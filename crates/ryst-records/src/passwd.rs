//! `<bbshome>/.PASSWDS`：`struct userec`，记录长**随 ABI 变化**。
//!
//! C 定义：`libythtbbs/user.h:5`；字段表与实测偏移：`docs/records/passwds.md`。
//!
//! 为什么同一个文件有两种宽度：结构里混着 `time_t` 与 `unsigned long`，YTHT 自己把
//! `sizeof(struct userec)` 当记录长用（`local_utl/fixzapbuf.c:68`）。于是同一份
//! `.PASSWDS` 在 LP64 上是 168 字节/条，在 ILP32 上是 128 字节/条。本模块按文件长度
//! 探测 ABI，全程按探测到的宽度读写，不写死任何一边。
//!
//! 口令字段：`salt == 0` 表示老的 DES crypt（13 字节串），否则 `passwd` 是 MD5 摘要。
//! 本层只搬运字节，不做校验；新口令一律走旁挂 + Argon2id（见 `AGENTS.md` 依赖政策）。

use crate::{RecordError, StrField, le};

/// `.PASSWDS` 的记录宽度（由 ABI 决定）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
    /// x86_64：`time_t`/`long` 都是 8 字节，记录长 168。
    Lp64,
    /// x86_32：`time_t`/`long` 都是 4 字节，记录长 128。
    Ilp32,
}

impl Abi {
    /// 一条记录的字节数。
    #[must_use]
    pub const fn record_len(self) -> usize {
        match self {
            Self::Lp64 => 168,
            Self::Ilp32 => 128,
        }
    }

    /// 探测：优先唯一整除者；两者都能整除则报歧义（真实站点文件几乎总能唯一判定）。
    pub fn detect(path: &str, len: u64) -> Result<Self, RecordError> {
        let lp64 = len % 168 == 0;
        let ilp32 = len % 128 == 0;
        match (lp64, ilp32) {
            (true, false) => Ok(Self::Lp64),
            (false, true) => Ok(Self::Ilp32),
            (false, false) => Err(RecordError::BadLength {
                path: path.to_owned(),
                len,
            }),
            (true, true) => {
                // 0 字节文件两种都成立，按 LP64（现代构建）处理。
                if len == 0 {
                    Ok(Self::Lp64)
                } else {
                    Err(RecordError::AmbiguousWidth {
                        path: path.to_owned(),
                        len,
                    })
                }
            }
        }
    }

    /// `time_t` 的字节宽度。
    #[must_use]
    pub const fn time_width(self) -> usize {
        match self {
            Self::Lp64 => 8,
            Self::Ilp32 => 4,
        }
    }
}

/// `struct userec` 的逻辑视图。时间统一提升为 `i64`，写回时按 ABI 截宽。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct UserRec {
    /// 用户名，C 侧宽度 `IDLEN + 2` = 14。
    pub userid: StrField<14>,
    /// 会话默认开关（`PAGER_FLAG`/`CLOAK_FLAG`/…）。
    pub flags: [u8; 2],
    /// 首次登录。
    pub firstlogin: i64,
    /// 最后登录。
    pub lastlogin: i64,
    /// 最后登出。
    pub lastlogout: i64,
    /// 位域字节：`dieday:3, inprison:1, mypic:1, hasblog:1, nouse1:2`。
    pub bits: u8,
    /// 附加生命值。
    pub extralife5: u8,
    /// 保留 2 字节。
    pub nouse: [u8; 2],
    /// 最后来源 IP（网络序 IPv4，存在 `unsigned long` 里）。
    pub lasthost: u64,
    /// 昵称/真实姓名，C 侧宽度 40。
    pub username: StrField<40>,
    /// 累计登录天数。
    pub numdays: u16,
    /// 信箱占用（KB）。
    pub mailsize: i16,
    /// 登录次数。
    pub numlogins: u32,
    /// 发文数。
    pub numposts: u32,
    /// 累计在线秒数。
    pub stay: i64,
    /// 权限级别。
    pub userlevel: u32,
    /// 注册/认证 IP（网络序 IPv4）。
    pub ip: u64,
    /// 站点自定义位，只透传。
    pub userdefine: u32,
    /// 口令摘要：`salt == 0` 时是 DES 13 字节串，否则 MD5。
    pub passwd: [u8; 16],
    /// 0 = DES；非 0 = MD5 的 salt。
    pub salt: i32,
    /// 强制下线时间戳，0 表示无。
    pub kickout: i64,
}

/// `flags[0]`：上次会话关闭了分页器（`user.h:34`）。
pub const PAGER_FLAG: u8 = 0x1;
/// `flags[0]`：上次会话隐身。
pub const CLOAK_FLAG: u8 = 0x2;
/// `flags[0]`：保留。
pub const NOUSE_FLAG: u8 = 0x8;
/// `flags[0]`：版面按热度排序。
pub const BRDSORT_FLAG2: u8 = 0x10;
/// `flags[0]`：排序方式掩码。
pub const BRDSORT_MASK: u8 = 0x30;
/// `flags[0]`：光标模式。
pub const CURSOR_FLAG: u8 = 0x80;
/// `flags[1]` 高位：启用动态版面（C 侧值 0x200，落在第二字节的 0x2）。
pub const ACTIVE_BOARD_FLAG1: u8 = 0x2;

impl UserRec {
    /// 按 ABI 解析一条记录。
    #[must_use]
    pub fn parse(buf: &[u8], abi: Abi) -> Self {
        match abi {
            Abi::Lp64 => Self::parse_lp64(buf),
            Abi::Ilp32 => Self::parse_ilp32(buf),
        }
    }

    fn parse_common(buf: &[u8], abi: Abi, o: Offsets) -> Self {
        let mut userid = [0u8; 14];
        userid.copy_from_slice(&buf[0..14]);
        let mut flags = [0u8; 2];
        flags.copy_from_slice(&buf[14..16]);
        let mut username = [0u8; 40];
        username.copy_from_slice(&buf[o.username..o.username + 40]);
        let mut nouse = [0u8; 2];
        nouse.copy_from_slice(&buf[o.nouse..o.nouse + 2]);
        let mut passwd = [0u8; 16];
        passwd.copy_from_slice(&buf[o.passwd..o.passwd + 16]);
        let w = abi.time_width();
        Self {
            userid: StrField(userid),
            flags,
            firstlogin: le::time_at(buf, o.firstlogin, w),
            lastlogin: le::time_at(buf, o.lastlogin, w),
            lastlogout: le::time_at(buf, o.lastlogout, w),
            bits: buf[o.bits],
            extralife5: buf[o.bits + 1],
            nouse,
            lasthost: le::time_at(buf, o.lasthost, w) as u64,
            username: StrField(username),
            numdays: le::u16_at(buf, o.numdays),
            mailsize: le::i16_at(buf, o.mailsize),
            numlogins: le::u32_at(buf, o.numlogins),
            numposts: le::u32_at(buf, o.numposts),
            stay: le::time_at(buf, o.stay, w),
            userlevel: le::u32_at(buf, o.userlevel),
            ip: le::time_at(buf, o.ip, w) as u64,
            userdefine: le::u32_at(buf, o.userdefine),
            passwd,
            salt: le::i32_at(buf, o.salt),
            kickout: le::time_at(buf, o.kickout, w),
        }
    }

    fn parse_lp64(buf: &[u8]) -> Self {
        Self::parse_common(buf, Abi::Lp64, LP64)
    }

    fn parse_ilp32(buf: &[u8]) -> Self {
        Self::parse_common(buf, Abi::Ilp32, ILP32)
    }

    /// 按 ABI 写回一条记录（只覆盖已知字段，padding/`nouse` 由结构体携带）。
    pub fn write_to(&self, buf: &mut [u8], abi: Abi) {
        let o = match abi {
            Abi::Lp64 => LP64,
            Abi::Ilp32 => ILP32,
        };
        let w = abi.time_width();
        buf[0..14].copy_from_slice(&self.userid.0);
        buf[14..16].copy_from_slice(&self.flags);
        le::put_time(buf, o.firstlogin, w, self.firstlogin);
        le::put_time(buf, o.lastlogin, w, self.lastlogin);
        le::put_time(buf, o.lastlogout, w, self.lastlogout);
        buf[o.bits] = self.bits;
        buf[o.bits + 1] = self.extralife5;
        buf[o.nouse..o.nouse + 2].copy_from_slice(&self.nouse);
        le::put_time(buf, o.lasthost, w, self.lasthost as i64);
        buf[o.username..o.username + 40].copy_from_slice(&self.username.0);
        le::put_u16(buf, o.numdays, self.numdays);
        le::put_i16(buf, o.mailsize, self.mailsize);
        le::put_u32(buf, o.numlogins, self.numlogins);
        le::put_u32(buf, o.numposts, self.numposts);
        le::put_time(buf, o.stay, w, self.stay);
        le::put_u32(buf, o.userlevel, self.userlevel);
        le::put_time(buf, o.ip, w, self.ip as i64);
        le::put_u32(buf, o.userdefine, self.userdefine);
        buf[o.passwd..o.passwd + 16].copy_from_slice(&self.passwd);
        le::put_i32(buf, o.salt, self.salt);
        le::put_time(buf, o.kickout, w, self.kickout);
    }

    /// 是否被关进监狱（`bits` 的 bit3）。
    #[must_use]
    pub fn in_prison(&self) -> bool {
        self.bits & 0b0000_1000 != 0
    }

    /// 禁用分页器。
    #[must_use]
    pub fn pager_off(&self) -> bool {
        self.flags[0] & PAGER_FLAG != 0
    }

    /// 隐身。
    #[must_use]
    pub fn cloaked(&self) -> bool {
        self.flags[0] & CLOAK_FLAG != 0
    }

    /// 口令是不是老 DES 格式。
    #[must_use]
    pub fn is_des_password(&self) -> bool {
        self.salt == 0
    }
}

/// 字段偏移表：把两种 ABI 的差异集中成数据，解析/写回共用一份。
#[derive(Clone, Copy)]
struct Offsets {
    firstlogin: usize,
    lastlogin: usize,
    lastlogout: usize,
    bits: usize,
    nouse: usize,
    lasthost: usize,
    username: usize,
    numdays: usize,
    mailsize: usize,
    numlogins: usize,
    numposts: usize,
    stay: usize,
    userlevel: usize,
    ip: usize,
    userdefine: usize,
    passwd: usize,
    salt: usize,
    kickout: usize,
}

/// 实测偏移（`docs/records/abi.md` 的 LP64 段）。
const LP64: Offsets = Offsets {
    firstlogin: 16,
    lastlogin: 24,
    lastlogout: 32,
    bits: 40,
    nouse: 42,
    lasthost: 48,
    username: 56,
    numdays: 96,
    mailsize: 98,
    numlogins: 100,
    numposts: 104,
    stay: 112,
    userlevel: 120,
    ip: 128,
    userdefine: 136,
    passwd: 140,
    salt: 156,
    kickout: 160,
};

/// 按 ILP32 规则手算（未在本机实测，见 `docs/records/abi.md`）。
const ILP32: Offsets = Offsets {
    firstlogin: 16,
    lastlogin: 20,
    lastlogout: 24,
    bits: 28,
    nouse: 30,
    lasthost: 32,
    username: 36,
    numdays: 76,
    mailsize: 78,
    numlogins: 80,
    numposts: 84,
    stay: 88,
    userlevel: 92,
    ip: 96,
    userdefine: 100,
    passwd: 104,
    salt: 120,
    kickout: 124,
};

/// `.PASSWDS` 文件：整块字节 + 按记录访问。
#[derive(Clone)]
pub struct PasswdFile {
    path: String,
    abi: Abi,
    bytes: Vec<u8>,
}

impl PasswdFile {
    /// 从字节构造，按长度探测 ABI。
    pub fn from_bytes(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, RecordError> {
        let path = path.into();
        let abi = Abi::detect(&path, bytes.len() as u64)?;
        Ok(Self { path, abi, bytes })
    }

    /// 读文件，按长度探测 ABI。
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, RecordError> {
        let path = path.as_ref();
        let bytes =
            std::fs::read(path).map_err(|e| RecordError::io(path.display().to_string(), e))?;
        Self::from_bytes(path.display().to_string(), bytes)
    }

    /// 探测到的 ABI（决定写回宽度）。
    #[must_use]
    pub fn abi(&self) -> Abi {
        self.abi
    }

    /// 用户数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len() / self.abi.record_len()
    }

    /// 是否没有用户。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 取第 `index` 个用户（用户号即下标）。
    pub fn get(&self, index: usize) -> Result<UserRec, RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let w = self.abi.record_len();
        let off = index * w;
        Ok(UserRec::parse(&self.bytes[off..off + w], self.abi))
    }

    /// 覆盖第 `index` 个用户。只动已知字段，保留字节保持原值。
    pub fn set(&mut self, index: usize, rec: &UserRec) -> Result<(), RecordError> {
        if index >= self.len() {
            return Err(RecordError::OutOfRange {
                index,
                total: self.len(),
            });
        }
        let w = self.abi.record_len();
        let off = index * w;
        rec.write_to(&mut self.bytes[off..off + w], self.abi);
        Ok(())
    }

    /// 按用户名查（大小写敏感）。
    #[must_use]
    pub fn find(&self, userid: &[u8]) -> Option<usize> {
        (0..self.len()).find(|i| self.get(*i).is_ok_and(|r| r.userid.as_bytes() == userid))
    }

    /// 遍历所有用户。
    pub fn iter(&self) -> impl Iterator<Item = UserRec> + '_ {
        (0..self.len()).filter_map(move |i| self.get(i).ok())
    }

    /// 写回文件。
    pub fn save(&self) -> Result<(), RecordError> {
        std::fs::write(&self.path, &self.bytes).map_err(|e| RecordError::io(self.path.clone(), e))
    }

    /// 原始字节。
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 路径（展示用）。
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }
}
