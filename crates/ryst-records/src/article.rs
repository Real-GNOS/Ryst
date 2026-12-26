//! `<bbshome>/boards/<版>/.DIR`：`struct fileheader`，128 字节定长记录。
//!
//! C 定义：`libythtbbs/article.h:5`；字段表与实测偏移：`docs/records/dir.md`。
//!
//! 关键语义（写代码前必须知道的三件事）：
//!
//! 1. `.DIR` 没有头部、没有偏移索引，就是结构体数组，记录数 = `filesize / 128`
//!    （`libythtbbs/article.c:557`）。
//! 2. 记录定位靠 `filetime` 值匹配，正文文件也叫 `M.<filetime>.A`（`article.c:9`），
//!    因此**单版内 `filetime` 必须唯一**。
//! 3. `sizebyte` 是对数分档（见 [`crate::sizebyte`]），不是字节数。

use crate::RecordError;
use crate::le;

/// 一条 `.DIR` 记录的字节宽度。
pub const FILEHEADER_LEN: usize = 128;

/// `accessed` 位：已读（对信件有意义）。`libythtbbs/article.h:28`。
pub const FH_READ: u32 = 0x1;
/// `accessed` 位：在文摘/回溯里隐藏。
pub const FH_HIDE: u32 = 0x2;
/// `accessed` 位：被标记。
pub const FH_MARKED: u32 = 0x4;
/// `accessed` 位：已入文摘。
pub const FH_DIGEST: u32 = 0x8;
/// `accessed` 位：禁止回复。
pub const FH_NOREPLY: u32 = 0x10;
/// `accessed` 位：带附件。
pub const FH_ATTACHED: u32 = 0x20;
/// `accessed` 位：标记删除。
pub const FH_DEL: u32 = 0x40;
/// `accessed` 位：待转入 0Announce（转后清零）。
pub const FH_SPEC: u32 = 0x80;
/// `accessed` 位：已写入 innd/out.bntp。
pub const FH_INND: u32 = 0x100;
/// `accessed` 位：已进 0Announce。
pub const FH_ANNOUNCE: u32 = 0x200;
/// `accessed` 位：已做过「1984」检查。
pub const FH_1984: u32 = 0x400;
/// `accessed` 位：该记录指向合订本（正文文件名 `G.*`）。
pub const FH_ISDIGEST: u32 = 0x800;
/// `accessed` 位：信件已回。
pub const FH_REPLIED: u32 = 0x1000;
/// `accessed` 位：允许所有人回复。
pub const FH_ALLREPLY: u32 = 0x2000;
/// `accessed` 位：正文含 itex 数学。
pub const FH_MATH: u32 = 0x4000;
/// `accessed` 位：危险内容。
pub const FH_DANGEROUS: u32 = 0x8000;
/// `accessed` 位：置顶。
pub const FH_ISTOP: u32 = 0x10000;
/// `accessed` 位：全站群发信，不计入 `mailsize`。
pub const FH_SYSMAIL: u32 = 0x20000;

/// `struct fileheader` 的字节精确镜像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArticleHeader {
    /// 发帖时间；同时是记录与正文文件名的身份。
    pub filetime: i32,
    /// 最后修改时间，0 表示未编辑。
    pub edittime: i32,
    /// 同主题首帖的 `filetime`。
    pub thread: i32,
    /// `FH_*` 位掩码。
    pub accessed: u32,
    /// 标题原始字节（站点编码）。
    pub title: [u8; 60],
    /// 作者原始字节；匿名帖首字节为 0，真名从第 2 个字节开始。
    pub owner: [u8; 14],
    /// 用途未核实的保留字段（见 docs/records/dir.md）。
    pub viewtime: u16,
    /// 正文长度档位（`crate::sizebyte`）。
    pub sizebyte: u8,
    /// 评分 × 50。
    pub staravg50: u8,
    /// 旧版投票计数。
    pub oldhasvoted: u8,
    /// 丢进废纸篓的时间，压缩为 `now/(3600*24) % 100`。
    pub deltime: u8,
    /// 参与评分人数。
    pub hasvoted: u16,
    /// 保留，写回原样。
    pub unused: [u8; 30],
}

impl Default for ArticleHeader {
    fn default() -> Self {
        Self {
            filetime: 0,
            edittime: 0,
            thread: 0,
            accessed: 0,
            title: [0; 60],
            owner: [0; 14],
            viewtime: 0,
            sizebyte: 0,
            staravg50: 0,
            oldhasvoted: 0,
            deltime: 0,
            hasvoted: 0,
            unused: [0; 30],
        }
    }
}

impl ArticleHeader {
    /// 从 128 字节解析。缓冲区长度必须正好是 [`FILEHEADER_LEN`]。
    #[must_use]
    pub fn parse(buf: &[u8]) -> Self {
        debug_assert_eq!(buf.len(), FILEHEADER_LEN);
        let mut title = [0u8; 60];
        title.copy_from_slice(&buf[16..76]);
        let mut owner = [0u8; 14];
        owner.copy_from_slice(&buf[76..90]);
        let mut unused = [0u8; 30];
        unused.copy_from_slice(&buf[98..128]);
        Self {
            filetime: le::i32_at(buf, 0),
            edittime: le::i32_at(buf, 4),
            thread: le::i32_at(buf, 8),
            accessed: le::u32_at(buf, 12),
            title,
            owner,
            viewtime: le::u16_at(buf, 90),
            sizebyte: buf[92],
            staravg50: buf[93],
            oldhasvoted: buf[94],
            deltime: buf[95],
            hasvoted: le::u16_at(buf, 96),
            unused,
        }
    }

    /// 写回 128 字节缓冲区；不碰 `unused` 以外的任何保留位（`unused` 由结构体携带）。
    pub fn write_to(&self, buf: &mut [u8]) {
        debug_assert_eq!(buf.len(), FILEHEADER_LEN);
        le::put_i32(buf, 0, self.filetime);
        le::put_i32(buf, 4, self.edittime);
        le::put_i32(buf, 8, self.thread);
        le::put_u32(buf, 12, self.accessed);
        buf[16..76].copy_from_slice(&self.title);
        buf[76..90].copy_from_slice(&self.owner);
        le::put_u16(buf, 90, self.viewtime);
        buf[92] = self.sizebyte;
        buf[93] = self.staravg50;
        buf[94] = self.oldhasvoted;
        buf[95] = self.deltime;
        le::put_u16(buf, 96, self.hasvoted);
        buf[98..128].copy_from_slice(&self.unused);
    }

    /// 是否置顶。
    #[must_use]
    pub fn is_top(&self) -> bool {
        self.accessed & FH_ISTOP != 0
    }

    /// 是否被标记删除。
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.accessed & FH_DEL != 0
    }

    /// 是否是合订本条目（正文 `G.<filetime>.A`）。
    #[must_use]
    pub fn is_digest(&self) -> bool {
        self.accessed & FH_ISDIGEST != 0
    }

    /// 是否带附件。
    #[must_use]
    pub fn has_attachment(&self) -> bool {
        self.accessed & FH_ATTACHED != 0
    }

    /// 显示用作者：匿名帖（`owner[0] == 0`）取自 `owner[1..]`，否则取 `owner[..]`。
    ///
    /// 对应 C 侧 `fh2realauthor()`（`article.c:39`）：匿名标记就是首字节 0，
    /// 真名后移一位存放。写回时不要丢这个前缀，否则 YTHT 会把匿名帖当实名帖。
    #[must_use]
    pub fn real_author(&self) -> &[u8] {
        fn cut(s: &[u8]) -> &[u8] {
            match s.iter().position(|b| *b == 0) {
                Some(n) => &s[..n],
                None => s,
            }
        }
        if self.owner[0] == 0 {
            cut(&self.owner[1..])
        } else {
            cut(&self.owner)
        }
    }

    /// 正文文件的文件名（`M.<t>.A` / `G.<t>.A`），对应 C 侧 `fh2fname()`。
    #[must_use]
    pub fn body_filename(&self) -> String {
        let prefix = if self.is_digest() { 'G' } else { 'M' };
        format!("{prefix}.{}.A", self.filetime)
    }
}

/// 一个版面的 `.DIR`：整块字节 + 按记录访问。
#[derive(Clone)]
pub struct BoardDir {
    path: String,
    bytes: Vec<u8>,
}

impl BoardDir {
    /// 从内存字节构造，校验长度。
    pub fn from_bytes(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, RecordError> {
        let path = path.into();
        if bytes.len() % FILEHEADER_LEN != 0 {
            return Err(RecordError::BadLength {
                path,
                len: bytes.len() as u64,
            });
        }
        Ok(Self { path, bytes })
    }

    /// 读文件。
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, RecordError> {
        let path = path.as_ref();
        let bytes =
            std::fs::read(path).map_err(|e| RecordError::io(path.display().to_string(), e))?;
        Self::from_bytes(path.display().to_string(), bytes)
    }

    /// 记录数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len() / FILEHEADER_LEN
    }

    /// 是否没有记录。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 取一条记录。
    pub fn get(&self, index: usize) -> Result<ArticleHeader, RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let off = index * FILEHEADER_LEN;
        Ok(ArticleHeader::parse(&self.bytes[off..off + FILEHEADER_LEN]))
    }

    /// 覆盖一条记录。调用方负责保持 `filetime` 唯一。
    pub fn set(&mut self, index: usize, fh: &ArticleHeader) -> Result<(), RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let off = index * FILEHEADER_LEN;
        fh.write_to(&mut self.bytes[off..off + FILEHEADER_LEN]);
        Ok(())
    }

    /// 追加一条记录（新帖占新槽位，C 侧靠 `flock` 串行化）。
    pub fn push(&mut self, fh: &ArticleHeader) {
        let mut buf = [0u8; FILEHEADER_LEN];
        fh.write_to(&mut buf);
        self.bytes.extend_from_slice(&buf);
    }

    /// 按 `filetime` 找记录下标；找不到返回 `None`。
    ///
    /// C 侧走二分或线性匹配（`article.c:530` `_get_fileheader_records`），
    /// 因为 `filetime` 与下标无对应关系。这里用线性扫描，语义一致。
    #[must_use]
    pub fn find_by_filetime(&self, filetime: i32) -> Option<usize> {
        (0..self.len()).find(|i| {
            let off = i * FILEHEADER_LEN;
            le::i32_at(&self.bytes, off) == filetime
        })
    }

    /// 在锁内**原地改写一条记录**（`substitute_record()` 语义：只动这 128 字节）。
    ///
    /// 与 `set()` + `save()` 的区别：后者整文件重写，会把并发追加的记录覆盖掉；
    /// 读信置 `FH_READ` 这类“改一个字段”的操作必须走这里。
    pub fn update_record(&mut self, index: usize, fh: &ArticleHeader) -> Result<(), RecordError> {
        use fs2::FileExt;
        let off = index * FILEHEADER_LEN;
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .map_err(|source| RecordError::Io {
                path: self.path.clone(),
                source,
            })?;
        file.lock_exclusive().map_err(|source| RecordError::Io {
            path: self.path.clone(),
            source,
        })?;
        let mut buf = [0u8; FILEHEADER_LEN];
        fh.write_to(&mut buf);
        let result = {
            use std::io::{Seek, SeekFrom, Write};
            let mut handle = &file;
            handle
                .seek(SeekFrom::Start(off as u64))
                .and_then(|_| handle.write_all(&buf))
        };
        let _ = fs2::FileExt::unlock(&file);
        result.map_err(|source| RecordError::Io {
            path: self.path.clone(),
            source,
        })?;
        self.bytes[off..off + FILEHEADER_LEN].copy_from_slice(&buf);
        Ok(())
    }

    /// 删掉一条记录并把文件截短（`delete_dir_callback()` 语义：`memmove` + `ftruncate`）。
    ///
    /// 注意这和“版面删帖”不同：版面的删帖会留 `FH_DEL` 记录，信箱删信是**物理移除**。
    pub fn remove_by_filetime(&mut self, filetime: i32) -> Result<bool, RecordError> {
        use fs2::FileExt;
        let Some(index) = self.find_by_filetime(filetime) else {
            return Ok(false);
        };
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .map_err(|source| RecordError::Io {
                path: self.path.clone(),
                source,
            })?;
        file.lock_exclusive().map_err(|source| RecordError::Io {
            path: self.path.clone(),
            source,
        })?;
        let off = index * FILEHEADER_LEN;
        self.bytes.drain(off..off + FILEHEADER_LEN);
        let result = {
            use std::io::{Seek, SeekFrom, Write};
            let mut handle = &file;
            handle
                .seek(SeekFrom::Start(off as u64))
                .and_then(|_| handle.write_all(&self.bytes[off..]))
                .and_then(|_| handle.set_len(self.bytes.len() as u64))
        };
        let _ = fs2::FileExt::unlock(&file);
        result.map_err(|source| RecordError::Io {
            path: self.path.clone(),
            source,
        })?;
        Ok(true)
    }

    /// 全零记录（洞）的数量。YTHT 允许中间留洞。
    #[must_use]
    pub fn hole_count(&self) -> usize {
        (0..self.len())
            .filter(|i| {
                let off = i * FILEHEADER_LEN;
                self.bytes[off..off + FILEHEADER_LEN]
                    .iter()
                    .all(|b| *b == 0)
            })
            .count()
    }

    /// 原始字节。
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 原始字节的可变视图（谨慎使用；绕过后请自行保证记录语义）。
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    /// 写回文件（原地覆盖，保留文件 inode，和 YTHT 的 `flock` 语义兼容）。
    pub fn save(&self) -> Result<(), RecordError> {
        std::fs::write(&self.path, &self.bytes).map_err(|e| RecordError::io(self.path.clone(), e))
    }

    /// 路径（展示用）。
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// 追加一条 128 字节记录（`record.c:123` `append_record_callback` 的语义）：
/// `O_APPEND` + 排他 `flock`，写完解锁。
///
/// 为什么必须 `flock`：多个会话可能同时往同一个 `.DIR` 追加；`O_APPEND` 只保证
/// 单次 write 不交错，不保证“先算 filetime 再写”的整段不被打断。锁粒度是整个文件，
/// 和 C 侧一致。
pub fn append_record<R: AsRef<std::path::Path>>(
    path: R,
    record: &ArticleHeader,
) -> Result<(), crate::RecordError> {
    use fs2::FileExt;
    let path = path.as_ref();
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|source| crate::RecordError::Io {
            path: path.display().to_string(),
            source,
        })?;
    file.lock_exclusive()
        .map_err(|source| crate::RecordError::Io {
            path: path.display().to_string(),
            source,
        })?;
    let mut buf = [0u8; FILEHEADER_LEN];
    record.write_to(&mut buf);
    let result = std::io::Write::write_all(&mut &file, &buf);
    let _ = fs2::FileExt::unlock(&file);
    result.map_err(|source| crate::RecordError::Io {
        path: path.display().to_string(),
        source,
    })
}
