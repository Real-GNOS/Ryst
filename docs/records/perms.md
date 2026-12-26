# `userec.userlevel` 的位

`struct userec` 里 `userlevel` 是 `unsigned int`（32 位，LP64 下偏移 120，见
[passwds.md](passwds.md)）。位定义在 `libythtbbs/permissions.h`，**不是**自己设计的模型。

Rust 侧：`crates/ryst-admin/src/perms.rs`。
证据：`tools/perm_probe.c` 在真头文件上跑出的下面这张表，`tests/perms.rs` 把这些数字
逐个钉死。

## 1. 单位位

```
PERM_BASIC         01            PERM_ACBOARD       01000000
PERM_CHAT          02            PERM_NOZAP         02000000
PERM_PAGE          04            PERM_FORCEPAGE     04000000
PERM_POST          010           PERM_EXT_IDLE      010000000
PERM_LOGINOK       020           PERM_SPECIAL1      020000000
PERM_DENYSIG       040           PERM_SPECIAL2      040000000
PERM_CLOAK         0100          PERM_SPECIAL3      0100000000
PERM_SEECLOAK      0200          PERM_SPECIAL4      0200000000
PERM_XEMPT         0400          PERM_SPECIAL5      0400000000
PERM_WELCOME       01000         PERM_SPECIAL6      01000000000
PERM_BOARDS        02000         PERM_SPECIAL7      02000000000
PERM_ACCOUNTS      04000         PERM_SPECIAL8      04000000000
PERM_ARBITRATE     010000        PERM_DENYMAIL      010000000000
PERM_OVOTE         020000
PERM_SYSOP         040000
PERM_POSTMASK      0100000
PERM_ANNOUNCE      0200000
PERM_OBOARDS       0400000
```

（左列 18 个、右列 13 个，纯排版；数值是按位从低到高的顺序。）

## 2. 组合掩码

```
PERM_DEFAULT       037          BASIC|CHAT|PAGE|POST|LOGINOK
PERM_ADMINMENU     01465000     ACCOUNTS|OVOTE|SYSOP|OBOARDS|WELCOME|ACBOARD
PERM_MULTILOG      040000       SYSOP
PERM_ESYSFILE      01041000     SYSOP|WELCOME|ACBOARD
PERM_LOGINCLOAK    045100       SYSOP|ACCOUNTS|WELCOME|CLOAK
PERM_SEEULEVELS    050200       SYSOP|ARBITRATE|SEECLOAK
PERM_BLEVELS       0440000      SYSOP|OBOARDS
PERM_MARKPOST      042000       SYSOP|BOARDS
PERM_UCLEAN        044000       SYSOP|ACCOUNTS
PERM_NOTIMEOUT     040000       SYSOP
```

这些是**"任一命中即通过"**的掩码，不是"全部满足"。头文件注释原话：

> These permissions are bitwise ORs of the basic bits. They work that way too.
> For example, anyone with PERM_SYSOP or PERM_OBOARDS or both has PERM_BLEVELS.

所以 `Perms::allows(PERM_BLEVELS)` 里的 `&` 判定就够了，不需要额外写 `==`。

## 3. `USERPERM()` 的零通配

```c
#define USERPERM(user, level) ((level)?(user)->userlevel&level:1)
```

`level == 0` 返回**真**——意思是"这一处不做检查"，不是"没权限"。YTHT 里
`USERPERM(u, 0)` 到处都是。Rust 侧照抄成 `Perms::allows(0) == true`，
`tests/perms.rs::zero_mask_always_passes` 守着。

## 4. 三个踩过的坑

1. **空槽不等于没登录**。`bm[]` 是 `char[16][13]`，空槽全零，解出来是 `""`。
   第一版 `board_master_of(header, "")` 会命中空槽 → 把游客判成版主。
   现在函数开头直接挡 `userid.is_empty()`。
2. **ID 比较是字节比较**。`strcmp` 大小写敏感，`bm[]` 里存的是原样字节，
   所以 `Board_Master("Ahui")` 与 `"ahui"` 是两个不同的版主位。
3. **`PERM_DENYMAIL` 停在 bit 30**，bit 31 没用到。所以 `userlevel` 永远是正数，
   不会被当成有符号数读出负数；反过来说，**不要**假设它是 `int`。

## 5. 谁在用这套位

| 位置 | 判定 |
|---|---|
| 读帖页 `d` 删帖（`crates/ryst-server/src/session.rs`） | `author == userid` 或 `board_master_of(board.header(), userid)` 或 `Perms::sysop()` |
| `ryst-admin` 的 `admin_menu()` / `bm_menu()` | 站务菜单与版主菜单的入口（M3 后续界面用） |

原来读帖页只允许作者自删，代码里留了一句"版主删帖在 M3 的权限层里"。现在补上了：
版主删的帖子进 `.DELETED`，作者自删进 `.JUNK`——与 `board.c cancelpost()` 一致。
