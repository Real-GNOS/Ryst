//! YTHT 磁盘记录层：`.PASSWDS`、`.BOARDS`、每版 `.DIR` 的逐字节读写。
//!
//! 契约来自 `AGENTS.md` 的不变式 ①：**磁盘格式只读不破**。本 crate 的每条记录
//! 都保留原始字节，写回时只覆盖调用方真正改过的字段，其余字节（含 padding、
//! `nouse`、`unused`）原样不动。字段表与实测偏移见 `docs/records/`。

// 磁盘布局是小端；大端目标上静默跑起来会把所有时间戳写成乱码，宁可编译失败。
#[cfg(not(target_endian = "little"))]
compile_error!("YTHT 的磁盘记录是小端布局，Ryst 不支持大端目标");

pub mod article;
pub mod board;
pub mod crypt;
pub mod id;
pub mod lock;
pub mod overrides;
pub mod passwd;
pub mod sizebyte;
pub mod userdata;
pub mod vote;

pub use article::{
    ArticleHeader, FH_1984, FH_ANNOUNCE, FH_ATTACHED, FH_DANGEROUS, FH_DEL, FH_DIGEST, FH_HIDE,
    FH_INND, FH_ISDIGEST, FH_ISTOP, FH_MARKED, FH_MATH, FH_NOREPLY, FH_READ, FH_REPLIED, FH_SPEC,
    FH_SYSMAIL,
};
pub use board::{BMNUM, BoardHeader};
pub use crypt::{MD5LEN, PasswordCheck, check_password, hash_password, new_salt};
pub use lock::PasswdLock;
pub use passwd::{Abi, PasswdFile, UserRec};
pub use userdata::{USERDATA_LEN, UserData, load_userdata, save_userdata, userdata_path};

use thiserror::Error;

/// 记录层错误。
#[derive(Debug, Error)]
pub enum RecordError {
    /// 文件长度不是记录长的整数倍，或两种 ABI 都能整除（无法判定）。
    #[error("{path}: 无法判断记录宽度（文件 {len} 字节，168 与 128 都不唯一成立）")]
    AmbiguousWidth {
        /// 文件路径（展示用）。
        path: String,
        /// 文件字节数。
        len: u64,
    },
    /// 文件长度不匹配任何已知记录宽。
    #[error("{path}: 长度 {len} 不是记录宽的整数倍（.PASSWDS 168/128，.BOARDS 512，.DIR 128）")]
    BadLength {
        /// 文件路径（展示用）。
        path: String,
        /// 文件字节数。
        len: u64,
    },
    /// 记录下标越界。
    #[error("记录下标 {index} 越界（共 {total} 条）")]
    OutOfRange {
        /// 请求的下标。
        index: usize,
        /// 实际记录数。
        total: usize,
    },
    /// 底层 IO 失败。
    #[error("{path}: {source}")]
    Io {
        /// 文件路径（展示用）。
        path: String,
        /// 原始错误。
        #[source]
        source: std::io::Error,
    },
}

impl RecordError {
    /// 是不是「文件不存在」（空版面没有 `.DIR` 属于正常情况）。
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound)
    }

    pub(crate) fn io(path: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

/// 字节序无关的定长整数字段读写工具（全部小端）。
pub(crate) mod le {
    pub(crate) fn u16_at(buf: &[u8], off: usize) -> u16 {
        u16::from_le_bytes([buf[off], buf[off + 1]])
    }

    pub(crate) fn i16_at(buf: &[u8], off: usize) -> i16 {
        i16::from_le_bytes([buf[off], buf[off + 1]])
    }

    pub(crate) fn u32_at(buf: &[u8], off: usize) -> u32 {
        u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    pub(crate) fn i32_at(buf: &[u8], off: usize) -> i32 {
        i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    pub(crate) fn i64_at(buf: &[u8], off: usize) -> i64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&buf[off..off + 8]);
        i64::from_le_bytes(b)
    }

    /// 按 `width`（4 或 8）读一个有符号时间戳，统一提升到 `i64`。
    pub(crate) fn time_at(buf: &[u8], off: usize, width: usize) -> i64 {
        if width == 8 {
            i64_at(buf, off)
        } else {
            i64::from(i32_at(buf, off))
        }
    }

    pub(crate) fn put_u16(buf: &mut [u8], off: usize, v: u16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn put_i16(buf: &mut [u8], off: usize, v: i16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn put_u32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn put_i32(buf: &mut [u8], off: usize, v: i32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn put_i64(buf: &mut [u8], off: usize, v: i64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    /// 按 `width`（4 或 8）写时间戳；32 位布局下超出 `i32` 的值会被截断，
    /// 调用方应在更高层阻止这种写入（见 `passwd::PasswdFile::abi`）。
    pub(crate) fn put_time(buf: &mut [u8], off: usize, width: usize, v: i64) {
        if width == 8 {
            put_i64(buf, off, v);
        } else {
            put_i32(buf, off, i32::try_from(v).unwrap_or(i32::MAX));
        }
    }
}

/// 定宽字符数组：保留原始字节，按第一个 NUL 截断来取内容。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StrField<const N: usize>(pub [u8; N]);

impl<const N: usize> Default for StrField<N> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<const N: usize> StrField<N> {
    /// 全零（YTHT 里的空字符串）。
    pub const EMPTY: Self = Self([0; N]);

    /// 从 C 侧宽度写入：先整体清零再拷内容，超长截断（保留 NUL 位）。
    #[must_use]
    pub fn new(bytes: &[u8]) -> Self {
        let mut out = [0u8; N];
        let n = bytes.len().min(N.saturating_sub(1));
        out[..n].copy_from_slice(&bytes[..n]);
        Self(out)
    }

    /// 原始字节（含 NUL 填充）。
    #[must_use]
    pub fn raw(&self) -> &[u8; N] {
        &self.0
    }

    /// 按第一个 NUL 截断后的内容；没有 NUL 则整段。
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self.0.iter().position(|b| *b == 0) {
            Some(n) => &self.0[..n],
            None => &self.0,
        }
    }

    /// 是否有内容。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_bytes().is_empty()
    }
}

impl<const N: usize> std::fmt::Debug for StrField<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 站点编码未知，这里只能按字节转义展示，避免把 GBK 当 UTF-8 打乱。
        write!(
            f,
            "StrField({:?})",
            String::from_utf8_lossy(self.as_bytes())
        )
    }
}
