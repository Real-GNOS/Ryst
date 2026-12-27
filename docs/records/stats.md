# 登录屏状态块与统计旁路

参照：`src/main.c` 的 `login_query()`（约 494 行起）、`include/bbsconfig.h:140`（`MAXACTIVERUN`）、
`src/mail.c`/`xyz.c` 里的 `usersum()`。

## 1. 原版打的三行

```c
fill_shmfile(5, "etc/endline", ...);
ansimore2("etc/issue", NA, 0, 20);
move(t_lines - 4, 0);
prints("欢迎光临 %s 目前上站人数 [%d/%d] WWW匿名[%d] 总用户[%d]", ...);
prints("系统持续运行 [%d天%d小时%d分钟] 最高人数记录 [%d] 本日最高人数 [%d]", ...);
prints("试用请输入 'guest', 注册请输入 'new', add '.' after YourID to login for BIG5");
```

数据来源：

| 数 | 原版来源 | Ryst |
|---|---|---|
| 上站人数 | `utmpshm->activeuser` | `Talks::online_peers().len() + 1`（含本次连接） |
| 上限 | `MAXACTIVERUN`（configure 替换宏，典型 1024） | `config.max_active`，默认 1024 |
| 总用户 | `usersum()` 数 `.PASSWDS` 有效槽 | `PasswdFile::len()` |
| 持续运行 | `getuptime()` | `now - 进程启动时刻`，负数当 0（时钟回拨） |
| 最高人数记录 | `utmpshm->maxuser` | 进程内 `max_user`，可被 pg 读回的历史值抬高 |
| 本日最高 | `utmpshm->maxtoday` | 进程内 `max_today`，`now/86400` 跨日归零 |
| WWW 匿名 | `wwwguestnum` | **不实现**（Ryst 没有 BBSWWW） |

「最高人数记录」在 YTHT 里活在共享内存里，**重启就归零**；Ryst 允许用 PostgreSQL 把它读回来。

## 2. 版面位置

自顶向下：`etc/issue`（≤20 行且 ≤`rows-2`）→ banner（填到状态块上面为止）→ 状态两行 →
末行登录提示。`login_status = false` 时状态块整块不出现，banner 照常填满，提示仍在末行。
banner 行数不够时用空行补齐，所以状态块始终贴着底边（等价于原版的 `move(t_lines - 4, 0)`）。

上站人数把「正在看 `Welcome2`、还没按键的人」也算进去：原版 `login.c` 先登记 `utmp`
再放欢迎画面，Ryst 把 `Talks::enter` 也挪到 `welcome::show_file` 之前。

## 3. 配置

```toml
login_status = true       # 打不开这块统计
max_active   = 1024       # `[现在/上限]` 里的上限
database_url = ""         # 空串＝只用进程内计数
```

三条都在 `/etc/ryst/config`，缺省值如上；`max_active` 最小取 1。

## 4. PostgreSQL 旁路

`database_url = "host=127.0.0.1 port=5432 user=ryst password=… dbname=ryst"`（`tokio_postgres`
的 `Config` 语法，URL 形式也吃）。启动时：

1. `connect`（5 秒超时）→ 失败只 `eprintln!` 一行，`Pg` 退化成空壳，BBS 照常开；
2. `prepare()` 建表 + 读历史最高：

```sql
CREATE TABLE IF NOT EXISTS ryst_session (
    id BIGSERIAL PRIMARY KEY, userid TEXT NOT NULL, host TEXT,
    login_at BIGINT NOT NULL, logout_at BIGINT);
CREATE INDEX IF NOT EXISTS ryst_session_login_at ON ryst_session (login_at);

CREATE TABLE IF NOT EXISTS ryst_daystat (
    day BIGINT PRIMARY KEY, max_user INT NOT NULL, max_today INT NOT NULL,
    active INT NOT NULL, total_users BIGINT NOT NULL, updated_at BIGINT NOT NULL);

SELECT COALESCE(MAX(max_user), 0) FROM ryst_daystat;   -- 历史最高，喂给 Stats::new
```

3. 一个后台任务消费 `mpsc` 事件：登录 `INSERT`、退站 `UPDATE` 最近一条未关闭会话、
   日统计 `INSERT … ON CONFLICT (day) DO UPDATE SET max_user = GREATEST(…)`。
   第一次写失败就打一行警告、置 `enabled = false` 并退出（fail-soft），不影响会话。

**pg 不是权威存储**：`.PASSWDS`/`.BOARDS`/`.DIR`/文章文件仍是唯一真相，磁盘契约一个字节不动。
连不上就是登录屏少几个数字。

## 5. 实测（本机没有 PostgreSQL）

| 场景 | 结果 |
|---|---|
| `login_status = true`（默认） | 登录屏倒数第 3、2 行出现两行统计，末行提示不变 |
| `login_status = false` | 状态块消失，banner 填满底部 |
| 两人在线 | `[2/1024]`，`最高人数记录 [2] 本日最高人数 [2]` |
| `database_url` 指向 `127.0.0.1:5432`（没有库） | 启动打 `ryst: PostgreSQL 连不上（error connecting to server），统计退化为进程内计数`，服务正常 |

SQL 正确性与建表语义只有单测覆盖（`status_lines_render_the_numbers` 等 4 个），
真库路径待有 pg 的环境验证——这条写在 ROADMAP 的未做项里。

## 6. 单测

- `stats_track_peaks_and_reset_daily`：历史最高不被小值压低、跨日只清本日最高；
- `uptime_is_never_negative`：时钟回拨不为负；
- `disabled_pg_swallows_events`：空壳 `Pg` 照收不报错；
- `status_lines_render_the_numbers`：占位符全替换、`[3/1024]`、`0天1小时2分钟`、`最高人数记录 [7]`。
