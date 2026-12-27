//! 注册新账号（原版 `src/register.c` 的 `m_register`/`CheckForm` 最小闭环）。
//!
//! 原版流程很长（同意条款 → 填表 → 复核 → 写 home 目录与 `userdata`）。Ryst 只做
//! 真正会影响登录的那几步：代号、口令（两遍）、昵称，然后往 `.PASSWDS` **追加**一条
//! 记录。写盘前后都持 `.PASSWDS.lock` 的独占锁：注册是跨进程写，两个 `new` 同时
//! 进来不能互相盖掉。
//!
//! 新记录的字段口径：`firstlogin = lastlogin = now`、`numlogins = 0`（真正的首次登录
//! 由这一次进入主界面时算）、`userlevel = PERM_DEFAULT | PERM_LOGINOK`（普通站友，能登录）。

use std::io::Write as _;
use std::path::Path;

use ryst_records::StrField;
use ryst_records::crypt::hash_password;
use ryst_records::passwd::{BRDSORT_FLAG2, PAGER_FLAG, PasswdFile, UserRec};

/// `PERM_DEFAULT`：普通站友的默认权限位（**不是**注册时给的，见 [`PERM_NEW_USER`]）。
pub const PERM_DEFAULT: u32 = 0o37;
/// 注册时给的权限：只有 `PERM_BASIC`（`register.c` 里 `newuser.userlevel = PERM_BASIC`）。
///
/// 也就是说新号**不能发帖、不能进聊天室**，要站长在站务菜单里审核（原版
/// `s_checkid`）把 `PERM_LOGINOK` 加上才算正式站友。以前这里给的是
/// `PERM_DEFAULT | PERM_LOGINOK`，等于注册完直接是正式站友——和原版不符。
pub const PERM_NEW_USER: u32 = 0o000001;
/// `PERM_LOGINOK`：账号已通过注册审查（bit 4；`0o040000` 是 `PERM_SYSOP`，别搞混）。
pub const PERM_LOGINOK: u32 = 0o000020;

/// 代号最长（`IDLEN`）。
pub const MAX_USERID: usize = 12;
/// 代号最短：两个字符的 ID 在老站上基本都是保留字。
pub const MIN_USERID: usize = 3;
/// 口令最短。
pub const MIN_PASSWORD: usize = 4;
/// 昵称在 `.PASSWDS` 里的字节上限（`NAMELEN - 1`）。
pub const MAX_NICK_BYTES: usize = 39;

/// `userdefine` 的 `DEF_NOLOGINSEND`（`permissions.h:92`，`0o10000000`）：
/// 进站时不发"上站通知"。新号默认清掉它 —— 也就是**要**发通知。
pub const DEF_NOLOGINSEND: u32 = 0o1000_0000;

/// 一条待写入的新记录。
pub struct NewUser<'a> {
    /// 代号。
    pub userid: &'a str,
    /// 明文口令（只在内存里活到算完摘要）。
    pub password: &'a str,
    /// 昵称（UTF-8，写盘时转 GBK）。
    pub nick: &'a str,
}

/// 注册失败的原因。
#[derive(Debug)]
pub enum RegisterError {
    /// 代号不合规：空、太短、太长、首字符不是字母、含非字母数字。
    BadUserid,
    /// 代号已存在（大小写不敏感，和登录一致）。
    Taken,
    /// 代号命中 `etc/badname0`（整名）或 `etc/badname`（子串）黑名单。
    BadName,
    /// 口令太短。
    ShortPassword,
    /// 昵称空或太长。
    BadNick,
    /// 读写 `.PASSWDS` 出错。
    Io(String),
}

impl std::fmt::Display for RegisterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUserid => write!(f, "代号不合法"),
            Self::Taken => write!(f, "代号已被占用"),
            Self::BadName => write!(f, "这个代号不允许注册"),
            Self::ShortPassword => write!(f, "口令太短"),
            Self::BadNick => write!(f, "昵称不合法"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

/// 代号规则：首字符字母，其余字母或数字，长度 `3..=12`（`register.c` 的 `checkuserid` 同义）。
#[must_use]
pub fn valid_userid(userid: &str) -> bool {
    let bytes = userid.as_bytes();
    if bytes.len() < MIN_USERID || bytes.len() > MAX_USERID {
        return false;
    }
    if !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    bytes.iter().all(u8::is_ascii_alphanumeric)
}

/// `goodgbid.c` 的 `is_bad_id()`：`etc/badname0` **整名**匹配、`etc/badname` **子串**
/// 匹配，两者都大小写不敏感；文件里每行只有第一个词算数（`sscanf(buf, "%s", ...)`），
/// 所以行尾的注释被自然忽略。文件缺失当空表。
#[must_use]
pub fn is_bad_id(root: &Path, userid: &str) -> bool {
    let needle = userid.to_lowercase();
    for (name, whole) in [("badname0", true), ("badname", false)] {
        let Ok(bytes) = std::fs::read(root.join("etc").join(name)) else {
            continue;
        };
        let body = ryst_board::decode_gbk(&bytes);
        // 每行只有第一个词算数（原版 `sscanf(buf, "%s", buf2)`），行尾注释自然被忽略。
        for word in body
            .lines()
            .filter_map(|line| line.split_whitespace().next())
        {
            let word = word.to_lowercase();
            if (whole && word == needle) || (!whole && needle.contains(&word)) {
                return true;
            }
        }
    }
    false
}

/// 把昵称转成站点编码（GBK）并检查长度。
pub fn nick_bytes(nick: &str) -> Option<Vec<u8>> {
    if nick.is_empty() {
        return None;
    }
    let (bytes, _, had_errors) = encoding_rs::GBK.encode(nick);
    if had_errors || bytes.len() > MAX_NICK_BYTES {
        return None;
    }
    Some(bytes.into_owned())
}

/// 追加一个用户，返回它的 uid（下标）。
pub fn append_user(root: &Path, new: &NewUser<'_>) -> Result<usize, RegisterError> {
    if !valid_userid(new.userid) {
        return Err(RegisterError::BadUserid);
    }
    if is_bad_id(root, new.userid) {
        return Err(RegisterError::BadName);
    }
    if new.password.chars().count() < MIN_PASSWORD {
        return Err(RegisterError::ShortPassword);
    }
    let nick = nick_bytes(new.nick).ok_or(RegisterError::BadNick)?;

    let path = root.join(".PASSWDS");
    let lock_path = root.join(".PASSWDS.lock");
    let mut lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|error| RegisterError::Io(error.to_string()))?;
    fs2::FileExt::lock_exclusive(&lock).map_err(|error| RegisterError::Io(error.to_string()))?;

    let result = append_locked(&path, new, &nick);
    let _ = fs2::FileExt::unlock(&lock);
    let _ = lock.flush();
    result
}

fn append_locked(path: &Path, new: &NewUser<'_>, nick: &[u8]) -> Result<usize, RegisterError> {
    let bytes = std::fs::read(path).map_err(|error| RegisterError::Io(error.to_string()))?;
    let file = PasswdFile::from_bytes(path.display().to_string(), bytes)
        .map_err(|error| RegisterError::Io(error.to_string()))?;
    // 大小写不敏感地查重：登录就接受大小写差异，注册必须堵住。
    if (0..file.len()).any(|index| {
        file.get(index).is_ok_and(|rec| {
            rec.userid
                .as_bytes()
                .eq_ignore_ascii_case(new.userid.as_bytes())
        })
    }) {
        return Err(RegisterError::Taken);
    }

    let width = file.abi().record_len();
    let mut raw = file.as_bytes().to_vec();
    raw.resize(raw.len() + width, 0);
    let mut file = PasswdFile::from_bytes(path.display().to_string(), raw)
        .map_err(|error| RegisterError::Io(error.to_string()))?;
    let index = file.len() - 1;

    // salt 不能是 0（0 表示 DES 老格式）。纳秒低位够随机，且不引入 rand 依赖。
    let nanos = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
    let mut salt = (nanos as i64 & 0x7fff_ffff) as i32;
    if salt == 0 {
        salt = 1;
    }
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let mut record = UserRec {
        userid: StrField::new(new.userid.as_bytes()),
        salt,
        firstlogin: now,
        lastlogin: now,
        // 原版：`userlevel = PERM_BASIC`，`flags[0] = PAGER_FLAG | BRDSORT_FLAG2`，
        // `userdefine = 0xffffffff & ~DEF_NOLOGINSEND`。
        userlevel: PERM_NEW_USER,
        flags: [PAGER_FLAG | BRDSORT_FLAG2, 0],
        userdefine: !DEF_NOLOGINSEND,
        ..UserRec::default()
    };
    record.passwd = hash_password(salt, new.password.as_bytes());
    record.username = StrField::new(nick);

    file.set(index, &record)
        .map_err(|error| RegisterError::Io(error.to_string()))?;
    file.save()
        .map_err(|error| RegisterError::Io(error.to_string()))?;
    // `sethomepath()`：`home/<首字母大写>/<userid>`，原版 `mkdir(0775)`。
    // 建不出来不算注册失败（记录已经写进去了），但要报上去让人知道。
    let first = char::from(new.userid.as_bytes()[0]).to_ascii_uppercase();
    let home = path
        .parent()
        .unwrap_or(Path::new("."))
        .join("home")
        .join(first.to_string())
        .join(new.userid);
    std::fs::create_dir_all(&home).map_err(|error| RegisterError::Io(error.to_string()))?;
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `is_bad_id`：`badname0` 整名、`badname` 子串，都大小写不敏感。
    #[test]
    fn is_bad_id_matches_whole_and_substring() {
        let dir = std::env::temp_dir().join(format!("ryst-badname-{}", std::process::id()));
        let etc = dir.join("etc");
        std::fs::create_dir_all(&etc).unwrap();
        std::fs::write(etc.join("badname0"), "SYSOP\nroot 老大的号\nother boss\n").unwrap();
        std::fs::write(etc.join("badname"), "admin\nfuck\n").unwrap();

        // 整名匹配，大小写不敏感。
        assert!(is_bad_id(&dir, "sysop"));
        assert!(is_bad_id(&dir, "SysOp"));
        // 整名表**不做**子串匹配。
        assert!(!is_bad_id(&dir, "sysopx"));
        // 子串表做子串匹配。
        assert!(is_bad_id(&dir, "myadmin"));
        assert!(is_bad_id(&dir, "Administrator"));
        // 每行只看第一个词：`root` 是第一个词，算；`boss` 是第二个词，不算。
        assert!(is_bad_id(&dir, "root"));
        assert!(!is_bad_id(&dir, "boss"));
        // 干净代号。
        assert!(!is_bad_id(&dir, "alice"));
        // 文件都不在也不该炸。
        assert!(!is_bad_id(&dir.join("nope"), "alice"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `valid_userid` 的边界。
    #[test]
    fn valid_userid_bounds() {
        assert!(valid_userid("abc"));
        assert!(valid_userid("a12345678901"));
        assert!(!valid_userid("ab"));
        assert!(!valid_userid("1abc"));
        assert!(!valid_userid("a123456789012"));
        assert!(!valid_userid("a_b"));
        assert!(!valid_userid("中文"));
    }
}
