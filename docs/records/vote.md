# 投票落盘格式（`libythtbbs/vote.h`）

实测工具：`tools/vote_probe.c`（gcc `-O0`，x86-64，`time_t` 8 字节）。
Rust 侧：`crates/ryst-records/src/vote.rs`。

```
$ gcc -O0 -o /tmp/vote_probe tools/vote_probe.c && /tmp/vote_probe
ballot   size=256 align=4 uid=0 voted=12 msg=16
votelog  size=48 align=8 uid=0 ip=13 votetime=32 voted=40
votebal  size=1336 align=8 userid=0 title=13 type=93 items=94 maxdays=1312 maxtkt=1316 totalitems=1320 flag=1322 opendate=1328
time_t   size=8
```

`STRLEN = 80`、`IDLEN = 12`（`libythtbbs/ythtbbs.h`）。

## `struct votebal`（1336 B，`vote/<board>/control`）

| 偏移 | 宽度 | 字段 | 备注 |
| --- | --- | --- | --- |
| 0 | 13 | `userid[IDLEN+1]` | 开启者 |
| 13 | 80 | `title[STRLEN]` | GBK |
| 93 | 1 | `type` | 1..=5，见下 |
| 94 | 1216 | `items[32][38]` | 每个选项 38 字节 GBK |
| 1312 | 4 | `maxdays` | 天数 |
| 1316 | 4 | `maxtkt` | 最多可选 |
| 1320 | 2 | `totalitems` | 实际选项数 |
| 1322 | 2 | `flag` | `VOTE_FLAG_OPENED 0x1` / `LIMITED 0x2` / `LIMITIP 0x4` |
| 1324 | 4 | *填充* | 8 字节对齐 |
| 1328 | 8 | `opendate` | `time_t` |

`type`：`1 VOTE_YN`、`2 VOTE_SINGLE`、`3 VOTE_MULTI`、`4 VOTE_VALUE`、`5 VOTE_ASKING`。
`vote_type[]` 名称表按 `type - 1` 取，短名 4 列（`%-4.4s`）：`Yn` / `Sing` / `Mult` / `Valu` / `Aski`。

## `struct ballot`（256 B，`vote/<board>/flag.<opendate>`）

| 偏移 | 宽度 | 字段 |
| --- | --- | --- |
| 0 | 12 | `uid[IDLEN]`（**12，不是 13**，原版这里没有 NUL 位） |
| 12 | 4 | `voted` |
| 16 | 240 | `msg[3][STRLEN]` |

## `struct votelog`（48 B，`vote/<board>/newlog.<opendate>`）

| 偏移 | 宽度 | 字段 |
| --- | --- | --- |
| 0 | 13 | `uid[IDLEN+1]` |
| 13 | 16 | `ip[16]` |
| 29 | 3 | *填充* |
| 32 | 8 | `votetime` |
| 40 | 4 | `voted` |

只对 `VOTE_FLAG_OPENED` 的箱子写流水（`user_vote()` 里那个分支）。

## 目录里另外两个文件

- `desc.<opendate>`：选项说明文本，`ansimore()` 直接显示。
- `results`：结果文本，`vote_results()` 直接 `ansimore()`，文件不在就印"目前没有任何投票的结果。"。

## 读取规则

原版一律 `get_record`/`get_num_records` 按固定宽度切，末尾半条丢掉。Ryst 的
`VoteDir` 用 `chunks_exact`，行为一致；文件不存在当空表（不是错误）。

## 已实现 / 未实现

- 已实现：`VoteDir` 读取 + 版面内 `v` 的投票箱列表（表头与数据行逐列对齐
  `voteexp()`/`printvote()`，未投票的行加 `\x1b[1m` 高亮）。
- 已实现：`user_vote()` 五类投票 + 写盘（`put_ballot`/`append_log`）。
- 已实现：开票 `mk_result()`（→ `results`/`log`/`slog`）+ 删箱 `dele_vote()` + 结果页
  `vote_results()` + 过期自动开票 `b_closepolls()`。
- 未实现：开票后的自动发帖（`postfile()`）、开新投票 `vote_maintain()`、
  `VOTE_FLAG_LIMITED`/`VOTE_FLAG_LIMITIP` 门槛。

## 写入规则（`user_vote()`）

原版用 `search_record` + `substitute_record`（有记录则原位改）或 `append_record`（没有则追加），
记录宽度固定，所以文件末尾**可能留着上次写到一半的残片**。Ryst 的做法：

1. 按 `chunks_exact(BALLOT_LEN)` 找 `uid` 大小写不敏感相等的第 0 条，命中就原位覆盖；
2. 没命中先按 `len / BALLOT_LEN * BALLOT_LEN` **截掉末尾残片**，再追加 256 B；
3. `fs::write` 整个文件回写（票箱是小文件，不值得增量写）。

`newlog.<opendate>` 同理，只是按 `VOTELOG_LEN=48` 追加，不做替换（流水只增不改）。

两处照抄上游、看起来像 bug 的行为：

- 投票**不检查** `VOTE_FLAG_OPENED` 是否已被 `b_closepolls()` 清掉——关箱后还能投，只是不记
  `newlog`。注释在 `user_vote()` 里，别"顺手修"。
- `multivote()` 的 `strollvote()` 会按 `time(NULL) % totalitems` 打乱选项显示顺序。Ryst **不做**：
  它让同一票箱每次进屏顺序都不同，与 `docs/tui-style.md` 的逐字节版式锁定直接冲突。

README 里的不变式仍然成立：写出来的文件必须能被 YTHT 原程序读——实测 `flag.*` 用
`tools/vote_probe.c` 的思路逐字段核对过（uid@0 宽 12、voted@12、msg@16 三行×80）。

## 开票（`mk_result()`）

`o`（版主/站长）或 `b_closepolls()` 的定时扫描触发，顺序与上游一致：

1. 统计 `flag.<opendate>`：`result[32]`=总人数、`result[0..32]`=各项票数；
   数值投票另算 `result[31]`=数值总和、`result[(voted*10)/(maxtkt+1)]`=10 档直方图；
   问答类只数人、不统计选项。`msg[0]` 非空的选票收集成「建议/作答」段。
2. 写 `results`（**GBK**，`ansimore` 直接显示，所以格式是数据契约不是界面文案）：
   `——————————————┤使用者建议或意见├——————————————` 横条 → `⊙ 投票开启于/主题/可投票数/票选题目描述`
   → 描述原文 → `** 投票结果:` → 每项 `(A) 选项(按 40 **字节**补齐)  N 票  约占 xx%` + 色块
   （`█▉▊▋▌▍▎▏`，`percent/16` 个 `█` + 一个半格，`\033[31..37m` 七色循环）→
   `投票总人数 = N 人` / `投票总票数 = N 票` → 尾部横条 → 各人建议。
3. 公开箱（`VOTE_FLAG_OPENED`）另写 `log` 与 `slog`：表头 `%12s   %16s   %24s`（ID/IP/投票时间），
   正文每行 `%12s   %16s   %s %s`（`slog` 按 `ip` 字节序排序，对齐 `cmpIP`）。
4. `remove_box()`：从 `control` 删掉该条、删 `flag.N`/`desc.N`/`newlog.N`；
   `control` 空了不写 `VOTE_FLAG`（`.VOTE` 标记文件原版才用，Ryst 列表直接看 `control`）。

`d` 直接走第 4 步（强制关箱，不产生 `results`）。

## 过期自动开票（`b_closepolls()`）

原版挂在 `main.c` 的定时器上，用共享内存 `pollvote` 做 300 秒节流、按最近关箱时间调度。
Ryst 单进程，`ryst serve` 起一个任务每 60 秒扫 `vote/*/control`，
`opendate + maxdays*86400 < now` 的箱子直接开票（**开票**不是关箱：会留下 `results`）。

一处照抄上游的偏差：原版开完票会给版面发三篇公告帖（结果／参与情况／按 IP），
Ryst 只落盘不自动发帖——发帖要改 `.DIR` 索引，等发帖链路那一批一起做。
