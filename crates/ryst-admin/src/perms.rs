//! `userlevel` 的位：逐字照抄 `libythtbbs/permissions.h`。
//!
//! 用八进制字面量写，是为了和 C 源码一眼对得上——`000010` 就是 `000010`，
//! 不需要在脑子里做十六进制换算。**不要**把这些改成 `0b…`：将来 diff 头文件时
//! 八进制是唯一能逐字符比的写法。

/// `PERM_BASIC`：最基本的注册用户。
pub const PERM_BASIC: u32 = 0o000001;
/// `PERM_CHAT`：能进聊天室。
pub const PERM_CHAT: u32 = 0o000002;
/// `PERM_PAGE`：能呼叫别人（呼叫器）。
pub const PERM_PAGE: u32 = 0o000004;
/// `PERM_POST`：能发文。
pub const PERM_POST: u32 = 0o000010;
/// `PERM_LOGINOK`：账号已通过注册审查。
pub const PERM_LOGINOK: u32 = 0o000020;
/// `PERM_DENYSIG`：禁止签名档。
pub const PERM_DENYSIG: u32 = 0o000040;
/// `PERM_CLOAK`：隐身。
pub const PERM_CLOAK: u32 = 0o000100;
/// `PERM_SEECLOAK`：能看穿隐身。
pub const PERM_SEECLOAK: u32 = 0o000200;
/// `PERM_XEMPT`：豁免"版面已读"之类的强制阅读。
pub const PERM_XEMPT: u32 = 0o000400;
/// `PERM_WELCOME`：能改欢迎档 / 进站画面。
pub const PERM_WELCOME: u32 = 0o001000;
/// `PERM_BOARDS`：能开/关版面。
pub const PERM_BOARDS: u32 = 0o002000;
/// `PERM_ACCOUNTS`：能管账号。
pub const PERM_ACCOUNTS: u32 = 0o004000;
/// `PERM_ARBITRATE`：仲裁（能看别人等级）。
pub const PERM_ARBITRATE: u32 = 0o010000;
/// `PERM_OVOTE`：能发起站务投票。
pub const PERM_OVOTE: u32 = 0o020000;
/// `PERM_SYSOP`：站长。
pub const PERM_SYSOP: u32 = 0o040000;
/// `PERM_POSTMASK`：发文时套马甲（匿名发文）。
pub const PERM_POSTMASK: u32 = 0o100000;
/// `PERM_ANNOUNCE`：全站公告。
pub const PERM_ANNOUNCE: u32 = 0o200000;
/// `PERM_OBOARDS`：总管所有版面（含非公开版）。
pub const PERM_OBOARDS: u32 = 0o400000;
/// `PERM_ACBOARD`：匿名版管理。
pub const PERM_ACBOARD: u32 = 0o1000000;
/// `PERM_NOZAP`：账号不会被清理。
pub const PERM_NOZAP: u32 = 0o2000000;
/// `PERM_FORCEPAGE`：强制开启呼叫器（别人关不掉）。
pub const PERM_FORCEPAGE: u32 = 0o4000000;
/// `PERM_EXT_IDLE`：超长发呆不清除。
pub const PERM_EXT_IDLE: u32 = 0o10000000;
/// `PERM_SPECIAL1..8`：站点自定义，YTHT 自己也没用满。
pub const PERM_SPECIAL1: u32 = 0o20000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL2: u32 = 0o40000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL3: u32 = 0o100000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL4: u32 = 0o200000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL5: u32 = 0o400000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL6: u32 = 0o1000000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL7: u32 = 0o2000000000;
/// 见 [`PERM_SPECIAL1`]。
pub const PERM_SPECIAL8: u32 = 0o4000000000;
/// `PERM_DENYMAIL`：禁收站内信（bit 30，最高位；bit 31 没用）。
pub const PERM_DENYMAIL: u32 = 0o10000000000;

/// `PERM_DEFAULT`：新账号的初始 `userlevel`。
pub const PERM_DEFAULT: u32 = PERM_BASIC | PERM_CHAT | PERM_PAGE | PERM_POST | PERM_LOGINOK;

/// `PERM_ADMINMENU`：能进站务菜单（任一命中即可）。
pub const PERM_ADMINMENU: u32 =
    PERM_ACCOUNTS | PERM_OVOTE | PERM_SYSOP | PERM_OBOARDS | PERM_WELCOME | PERM_ACBOARD;
/// `PERM_MULTILOG`：允许重复登录。
pub const PERM_MULTILOG: u32 = PERM_SYSOP;
/// `PERM_ESYSFILE`：能改系统文件。
pub const PERM_ESYSFILE: u32 = PERM_SYSOP | PERM_WELCOME | PERM_ACBOARD;
/// `PERM_LOGINCLOAK`：能隐身登录。
pub const PERM_LOGINCLOAK: u32 = PERM_SYSOP | PERM_ACCOUNTS | PERM_WELCOME | PERM_CLOAK;
/// `PERM_SEEULEVELS`：能看别人的 `userlevel`。
pub const PERM_SEEULEVELS: u32 = PERM_SYSOP | PERM_ARBITRATE | PERM_SEECLOAK;
/// `PERM_BLEVELS`：版主菜单。
pub const PERM_BLEVELS: u32 = PERM_SYSOP | PERM_OBOARDS;
/// `PERM_MARKPOST`：能给文章打标记。
pub const PERM_MARKPOST: u32 = PERM_SYSOP | PERM_BOARDS;
/// `PERM_UCLEAN`：能清理账号。
pub const PERM_UCLEAN: u32 = PERM_SYSOP | PERM_ACCOUNTS;
/// `PERM_NOTIMEOUT`：永不断线。
pub const PERM_NOTIMEOUT: u32 = PERM_SYSOP;

/// 一个用户的 `userlevel`（`struct userec` 里那个 `u32`）。
///
/// 单独包一层是为了让判定函数只认这一种类型，不会有人顺手把 `boardheader.level`
/// 或 `flag` 传进来。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Perms(u32);

impl Perms {
    /// 从记录层读出来的原始 `userlevel`。
    #[must_use]
    pub const fn new(level: u32) -> Self {
        Self(level)
    }

    /// 原始位，写回 `.PASSWDS` 时用这个。
    #[must_use]
    pub const fn level(self) -> u32 {
        self.0
    }

    /// `USERPERM(user, level)` 的等价物：`mask` 为 0 时恒真。
    ///
    /// 这条"0 是通配"的语义很要紧：YTHT 里 `USERPERM(u, 0)` 到处都是，
    /// 意思是"不做权限检查"，不是"没有权限"。
    #[must_use]
    pub const fn allows(self, mask: u32) -> bool {
        mask == 0 || self.0 & mask != 0
    }

    /// 站务菜单的入口（`PERM_ADMINMENU`）。
    #[must_use]
    pub const fn admin_menu(self) -> bool {
        self.allows(PERM_ADMINMENU)
    }

    /// 站长。
    #[must_use]
    pub const fn sysop(self) -> bool {
        self.allows(PERM_SYSOP)
    }

    /// 版主菜单（站长或版面总管）。
    #[must_use]
    pub const fn bm_menu(self) -> bool {
        self.allows(PERM_BLEVELS)
    }

    /// 能发文。
    #[must_use]
    pub const fn can_post(self) -> bool {
        self.allows(PERM_POST)
    }

    /// 能进聊天室。
    #[must_use]
    pub const fn can_chat(self) -> bool {
        self.allows(PERM_CHAT)
    }

    /// 能用呼叫器叫人。
    #[must_use]
    pub const fn can_page(self) -> bool {
        self.allows(PERM_PAGE)
    }

    /// 被禁收站内信（`PERM_DENYMAIL` 是负向位）。
    #[must_use]
    pub const fn mail_denied(self) -> bool {
        self.0 & PERM_DENYMAIL != 0
    }

    /// 能给文章打标记。
    #[must_use]
    pub const fn can_mark(self) -> bool {
        self.allows(PERM_MARKPOST)
    }

    /// 能给账号打"不清理"标记。
    #[must_use]
    pub const fn no_zap(self) -> bool {
        self.allows(PERM_NOZAP)
    }
}
