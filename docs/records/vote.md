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
- 未实现：`m_vote()` 开票、`x_results()`/`mk_result()` 结果、`b_closepolls()` 过期清箱、
  `dele_vote()` 删箱、`VOTE_FLAG_LIMITED`/`VOTE_FLAG_LIMITIP` 门槛。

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
