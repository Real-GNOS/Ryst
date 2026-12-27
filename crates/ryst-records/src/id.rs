//! 代号（`userid`）的合法性判定。
//!
//! `userid` 进 `.PASSWDS` 的 **14 字节定长字段**（`IDLEN`），所以长度上限是 13 字节。
//!
//! **与原版 `libythtbbs/goodgbid.c` 的差异（已知且有意）**：原版允许 GBK 汉字代号
//! （`whatch()` 认 `0xA1..=0xFE` 双字节），Ryst **暂不支持中文代号**。中文代号不是
//! 「一处校验」的事：`ryst-board`/`ryst-mail`/`ryst-admin::vote` 的公开 API 全部以
//! UTF-8 `&str` 承载代号，`.DIR` 的 `发信人`、`mail/<首字节>/<userid>/` 路径、`vote`
//! 的 `Ballot.userid` 都得逐处改成 GBK 字节——那是跨 crate 重构，归到 M4 的
//! `ryst-migrate`（老站中文代号迁移）一起做。
//!
//! 中文请填**昵称**（`username`，40 字节 GBK 字段，UTF-8/GBK 输入都收）。

/// `.PASSWDS` 里 `userid` 字段长度（`IDLEN`），`strlen` 上限是它减一。
pub const IDLEN: usize = 14;
/// 代号最大字节数（`IDLEN - 1`）。
pub const MAX_ID_BYTES: usize = IDLEN - 1;
/// 代号最短：`register.c` 只拒 `strlen < 2`。
pub const MIN_ID_BYTES: usize = 2;

/// 代号规则：**首字符 ASCII 字母，其余 ASCII 字母或数字**，`2..=13` 字节。
///
/// ASCII 在 UTF-8 与 GBK 里是同一串字节，所以判定不需要编码转换，落盘也不会出现
/// 「UTF-8 写进 GBK 字段」的错位。
#[must_use]
pub fn valid_id(userid: &[u8]) -> bool {
    if userid.len() < MIN_ID_BYTES || userid.len() > MAX_ID_BYTES {
        return false;
    }
    let mut bytes = userid.iter();
    match bytes.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    bytes.all(u8::is_ascii_alphanumeric)
}

/// 便利版：按 UTF-8 `&str` 判（非 ASCII 一律不合法）。
#[must_use]
pub fn valid_userid(userid: &str) -> bool {
    valid_id(userid.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_letters_and_digits_are_valid() {
        for good in [
            "ab",
            "test",
            "SYSOP",
            "Picknine",
            "user123",
            "abcdefghijklm",
        ] {
            assert!(valid_userid(good), "{good} 该合法");
        }
    }

    #[test]
    fn first_byte_must_be_a_letter() {
        for bad in ["1abc", "_ab", "-ab", " a"] {
            assert!(!valid_userid(bad), "{bad} 不该合法");
        }
    }

    #[test]
    fn length_bounds() {
        assert!(!valid_userid("a"), "1 字节太短");
        assert!(!valid_userid("abcdefghijklmn"), "14 字节超过 IDLEN-1");
    }

    #[test]
    fn chinese_is_rejected_with_a_reason() {
        // 原版 goodgbid 允许汉字，Ryst 暂不支持：board/mail/vote 的 ID 载体还是 UTF-8，
        // 半个支持会产生「能注册、登录不上、路径乱码」的坏账号（见模块文档）。
        for bad in ["星野酱", "中文"] {
            assert!(!valid_userid(bad), "{bad} 现在不该合法");
        }
    }
}
