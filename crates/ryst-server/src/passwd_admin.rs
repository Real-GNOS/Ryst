//! 删账号：`delete.c:219 d_user()` 的落点。
//!
//! 上游这里其实**没删过东西**，两个坑都在同一段里：
//!
//! 1. `kickoutuserec()` 在全仓只有一处调用（`delete.c:266`）、**没有任何定义**——
//!    `grep -ran kickoutuserec src ythtlib include` 只命中那一行。能链过是因为
//!    `d_user` 挂在 `comm_lists.c:146` 的 `DelUser` 菜单项里，老编译器按旧式声明
//!    隐式省略，运行到这一行就是执行一段随机地址。所以原版的「删除使用者帐号」
//!    从来没有真正删掉过账号。
//! 2. `mcuZero()`（`moneycenter.c:6758`）看名字像「清零用户记录」，实际只清
//!    **游戏币**（cash/credit/interest/safemoney 归公库），跟 `.PASSWDS` 无关。
//!
//! 所以 Ryst 这里不照抄死代码，按 `.PASSWDS` 的槽位语义做真删：整条记录清零
//! （`userid[0] = 0`），长度不变——原版 `getuser()`/`usercomplete()` 就是拿
//! `userid[0] == 0` 当空槽跳过，所以清完的槽位能被后续注册直接复用，磁盘布局
//! 一个字节都不动。`home` 目录**保留**（原版也没删，误删用户数据比留垃圾更糟）。

use std::io::Write;
use std::path::Path;

use ryst_records::passwd::{PasswdFile, UserRec};

/// 删账号会失败的那几种情况。
#[derive(Debug, PartialEq, Eq)]
pub enum DeleteError {
    /// 没有这个代号。
    NotFound,
    /// `SYSOP` 不能删（`delete.c:262` 同一句判定）。
    Protected,
    /// 磁盘错误。
    Io(String),
}

impl std::fmt::Display for DeleteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "no such user"),
            Self::Protected => write!(f, "SYSOP cannot be deleted"),
            Self::Io(error) => write!(f, "io: {error}"),
        }
    }
}

/// 在一个 `.PASSWDS` 里找代号：字节精确，ASCII 部分大小写不敏感（和登录同一口径）。
#[must_use]
pub fn find_user(file: &PasswdFile, userid: &str) -> Option<usize> {
    let wanted = userid.as_bytes();
    (0..file.len()).find(|index| {
        file.get(*index)
            .is_ok_and(|record| record.userid.as_bytes().eq_ignore_ascii_case(wanted))
    })
}

/// 删账号：持 `.PASSWDS.lock` 独占锁，重读 → 查 → 清零 → 写回。
///
/// 返回被清掉的槽位号。写盘失败时**不**动原文件（`PasswdFile::save` 是整份覆盖，
/// 失败即保持原样）。
pub fn delete_user(root: &Path, userid: &str) -> Result<usize, DeleteError> {
    let path = root.join(".PASSWDS");
    let lock_path = root.join(".PASSWDS.lock");
    let mut lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|error| DeleteError::Io(error.to_string()))?;
    fs2::FileExt::lock_exclusive(&lock).map_err(|error| DeleteError::Io(error.to_string()))?;
    let result = delete_locked(&path, userid);
    let _ = fs2::FileExt::unlock(&lock);
    let _ = lock.flush();
    result
}

fn delete_locked(path: &Path, userid: &str) -> Result<usize, DeleteError> {
    let bytes = std::fs::read(path).map_err(|error| DeleteError::Io(error.to_string()))?;
    let mut file = PasswdFile::from_bytes(path.display().to_string(), bytes)
        .map_err(|error| DeleteError::Io(error.to_string()))?;
    let empty = UserRec::default();
    let index = find_user(&file, userid).ok_or(DeleteError::NotFound)?;
    let record = file
        .get(index)
        .map_err(|error| DeleteError::Io(error.to_string()))?;
    // 原版：`!strcmp(userid, "SYSOP")` 直接「无法删除!!」。这里再多拦一步：
    // 任何还带 `PERM_SYSOP` 位的账号都算站长，别让一个手滑把站删死。
    if record.userid.as_bytes().eq_ignore_ascii_case(b"SYSOP")
        || record.userlevel & ryst_admin::perms::PERM_SYSOP != 0
    {
        return Err(DeleteError::Protected);
    }
    file.set(index, &empty)
        .map_err(|error| DeleteError::Io(error.to_string()))?;
    file.save()
        .map_err(|error| DeleteError::Io(error.to_string()))?;
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ryst-del-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 用注册链路造账号（`.PASSWDS` 的记录是 14 字节定长，自己拼容易错位），
    /// 再把权限位改成想要的档。
    fn make(dir: &Path, users: &[(&str, u32)]) {
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::fs::write(dir.join("etc/badname0"), "").unwrap();
        std::fs::write(dir.join("etc/badname"), "").unwrap();
        std::fs::write(dir.join(".PASSWDS"), "").unwrap();
        for (userid, _) in users {
            let new = crate::register::NewUser {
                userid,
                password: "secret",
                nick: userid,
            };
            crate::register::append_user(dir, &new).unwrap();
        }
        let mut file = PasswdFile::open(dir.join(".PASSWDS")).unwrap();
        for (index, (_, level)) in users.iter().enumerate() {
            let mut record = file.get(index).unwrap();
            record.userlevel = *level;
            record.salt = 1;
            file.set(index, &record).unwrap();
        }
        file.save().unwrap();
    }

    #[test]
    fn delete_clears_the_slot_and_keeps_length() {
        let dir = site("clear");
        make(&dir, &[("SYSOP", 0o40000), ("Picknine", 0o37)]);
        let before = std::fs::read(dir.join(".PASSWDS")).unwrap().len();
        assert_eq!(delete_user(&dir, "picknine"), Ok(1));
        let after = std::fs::read(dir.join(".PASSWDS")).unwrap();
        assert_eq!(after.len(), before);
        let file = PasswdFile::open(dir.join(".PASSWDS")).unwrap();
        assert!(file.get(1).unwrap().userid.as_bytes().is_empty());
        // 站长那条不受影响。
        assert_eq!(file.get(0).unwrap().userid.as_bytes(), b"SYSOP");
    }

    #[test]
    fn sysop_and_any_sysop_bit_are_protected() {
        let dir = site("protect");
        make(
            &dir,
            &[("SYSOP", 0o40000), ("boss", 0o40000), ("kid", 0o37)],
        );
        assert_eq!(delete_user(&dir, "SYSOP"), Err(DeleteError::Protected));
        assert_eq!(delete_user(&dir, "boss"), Err(DeleteError::Protected));
        assert_eq!(delete_user(&dir, "nobody"), Err(DeleteError::NotFound));
        assert_eq!(delete_user(&dir, "kid"), Ok(2));
    }

    #[test]
    fn lookup_is_case_insensitive_but_byte_exact_otherwise() {
        let dir = site("case");
        make(&dir, &[("Picknine", 0o37)]);
        assert_eq!(
            find_user(&PasswdFile::open(dir.join(".PASSWDS")).unwrap(), "PICKNINE"),
            Some(0)
        );
        assert_eq!(
            find_user(&PasswdFile::open(dir.join(".PASSWDS")).unwrap(), "Picknin"),
            None
        );
    }
}
