/*
 * perm_probe.c — 把 YTHT `libythtbbs/permissions.h` 的每个 `PERM_*` 宏打进 stdout，
 * 用 `%#o` 输出（八进制，带 0 前缀），好和 Rust 里的 `0o…` 字面量逐字符比。
 *
 * 编译（在 ytht 克隆目录下）：
 *   cc -Ilibythtbbs -o /tmp/perm_probe /path/to/Ryst/tools/perm_probe.c
 *   /tmp/perm_probe > /tmp/perm_c.txt
 *   cargo run -q -p ryst-admin --example perms > /tmp/perm_rust.txt   # 无此 example
 *
 * Rust 侧的对齐由 `crates/ryst-admin/tests/perms.rs` 里的硬编码断言守着；
 * 这个探针是"当年那两个数字长什么样"的证据，改了头文件就能重打一遍对照。
 *
 * 本文件只 include 头文件，不链 libythtbbs —— 全是 `#define`，编译期就能拿到值。
 */

#include <stdio.h>

#include "permissions.h"

#define P(name) printf("%-18s %#o\n", #name, (unsigned)name)

int main(void) {
    P(PERM_BASIC);
    P(PERM_CHAT);
    P(PERM_PAGE);
    P(PERM_POST);
    P(PERM_LOGINOK);
    P(PERM_DENYSIG);
    P(PERM_CLOAK);
    P(PERM_SEECLOAK);
    P(PERM_XEMPT);
    P(PERM_WELCOME);
    P(PERM_BOARDS);
    P(PERM_ACCOUNTS);
    P(PERM_ARBITRATE);
    P(PERM_OVOTE);
    P(PERM_SYSOP);
    P(PERM_POSTMASK);
    P(PERM_ANNOUNCE);
    P(PERM_OBOARDS);
    P(PERM_ACBOARD);
    P(PERM_NOZAP);
    P(PERM_FORCEPAGE);
    P(PERM_EXT_IDLE);
    P(PERM_SPECIAL1);
    P(PERM_SPECIAL2);
    P(PERM_SPECIAL3);
    P(PERM_SPECIAL4);
    P(PERM_SPECIAL5);
    P(PERM_SPECIAL6);
    P(PERM_SPECIAL7);
    P(PERM_SPECIAL8);
    P(PERM_DENYMAIL);
    P(PERM_DEFAULT);
    P(PERM_ADMINMENU);
    P(PERM_MULTILOG);
    P(PERM_ESYSFILE);
    P(PERM_LOGINCLOAK);
    P(PERM_SEEULEVELS);
    P(PERM_BLEVELS);
    P(PERM_MARKPOST);
    P(PERM_UCLEAN);
    P(PERM_NOTIMEOUT);
    return 0;
}
