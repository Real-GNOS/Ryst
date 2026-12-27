# 注册与审核（`register.c` / `maintain.c`: `scanreg`）

Ryst 的注册**只写原版会写的那几个字段**，其余留默认值；新号一律要站长审核才转正。
本文记录读源码得到的事实、Ryst 的实现口径、以及和上游的偏差。

## 一、原版 `src/register.c`（441 行）的事实

- 入口是登录屏输 `new`。`new_register()` 实际**只收三项**：代号、口令、口令确认。
  没有邮箱、没有真实姓名（那些在 `scanreg` 的注册单里，用户自己填的是 `etc/register` 之后
  的 `register` 文件流程，不属于 `new_register()`）。
- 注册前 `ansimore("etc/register")`：注册须知，一屏一屏按键看。文件不存在就跳过。
- 代号校验链：`goodgbid()` → 长度 ≥ 2 → `is_bad_id()` → `user_registered()`
  - `goodgbid()` 允许 **GBK 双字节**中文代号（`0xA1..0xFE` 每字节），但 ASCII 与 GBK
    **不能混**（`q` 标志一旦建立就不能再出现另一类字节）。
  - `user_registered()` 返回 >0 = 已有人用；<0 = 刚死亡、待清理的记录，可以复用。
- 新记录口径：
  | 字段 | 值 |
  | --- | --- |
  | `userlevel` | `PERM_BASIC` = `0o1`（**只有**这一位） |
  | `flags[0]` | `PAGER_FLAG \| BRDSORT_FLAG2` = `0x11` |
  | `userdefine` | `0xffffffff & ~DEF_NOLOGINSEND` |
  | `firstlogin` = `lastlogin` | `now` |
  | `lastlogout` | `0` |
  | `ip` | `0` |
- `sethomepath()`：`home/<userid[0] 大写>/<userid>`，`mkdir(0775)`。
- `tracelog("... newaccount ...")`。

### 关键结论：新号发不了帖是**设计**

`PERM_BASIC` 不含 `PERM_POST`（`0o10`）、`PERM_CHAT`（`0o2`）、`PERM_LOGINOK`（`0o20`）。
所以刚注册的号**只能看**：发帖被 `post-denied` 挡、聊天室进不去、信箱发不了信。
这和"注册即正式站友"是两种站点策略，YTHT 选的是前者。

### 关键纠正：`s_checkid()` **不是**审核注册

`src/xyz.c:1343 s_checkid()` 是「调查某个 ID 的发文情况」：问代号、问天数，
`finddf()` 统计，然后把报告 `mail_file` 给自己。和注册审核毫无关系。

真正的审核在 `src/maintain.c` 的 `scanreg`（注册单扫描）：

```c
case 'Y': case 'y':
    urec.userlevel |= PERM_DEFAULT;   // by ylsdd
    updateuserec(&urec, 0);
    /* 写 sucessreg 标记、把 register 改名成 register.old */
case 'D': case 'd':
    urec.userlevel &= ~PERM_DEFAULT;
```

注意 `|= PERM_DEFAULT`（`0o37`，含 `PERM_POST|PERM_LOGINOK`），**不是**只加
`PERM_LOGINOK`。只加 `PERM_LOGINOK` 的话新号 `can_post()` 仍然是 false，
"审核通过"了还是发不了帖——这是我方实现里踩过的错，已修。

## 二、Ryst 的口径

`crates/ryst-server/src/register.rs`：

- `PERM_NEW_USER = 0o001`，注释写明"不是 `PERM_DEFAULT`"。
- `DEF_NOLOGINSEND = 0o1000_0000`（`permissions.h:92`），`userdefine = !DEF_NOLOGINSEND`
  = `0xFFDF_FFFF`。
- `append_user()` 在 `.PASSWDS.lock` 独占锁内重读、查重（ASCII 大小写不敏感）、
  `resize` 重建、`set`、`save`，然后建 `home/<大写首字母>/<userid>`（`create_dir_all`）。
- `is_bad_id(root, userid)`：`etc/badname0` 整名、`etc/badname` 子串，都大小写不敏感；
  **每行只看第一个词**（原版 `sscanf(buf, "%s", buf2)`），行尾注释自然被忽略。
  两个文件都缺失当空表。
- `session.rs::register_flow` 先 `welcome::show_file(etc/register)`，再收三项，
  成功后返回 `userlevel = PERM_NEW_USER`。

站务菜单第 `4` 项 → `scan_registrations()`：列出所有 `PERM_LOGINOK` 未置位的非空记录，
逐条显示 `代号（昵称）注册于 YYYY-MM-DD HH:MM`：

- 回车 / `Y` → `userlevel |= PERM_DEFAULT`（转正）
- `n` → 跳过
- `d` → `userlevel &= !PERM_DEFAULT`（连 `PERM_BASIC` 一起清，等于封掉上站）

## 三、与上游的偏差（有意）

1. **不支持 GBK 中文代号**。`ryst_records::id::valid_userid()` 只允许 ASCII 字母开头、
   其余字母或数字、**2–13 字节**（原版 `goodgbid()` 是 ≥2 且允许 GBK 双字节）。
   原因不是「一处校验」：`ryst-board`/`ryst-mail`/`ryst-admin::vote` 的公开 API 全部以
   UTF-8 `&str` 承载代号，`.DIR` 的 `发信人`、`mail/<首字节>/<userid>/` 路径、`Ballot.userid`
   都得逐处改成 GBK 字节，是一次跨 crate 重构 → 归到 M4 的 `ryst-migrate`。
   **中文请填昵称**：`username` 是 40 字节 GBK 字段，输入 UTF-8 或 GBK 都收
   （`ryst_board::decode_text` 先试 UTF-8、再回退 GBK），落盘 `nick_bytes()` 转 GBK。

### 代号与昵称的编码（真 telnet 实测）

| 输入 | 结果 |
|---|---|
| 代号 `Picknine` + 昵称 `星野酱`（UTF-8 终端） | 通过；`.PASSWDS` 里 `userid=b"Picknine"`、`username=D0 C7 D2 B0 BD B4`（GBK「星野酱」）、`home/P/Picknine/` |
| 同上但终端按 GBK 发昵称 | 通过（`decode_text` 回退 GBK），落盘字节相同 |
| 代号 `星野酱` | 明确判「代号不合法」，提示「中文请写在昵称里」（不再出现「能注册、登录不上」的坏账号） |

以前那条「昵称被判不合法」的根因：`String::from_utf8_lossy` 把 GBK 昵称打成 `��`，
再 `GBK.encode` 时 `had_errors` 为真 → `BadNick`。现在代号与昵称两侧都走
`decode_text`（UTF-8 优先、GBK 回退），`ryst-records::id` 只做 ASCII 判定。
2. **没做 `show_cake()`**（原版注册页那个反机器人动画）与 `sucessreg`/`register.old` 标记文件。
3. **没有"刚死亡待清理"复用**：Ryst 还没有删号功能，`user_registered()` 的 <0 分支无意义。
4. `etc/register` 缺失时静默跳过（原版 `ansimore` 同样容忍缺失）。

## 四、验收

- 单测：`register::tests::is_bad_id_matches_whole_and_substring`、`valid_userid_bounds`、
  `chinese_nick_is_stored_as_gbk`、`chinese_userid_is_refused`；`ryst_records::id`
  的 4 条（字母数字、首字节必须字母、长度边界、中文被拒）。
- 集成：`tests/session.rs`
  - `register_new_user_writes_passwds_and_can_log_in`：断言 `userlevel == 0o1`、
    `flags[0] == 0x11`、`userdefine == 0xFFDF_FFFF`、`home/A/alice` 存在。
  - `new_user_cannot_post_until_admin_approves`：注册 → 看到 `etc/register` → 发帖被挡 →
    站长菜单 `4` → `Y` → 同一账号能发帖，且盘上 `PERM_LOGINOK` 置位。
  - `crlf_registration_completes_in_one_pass`：真 telnet 的 `\r\n` 输入一次过。
- 真 telnet 实测（netkit `telnet`，pty 驱动）：banner → 须知 → 三项 → 注册成功 → Welcome2 →
  版面列表 → 进版 → 发帖被挡 → 站长审核 → 转正后 `标题：`，22 项全过。
