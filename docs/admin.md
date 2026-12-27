# 站务菜单与"封禁"（`sysconf` / `xyz.c` / `delete.c`）

先纠正三处常见误解，都是照源码核过的：

| 常见说法 | 源码事实 |
| --- | --- |
| "站务菜单是 `src/station.c`" | `station.c` 是 **`bbschatd` 聊天守护进程**（`chat_clear_ops` / `enter_room` / `chat_kick` / `main`）。真正的站务菜单是 `src/comm_lists.c` 的 `sysconf_cmdlist[]`（菜单文件驱动，项名 → 函数指针）。 |
| "封禁是 `src/killer.c`" | `killer.c` 是站内**"杀人游戏"**（`MAX_ROOM 30` / `MAX_PEOPLE 100` / `mode = KILLER`）。封禁真正的落点是 `src/delete.c:276 kick_user()` 与 `src/xyz.c x_denylevel()`。 |
| "踢人另有一套" | 踢人就一句 `kick_user(struct user_info *)`（`proto.h:77`），使用者列表里的 `k` 与菜单里的 `KickUser` 调的是同一个函数。 |

## Ryst 的站务菜单

入口：版面列表按 **`A`**（单键，和 `w` 一样）。门槛 `Perms::admin_menu()`，
即 `PERM_ADMINMENU = PERM_ACCOUNTS | PERM_OVOTE | PERM_SYSOP | PERM_OBOARDS | PERM_WELCOME | PERM_ACBOARD = 0o1465000`。

| 键 | 项 | 对应原版 |
| --- | --- | --- |
| `1` | 更改使用者权限（封禁／解封） | `DenyLevel` → `x_denylevel()` |
| `2` | 踢出站外 | `KickUser` → `kick_user()` |
| `3` | 全站广播 | `Announceall` → `wall()` |
| `4` | 审核注册（新号转正） | `maintain.c` `scanreg` |
| `5` | 删除使用者帐号 | `delete.c:219 d_user()`（上游是死代码，见 `docs/records/account-admin.md`） |
| `6` | 设置站务密码（`etc/.syspasswd`） | `maintain.c:92 setsystempasswd()` |
| `7` | 开启新讨论区 | `maintain.c:405 m_newbrd()` |
| `8` | 修改讨论区资讯 | `maintain.c:624 m_editbrd()` |
| `9` | 删除讨论区 | `delete.c:28 d_board()` |
| `q` | 返回版面列表 | — |

原版的菜单项和键位来自 `etc/menu.ini` 一类的菜单文件（`sysconf` 解析），不同站点不一样；
Ryst 固定键位，菜单文本也不读菜单文件——这是与上游的**有意偏差**，列在下面。

## `x_denylevel()` 的位映射

原版七组开关，逐条照 `src/xyz.c`：

| 选项 | 原版动作 | Ryst |
| --- | --- | --- |
| `1` / `A` | `userlevel &= ~PERM_POST` / `\|= PERM_POST` | 同 |
| `2` / `B` | `PERM_BASIC` | 同 |
| `3` / `C` | `PERM_CHAT` | 同 |
| `4` / `D` | `PERM_PAGE` | 同 |
| `5` / `E` | `\|= PERM_SPECIAL8` / `&= ~PERM_SPECIAL8` | 同（`0o4000000000`，bit 29） |
| `6` / `F` | `PERM_DENYMAIL` | **偏差**：原版该宏是 `0o100000000000`＝2^33，而 `struct userec.userlevel` 是 `unsigned`（32 位），C 里 `\|=` 会被截断成 0——这一项在**上游从来没生效过**。Ryst 保持 32 位磁盘契约，把它映射到 bit 30（`0o10000000000`），所以只有 Ryst 认这一位，老程序读到的是它自己的语义。 |
| `7` / `G` | `\|= PERM_DENYSIG` / `&= ~PERM_DENYSIG` | 同（`0o40`） |

第 (5) 项容易被写成 `PERM_XEMPT`（`0o400`，那是"豁免强制阅读"），别混。

## 审核注册（`maintain.c` 的 `scanreg`）

站务菜单第 `4` 项。列出所有 `PERM_LOGINOK` 未置位的非空账号（注册后只有 `PERM_BASIC` 的那批），
逐条显示 `代号（昵称）注册于 YYYY-MM-DD HH:MM`：

| 按键 | 动作 | 磁盘 |
| --- | --- | --- |
| 回车 / `Y` | 转正 | `userlevel \|= PERM_DEFAULT`（`0o37`） |
| `n` | 跳过 | 不动 |
| `d` | 拒绝 | `userlevel &= !PERM_DEFAULT`（连 `PERM_BASIC` 一起清） |

**只加 `PERM_LOGINOK` 是错的**：`0o20` 里没有 `PERM_POST`，转正了照样发不了帖。
原版接受分支是 `urec.userlevel |= PERM_DEFAULT`（`maintain.c`，注释 `// by ylsdd`）。

另一个容易搞错的点：`src/xyz.c:1343 s_checkid()` **不是**审核注册，它是「调查某个 ID 的发文情况」，
`finddf()` 统计后把报告寄给自己。详见 `docs/records/register.md`。

## 与上游的其余偏差

1. **不进 `check_systempasswd()`**：原版改权限前要站务密码。Ryst 的站务密码还没做，
   门槛落在菜单本身要 `PERM_ADMINMENU`。见 `ROADMAP.md`。
2. **权限只改磁盘**：正在线的会话拿的是登录那一刻的 `userec` 副本，要重新登录才生效
   —— 原版 `currentuser` 是 shm 里的副本，行为一致，不是 Ryst 的缺陷。
3. **广播不落盘**：原版 `wall()` 直接往每个会话的 tty 印一行。Ryst 各会话在独立任务里，
   改成 `Talks` 入队、会话在**空闲轮询点**取走并印一行（`read_command_paged` 的 200ms 超时分支），
   不会打断正在敲的命令。
4. **不做**：`DelUser`（删账号）、`NewBoard`/`EditBoard`/`DelBoard`、`SetTrace`、
   `EditSFiles`、`OrdainBM`/`RetireBM`、`CheckID`、`KILLER`（游戏）。见 `ROADMAP.md`。

## 测试

- `crates/ryst-server/tests/session.rs::admin_menu_deny_level_wall_and_kick`
  —— 游客进不去；站务改 bob 的 `PERM_POST` 并逐字节核对 `.PASSWDS`；
  按名字踢人；广播；`q` 回版面列表。
- 真 socket 实测：`A` → `1` → `test` → `1`（封禁发帖）→ 空白键 → `2` → `nobody`
  （不在线提示）→ `3` → 中文广播（另一会话在空闲点收到 `※ 关站维护 十分钟`）。
