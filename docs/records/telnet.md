# telnet 层按 YTHT 口径对齐

对账依据是原版源码，不是文档描述：`src/bbsd.c`（默认构建的 `telnet_init()`）、
`src/tmachine.c`（`#ifdef CAN_EXEC` 那一套）、`src/io.c`（`telnet_machine()` /
`ochar()` / `output()` / `hit_alarm_clock()`）、`src/smth_screen.c`（`do_naws()`）、
`src/main.c`（登录超时、满员、三次错口令）、`src/list.c`（用户列表踢人）、
`include/bbsconfig.h.in`（超时与上限常量）。

## 1. 协商：只发原版默认那五项

原版 `configure.ac` 不带 `CAN_EXEC`，所以线上跑的是 `bbsd.c:59-71`：

```
IAC WILL ECHO / IAC WILL SGA / IAC WILL BINARY / IAC DO NAWS / IAC DO BINARY
```

`DO TTYPE` 那两行在源码里被注释掉，**默认根本不协商 TTYPE**。Ryst 之前自己加了
`DO TTYPE`，还把应答方向接反（对端 `DO TTYPE` 时回 `WILL`）。现在：

- `greeting()` 就是上面五项，顺序照抄，`greeting_never_asks_for_ttype` 守着；
- 只有收到 `IAC WILL TTYPE` 才回 `IAC SB TTYPE SEND IAC SE`，方向照 `tmachine.c:80-89`；
- `WONT TTYPE` 兜底 `vt220`（只记录，不上屏），`WONT NAWS` 把窗口退回 80×24。

## 2. NAWS：夹取 + 负载隔离

`smth_screen.c:1009 do_naws()` 的行为不对称：

| 维度 | 越界处理 |
| --- | --- |
| 列 | `< 80 → 80`，`> 240 → 240`（夹） |
| 行 | `< 24` 或 `> MAXT_LINES(100)` → 一律回 24（不是夹） |

`ryst_telnet::clamp_window()` 逐字照抄，测试 `naws_is_clamped_like_do_naws`、
`huge_window_cannot_blow_up_the_screen` 守着。`Conn::pump()` 收到 `Event::WindowSize`
直接收下夹好的值，不再自己 `max(20)` —— 之前 server 和 codec 两套夹取并存，
65535×65535 能把 `draw()` 撑爆。

子协商负载原先会和用户输入混在一个 `pending` 缓冲里，`SubIac` 一旦把状态读歪，
负载就当成用户敲的字漏进输入。现在 `sub` 与 `pending` 分开：负载上限 `MAX_SUB=64`
（`tmachine.c` 的 `sb_buf[64]`），超长整段作废，`IAC IAC` 在子协商里当字面 255。

## 3. 输出转义：`0xFF` 必须双写

`io.c:116-156 ochar()/output()` 把输出里每个 `0xFF` 翻成 `IAC IAC`。Ryst 之前没做，
只是碰巧没炸——现在只发 UTF-8，撞不上 `0xFF`；等 GBK 站编码或二进制粘贴一生效就会
被客户端当命令吃掉。`ryst_telnet::escape_out()` 实现这条语义，`Conn::write_str` /
单字节回显全部改走 `Conn::write_bytes`，一处直写都不留。

## 4. 超时与满员

| 项 | 原版 | Ryst |
| --- | --- | --- |
| 登录阶段 | `main.c:425-428` `alarm(LOGIN_TIMEOUT)`，`LOGIN_TIMEOUT = 60*1` | `config.login_timeout`（默认 60，0＝不限） |
| 登录后空闲 | `IDLE_TIMEOUT = 60*50`，`hit_alarm_clock()` 打 `Idle timeout exceeded! Booting...` | `config.idle_timeout`（默认 3000，0＝不限） |
| 豁免 | `PERM_NOTIMEOUT` | `userlevel & PERM_NOTIMEOUT`（＝`PERM_SYSOP`）→ 不设空闲上限 |
| 满员 | `main.c:486-490`：`activeuser >= MAXACTIVERUN` → `ansimore("etc/loginfull")` → `sleep(1)` → `exit(1)` | `active > max_active`（`active` 含本次连接）→ 放 `etc/loginfull` → 睡 1 秒 → 退站 |
| 用户列表踢人 | `list.c:998-1009`：`lasttime` 超过 `IDLE_TIMEOUT`（`ext_idle` 时 ×3）`kill(SIGHUP)` | 进列表先扫在线表，按 `idle_timeout` 踢；`PERM_NOTIMEOUT` 现查 `.PASSWDS` 豁免 |

两处已知偏差，都写在代码注释里：

1. **登录超时的语义**：原版 60 秒的 alarm 只是把 `i_mode` 从 LOGIN 切成 INPUT_IDLE
   （不踢），要再空闲 50 分钟才真正 SIGHUP。Ryst 直接按「登录屏 60 秒无输入就断」
   处理——同一句 `Idle timeout exceeded! Booting...`，行为对维护者更好理解。
2. **`ext_idle` ×3**：原版某些站会把阈值放大三倍。Ryst 统一用 `idle_timeout`，没有
   这一档开关（真要放大就把配置值改成 9000）。

`MAXACTIVERUN` 之前只显示不执行（登录屏上打 `[n/1024]` 但不拦人），现在真拦。

用户列表踢人依赖 `lasttime` 可信，所以 `board_loop` 每画一屏版面列表就
`touch(READBRD)` 一次：原版 `lasttime` 由 utmp 在每个动作里刷新，Ryst 只在一个位置
刷新会把「正在翻页的人」当成挂机的踢掉。

## 5. 实测（真 telnet，`pty.fork` + `telnet` 客户端）

演示站 `/tmp/ryst-cn`，配置 `login_timeout = 4`、`idle_timeout = 6`、`max_active = 1`。

| 场景 | 结果 |
| --- | --- |
| 连上不输入 | 4 秒后 `Idle timeout exceeded! Booting...` + `Connection closed by foreign host.` |
| 站务在线时第二人连 | 直接 `etc/loginfull`：`Ryst 演示站 现在人满了。` / `本站同时在线上限已到，请过一会儿再来。` |
| 游客登录后不输入 | 6 秒后同上那句，会话结束 |
| 游客正常进站 | 版面列表三栏版式不变（回归） |

## 6. 未做（坦白）

- `TCP_NODELAY`：原版也没设（全仓 grep 无），不算偏离。
- 每 IP 限流：原版没有，Ryst 也不做。
- `MAXACTIVERUN` 之外，原版 `bbsd` 还有一条 load-average > 20 拒绝接管连接；
  Ryst 是单进程 `serve`，没有 fork 那一层，这条没有对应物。
