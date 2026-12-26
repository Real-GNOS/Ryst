//! 站内讯息（MSG）：`libythtbbs/msg.c` 的磁盘格式，逐字节对齐。
//!
//! 每个用户在自己 home 下有三个文件：
//!
//! | 文件 | 内容 | 出处 |
//! |---|---|---|
//! | `msgindex` | **前 4 字节 `i32` = 已读位置**，其后是 `msghead` 数组（收到的 + 自己发的副本） | `save_msgtext()` / `get_msgcount()` |
//! | `msgindex2` | 前 4 字节是**已读条数**，其后只有 `sent == 0` 的（收到的）头 | 同上 |
//! | `msgcontent` | 正文池，`\0` 结尾；`head.pos` / `head.len` 索引 | `load_msgtext()` |
//!
//! `msghead` 是 40 字节（`tools/msg_probe.c` 实测）：
//!
//! ```text
//!  0 pos(i32)  4 len(i32)  8 sent(u8)  9 mode(u8)  10 id[14]
//! 24 time(i64)  32 frompid(i32)  36 topid(i32)
//! ```
//!
//! 未读数 = `count(msgindex2) - readpos`（`get_unreadcount()`），读一条就是把
//! `msgindex2` 的 `readpos` 加一（`get_unreadmsg()`）。
//!
//! 正文一律 GBK：站点数据是老程序也要读的，UTF-8 会让它显示乱码。

#![deny(unsafe_code)]
#![warn(missing_docs)]

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ryst_records::RecordError;

/// `sizeof(struct msghead)`（`tools/msg_probe.c` 实测，LP64）。
pub const HEAD_SIZE: usize = 40;
/// `MAX_MSG_SIZE`（`msg.h`）：单条正文上限（含结尾 `\0`）。
pub const MAX_MSG_SIZE: usize = 1024;
/// `MAXMESSAGE`（`ythtbbs.h`）：对方积压超过这个数就不再收。
pub const MAX_MESSAGE: i32 = 5;
/// `struct msghead.id` 的长度（`IDLEN + 2`）。
pub const ID_SIZE: usize = 14;

/// 一条讯息头。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsgHead {
    /// 正文在 `msgcontent` 里的偏移。
    pub pos: i32,
    /// 正文长度（含结尾 `\0`）。
    pub len: i32,
    /// 这条是“自己发出的副本”吗（`sent`）。
    pub sent: bool,
    /// `mode`：0 站长公告、2 普通讯息（`translate_msg()` 只区分这三种）。
    pub mode: u8,
    /// `sent == 0` 时是发件人，`sent == 1` 时是收件人。
    pub id: String,
    /// 发送时间（`time_t`）。
    pub time: i64,
    /// 发送方 pid（单进程站点恒 0）。
    pub frompid: i32,
    /// 接收方 pid（单进程站点恒 0）。
    pub topid: i32,
}

impl MsgHead {
    /// 序列化成 40 字节（小端，与 `struct msghead` 的内存布局一致）。
    #[must_use]
    pub fn to_bytes(&self) -> [u8; HEAD_SIZE] {
        let mut out = [0u8; HEAD_SIZE];
        out[0..4].copy_from_slice(&self.pos.to_le_bytes());
        out[4..8].copy_from_slice(&self.len.to_le_bytes());
        out[8] = u8::from(self.sent);
        out[9] = self.mode;
        let id = self.id.as_bytes();
        let take = id.len().min(ID_SIZE - 1);
        out[10..10 + take].copy_from_slice(&id[..take]);
        out[24..32].copy_from_slice(&self.time.to_le_bytes());
        out[32..36].copy_from_slice(&self.frompid.to_le_bytes());
        out[36..40].copy_from_slice(&self.topid.to_le_bytes());
        out
    }

    /// 从 40 字节解析；不足 40 字节返回 `None`。
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEAD_SIZE {
            return None;
        }
        let int = |at: usize| -> i32 {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&bytes[at..at + 4]);
            i32::from_le_bytes(buf)
        };
        let mut time = [0u8; 8];
        time.copy_from_slice(&bytes[24..32]);
        let raw_id = &bytes[10..24];
        let end = raw_id.iter().position(|b| *b == 0).unwrap_or(raw_id.len());
        Some(Self {
            pos: int(0),
            len: int(4),
            sent: bytes[8] != 0,
            mode: bytes[9],
            id: String::from_utf8_lossy(&raw_id[..end]).into_owned(),
            time: i64::from_le_bytes(time),
            frompid: int(32),
            topid: int(36),
        })
    }
}

/// 一个用户的讯息箱（`home/<X>/<userid>/` 下的三个文件）。
#[derive(Clone, Debug)]
pub struct Inbox {
    dir: PathBuf,
}

impl Inbox {
    /// 指向某个用户的讯息箱；目录不存在也照样返回（读的时候当空）。
    ///
    /// 路径是 `home/<大写首字母>/<userid>/`（`sethomefile()`）。
    #[must_use]
    pub fn new(bbshome: &Path, userid: &str) -> Self {
        let bucket = userid
            .chars()
            .next()
            .map(|first| first.to_uppercase().collect::<String>())
            .unwrap_or_default();
        Self {
            dir: bbshome.join("home").join(bucket).join(userid),
        }
    }

    /// 目录。
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn index(&self) -> PathBuf {
        self.dir.join("msgindex")
    }

    fn unread_index(&self) -> PathBuf {
        self.dir.join("msgindex2")
    }

    fn content(&self) -> PathBuf {
        self.dir.join("msgcontent")
    }

    /// 未读条数（`get_unreadcount()`）；没有 `msgindex2` 就是 0。
    #[must_use]
    pub fn unread(&self) -> i32 {
        let Ok(bytes) = std::fs::read(self.unread_index()) else {
            return 0;
        };
        if bytes.len() < 4 {
            return 0;
        }
        let count = (bytes.len() - 4) / HEAD_SIZE;
        let mut raw = [0u8; 4];
        raw.copy_from_slice(&bytes[0..4]);
        let read = i32::from_le_bytes(raw);
        if read >= count as i32 {
            0
        } else {
            count as i32 - read
        }
    }

    /// `msgindex` 里的总条数（含自己发的副本）。
    #[must_use]
    pub fn total(&self) -> usize {
        match std::fs::metadata(self.index()) {
            Ok(meta) if meta.len() > 4 => (meta.len() as usize - 4) / HEAD_SIZE,
            _ => 0,
        }
    }

    /// 所有头（`msgindex` 顺序，最旧在前）。
    #[must_use]
    pub fn heads(&self) -> Vec<MsgHead> {
        let Ok(bytes) = std::fs::read(self.index()) else {
            return Vec::new();
        };
        if bytes.len() <= 4 {
            return Vec::new();
        }
        bytes[4..]
            .chunks_exact(HEAD_SIZE)
            .filter_map(MsgHead::from_bytes)
            .collect()
    }

    /// 取一条正文（`load_msgtext()` 的语义：按 `pos`/`len` 读，`\0` 结尾）。
    #[must_use]
    pub fn text(&self, head: &MsgHead) -> String {
        let Ok(mut file) = std::fs::File::open(self.content()) else {
            return String::new();
        };
        if file.seek(SeekFrom::Start(head.pos.max(0) as u64)).is_err() {
            return String::new();
        }
        let len = (head.len.max(0) as usize).min(MAX_MSG_SIZE - 1);
        let mut buf = vec![0u8; len];
        let mut got = 0usize;
        while got < len {
            match file.read(&mut buf[got..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => got += n,
            }
        }
        buf.truncate(got);
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        ryst_board::decode_gbk(&buf[..end])
    }

    /// 读下一条未读（`get_unreadmsg()`）：把 `msgindex2` 的已读位置推进一格。
    ///
    /// 没有未读就返回 `None`；返回的是**推进之前**那一条。
    pub fn next_unread(&self) -> Option<(MsgHead, String)> {
        let path = self.unread_index();
        let bytes = std::fs::read(&path).ok()?;
        if bytes.len() < 4 {
            return None;
        }
        let count = (bytes.len() - 4) / HEAD_SIZE;
        let mut raw = [0u8; 4];
        raw.copy_from_slice(&bytes[0..4]);
        let read = i32::from_le_bytes(raw);
        if read >= count as i32 {
            return None;
        }
        let head = MsgHead::from_bytes(&bytes[4 + read as usize * HEAD_SIZE..])?;
        let text = self.text(&head);
        // 已读位置 +1（原版是就地写回那 4 字节）。
        let mut file = std::fs::OpenOptions::new().write(true).open(&path).ok()?;
        file.seek(SeekFrom::Start(0)).ok()?;
        file.write_all(&(read + 1).to_le_bytes()).ok()?;
        Some((head, text))
    }

    /// 删掉三个文件（`clear_msg()`）。
    pub fn clear(&self) -> Result<(), RecordError> {
        for path in [self.index(), self.unread_index(), self.content()] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(RecordError::Io {
                        path: path.display().to_string(),
                        source,
                    });
                }
            }
        }
        Ok(())
    }
}

/// 往一个用户自己的 `msgindex`/`msgcontent`（必要时 `msgindex2`）追加一条。
fn save(root: &Path, userid: &str, head: &MsgHead, text: &str) -> Result<(), RecordError> {
    let inbox = Inbox::new(root, userid);
    std::fs::create_dir_all(inbox.dir()).map_err(|source| RecordError::Io {
        path: inbox.dir().display().to_string(),
        source,
    })?;
    let mut body = text.as_bytes().to_vec();
    body.truncate(MAX_MSG_SIZE - 1);
    // 正文走 GBK（老程序要读），编不出来的字符直接报错而不是悄悄丢。
    let mut gbk = ryst_board::encode_gbk(&String::from_utf8_lossy(&body))?;
    gbk.push(0);
    gbk.truncate(MAX_MSG_SIZE);

    // 正文池先落盘，拿到偏移，再写头（原版 `save_msgtext()` 也是这个顺序）。
    let mut content = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(inbox.content())
        .map_err(|source| RecordError::Io {
            path: inbox.content().display().to_string(),
            source,
        })?;
    let pos = content
        .seek(SeekFrom::End(0))
        .map_err(|source| RecordError::Io {
            path: inbox.content().display().to_string(),
            source,
        })?;
    content.write_all(&gbk).map_err(|source| RecordError::Io {
        path: inbox.content().display().to_string(),
        source,
    })?;

    let head = MsgHead {
        pos: i32::try_from(pos).unwrap_or(i32::MAX),
        len: i32::try_from(gbk.len()).unwrap_or(i32::MAX),
        ..head.clone()
    };
    append_head(&inbox.index(), &head)?;
    if !head.sent {
        append_head(&inbox.unread_index(), &head)?;
    }
    Ok(())
}

/// 往 `msgindex*` 末尾追加一个头；文件不存在或太短就先写 4 字节的 0。
fn append_head(path: &Path, head: &MsgHead) -> Result<(), RecordError> {
    let io_error = |source: std::io::Error| RecordError::Io {
        path: path.display().to_string(),
        source,
    };
    // 追加写：绝不截断已有头，`truncate(false)` 是显式声明（clippy 要）。
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(io_error)?;
    let size = file.metadata().map_err(io_error)?.len();
    if size < 4 {
        file.set_len(0).map_err(io_error)?;
        file.seek(SeekFrom::Start(0)).map_err(io_error)?;
        file.write_all(&0i32.to_le_bytes()).map_err(io_error)?;
    }
    file.seek(SeekFrom::End(0)).map_err(io_error)?;
    file.write_all(&head.to_bytes()).map_err(io_error)?;
    Ok(())
}

/// 发一条讯息给 `to`，同时给 `from` 留一份 `sent = 1` 的副本。
///
/// 对应 `sendmsgfunc()`：对方积压超过 [`MAX_MESSAGE`] 就拒收；自己发给自己直接跳过。
pub fn deliver(
    bbshome: &Path,
    from: &str,
    to: &str,
    text: &str,
    now: i64,
) -> Result<i64, DeliverError> {
    if to.is_empty() {
        return Err(DeliverError::EmptyRecipient);
    }
    // `canmsg()`：只要有一方把对方列进 `rejects`，就不给送（双向黑名单）。
    if ryst_records::overrides::reject_between(bbshome, from.as_bytes(), to.as_bytes()) {
        return Err(DeliverError::Rejected);
    }
    let inbox = Inbox::new(bbshome, to);
    if inbox.unread() > MAX_MESSAGE {
        return Err(DeliverError::Backlog);
    }
    let received = MsgHead {
        pos: 0,
        len: 0,
        sent: false,
        mode: 2,
        id: from.to_owned(),
        time: now,
        frompid: 0,
        topid: 0,
    };
    save(bbshome, to, &received, text).map_err(DeliverError::Io)?;
    if !from.eq_ignore_ascii_case(to) {
        let sent = MsgHead {
            sent: true,
            id: to.to_owned(),
            ..received
        };
        save(bbshome, from, &sent, text).map_err(DeliverError::Io)?;
    }
    Ok(now)
}

/// 发讯息失败的原因。**不带面向用户的句子**：文案由会话层按 Fluent 取。
#[derive(Debug)]
pub enum DeliverError {
    /// 收件人为空。
    EmptyRecipient,
    /// 对方积压超过 [`MAX_MESSAGE`] 条。
    Backlog,
    /// `rejects` 命中（任意一方拉了黑名单）。
    Rejected,
    /// 磁盘错误。
    Io(RecordError),
}

impl std::fmt::Display for DeliverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyRecipient => f.write_str("empty recipient"),
            Self::Backlog => f.write_str("recipient backlog"),
            Self::Rejected => f.write_str("rejected by blacklist"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for DeliverError {}

/// 一条待显示的讯息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// 头。
    pub head: MsgHead,
    /// 正文（UTF-8）。
    pub text: String,
}

/// 读这个用户的全部未读（用于登录时提示与逐条阅读）。
#[must_use]
pub fn unread_all(bbshome: &Path, userid: &str) -> i32 {
    Inbox::new(bbshome, userid).unread()
}
