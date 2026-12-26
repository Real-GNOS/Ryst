//! 站内信件：`libythtbbs/mail.c` 的 Rust 版（M2）。
//!
//! 磁盘布局全部来自 YTHT：
//!
//! | 数据 | 路径 | 出处 |
//! |---|---|---|
//! | 信箱目录 | `<bbshome>/mail/<大写首字母>/<userid>/` | `user.c:31` `setmailfile()` |
//! | 信件索引 | `<bbshome>/mail/<X>/<userid>/.DIR` | `mail.c` `_mail_buf()` |
//! | 信件正文 | `<bbshome>/mail/<X>/<userid>/M.<filetime>.A` | 同上 `sprintf(fname, "M.%d.A", now)` |
//!
//! 信件正文的头三行（`mail.c` 的 `fprintf` 原文）：
//!
//! ```text
//! 寄信人: <sender>
//! 标  题: <title>
//! 发信站: <站点名> (<ctime>)
//!
//! <正文>
//! ```
//!
//! 注意和版内文章的区别：邮件是**寄信人/标  题/发信站**，文章是**发信人/标  题/发信站**；
//! 两者都不能混用，否则 YTHT 的 `strstr()` 找不到字段。
//!
//! 本 crate 只做“读、写、索引”，不含界面；`.DIR` 记录同样是 128 字节 `fileheader`，
//! 与版面共用 `ryst-records`。

#![deny(unsafe_code)]
#![warn(missing_docs)]

use std::path::{Path, PathBuf};

use ryst_records::RecordError;
use ryst_records::article::{self, ArticleHeader, BoardDir, FH_READ, FH_REPLIED, FH_SYSMAIL};
use ryst_records::passwd::PasswdFile;
use ryst_records::sizebyte::numbyte;

pub use ryst_board::decode_gbk;
pub use ryst_board::post::encode_gbk;

/// 一个用户的信箱。
#[derive(Clone, Debug)]
pub struct Mailbox {
    root: PathBuf,
    userid: String,
}

/// 一封信（索引记录 + 正文）。
#[derive(Clone, Debug)]
pub struct Mail {
    /// `.DIR` 里的记录。
    pub header: ArticleHeader,
    /// 正文（已从站点编码转成 UTF-8，含发信头）。
    pub body: String,
}

impl Mailbox {
    /// 绑定 `<bbshome>/mail/<X>/<userid>`；不创建目录。
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, userid: &str) -> Self {
        Self {
            root: root.into(),
            userid: userid.to_owned(),
        }
    }

    /// 站点根。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 信箱目录。
    #[must_use]
    pub fn dir(&self) -> PathBuf {
        let first = self
            .userid
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or('_');
        self.root
            .join("mail")
            .join(first.to_string())
            .join(&self.userid)
    }

    /// 建信箱目录（`mail.c` 在投递前 `mkdir(0775)`）。
    pub fn ensure_dir(&self) -> Result<(), RecordError> {
        let dir = self.dir();
        std::fs::create_dir_all(&dir).map_err(|source| RecordError::Io {
            path: dir.display().to_string(),
            source,
        })
    }

    /// 信件索引（`.DIR`）。信箱不存在时返回空。
    pub fn index(&self) -> Result<BoardDir, RecordError> {
        let path = self.dir().join(".DIR");
        if !path.exists() {
            return BoardDir::from_bytes(path.display().to_string(), Vec::new());
        }
        BoardDir::open(&path)
    }

    /// 全部信件，`.DIR` 顺序（旧 → 新）。洞跳过。
    pub fn mails(&self) -> Result<Vec<Mail>, RecordError> {
        let index = self.index()?;
        let mut out = Vec::new();
        for slot in 0..index.len() {
            let header = match index.get(slot) {
                Ok(header) => header,
                Err(_) => continue,
            };
            if header.filetime == 0 && header.owner[0] == 0 && header.title[0] == 0 {
                continue;
            }
            let body = self.read_text(&header).unwrap_or_default();
            out.push(Mail { header, body });
        }
        Ok(out)
    }

    /// 一封信的原始字节（站点编码）。
    pub fn read_bytes(&self, header: &ArticleHeader) -> Result<Vec<u8>, RecordError> {
        let path = self.body_path(header.filetime);
        std::fs::read(&path).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    /// 一封信的正文（UTF-8）。
    pub fn read_text(&self, header: &ArticleHeader) -> Result<String, RecordError> {
        Ok(decode_gbk(&self.read_bytes(header)?))
    }

    /// 投递一封信，返回它的 `filetime`。
    ///
    /// `sysmail` 对应 `accessed & FH_SYSMAIL`：系统公告不受信箱容量限制（`mail.c`
    /// `update_mailsize_up()` 的分支），这里只落标记，容量计算留给 M3 的站务层。
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        from: &str,
        from_nick: &str,
        title: &str,
        body: &str,
        site_name: &str,
        sysmail: bool,
    ) -> Result<i32, RecordError> {
        self.ensure_dir()?;
        let title_bytes = encode_gbk(title)?;
        if title_bytes.len() > 59 {
            return Err(RecordError::Io {
                path: self.dir().display().to_string(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "标题超过 59 字节（GBK 下约 29 个汉字）",
                ),
            });
        }
        let body_bytes = encode_gbk(body)?;

        // 头部三行是站点编码，按字节拼（不能过 String）。
        let mut text = Vec::new();
        text.extend_from_slice(&encode_gbk("寄信人: ")?);
        text.extend_from_slice(from.as_bytes());
        text.extend_from_slice(b" (");
        text.extend_from_slice(&encode_gbk(from_nick)?);
        text.extend_from_slice(b")\n");
        text.extend_from_slice(&encode_gbk("标  题: ")?);
        text.extend_from_slice(&title_bytes);
        text.extend_from_slice(b"\n");
        text.extend_from_slice(&encode_gbk("发信站: ")?);
        text.extend_from_slice(&encode_gbk(site_name)?);
        text.extend_from_slice(b" (");
        text.extend_from_slice(ryst_board::post::ctime_now().as_bytes());
        text.extend_from_slice(b")\n\n");
        text.extend_from_slice(&body_bytes);
        if !body_bytes.ends_with(b"\n") {
            text.push(b'\n');
        }

        self.deliver(&text, &title_bytes, from, sysmail)
    }

    /// 只做落盘：`text` 已经是整份信件字节（含头三行），`title_bytes` 是站点编码的标题。
    fn deliver(
        &self,
        text: &[u8],
        title_bytes: &[u8],
        from: &str,
        sysmail: bool,
    ) -> Result<i32, RecordError> {
        let dir = self.dir();
        let index_path = dir.join(".DIR");
        let existing = if index_path.exists() {
            BoardDir::open(&index_path)?
        } else {
            BoardDir::from_bytes(index_path.display().to_string(), Vec::new())?
        };

        // filetime 唯一：文件名与索引定位都只认它。
        let mut filetime = now_secs() as i32;
        for _ in 0..1024 {
            if existing.find_by_filetime(filetime).is_none() {
                let path = self.body_path(filetime);
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                {
                    Ok(mut file) => {
                        use std::io::Write;
                        file.write_all(text).map_err(|source| RecordError::Io {
                            path: path.display().to_string(),
                            source,
                        })?;
                        break;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        filetime += 1;
                        continue;
                    }
                    Err(source) => {
                        return Err(RecordError::Io {
                            path: path.display().to_string(),
                            source,
                        });
                    }
                }
            }
            filetime += 1;
        }

        let mut record = ArticleHeader {
            filetime,
            ..ArticleHeader::default()
        };
        record.title[..title_bytes.len()].copy_from_slice(title_bytes);
        // 信件记录同样 `fh_setowner()`：只留 userid，截断到 `.`/`@`/空格。
        let owner = encode_gbk(from)?;
        let cut = owner
            .iter()
            .position(|b| *b == b'.' || *b == b'@' || *b == b' ')
            .unwrap_or(owner.len());
        let n = cut.min(13);
        record.owner[..n].copy_from_slice(&owner[..n]);
        record.sizebyte = numbyte(u32::try_from(text.len()).unwrap_or(u32::MAX));
        record.accessed = if sysmail { FH_SYSMAIL } else { 0 };

        article::append_record(&index_path, &record)?;
        Ok(filetime)
    }

    /// 标记为已读并写回索引（`mail.c:706`：读信后 `accessed |= FH_READ`）。
    pub fn mark_read(&self, header: &ArticleHeader) -> Result<(), RecordError> {
        self.mark(header, FH_READ)
    }

    /// 标记为已回信（`mail.c:770`：`accessed |= FH_REPLIED`）。
    pub fn mark_replied(&self, header: &ArticleHeader) -> Result<(), RecordError> {
        self.mark(header, FH_REPLIED)
    }

    fn mark(&self, header: &ArticleHeader, bit: u32) -> Result<(), RecordError> {
        let mut index = self.index()?;
        let Some(slot) = index.find_by_filetime(header.filetime) else {
            return Ok(());
        };
        let mut record = index.get(slot)?;
        if record.accessed & bit == bit {
            return Ok(());
        }
        record.accessed |= bit;
        index.update_record(slot, &record)
    }

    /// 删掉一封信：记录物理移除 + 正文移进 `mail/.junk` + `mailsize` 扣减。
    ///
    /// `mail.c` 的 `mail_del()` 走 `delete_dir_callback`（`memmove` + `ftruncate`）
    /// 再 `deltree()`。`deltree()` **不真删**：它把文件 rename 到
    /// `<bbshome>/mail/.junk/<相对路径>`，相对路径里的 `/` 被 `normalize()` 换成 `:`
    /// （`ythtlib/strop.c`），所以落点是 `mail/.junk/T:test:M.123.A`。重名时追加
    /// `+0`、`+1`……（`deltree()` 的 1000 次重试）。`Ctrl+E` 翻拣垃圾就是把这个目录里
    /// 自己的信重新投回信箱。
    pub fn delete(&self, header: &ArticleHeader) -> Result<bool, RecordError> {
        let mut index = self.index()?;
        let removed = index.remove_by_filetime(header.filetime)?;
        if !removed {
            return Ok(false);
        }
        let path = self.body_path(header.filetime);
        match std::fs::rename(
            &path,
            unique_path(&junk_path(&self.root, &self.userid, header.filetime))?,
        ) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(RecordError::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        }
        // 容量扣减失败不算删信失败（信已经没了），由调用方记日志。
        let _ = reduce_mailsize(
            &self.root,
            &self.userid,
            ryst_records::sizebyte::bytenum(header.sizebyte),
        );
        Ok(true)
    }

    /// 翻拣垃圾：把 `mail/.junk` 里属于本信箱的信重新投回信箱（`mail.c mail_rjunk()`）。
    ///
    /// 原信正文（含旧头三行）整份成为新信的正文，新信头用垃圾文件里记的标题与寄信人，
    /// 和 `system_mail_file()` 一致。拣回来的垃圾文件随即删除。返回拣回的封数。
    pub fn pick_junk(&self, site_name: &str) -> Result<usize, RecordError> {
        let junk = self.root.join("mail").join(".junk");
        let prefix = format!("{}:{}:", mytoupper(&self.userid), self.userid);
        let entries = match std::fs::read_dir(&junk) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(source) => {
                return Err(RecordError::Io {
                    path: junk.display().to_string(),
                    source,
                });
            }
        };
        let mut picked = 0usize;
        for entry in entries {
            let entry = entry.map_err(|source| RecordError::Io {
                path: junk.display().to_string(),
                source,
            })?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with(&prefix) || !name[prefix.len()..].starts_with("M.") {
                continue;
            }
            let path = entry.path();
            let bytes = std::fs::read(&path).map_err(|source| RecordError::Io {
                path: path.display().to_string(),
                source,
            })?;
            let (sender, title) = header_fields(&bytes);
            // `system_mail_file()` 是把整份垃圾文件当正文塞进新信的（连旧信头一起），
            // 所以这里 body 用整个 `bytes`，不要只取旧正文。
            let text = render_bytes(&sender, "", &title, &bytes, site_name);
            if self.deliver(&text, &title, &sender, false).is_err() {
                continue;
            }
            let _ = std::fs::remove_file(&path);
            picked += 1;
        }
        Ok(picked)
    }

    /// 我在这个信箱里**还能撤回**的信：寄信人是我、收信人还没读（`m_cancel_1()`：
    /// `!strncmp(me, fh2owner(fh)) && !(fh->accessed & FH_READ)`）。
    pub fn recallable(&self, me: &str) -> Result<Vec<ArticleHeader>, RecordError> {
        let index = self.index()?;
        Ok((0..index.len())
            .filter_map(|slot| index.get(slot).ok())
            .filter(|header| {
                header.filetime != 0
                    && header.accessed & FH_READ == 0
                    && header.real_author() == me.as_bytes()
            })
            .collect())
    }

    /// 撤回一封信（`m_cancel()`）：先在自己的信箱里留一份
    /// `[系统]撤回的邮件备份`，再把收信人那封的正文换成
    /// `本文已经于 <ctime> 被 <me> 撤回`（头三行保留、后面整段截掉）。
    pub fn recall(
        &self,
        header: &ArticleHeader,
        me: &str,
        backup: &Mailbox,
        site_name: &str,
    ) -> Result<(), RecordError> {
        // 以磁盘上的记录为准：调用方手里的 header 可能是读信之前拷的旧值。
        let index = self.index()?;
        let Some(slot) = index.find_by_filetime(header.filetime) else {
            return Err(RecordError::Io {
                path: self.dir().display().to_string(),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "这封信已经不在索引里"),
            });
        };
        let header = &index.get(slot)?;
        if header.accessed & FH_READ != 0 || header.real_author() != me.as_bytes() {
            return Err(RecordError::Io {
                path: self.dir().display().to_string(),
                source: std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "只能撤回自己寄出且对方还没读的信",
                ),
            });
        }
        backup.ensure_dir()?;
        let bytes = self.read_bytes(header)?;
        // 备份：正文用原信整份内容（和 `system_mail_file(buf, …, "[系统]撤回的邮件备份", …)`
        // 一样，连旧信头一起搬）。
        let stamp = ryst_board::post::ctime_now();
        let backup_text = render_bytes(
            me,
            "",
            &encode_gbk("[系统]撤回的邮件备份")?,
            &bytes,
            site_name,
        );
        backup.deliver(
            &backup_text,
            &encode_gbk("[系统]撤回的邮件备份")?,
            me,
            false,
        )?;

        let mut rewritten = bytes[..header_len(&bytes)].to_vec();
        rewritten.extend_from_slice(&encode_gbk(&format!("本文已经于 {stamp} 被 {me} 撤回\n"))?);
        let path = self.body_path(header.filetime);
        std::fs::write(&path, &rewritten).map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })?;

        // 收信人那边现在是“说明文字”，大小按新文件重算（`DIR_do_editmail()` 的净变化）。
        let before = ryst_records::sizebyte::bytenum(header.sizebyte);
        let after = u32::try_from(rewritten.len()).unwrap_or(u32::MAX);
        if before > after {
            let _ = reduce_mailsize(&self.root, &self.userid, before - after);
        } else {
            let _ = bump_mailsize(&self.root, &self.userid, after - before);
        }
        Ok(())
    }

    /// 记录一条已经存在的信件（转寄/链接投递用，M3）。
    pub fn append_record(&self, record: &ArticleHeader) -> Result<(), RecordError> {
        self.ensure_dir()?;
        article::append_record(self.dir().join(".DIR"), record)
    }

    fn body_path(&self, filetime: i32) -> PathBuf {
        self.dir().join(format!("M.{filetime}.A"))
    }
}

/// `deltree()` 的落点：`mail/.junk/<大写首字母>:<userid>:M.<filetime>.A`。
/// `normalize()` 把相对路径里的 `/` 换成 `:`。
#[must_use]
pub fn junk_path(root: &Path, userid: &str, filetime: i32) -> PathBuf {
    root.join("mail")
        .join(".junk")
        .join(format!("{}:{}:M.{filetime}.A", mytoupper(userid), userid))
}

fn unique_path(path: &Path) -> Result<PathBuf, RecordError> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| RecordError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        return Ok(path.to_path_buf());
    }
    let base = path.to_string_lossy().into_owned();
    for i in 0..1000 {
        let candidate = PathBuf::from(format!("{base}+{i}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(RecordError::Io {
        path: base,
        source: std::io::Error::new(std::io::ErrorKind::AlreadyExists, "垃圾箱里重名太多"),
    })
}

/// `mytoupper()`：只把首字母（ASCII）转大写。
fn mytoupper(text: &str) -> char {
    text.chars()
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('_')
}

/// 信件头（三行 + 空行）的字节长度；没有空行就整份算头。
fn header_len(bytes: &[u8]) -> usize {
    bytes
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .map_or(bytes.len(), |at| at + 2)
}

/// 从信件头里取 `寄信人:` 与 `标  题:`（站点编码原样字节）。
fn header_fields(bytes: &[u8]) -> (String, Vec<u8>) {
    let head = &bytes[..header_len(bytes)];
    let text = decode_gbk(head);
    let mut sender = String::new();
    let mut title = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("寄信人: ") {
            // `寄信人: uid (nick)`：只取 userid。
            sender = rest.split(' ').next().unwrap_or("").to_owned();
        } else if let Some(rest) = line.strip_prefix("标  题: ") {
            title = encode_gbk(rest).unwrap_or_default();
        }
    }
    (sender, title)
}

/// 拼一份信件（头三行 + 空行 + 正文），全按站点编码字节拼。
fn render_bytes(sender: &str, nick: &str, title: &[u8], body: &[u8], site_name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&encode_gbk("寄信人: ").unwrap_or_default());
    out.extend_from_slice(&encode_gbk(sender).unwrap_or_default());
    if !nick.is_empty() {
        out.extend_from_slice(b" (");
        out.extend_from_slice(&encode_gbk(nick).unwrap_or_default());
        out.extend_from_slice(b")");
    }
    out.push(b'\n');
    out.extend_from_slice(&encode_gbk("标  题: ").unwrap_or_default());
    out.extend_from_slice(title);
    out.push(b'\n');
    out.extend_from_slice(&encode_gbk("发信站: ").unwrap_or_default());
    out.extend_from_slice(&encode_gbk(site_name).unwrap_or_default());
    out.extend_from_slice(b" (");
    out.extend_from_slice(ryst_board::post::ctime_now().as_bytes());
    out.extend_from_slice(b")\n\n");
    out.extend_from_slice(body);
    if !body.ends_with(b"\n") {
        out.push(b'\n');
    }
    out
}

/// 未读信数：索引里没有 `FH_READ` 的记录条数（`mail.c:638` 同款判断）。
#[must_use]
pub fn unread_count(root: &Path, userid: &str) -> usize {
    let box_ = Mailbox::new(root, userid);
    let Ok(index) = box_.index() else {
        return 0;
    };
    (0..index.len())
        .filter_map(|slot| index.get(slot).ok())
        .filter(|header| header.filetime != 0 && header.accessed & FH_READ == 0)
        .count()
}

/// 给信箱记上“用了多少 KB”（`update_mailsize_up`）：`userec.mailsize` 是 i16，
/// 溢出按 `SHRT_MAX` 截断（`mail.c` 同款）。
pub fn bump_mailsize(root: &Path, userid: &str, size_bytes: u32) -> Result<i16, RecordError> {
    let _lock = ryst_records::lock::PasswdLock::acquire(root)?;
    let path = root.join(".PASSWDS");
    let mut file = PasswdFile::open(&path)?;
    let Some(index) = file.find(userid.as_bytes()) else {
        return Err(RecordError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "没有这个用户"),
        });
    };
    let Some(mut record) = file.iter().nth(index) else {
        return Err(RecordError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "没有这个用户"),
        });
    };
    let kb = i16::try_from(size_bytes / 1024).unwrap_or(1).max(1);
    record.mailsize = record.mailsize.saturating_add(kb);
    file.set(index, &record)?;
    file.save()?;
    Ok(record.mailsize)
}

/// `update_mailsize_down()`：按字节约算 KB 扣减，扣到 0 为止。
pub fn reduce_mailsize(root: &Path, userid: &str, size_bytes: u32) -> Result<i16, RecordError> {
    let _lock = ryst_records::lock::PasswdLock::acquire(root)?;
    let path = root.join(".PASSWDS");
    let mut file = PasswdFile::open(&path)?;
    let Some(index) = file.find(userid.as_bytes()) else {
        return Err(RecordError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "没有这个用户"),
        });
    };
    let Some(mut record) = file.iter().nth(index) else {
        return Err(RecordError::Io {
            path: path.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "没有这个用户"),
        });
    };
    let kb = i16::try_from(size_bytes / 1024).unwrap_or(i16::MAX).max(1);
    record.mailsize = record.mailsize.saturating_sub(kb).max(0);
    file.set(index, &record)?;
    file.save()?;
    Ok(record.mailsize)
}

/// 回信标题：已经是 `Re:` 开头就原样，否则加 `Re: `（`mail.c:752`）。
#[must_use]
pub fn reply_title(title: &str) -> String {
    if title.len() >= 3 && title[..3].eq_ignore_ascii_case("Re:") {
        title.to_owned()
    } else {
        format!("Re: {title}")
    }
}

/// 引文块：`【 在 <who> 的来信中提到: 】` + 原文正文（跳过信头三行与空行）。
///
/// 抬头取自 `bbs.c:1458` 的 `fprintf(outf, "\n【 在 %-.55s 的来信中提到: 】\n", quser)`；
/// 每行前缀 `: ` 对应 `quote_mode == 'A'`。`max_lines` 限制引用长度，超出的用
/// `...` 截断，避免回信变成整封转发。
#[must_use]
pub fn quote_block(who: &str, body: &str, max_lines: usize) -> String {
    let mut out = format!("\n【 在 {who} 的来信中提到: 】\n");
    let mut lines = 0;
    for line in body.split('\n').skip(4) {
        if max_lines > 0 && lines >= max_lines {
            out.push_str(": ...\n");
            break;
        }
        if line.is_empty() {
            continue;
        }
        out.push_str(": ");
        out.push_str(line);
        out.push('\n');
        lines += 1;
    }
    out
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}
