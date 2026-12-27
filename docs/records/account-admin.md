# 删账号与站务密码（`delete.c` / `maintain.c`）

这一轮补的是 M3 里「站务密码（`check_systempasswd`）、删账号（`d_user`）」那条。
两处都先做了源码核对，结论不乐观：**上游这两块本身是坏的**。

## 1. `d_user()` 从来没有删掉过账号

`delete.c:219 d_user()` 里只有两句有副作用：

```c
mcuZero(lookupuser->userid);
kickoutuserec(lookupuser->userid);
```

- `mcuZero()` 在 `moneycenter.c:6758`，看名字像「清零用户记录」，实际只清**游戏币**：
  `cash/credit/interest/safemoney` 归公库、`luck` 夹到 ≤0、从 `ROBUNION` 里删一行。
  跟 `.PASSWDS` 毫无关系。
- `kickoutuserec()` **全仓没有定义**：

  ```
  grep -ran kickoutuserec src ythtlib include
  → src/delete.c:266  （唯一一处，是调用）
  ```

  它能链过是因为 `d_user` 挂在 `comm_lists.c:146` 的 `{"DelUser", (void *) d_user}` 里，
  老编译器按旧式声明隐式省略，真跑到这一行就是跳进一段野地址。

所以原版「删除使用者帐号」的实际效果是：**清了对方的游戏币，然后可能崩掉**，账号还在。

### Ryst 的做法

按 `.PASSWDS` 的槽位语义做真删，`crates/ryst-server/src/passwd_admin.rs`：

| 步骤 | 实现 |
| --- | --- |
| 加锁 | `.<PASSWDS>.lock` 独占（与注册同一把锁，跨进程） |
| 查人 | 字节精确 + ASCII 部分大小写不敏感（与登录同一口径） |
| 拒绝 | `SYSOP` 代号、以及任何还带 `PERM_SYSOP` 位的账号 |
| 落地 | 整条记录替换成 `UserRec::default()`——`userid[0] = 0`，**文件长度不变** |
| 保留 | `home/<桶>/<代号>` 目录不动（原版也没删；误删用户数据比留垃圾更糟） |
| 下线 | `Talks::kick()`（原版想用 `kickoutuserec()` 干这个） |

空槽可被后续注册复用：`getuser()` / `usercomplete()` 本来就是拿 `userid[0] == 0` 当空槽跳过，
所以这个操作对原程序完全透明。

## 2. 站务密码：`etc/.syspasswd` 是 DES

原版 `maintain.c:42 check_systempasswd()`：

- 读 `etc/.syspasswd` 第一行，`checkpasswd_des(prepass, passbuf)` 验；
- **文件不存在就直接放行**（`fopen` 失败 → `return YEA`），所以新站没有这道关；
- 输入为空也直接 `return NA`；
- 连错会 `securityreport()` 记一笔。

`setsystempasswd()`（`maintain.c:92`）额外两条：只有 `userid == "SYSOP"` 能改；
新密码与确认必须一致，长度上限 `getdata(..., 19)`。

### Ryst 的做法

Ryst 不移植 DES（和 `.PASSWDS` 里 `salt == 0` 的老账号同一条口径），所以定自己的行格式：

```text
$ryst$<salt 8 位十六进制>$<md5 32 位十六进制>
```

- 摘要复用 `ryst_records::crypt::hash_password`（`md5(le32(salt) ++ password)`），少一套算法少一处错；
- 写盘 `0600`（原版 `fopen("w")` 是 0644，口令文件不该给别人读）；
- 读到不是 `$ryst$` 前缀的文件 → `SysCheck::LegacyDes`，界面明确提示「老格式，Ryst 不认，请重设」，
  **绝不静默放行、也绝不覆盖**；
- 空文件 = 没有这道关（与原版 `fopen` 失败放行同义）。

**一处刻意偏差**：门槛从「`userid` 字面量等于 `SYSOP`」改成「带 `PERM_SYSOP` 位」。
Ryst 建站时站务叫什么由站长定（`ryst init` 里填），死磕那个字面量会让「改站务密码」
永远没人能做。

## 3. 站务菜单新键位

| 键 | 项 | 原版函数 |
| --- | --- | --- |
| `5` | 删除使用者帐号 | `delete.c:219 d_user()` |
| `6` | 设置站务密码 | `maintain.c:92 setsystempasswd()` |

两个都要求 `Perms::admin_menu()`（进菜单的前提）；`6` 还额外要求 `Perms::sysop()`。
原版 `d_user` 只要求系统密码通过——没有 `.syspasswd` 的站等于人人能删账号，这条不照抄。

## 4. 实测（真 telnet）

| 场景 | 结果 |
| --- | --- |
| `5` → `kid` → `y` | 「已删除使用者「kid」，该槽位已清零，家目录保留。」；`.PASSWDS` 里第 3 条 `userid` 变空、文件长度仍 504 |
| `5` → `nosuch` → `y` | 「错误的使用者代号。」 |
| `5` → `SYSOP` | 「无法删除：站长帐号不能删。」（单元测试覆盖；界面同一路径） |
| `6` 首次 | 直接问新密码两次 → 「站务密码已更新（etc/.syspasswd，0600）。」；文件 `-rw-------`、48 字节、`$ryst$…` |
| `6` 再进，旧密码错 | 「错误的系统密码。」，文件未变 |
| `6` 再进，旧密码对 | 可以改；salt 与摘要都变（`a1cb469a…` → `555645fe…`） |
| `6` 非站长 | 「只有站长（PERM_SYSOP 权限）能改站务密码。」 |

测试数：275 → 282（`passwd_admin` 3 条 + `syspasswd` 4 条）。

## 5. 仍没做的

- 删账号不删 `home` 目录、不删该用户的信件/文章/投票——原版一样没做，
  真要清干净得先定义"清到什么程度"，那是 `ryst-migrate`（M4）的事。
- 站务密码没有失败次数限制、没有 `securityreport()` 那套审计信（原版会把失败写进
  `securityreport`，投给站务信箱）。审计信道要等 M4 的日志方案。
