//! 站务权限：`userlevel` 位与版主判定。
//!
//! 全部来自 YTHT 的头文件，**不是**自己发明的模型：
//!
//! - `libythtbbs/permissions.h` — `PERM_*` 位定义、`USERPERM()` 宏、组合掩码；
//! - `libythtbbs/user.h` — `struct userec` 的 `userlevel`（`u32`）；
//! - `libythtbbs/board.h` — `struct boardheader` 的 `bm[BMNUM]`（版主名单）。
//!
//! `tools/perm_probe.c` 在真头文件上把每个宏的值打出来，`tests/perms.rs` 把同一批
//! 数字钉进 Rust 常量，两边对不上一律当错。
//!
//! 依赖方向（`AGENTS.md` §2.1）：`ryst-records ← ryst-admin ← ryst-server`。
//! 这一层**不碰会话、不碰 TUI**，只回答"这个人能不能干这件事"。

pub mod level;
pub mod master;
pub mod perms;

pub use level::{ExpLevel, NO_LEVEL, PerfLevel, exp, exp_level, life, perf, perf_level};
pub use master::{board_master_of, masters_of};
pub use perms::{
    PERM_ACBOARD, PERM_ACCOUNTS, PERM_ADMINMENU, PERM_ANNOUNCE, PERM_ARBITRATE, PERM_BASIC,
    PERM_BLEVELS, PERM_BOARDS, PERM_CHAT, PERM_CLOAK, PERM_DEFAULT, PERM_DENYMAIL, PERM_DENYSIG,
    PERM_ESYSFILE, PERM_EXT_IDLE, PERM_FORCEPAGE, PERM_LOGINCLOAK, PERM_LOGINOK, PERM_MARKPOST,
    PERM_MULTILOG, PERM_NOTIMEOUT, PERM_NOZAP, PERM_OBOARDS, PERM_OVOTE, PERM_PAGE, PERM_POST,
    PERM_POSTMASK, PERM_SEECLOAK, PERM_SPECIAL8, PERM_SYSOP, PERM_UCLEAN, PERM_WELCOME, PERM_XEMPT,
    Perms,
};
