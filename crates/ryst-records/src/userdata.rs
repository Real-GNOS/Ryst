//! 每用户数据文件 `<bbshome>/home/<X>/<userid>/userdata`。
//!
//! C 定义：`libythtbbs/user.h:40` 的 `struct userdata`（256 字节，无对齐填充）。
//! 路径拼法来自 `libythtbbs/user.c:15` `sethomepath` 与 `:23` `sethomefile`：
//!
//! ```c
//! sprintf(buf, MY_BBS_HOME "/home/%c/%s/%s", mytoupper(userid[0]), userid, filename);
//! ```
//!
//! 也就是说用户主目录是**首字母打成大写**的一级目录，用户 id 本身保持原样大小写。
//! 这个细节错了，站点上所有用户都会“查无此人”。
//!
//! 写入语义照抄 `saveuserdata`（`user.c:286`）：先写 `newuserdata` 再 `rename`，
//! 所以半截写到一半断电也不会留下损坏的 `userdata`。

use std::path::{Path, PathBuf};

use crate::{RecordError, StrField};

/// `struct userdata` 的字节数。字段全为 `char[]`，没有 padding。
pub const USERDATA_LEN: usize = 256;

/// `struct userdata` 的逻辑视图。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserData {
    /// 真实邮箱（注册时填的）。
    pub realmail: StrField<60>,
    /// 对外邮箱。
    pub email: StrField<60>,
    /// 真实姓名。
    pub realname: StrField<40>,
    /// 住址。
    pub address: StrField<40>,
    /// 未用字节，原样保留。
    pub unused: [u8; 56],
}

impl Default for UserData {
    fn default() -> Self {
        Self {
            realmail: StrField::EMPTY,
            email: StrField::EMPTY,
            realname: StrField::EMPTY,
            address: StrField::EMPTY,
            unused: [0u8; 56],
        }
    }
}

impl UserData {
    /// 从 256 字节解析。
    pub fn parse(buf: &[u8]) -> Result<Self, RecordError> {
        if buf.len() != USERDATA_LEN {
            return Err(RecordError::BadLength {
                path: "userdata".to_owned(),
                len: buf.len() as u64,
            });
        }
        let mut unused = [0u8; 56];
        unused.copy_from_slice(&buf[200..256]);
        Ok(Self {
            realmail: field::<60>(buf, 0),
            email: field::<60>(buf, 60),
            realname: field::<40>(buf, 120),
            address: field::<40>(buf, 160),
            unused,
        })
    }

    /// 写回 256 字节。
    pub fn write_to(&self, buf: &mut [u8]) {
        buf[0..60].copy_from_slice(&self.realmail.0);
        buf[60..120].copy_from_slice(&self.email.0);
        buf[120..160].copy_from_slice(&self.realname.0);
        buf[160..200].copy_from_slice(&self.address.0);
        buf[200..256].copy_from_slice(&self.unused);
    }
}

fn field<const N: usize>(buf: &[u8], at: usize) -> StrField<N> {
    let mut out = [0u8; N];
    out.copy_from_slice(&buf[at..at + N]);
    StrField(out)
}

/// `mytoupper`：只处理 ASCII；用户名首字符本来就是 ASCII 字母。
fn upper_first(userid: &[u8]) -> u8 {
    match userid.first() {
        Some(b) if b.is_ascii_lowercase() => b.to_ascii_uppercase(),
        Some(b) => *b,
        None => b'_',
    }
}

/// `<bbshome>/home/<X>/<userid>`
#[must_use]
pub fn home_dir(bbshome: &Path, userid: &[u8]) -> PathBuf {
    let letter = upper_first(userid) as char;
    bbshome
        .join("home")
        .join(letter.to_string())
        .join(String::from_utf8_lossy(userid).into_owned())
}

/// `<bbshome>/home/<X>/<userid>/userdata`
#[must_use]
pub fn userdata_path(bbshome: &Path, userid: &[u8]) -> PathBuf {
    home_dir(bbshome, userid).join("userdata")
}

/// 读 `userdata`：文件不存在返回 `Ok(None)`（新注册但没登录过的用户就是这样）。
pub fn load_userdata(bbshome: &Path, userid: &[u8]) -> Result<Option<UserData>, RecordError> {
    let path = userdata_path(bbshome, userid);
    match std::fs::read(&path) {
        Ok(bytes) => UserData::parse(&bytes).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(RecordError::Io {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// 写 `userdata`：写 `newuserdata` 再 `rename`，和 `saveuserdata` 同语义。
pub fn save_userdata(bbshome: &Path, userid: &[u8], data: &UserData) -> Result<(), RecordError> {
    let dir = home_dir(bbshome, userid);
    std::fs::create_dir_all(&dir).map_err(|source| RecordError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    let tmp = dir.join("newuserdata");
    let mut buf = [0u8; USERDATA_LEN];
    data.write_to(&mut buf);
    std::fs::write(&tmp, buf).map_err(|source| RecordError::Io {
        path: tmp.display().to_string(),
        source,
    })?;
    let dst = dir.join("userdata");
    std::fs::rename(&tmp, &dst).map_err(|source| RecordError::Io {
        path: dst.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_256_bytes_without_padding() {
        assert_eq!(USERDATA_LEN, 60 + 60 + 40 + 40 + 56);
        let mut buf = [0u8; USERDATA_LEN];
        let data = UserData {
            realmail: StrField::new(b"a@b.c"),
            email: StrField::new(b"x@y.z"),
            realname: StrField::new(b"name"),
            address: StrField::new(b"addr"),
            unused: [7u8; 56],
        };
        data.write_to(&mut buf);
        assert_eq!(&buf[0..5], b"a@b.c");
        assert_eq!(&buf[60..65], b"x@y.z");
        assert_eq!(&buf[120..124], b"name");
        assert_eq!(&buf[160..164], b"addr");
        assert_eq!(*buf.last().unwrap(), 7);
        assert_eq!(UserData::parse(&buf).unwrap(), data);
    }

    #[test]
    fn bad_length_is_rejected() {
        assert!(UserData::parse(&[0u8; 255]).is_err());
    }

    #[test]
    fn path_uppercases_first_letter_only() {
        let base = Path::new("/srv/bbs");
        assert_eq!(
            userdata_path(base, b"yin"),
            Path::new("/srv/bbs/home/Y/yin/userdata")
        );
        assert_eq!(home_dir(base, b"Tom"), Path::new("/srv/bbs/home/T/Tom"));
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ryst-ud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = UserData {
            realname: StrField::new(b"real name"),
            ..UserData::default()
        };
        save_userdata(&dir, b"yin", &data).unwrap();
        assert_eq!(load_userdata(&dir, b"yin").unwrap(), Some(data));
        // 临时文件必须已经被 rename 掉。
        assert!(!dir.join("home/Y/yin/newuserdata").exists());
        assert_eq!(load_userdata(&dir, b"nobody").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
