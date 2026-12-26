//! `.PASSWDS` 的写锁：`flock(LOCK_EX)` on `<bbshome>/.PASSWDS.lock`。
//!
//! C 侧是 `libythtbbs/user.c:321` `lock_passwd()`：打开 `.PASSWDS.lock`（`0600`）后
//! `flock(fd, LOCK_EX)`，`unlock_passwd(fd)` 里 `flock(fd, LOCK_UN)` 再关闭。
//! 语义要点：
//!
//! - 锁文件**与数据文件分开**：`.PASSWDS` 被并发 `rename` 替换时锁仍然有效，
//!   所以锁的是独立文件，不是 `.PASSWDS` 本身。
//! - `flock` 是**进程级**的（同一进程重复加锁不阻塞自己），所以一个进程里只该有
//!   一个写路径持有它。
//! - 锁随 fd 关闭自动释放，进程崩了也不会留下死锁文件——这正是选 `flock` 而不是
//!   “创建 marker 文件”的原因。
//!
//! `#![deny(unsafe_code)]` 之下不能直接调 `libc::flock`，用 `fs2` 的安全封装；
//! 登记见 `docs/deps.md`。

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::RecordError;

/// `.PASSWDS.lock` 的持有者；`Drop` 时释放锁并关闭 fd。
#[derive(Debug)]
pub struct PasswdLock {
    file: File,
    path: PathBuf,
}

impl PasswdLock {
    /// 阻塞直到拿到排他锁。
    pub fn acquire(bbshome: &Path) -> Result<Self, RecordError> {
        use fs2::FileExt;
        let path = bbshome.join(".PASSWDS.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|source| RecordError::Io {
                path: path.display().to_string(),
                source,
            })?;
        file.lock_exclusive().map_err(|source| RecordError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(Self { file, path })
    }

    /// 锁文件路径（日志/测试用）。
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PasswdLock {
    fn drop(&mut self) {
        // 释放失败没有补救手段，且进程退出时内核也会释放；这里只吞掉错误。
        // 用全限定调用：Rust 1.89 起 `File` 自带 `unlock`，不限定会绕开 fs2 的 MSRV 路径。
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_lock_file_and_releases_on_drop() {
        let dir = std::env::temp_dir().join(format!("ryst-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        {
            let lock = PasswdLock::acquire(&dir).unwrap();
            assert!(lock.path().is_file());
        }
        // 释放后可以立刻再次拿到（同进程内重复加锁本来就不阻塞，这里验证 fd 已关闭）。
        let again = PasswdLock::acquire(&dir).unwrap();
        assert_eq!(again.path(), dir.join(".PASSWDS.lock"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
