# 离站画面（`Q_Goodbye()`）

原版退出站点不是打一行「再见」，而是整屏画面。这里记的是 `src/main.c` 的 `Q_Goodbye()`
（约 1292-1330 行）、`src/goodbye.c` 的 `countlogouts()` / `user_display()` /
`showstuff()` 被搬到 Ryst 之后的对照关系，以及真 telnet 实测结果。

## 1. 三处来源与优先级

| 顺序 | 文件 | 生效条件 | 分段 |
| --- | --- | --- | --- |
| 1 | `$BBSHOME/home/<大写首字母>/<userid>/notes` | `userdefine & DEF_OUTNOTE`（0o100000） | 不分段，整份全显 |
| 2 | 同目录 `logout` | `userdefine & DEF_LOGOUT`（0o400000） | 按标记分段 |
| 3 | `$BBSHOME/etc/logout` | 兜底，谁都能看 | 按标记分段 |

两个 `DEF_*` 位在 `libythtbbs/permissions.h` 第 86/88 行；Ryst 侧常量放在
`ryst-server::goodbye`，值跟原版一致（**不放进 `ryst_admin::Perms`**，因为它们是
`userdefine` 位不是权限位，`Perms::allows` 查的是 `userlevel`）。

## 2. 分段规则

`countlogouts()` 逐行数：出现 `@logout@` 或 `@login@` 就算一个分隔，段数 = 分隔数 + 1。
`user_display()` 逐行读，遇标记 `count++` 并跳过该行，只输出 `count == number` 的行。

段号：`logouts == 1 ? 1 : numlogins % logouts + 1`。注意 `numlogins` 在**登录时**已经
`++` 过，所以第一次进站看到的是第 2 段——这是原版行为，照抄不修。

原版全站画面走共享内存 `GOODBYE_SHM` 轮换；Ryst 单进程没有这块共享内存，直接用
`numlogins` 算段号，效果等价（同一个人每次看到的段不一样），且省掉一块 ABI。

段号 0 或越界（文件被改短）一律退到第 1 段，不把画面打成空白。

## 3. `$tag 替换`

原版格式是 `$` + tag，**没有结尾 `$`**（`$userid`，不是 `$userid$`），
按 tag 名做一个大小写敏感的前缀匹配，17 个 tag：

`userid` `username` `lasthost` `ip` `rgtday` `log` `pst` `lastlogin` `lastlogout`
`now` `bbsname` `stay` `alltime` `exp` `cexp` `perf` `cperf`

取值：

| tag | 来源 |
| --- | --- |
| `userid` / `username` | `.PASSWDS`，`username` 是 GBK，取到 NUL 截断 |
| `lasthost` / `ip` | `UserRec.lasthost` / `ip`，32 位地址按主机序存，打 `a.b.c.d` |
| `rgtday` | `firstlogin`，`ctime` 风格（`Sun Dec 27 06:24:47 2026`） |
| `log` / `pst` | `numlogins` / `numposts` |
| `lastlogin` / `lastlogout` / `now` | 同上 `ctime` 风格 |
| `bbsname` | 站点名 |
| `stay` | 本次在线分钟数（`now - 登录时刻`） |
| `alltime` | 累计 `stay`：`N小时M分钟` |
| `exp` / `cexp` | `ryst_admin::exp` 数值 + 经验称号 |
| `perf` / `cperf` | 留空（表现值未接） |

补齐：原版用 `%-*.*s`，宽度就是 tag 名长度。Ryst 按 **cell 宽度**补（`ryst_tui::cell_width`），
中文按 2 列算——GBK 的 `strlen` 也是 2 字节/字，两边算出来的列数一致。

认不出的 `$` 原样输出（原版也是 `$` 落屏），不要吞字符：站点文件里可能有价格 `$5`。

## 4. 退出时写回

顺序跟原版一致：**先画面、等键，再写回**。

- `stay += now - lastlogin`（`lastlogin` 在登录成功时就写成了 `now`，所以差就是本次在线秒数）；
- `lastlogout = now`；
- 只对非游客做，游客没有记录。

## 5. 真 telnet 实测（2026-12-27）

环境：`mksite` 演示站 + `./target/debug/ryst --no-elevate serve`，GNU telnet 客户端
（`pty.fork` + `telnet -E`），账号 `test`。

| 场景 | 结果 |
| --- | --- |
| 第二次进站退出 | 打 `etc/logout` 第 2 段：`test  ，下次再来。` / `本站开站自 Ryst   。` |
| 第三次进站退出 | 打第 1 段，`$userid`/`$username`/`$stay`/`$alltime`/`$rgtday`/`$exp`/`$cexp` 全部替换正确 |
| `userdefine = DEF_OUTNOTE` + `~/notes` | 打 `~/notes` 整份，`$userid`/`$stay` 替换正确 |
| `userdefine = DEF_LOGOUT` + `~/logout` | 打 `~/logout` 的第 1 段，不再落到 `etc/logout` |

实测踩到一个真实的越界：`.PASSWDS` 的 `userdefine` 在 LP64 下是**偏移 136**（记录 168 字节），
不是 120（那是 `userlevel`）。手写二进制做测试时按 120 写会把 `userlevel` 覆盖掉——
`sit` 脚本里如果改 `userdefine`，一定用 `PasswdFile`/`UserRec` 而不是手算偏移。

## 6. 没有画面文件时

`etc/logout` 不存在或为空 → 退回一行 `<goodbye>再见，{user}。</goodbye>`。
`login_board_list_article_and_quit` 这个老测试就是这么过的（fixture 不建 `etc/logout`）。
