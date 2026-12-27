//! 站务密码：`maintain.c:42 check_systempasswd()` / `:92 setsystempasswd()`。
//!
//! 原版把口令存在 `etc/.syspasswd`，**一行 DES 密文**，用 `checkpasswd_des()` 验
//! （`maintain.c:47-48`）。文件不存在时 `check_systempasswd()` 直接放行
//! （`fopen` 失败就 `return YEA`），所以新站没有这道关。
//!
//! Ryst 不移植 DES（和 `.PASSWDS` 的 `salt == 0` 老账号同一条口径），所以这里定
//! 一份自己的行格式：
//!
//! ```text
//! $ryst$<salt 8 位小写十六进制>$<md5 32 位小写十六进制>
//! ```
//!
//! 摘要仍是 `md5(le32(salt) ++ password)`——和站点账号同一个 `yst_records::crypt`，
//! 少一套算法就少一处错。读到不是这个前缀的文件（典型是老站的 13 字节 DES 串）
//! 明确报 `LegacyDes`，由界面提示站长重设，绝不静默放行。

use std::io::Write;
use std::path::Path;

use ryst_records::crypt::{PasswordCheck, hash_password};

/// `etc/.syspasswd` 里一次校验的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SysCheck {
    /// 没有这个文件：原版放行。
    Missing,
    /// 口令对。
    Ok,
    /// 口令错。
    Wrong,
    /// 老站的 DES 密文，Ryst 不认。
    LegacyDes,
}

const PREFIX: &str = "$ryst$";

fn path(root: &Path) -> std::path::PathBuf {
    root.join("etc/.syspasswd")
}

/// 解析一行：`(salt, hash)`。
fn parse(line: &str) -> Option<(i32, [u8; 16])> {
    let rest = line.strip_prefix(PREFIX)?;
    let (salt_hex, hash_hex) = rest.split_once('$')?;
    if salt_hex.len() != 8 || hash_hex.len() != 32 {
        return None;
    }
    let salt = u32::from_str_radix(salt_hex, 16).ok()? as i32;
    let mut hash = [0u8; 16];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hash_hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some((salt, hash))
}

/// 校验站务密码。文件不存在 → [`SysCheck::Missing`]（调用方按“没有这道关”处理）。
#[must_use]
pub fn check(root: &Path, password: &[u8]) -> SysCheck {
    let Ok(text) = std::fs::read_to_string(path(root)) else {
        return SysCheck::Missing;
    };
    let line = text.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        return SysCheck::Missing;
    }
    let Some((salt, hash)) = parse(line) else {
        return SysCheck::LegacyDes;
    };
    // 空口令永远不通过（原版 `passbuf[0] == '\\0'` 直接 `return NA`）。
    if password.is_empty() {
        return SysCheck::Wrong;
    }
    match ryst_records::crypt::check_password(&hash, salt, password) {
        PasswordCheck::Ok => SysCheck::Ok,
        PasswordCheck::Wrong => SysCheck::Wrong,
        PasswordCheck::LegacyDes => SysCheck::LegacyDes,
    }
}

/// 写新的站务密码（`setsystempasswd()`）。上限 19 字节，和原版 `getdata(..., 19)` 一致。
pub fn set(root: &Path, password: &[u8]) -> std::io::Result<()> {
    if password.is_empty() || password.len() > 19 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "system password must be 1..=19 bytes",
        ));
    }
    let salt = ryst_records::crypt::new_salt()?;
    let hash = hash_password(salt, password);
    let mut hex = String::with_capacity(32);
    for byte in hash {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    let line = format!("{PREFIX}{:08x}${hex}\n", salt as u32);
    let target = path(root);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // 口令文件不给别人读：原版 fopen(...,"w") 是 0644，这里收到 0600。
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&target)?;
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600));
    file.write_all(line.as_bytes())?;
    file.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ryst-syspw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        dir
    }

    #[test]
    fn missing_file_passes_like_upstream() {
        let dir = site("missing");
        assert_eq!(check(&dir, b"whatever"), SysCheck::Missing);
    }

    #[test]
    fn set_then_check_roundtrip() {
        let dir = site("roundtrip");
        set(&dir, b"hunter2").unwrap();
        assert_eq!(check(&dir, b"hunter2"), SysCheck::Ok);
        assert_eq!(check(&dir, b"hunter3"), SysCheck::Wrong);
        assert_eq!(check(&dir, b""), SysCheck::Wrong);
        let text = std::fs::read_to_string(dir.join("etc/.syspasswd")).unwrap();
        assert!(text.starts_with("$ryst$") && text.trim_end().len() == 6 + 8 + 1 + 32);
    }

    #[test]
    fn legacy_des_line_is_reported_not_accepted() {
        let dir = site("des");
        std::fs::write(dir.join("etc/.syspasswd"), "abJnggxhB/yWI\n").unwrap();
        assert_eq!(check(&dir, b"pass"), SysCheck::LegacyDes);
    }

    #[test]
    fn empty_file_counts_as_no_password() {
        let dir = site("empty");
        std::fs::write(dir.join("etc/.syspasswd"), "\n").unwrap();
        assert_eq!(check(&dir, b"pass"), SysCheck::Missing);
    }
}
