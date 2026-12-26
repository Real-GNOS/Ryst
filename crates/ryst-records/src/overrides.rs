//! `home/<X>/<userid>/{friends,rejects}`：`struct override` 记录数组。
//!
//! C 定义（`libythtbbs/user.h:76`）：
//!
//! ```c
//! struct override { char id[IDLEN + 1]; char exp[40]; };
//! ```
//!
//! `IDLEN = 12`（`libythtbbs/ythtbbs.h`，`include/chat.h` 里也是 12），所以
//! `id[IDLEN + 1] = 13`，全是 `char`、对齐 1，一条 **53 字节**
//! （`tools/override_probe.c` 实测 `sizeof(struct override) = 53`）。文件就是这些记录首尾相接，
//! 没有头。删除一条记在中间时，YTHT 用 `delete_record()` 把后面的记录整体前移再
//! `ftruncate`（`libythtbbs/record.c`），所以文件始终是 54 的整数倍。
//!
//! 两条上限由调用方守：`friends` 最多 `MAXFRIENDS = 200`、`rejects` 最多
//! `MAXREJECTS = 32`（`include/bbs.h`）。本层只搬字节。

use crate::{RecordError, StrField};

/// 一条记录的字节数（`id[13] + exp[40]`）。
pub const OVERRIDE_LEN: usize = 53;

/// `friends` 的上限（`MAXFRIENDS`）。
pub const MAX_FRIENDS: usize = 200;

/// `rejects` 的上限（`MAXREJECTS`）。
pub const MAX_REJECTS: usize = 32;

/// `struct override`：好友/黑名单里的一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Override {
    /// 对方 `userid`，C 侧宽度 13（`IDLEN + 1`）。
    pub id: StrField<13>,
    /// 备注（原版的 `exp`，界面上没有入口，透传）。
    pub exp: StrField<40>,
}

impl Override {
    /// 用 `userid` 造一条（备注留空）。
    #[must_use]
    pub fn new(userid: &[u8]) -> Self {
        Self {
            id: StrField::new(userid),
            exp: StrField::EMPTY,
        }
    }

    /// `userid` 的字节（去掉尾部 NUL）。
    #[must_use]
    pub fn userid(&self) -> &[u8] {
        self.id.as_bytes()
    }

    /// 53 字节（全 `char`，无对齐填充）的磁盘形态。
    #[must_use]
    pub fn to_bytes(&self) -> [u8; OVERRIDE_LEN] {
        let mut out = [0u8; OVERRIDE_LEN];
        // 直接抄定长数组：`as_bytes()` 会截掉尾部 NUL，长度对不上。
        out[..13].copy_from_slice(&self.id.0);
        out[13..].copy_from_slice(&self.exp.0);
        out
    }

    /// 从 53 字节还原。
    ///
    /// # Errors
    ///
    /// `bytes` 不足 53 字节时返回 [`RecordError::BadLength`]。
    pub fn from_bytes(path: &str, bytes: &[u8]) -> Result<Self, RecordError> {
        if bytes.len() < OVERRIDE_LEN {
            return Err(RecordError::BadLength {
                path: path.to_owned(),
                len: bytes.len() as u64,
            });
        }
        let mut id = [0u8; 13];
        id.copy_from_slice(&bytes[..13]);
        let mut exp = [0u8; 40];
        exp.copy_from_slice(&bytes[13..OVERRIDE_LEN]);
        Ok(Self {
            id: StrField(id),
            exp: StrField(exp),
        })
    }
}

/// 一份 `friends` 或 `rejects`。
#[derive(Clone, Debug)]
pub struct OverrideFile {
    path: std::path::PathBuf,
    records: Vec<Override>,
}

impl OverrideFile {
    /// 打开；文件不存在当空表。
    ///
    /// # Errors
    ///
    /// 读取失败，或长度不是 53 的整数倍。
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, RecordError> {
        let path = path.as_ref();
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Err(RecordError::io(path.display().to_string(), error));
            }
        };
        if bytes.len() % OVERRIDE_LEN != 0 {
            return Err(RecordError::BadLength {
                path: path.display().to_string(),
                len: bytes.len() as u64,
            });
        }
        let name = path.display().to_string();
        let records = bytes
            .chunks_exact(OVERRIDE_LEN)
            .map(|chunk| Override::from_bytes(&name, chunk))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            path: path.to_path_buf(),
            records,
        })
    }

    /// 记录数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// 空表。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// 第 `index` 条。
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Override> {
        self.records.get(index)
    }

    /// 全部记录。
    #[must_use]
    pub fn records(&self) -> &[Override] {
        &self.records
    }

    /// 有没有这个人。
    #[must_use]
    pub fn contains(&self, userid: &[u8]) -> bool {
        self.records
            .iter()
            .any(|record| record.userid().eq_ignore_ascii_case(userid))
    }

    /// 加一条（已存在返回 `false`，与 `addoverride()` 的幂等一致）。
    pub fn add(&mut self, userid: &[u8]) -> bool {
        if self.contains(userid) {
            return false;
        }
        self.records.push(Override::new(userid));
        true
    }

    /// 删一条：后面的记录整体前移，文件跟着变短（`delete_record()` 语义）。
    pub fn remove(&mut self, userid: &[u8]) -> bool {
        let Some(index) = self
            .records
            .iter()
            .position(|record| record.userid().eq_ignore_ascii_case(userid))
        else {
            return false;
        };
        self.records.remove(index);
        true
    }

    /// 写回。
    ///
    /// # Errors
    ///
    /// 写盘失败。
    pub fn save(&self) -> Result<(), RecordError> {
        let mut bytes = Vec::with_capacity(self.records.len() * OVERRIDE_LEN);
        for record in &self.records {
            bytes.extend_from_slice(&record.to_bytes());
        }
        std::fs::write(&self.path, &bytes)
            .map_err(|error| RecordError::io(self.path.display().to_string(), error))
    }
}

/// `home/<首字母大写>/<userid>/<name>`（`libythtbbs/user.c` 的 `sethomefile()`）。
///
/// 桶目录按 `userid` **首字节的 ASCII 大写**：`test` → `home/T/test`。非 ASCII 首字节
/// 原样保留（YTHT 也只做 `toupper()`）。
#[must_use]
pub fn home_file(root: &std::path::Path, userid: &[u8], name: &str) -> std::path::PathBuf {
    let bucket = match userid.first() {
        Some(byte) => char::from(byte.to_ascii_uppercase()).to_string(),
        None => "_".to_owned(),
    };
    root.join("home")
        .join(bucket)
        .join(String::from_utf8_lossy(userid).into_owned())
        .join(name)
}

/// 打开某个人的一份 `friends` / `rejects`；读不出来当空表（原版 `getrejectstr()`
/// 读不到也是返回 -1、按没有处理）。
#[must_use]
pub fn open_home_file(root: &std::path::Path, userid: &[u8], name: &str) -> Option<OverrideFile> {
    OverrideFile::open(home_file(root, userid, name)).ok()
}

/// `isreject()`：**任意一方**把对方列进 `rejects` 就算拒收。
///
/// C 侧（`libythtbbs/uinfo.c`）是拿两份已经在内存里的 utmp 数组比；这里按文件比。
/// 自己 `rejects` 里没有对方、对方 `rejects` 里也没有我，才算没拒。
#[must_use]
pub fn reject_between(root: &std::path::Path, me: &[u8], them: &[u8]) -> bool {
    if me.eq_ignore_ascii_case(them) {
        return false;
    }
    let mine = open_home_file(root, me, "rejects");
    if mine.is_some_and(|file| file.contains(them)) {
        return true;
    }
    open_home_file(root, them, "rejects").is_some_and(|file| file.contains(me))
}
