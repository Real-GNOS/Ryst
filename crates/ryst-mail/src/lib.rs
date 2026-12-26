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
use ryst_records::article::{self, ArticleHeader, BoardDir, FH_SYSMAIL};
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
                        file.write_all(&text).map_err(|source| RecordError::Io {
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
        record.title[..title_bytes.len()].copy_from_slice(&title_bytes);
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

    /// 记录一条已经存在的信件（转寄/链接投递用，M3）。
    pub fn append_record(&self, record: &ArticleHeader) -> Result<(), RecordError> {
        self.ensure_dir()?;
        article::append_record(self.dir().join(".DIR"), record)
    }

    fn body_path(&self, filetime: i32) -> PathBuf {
        self.dir().join(format!("M.{filetime}.A"))
    }
}

/// 未读信数：`mailsize` 之外 YTHT 另有“未读”标记（`accessed & FH_READ`），
/// 这里按“索引里有、且没有被读过的标记”粗算——目前等于信件总数，`ryst` 读到一封
/// 就置位并写回由 M2 后续的阅读器负责（见 ROADMAP）。
#[must_use]
pub fn unread_count(root: &Path, userid: &str) -> usize {
    let box_ = Mailbox::new(root, userid);
    box_.index().map(|index| index.len()).unwrap_or(0)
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

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}
