//! 口令校验：YTHT 的 MD5 方案（`ythtlib/crypt.c:551` `genpasswd`）。
//!
//! C 侧算法只有两行：
//!
//! ```c
//! MD5Init(&mdc);
//! MD5Update(&mdc, (void *)(&salt), sizeof(int));   // salt 按主机字节序
//! MD5Update(&mdc, pw_input, strlen(pw_input));      // 口令原始字节，不转码
//! MD5Final(pw_crypted, &mdc);
//! ```
//!
//! 三个必须照抄的细节：
//!
//! 1. **salt 按主机字节序参与摘要**。`&salt` 是 `int *`，x86 小端，所以是 4 字节
//!    小端。写成大端整个站点的老账号全部登不上。
//! 2. **口令按客户端发来的原始字节算**，不做 GBK→UTF-8 转换。中文口令在 GBK 终端
//!    下是 GBK 字节，转换后再摘要就永远对不上。
//! 3. **`salt == 0` 是老的 DES crypt**（13 字节串，见 `genpasswd_des`）。本 crate
//!    不移植 DES，只如实报告“这个账号是 DES”，由上层提示迁移。
//!
//! 新口令不写回这个格式：`AGENTS.md` 的依赖政策要求新口令走旁挂 + Argon2id。

use md5::{Digest, Md5};

/// MD5 摘要长度，与 `ythtlib/crypt.h:4` 的 `MD5LEN` 一致。
pub const MD5LEN: usize = 16;

/// 口令校验结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordCheck {
    /// 口令正确。
    Ok,
    /// 口令错误。
    Wrong,
    /// 账号还是 `salt == 0` 的 DES 口令，Ryst 没有实现 DES。
    LegacyDes,
}

/// 按 YTHT 的算法算摘要：`md5(le32(salt) ++ password)`。
#[must_use]
pub fn hash_password(salt: i32, password: &[u8]) -> [u8; MD5LEN] {
    let mut hasher = Md5::new();
    hasher.update(salt.to_le_bytes());
    hasher.update(password);
    hasher.finalize().into()
}

/// 校验口令。`hash` 是 `.PASSWDS` 里的 16 字节摘要，`salt` 是同一个记录的 `salt`。
#[must_use]
pub fn check_password(hash: &[u8; MD5LEN], salt: i32, password: &[u8]) -> PasswordCheck {
    if salt == 0 {
        return PasswordCheck::LegacyDes;
    }
    let computed = hash_password(salt, password);
    // 摘要不是机密本身，但常量时间比较仍然更省心（长度固定 16）。
    let mut diff = 0u8;
    for (a, b) in computed.iter().zip(hash.iter()) {
        diff |= a ^ b;
    }
    if diff == 0 {
        PasswordCheck::Ok
    } else {
        PasswordCheck::Wrong
    }
}

/// 生成新 salt（`getsalt_md5()` 的等价物：从 `/dev/urandom` 取 4 字节，**不许为 0**）。
///
/// 0 在 YTHT 里是“DES 账号”的哨兵值，所以拿到 0 必须重抽，不能直接落盘。
pub fn new_salt() -> std::io::Result<i32> {
    use std::io::Read;
    let mut file = std::fs::File::open("/dev/urandom")?;
    loop {
        let mut raw = [0u8; 4];
        file.read_exact(&mut raw)?;
        let salt = i32::from_ne_bytes(raw);
        if salt != 0 {
            return Ok(salt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_c_layout() {
        // 期望值由 C 实现独立算出：`MD5Update(&salt, 4)` + `MD5Update("secret", 6)`。
        let salt: i32 = 0x1234_5678;
        let hash = hash_password(salt, b"secret");
        assert_eq!(
            hash,
            [
                0x3f, 0x2a, 0x9e, 0x34, 0x66, 0xac, 0x89, 0xb4, 0xd1, 0x9f, 0x5a, 0x05, 0x30, 0x51,
                0x06, 0xc4
            ]
        );
    }

    #[test]
    fn wrong_salt_is_wrong_password() {
        let hash = hash_password(7, b"secret");
        assert_eq!(check_password(&hash, 7, b"secret"), PasswordCheck::Ok);
        assert_eq!(check_password(&hash, 8, b"secret"), PasswordCheck::Wrong);
    }

    #[test]
    fn salt_zero_is_legacy_des() {
        assert_eq!(
            check_password(&[0u8; MD5LEN], 0, b"anything"),
            PasswordCheck::LegacyDes
        );
    }

    #[test]
    fn password_bytes_are_not_transcoded() {
        // GBK 的「密」= 0xC3 0xDC；按字节算，不做任何转码。
        let gbk = [0xC3u8, 0xDC];
        let hash = hash_password(42, &gbk);
        assert_eq!(check_password(&hash, 42, &gbk), PasswordCheck::Ok);
        assert_eq!(
            check_password(&hash, 42, "密".as_bytes()),
            PasswordCheck::Wrong
        );
    }

    #[test]
    fn new_salt_is_never_zero() {
        for _ in 0..64 {
            assert_ne!(new_salt().unwrap(), 0);
        }
    }
}
