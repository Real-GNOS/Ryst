//! 发帖：正文文件 + `.DIR` 记录，两个都写对了 YTHT 才认。
//!
//! ## 正文文件长什么样
//!
//! YTHT 的正文文件是**带着发信头的纯文本**，格式来自 `src/edit.c` `write_header()`：
//!
//! ```text
//! 发信人: <uid> (<nick>), 信区: <board>
//! 标  题: <title>
//! 发信站: <site> (<ctime 前 24 字节>), 本站(<domain>)
//!
//! <正文>
//! ```
//!
//! 三处细节不能自己发明：
//!
//! - `标  题:` 中间是**两个空格**（`fprintf(fp, "标  题: %s\n")`）。写成“标题:”之后
//!   `bbs.c` 里 `strstr(buf, "标  题: ")` 就找不到标题，转信/合集都会丢标题。
//! - 发信站行用 `%24.24s` 截 `ctime()` 的前 24 字节——`ctime` 结尾的 `\n` 被截掉，
//!   于是这一行没有换行符，紧跟 `, 本站(...)` 再换行。
//! - 头部之后是**一个空行**（`fprintf(fp, "\n\n")`：先结束发信站行，再空一行）。
//!
//! ## 落盘顺序
//!
//! 1. 先 `create_new` 正文文件（`O_EXCL`）：`filetime` 撞车的第二个写者会直接失败，
//!    换个 `filetime` 重试——这就是 YTHT `link()` 冲突重试的等价物。
//! 2. 再 `flock(LOCK_EX)` 住 `.DIR` 追加 128 字节记录（`libythtbbs/record.c:123`
//!    `append_record_callback`：`O_APPEND` + `flock`）。
//!
//! 顺序反过来会出现“索引里有、正文没有”的文章——读者点进去就是坏帖。

use std::io::Write;

use ryst_records::RecordError;
use ryst_records::article::{self, ArticleHeader, BoardDir, FH_DEL, FH_DIGEST, FH_MARKED, FH_SPEC};
use ryst_records::sizebyte::numbyte;

use crate::Board;

/// 发帖参数。
pub struct Post<'a> {
    /// 作者 userid。
    pub author: &'a str,
    /// 昵称（`userec.username`），写进发信头的括号里。
    pub nick: &'a str,
    /// 标题（UTF-8，落盘转 GBK）。
    pub title: &'a str,
    /// 正文（UTF-8，落盘转 GBK）。
    pub body: &'a str,
    /// 站点名（`MY_BBS_NAME`）。
    pub site_name: &'a str,
    /// 站点域名（`MY_BBS_DOMAIN`）。
    pub domain: &'a str,
    /// 回复时传父帖：`thread` 字段用它的 `thread`（0 则用它的 `filetime`）。
    pub parent: Option<&'a ArticleHeader>,
}

/// 改帖的入参：除 `filetime` 外全要（正文重写，标题也一起写）。
pub struct Edit<'a> {
    /// 原文记录（决定 `filetime` 与落盘文件名）。
    pub header: &'a ArticleHeader,
    /// 作者 userid。
    pub author: &'a str,
    /// 昵称。
    pub nick: &'a str,
    /// 新标题。
    pub title: &'a str,
    /// 新正文。
    pub body: &'a str,
    /// 站点名。
    pub site_name: &'a str,
    /// 站点域名。
    pub domain: &'a str,
}

/// 发帖结果。
pub struct Posted {
    /// 落盘的记录（已含 `filetime`）。
    pub header: ArticleHeader,
}

/// UTF-8 → 站点编码（GBK）。有字符编不出来就报错，不静默变成 `&#NNNN;`。
pub fn encode_gbk(text: &str) -> Result<Vec<u8>, RecordError> {
    let (bytes, _, had_errors) = encoding_rs::GBK.encode(text);
    if had_errors {
        return Err(RecordError::Io {
            path: "gbk".to_owned(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "正文里有 GBK 编不出来的字符（emoji 之类）",
            ),
        });
    }
    Ok(bytes.into_owned())
}

/// `ctime()` 的等价输出：`Thu Dec 26 12:00:00 2026`。
///
/// 自己算而不是引 `time` crate：这里只要 `%a %b %e %H:%M:%S %Y` 一个格式，
/// 而 `chrono`/`time` 的本地时区支持会拖进一堆平台代码。
/// `ctime()` 的等价物（C 的 24 字节格式：`Thu Dec 26 14:58:34 2026`）。
///
/// 自己算而不引 `time`/`chrono`：只需要这一种格式，且要保证日号用空格补齐（`%e`）。
#[must_use]
pub fn ctime_like(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // 1970-01-01 是周四。
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days % 7) as usize];
    // 公历年月日（Howard Hinnant 的 civil_from_days）。
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // ctime 的日期是两位空格对齐（`%e`）：个位数日期前面补空格。
    format!(
        "{weekday} {} {:>2} {:02}:{:02}:{:02} {year}",
        months[(month - 1) as usize],
        day,
        hour,
        minute,
        second
    )
}

impl Board {
    /// 写一篇新帖。返回落盘的记录。
    pub fn post(&self, post: &Post<'_>) -> Result<Posted, RecordError> {
        // 标题：C 侧 `title[60]`，留一个 NUL 位。
        let title_bytes = encode_gbk(post.title)?;
        if title_bytes.len() > 59 {
            return Err(RecordError::Io {
                path: "title".to_owned(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "标题超过 59 字节（GBK 下约 29 个汉字）",
                ),
            });
        }
        let body_bytes = encode_gbk(post.body)?;
        let now = now_secs();
        let thread = match post.parent {
            Some(parent) if parent.thread != 0 => parent.thread,
            Some(parent) => parent.filetime,
            None => 0,
        };

        // filetime 必须单版唯一：正文文件名与 `.DIR` 定位都只认它。
        let dir_path = self.root().join("boards").join(self.name()).join(".DIR");
        let existing = BoardDir::open(&dir_path).unwrap_or_else(|_| {
            BoardDir::from_bytes(dir_path.display().to_string(), Vec::new()).unwrap()
        });
        let mut filetime = now as i32;
        let mut created = None;
        let mut text_len = 0_u32;
        for _ in 0..1024 {
            if existing.find_by_filetime(filetime).is_some() {
                filetime += 1;
                continue;
            }
            let text = render(post, self.name(), &title_bytes, &body_bytes, filetime);
            match self.create_body_file(filetime, &text) {
                Ok(()) => {
                    text_len = u32::try_from(text.len()).unwrap_or(u32::MAX);
                    created = Some(text);
                    break;
                }
                // 另一个进程抢先占了这个 filetime：换下一个。
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    filetime += 1;
                }
                Err(source) => {
                    return Err(RecordError::Io {
                        path: dir_path.display().to_string(),
                        source,
                    });
                }
            }
        }
        let Some(_) = created else {
            return Err(RecordError::Io {
                path: dir_path.display().to_string(),
                source: std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "连续 1024 个 filetime 都被占用",
                ),
            });
        };

        let mut record = ArticleHeader {
            filetime,
            thread: if thread == 0 { filetime } else { thread },
            ..ArticleHeader::default()
        };
        record.title[..title_bytes.len()].copy_from_slice(&title_bytes);
        // `owner` 存的是 **userid，且截断到第一个 `.`/`@`/空格**（`fh_setowner()`，
        // `article.c:53`）。昵称不落在这里——它只出现在正文发信头的括号里。
        let owner_bytes = encode_gbk(post.author)?;
        let cut = owner_bytes
            .iter()
            .position(|b| *b == b'.' || *b == b'@' || *b == b' ')
            .unwrap_or(owner_bytes.len());
        let n = cut.min(13);
        record.owner[..n].copy_from_slice(&owner_bytes[..n]);
        // `sizebyte` 是 `numbyte(正文文件字节数)` 的分档编码（`src/post.c` 写记录时同款），
        // 不是 0：0 会让 YTHT 的列表把每篇帖都显示成“空”。
        record.sizebyte = numbyte(text_len);
        record.accessed = ryst_records::article::FH_READ;

        article::append_record(&dir_path, &record)?;
        Ok(Posted { header: record })
    }

    /// 改帖：用**同一个 `filetime`** 重写正文文件，并刷新 `.DIR` 记录里的
    /// `edittime` / `sizebyte`（`edit.c` 的 `write_header()` 每次存盘都重写整份头，
    /// 发信站时间取“这次存盘的时间”，没有额外的“修改于”标记）。
    pub fn edit(&self, edit: &Edit<'_>) -> Result<ArticleHeader, RecordError> {
        let title_bytes = encode_gbk(edit.title)?;
        if title_bytes.len() > 59 {
            return Err(RecordError::Io {
                path: edit.title.to_owned(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "标题超过 59 字节（GBK 下约 29 个汉字）",
                ),
            });
        }
        let body_bytes = encode_gbk(edit.body)?;
        let post = Post {
            author: edit.author,
            nick: edit.nick,
            title: edit.title,
            body: edit.body,
            site_name: edit.site_name,
            domain: edit.domain,
            parent: None,
        };
        let text = render(
            &post,
            self.name(),
            &title_bytes,
            &body_bytes,
            edit.header.filetime,
        );
        let target = self.body_path(edit.header.filetime);
        // 先写临时文件再 rename：中途崩掉不会留下半个正文。
        let temp = target.with_extension("A.tmp");
        std::fs::write(&temp, &text).map_err(|source| RecordError::Io {
            path: temp.display().to_string(),
            source,
        })?;
        std::fs::rename(&temp, &target).map_err(|source| RecordError::Io {
            path: target.display().to_string(),
            source,
        })?;

        let dir_path = self.root().join("boards").join(self.name()).join(".DIR");
        let mut dir = BoardDir::open(&dir_path)?;
        let Some(slot) = dir.find_by_filetime(edit.header.filetime) else {
            return Err(RecordError::Io {
                path: dir_path.display().to_string(),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "这帖已经不在 .DIR 里"),
            });
        };
        let mut record = dir.get(slot)?;
        record.title = [0u8; 60];
        record.title[..title_bytes.len()].copy_from_slice(&title_bytes);
        record.edittime = now_secs() as i32;
        record.sizebyte = numbyte(u32::try_from(text.len()).unwrap_or(u32::MAX));
        dir.update_record(slot, &record)?;
        Ok(record)
    }

    /// 删帖（`cancelpost()`）：先把记录抄进 `.DELETED`（版主删自己的进 `.JUNK`），
    /// 再给 `.DIR` 里的原记录打 `FH_DEL`。
    ///
    /// 正文文件**不移动也不删除**（`article.c:279` 的注释写明“filename is not changed”），
    /// 这样回复链里的 `filetime` 仍然指得到东西。
    pub fn cancel(
        &self,
        header: &ArticleHeader,
        userid: &str,
        owned: bool,
    ) -> Result<(), RecordError> {
        let dir_path = self.root().join("boards").join(self.name()).join(".DIR");
        let mut dir = BoardDir::open(&dir_path)?;
        let Some(slot) = dir.find_by_filetime(header.filetime) else {
            return Err(RecordError::Io {
                path: dir_path.display().to_string(),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "这帖已经不在 .DIR 里"),
            });
        };
        let mut record = dir.get(slot)?;
        if record.accessed & FH_DEL != 0 {
            return Ok(());
        }

        // 存档记录：清标记、`deltime` 记天数、标题变 “标题 - 删帖人”（`%-32.32s`）。
        let mut archived = record;
        archived.accessed &= !(FH_MARKED | FH_SPEC | FH_DIGEST);
        archived.deltime = u8::try_from((now_secs() / 86400) % 100).unwrap_or(0);
        let stamped = format!("{} - {userid}", crate::title_of(&record));
        let stamped = encode_gbk(&stamped)?;
        let stamped = &stamped[..stamped.len().min(32)];
        archived.title = [0u8; 60];
        archived.title[..stamped.len()].copy_from_slice(stamped);

        let board_dir = self.root().join("boards").join(self.name());
        let archive = board_dir.join(if owned { ".JUNK" } else { ".DELETED" });
        ryst_records::article::append_record(&archive, &archived)?;

        record.accessed |= FH_DEL;
        dir.update_record(slot, &record)?;
        Ok(())
    }

    /// 正文文件路径。
    fn body_path(&self, filing: i32) -> std::path::PathBuf {
        let mut header = ArticleHeader {
            filetime: filing,
            ..ArticleHeader::default()
        };
        header.accessed = 0;
        self.root()
            .join("boards")
            .join(self.name())
            .join(header.body_filename())
    }

    fn create_body_file(&self, filing: i32, text: &[u8]) -> std::io::Result<()> {
        let path = self.body_path(filing);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(text)?;
        file.flush()?;
        Ok(())
    }
}

/// 拼出正文文件全文（含发信头）。
///
/// 头部的三行是**站点编码**字节：标题和正文已经转成 GBK，所以这里按字节拼，
/// 不经过 `String`（混进去会把非法 UTF-8 的 GBK 字节搞坏）。
fn render(post: &Post<'_>, board: &str, title: &[u8], body: &[u8], filetime: i32) -> Vec<u8> {
    // 关键字面量一律走 GBK：整份文件必须是站点编码，混入 UTF-8 会让 YTHT 的
    // `strstr("发信人: ")` 直接失配。
    let mut out = Vec::new();
    out.extend_from_slice(&encode_gbk("发信人: ").unwrap_or_default());
    out.extend_from_slice(post.author.as_bytes());
    out.extend_from_slice(b" (");
    out.extend_from_slice(&encode_gbk(post.nick).unwrap_or_default());
    out.extend_from_slice(b"), ");
    out.extend_from_slice(&encode_gbk("信区: ").unwrap_or_default());
    out.extend_from_slice(&encode_gbk(board).unwrap_or_default());
    out.extend_from_slice(b"\n");
    // 「标  题」中间是两个空格，照 `edit.c` 的 fprintf 原样写。
    out.extend_from_slice(&encode_gbk("标  题: ").unwrap_or_default());
    out.extend_from_slice(title);
    out.extend_from_slice(b"\n");
    out.extend_from_slice(&encode_gbk("发信站: ").unwrap_or_default());
    out.extend_from_slice(&encode_gbk(post.site_name).unwrap_or_default());
    out.extend_from_slice(b" (");
    out.extend_from_slice(ctime_like(i64::from(filetime)).as_bytes());
    out.extend_from_slice(b"), ");
    out.extend_from_slice(&encode_gbk("本站(").unwrap_or_default());
    out.extend_from_slice(&encode_gbk(post.domain).unwrap_or_default());
    out.extend_from_slice(b")\n\n");
    out.extend_from_slice(body);
    if !body.ends_with(b"\n") {
        out.push(b'\n');
    }
    out
}

/// 当前时间的 `ctime()` 形式，写发信头用。
#[must_use]
pub fn ctime_now() -> String {
    ctime_like(now_secs())
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// `append_record_callback` 的等价物：`O_APPEND` + `flock(LOCK_EX)`。
/// `numposts` 自增：`post.c` 发完帖会 `user->numposts++` 并写回 `.PASSWDS`。
///
/// 整段在 `.PASSWDS.lock` 的排他锁里做（`lock_passwd()` 语义）：读 → 改一条 →
/// 整文件写回。失败**不能**让已经落盘的帖子作废，所以调用方只记日志。
pub fn bump_numposts(root: &std::path::Path, userid: &str) -> Result<u32, RecordError> {
    let _lock = ryst_records::lock::PasswdLock::acquire(root)?;
    let path = root.join(".PASSWDS");
    let mut file = ryst_records::passwd::PasswdFile::open(&path)?;
    let key = encode_gbk(userid)?;
    let Some(index) = file.find(&key) else {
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
    record.numposts = record.numposts.saturating_add(1);
    file.set(index, &record)?;
    file.save()?;
    Ok(record.numposts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctime_matches_libc_format() {
        // 2026-12-26 04:00:00 UTC
        assert_eq!(ctime_like(1_798_257_600), "Sat Dec 26 04:00:00 2026");
        // 1970-01-01 00:00:00 UTC 是周四
        assert_eq!(ctime_like(0), "Thu Jan  1 00:00:00 1970");
    }

    #[test]
    fn unencodable_text_is_rejected() {
        assert!(encode_gbk("正常").is_ok());
        assert!(encode_gbk("emoji 😀").is_err());
    }
}
