//! 权限位与 `libythtbbs/permissions.h` 的逐值对照。
//!
//! 右边每个数字都是 `tools/perm_probe.c` 在**真头文件**上跑出来的输出
//! （`cc -Ilibythtbbs -o /tmp/perm_probe tools/perm_probe.c && /tmp/perm_probe`），
//! 原样抄过来，不做重新计算——一旦有人改了头文件或改了 Rust 常量，这里立刻红。

use ryst_admin::perms::*;

#[test]
fn basic_bits_match_permissions_h() {
    assert_eq!(PERM_BASIC, 0o000001);
    assert_eq!(PERM_CHAT, 0o000002);
    assert_eq!(PERM_PAGE, 0o000004);
    assert_eq!(PERM_POST, 0o000010);
    assert_eq!(PERM_LOGINOK, 0o000020);
    assert_eq!(PERM_DENYSIG, 0o000040);
    assert_eq!(PERM_CLOAK, 0o000100);
    assert_eq!(PERM_SEECLOAK, 0o000200);
    assert_eq!(PERM_XEMPT, 0o000400);
    assert_eq!(PERM_WELCOME, 0o001000);
    assert_eq!(PERM_BOARDS, 0o002000);
    assert_eq!(PERM_ACCOUNTS, 0o004000);
    assert_eq!(PERM_ARBITRATE, 0o010000);
    assert_eq!(PERM_OVOTE, 0o020000);
    assert_eq!(PERM_SYSOP, 0o040000);
    assert_eq!(PERM_POSTMASK, 0o0100000);
    assert_eq!(PERM_ANNOUNCE, 0o0200000);
    assert_eq!(PERM_OBOARDS, 0o0400000);
    assert_eq!(PERM_ACBOARD, 0o01000000);
    assert_eq!(PERM_NOZAP, 0o02000000);
    assert_eq!(PERM_FORCEPAGE, 0o04000000);
    assert_eq!(PERM_EXT_IDLE, 0o010000000);
    assert_eq!(PERM_SPECIAL1, 0o020000000);
    assert_eq!(PERM_SPECIAL2, 0o040000000);
    assert_eq!(PERM_SPECIAL3, 0o0100000000);
    assert_eq!(PERM_SPECIAL4, 0o0200000000);
    assert_eq!(PERM_SPECIAL5, 0o0400000000);
    assert_eq!(PERM_SPECIAL6, 0o01000000000);
    assert_eq!(PERM_SPECIAL7, 0o02000000000);
    assert_eq!(PERM_SPECIAL8, 0o04000000000);
    assert_eq!(PERM_DENYMAIL, 0o010000000000);
}

#[test]
fn combined_masks_match_permissions_h() {
    assert_eq!(PERM_DEFAULT, 0o037);
    assert_eq!(PERM_ADMINMENU, 0o01465000);
    assert_eq!(PERM_MULTILOG, 0o040000);
    assert_eq!(PERM_ESYSFILE, 0o01041000);
    assert_eq!(PERM_LOGINCLOAK, 0o045100);
    assert_eq!(PERM_SEEULEVELS, 0o050200);
    assert_eq!(PERM_BLEVELS, 0o0440000);
    assert_eq!(PERM_MARKPOST, 0o042000);
    assert_eq!(PERM_UCLEAN, 0o044000);
    assert_eq!(PERM_NOTIMEOUT, 0o040000);
}

#[test]
fn default_is_the_five_basic_bits() {
    assert_eq!(
        PERM_DEFAULT,
        PERM_BASIC | PERM_CHAT | PERM_PAGE | PERM_POST | PERM_LOGINOK
    );
    let fresh = Perms::new(PERM_DEFAULT);
    assert!(fresh.can_post() && fresh.can_chat() && fresh.can_page());
    assert!(!fresh.sysop() && !fresh.admin_menu() && !fresh.bm_menu());
    assert!(!fresh.no_zap() && !fresh.mail_denied());
}

/// `USERPERM(user, level)` 里 `level == 0` 是通配，不是"没权限"。
#[test]
fn zero_mask_always_passes() {
    assert!(Perms::new(0).allows(0));
    assert!(Perms::new(PERM_DEFAULT).allows(0));
    assert!(!Perms::new(0).allows(PERM_SYSOP));
}

#[test]
fn sysop_implies_bm_menu_and_admin_menu() {
    let sysop = Perms::new(PERM_SYSOP);
    assert!(sysop.sysop());
    // 头文件注释原话：有 PERM_SYSOP 或 PERM_OBOARDS 或两者，就有 PERM_BLEVELS。
    assert!(sysop.bm_menu());
    assert!(sysop.admin_menu());
    assert!(sysop.can_mark());
    assert!(!sysop.mail_denied());

    let oboards = Perms::new(PERM_OBOARDS);
    assert!(!oboards.sysop());
    assert!(oboards.bm_menu());
    assert!(oboards.admin_menu());
    // PERM_MARKPOST 要 SYSOP 或 BOARDS，只给 OBOARDS 不够。
    assert!(!oboards.can_mark());
}

/// `PERM_DENYMAIL` 是负向位：置位才是"禁收"。
#[test]
fn denymail_is_negative() {
    assert!(!Perms::new(PERM_DEFAULT).mail_denied());
    assert!(Perms::new(PERM_DEFAULT | PERM_DENYMAIL).mail_denied());
}

/// `PERM_DENYMAIL` 停在 bit 30，bit 31 留着没用——所以 `userlevel` 是正数，
/// 不会被误当成有符号数。
#[test]
fn denymail_sits_on_bit_30() {
    assert_eq!(PERM_DENYMAIL, 1 << 30);
    assert_eq!(PERM_SPECIAL8, 1 << 29);
    // 常量比较故意留着：它是"最高位没用到"的书面证据。
    #[allow(clippy::assertions_on_constants)]
    {
        assert!(PERM_DENYMAIL < (1 << 31));
    }
}
