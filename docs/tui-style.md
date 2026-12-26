# TUI 版式规格（冻结）

telnet 最终是给人用的：屏幕上的每一列位置、每一个标记字符都是**接口**，不是实现细节。
本文件是该接口的唯一规格；`crates/ryst-tui/src/ytht.rs` 是它的实现，
`crates/ryst-server/tests/golden/*.txt` 是它的黄金快照。

> **锁定条款**：未经本文件同改的版式改动一律回滚。
> 改版式的正确顺序是：先改本文件 → 再改 `ytht.rs` → 最后
> `RYST_GOLDEN_UPDATE=1 cargo test -p ryst-server --test session style_is_locked`
> 重新生成黄金快照，三个改动进**同一个提交**。任何只改代码不改本文件的提交，维护者直接
> `git revert`。

## 1. 画布

- 固定 80×24 cell（telnet NAWS 可覆盖，但版式按 80 列排；超宽由 `fit_cells` 截断）。
- 一个全角字符占 2 cell，所有定宽字段按 **cell** 补空格（`field`/`field_right`），
  不用 `format!("{:<12}")`——那数的是 `char`，一个汉字就把整列顶歪。
- 每次整屏重绘：`ESC[H ESC[2J` + 24 行 + `CRLF`，行尾不补尾随空格以外的内容。

## 2. 版面列表（`boards.c printboardmain()`）

屏幕骨架（自上而下）：

| 行 | 内容 | 来源 |
| --- | --- | --- |
| 0 | `欢迎，<user>。` | Fluent `login-welcome` |
| 1 | `版面列表（<n> 个）` | Fluent `board-list-title` |
| 2 | `编号  未 讨论区名称   V类别                         管理员       文章  人气` | `ytht::board_header()` |
| 3… | 每个版面一行 | `ytht::BoardRow` |
| (可选) | `<n> 封未读信件` | Fluent `mail-unread-line`，插在列名行之前 |
| 末行 | `回车下一页，数字进入，p 发帖，m 信箱，q 返回` | Fluent `list-hint` |

列定义（cell 列号，0 起，整行 75 cell）：

| 列 | 位置 | 宽 | 内容 |
| --- | --- | --- | --- |
| 编号 | 0 | 4 | 右对齐序号 |
| 未读 | 7 | 1 | 有未读 `◆`，否则 `◇` |
| 版名 | 9 | 13 | `boardheader.filename` |
| 投票 | 22 | 1 | YTHT 的 `V`（红字），Ryst 留空 |
| `[类别] 标题` | 23 | 28 | `[<boardheader.type>] <标题>` |
| 状态 | 51 | 1 | YTHT 的 `ptr->status`，Ryst 留空 |
| 管理员 | 52 | 12 | `bm[0]`，空则 `诚征版主中` |
| 文章 | 65 | 4 | 右对齐，`getlastpost()` 的 `total`（含洞，与 C 侧一致） |
| 人气 | 69 | 6 | 右对齐，暂恒 `0` |

表头把“未”放在第 6 格（比数据行的标记早一格，YTHT 亦然），版名仍对齐在 9。

## 3. 文章列表（`boards.c readdoent()`）

| 行 | 内容 |
| --- | --- |
| 0 | `<版名>：<n> 篇`（Fluent `article-list-title`） |
| 1 | `编号   刊 登 者     日  期    标  题`（`ytht::article_header()`） |
| 2… | 每篇一行（`ytht::ArticleRow`） |
| 末行 | `list-hint` |

列定义（整行 75 cell）：

| 列 | 位置 | 宽 | 内容 |
| --- | --- | --- | --- |
| 编号 | 0 | 4 | 右对齐序号 |
| 类型 | 4 | 3 | `X`（`FH_DEL`）/`g`（`FH_ISDIGEST`）/空格 |
| 作者 | 7 | 12 | `owner`（匿名帖取真名） |
| 日期 | 20 | 6 | `Dec 26` / `Dec  6`；`filetime ≤ 740000000` 打 6 空格（YTHT 哨兵） |
| 附件 | 27 | 1 | `FH_ATTACHED` → `@` |
| 主题 | 28 | 1 | `●` |
| 标题 | 30 | 45 | 标题，按 cell 截断 |

## 4. 信箱列表（`mail.c mailtitle()` / `maildoent()`）

| 行 | 内容 |
| --- | --- |
| 0 | `信箱：<n> 封（未读 <m> 封）`（Fluent `mail-list-title-unread`） |
| 1 | `编号    发信者       日  期    标  题`（`ytht::mail_header()`） |
| 2… | 每封一行（`ytht::MailRow`），新信在上 |
| 末行 | `数字读信，s 写信，c 撤回，J 拣垃圾，q 返回`（Fluent `mail-list-hint`） |

列定义（整行 78 cell）：

| 列 | 位置 | 宽 | 内容 |
| --- | --- | --- | --- |
| 编号 | 0 | 4 | 右对齐（`" %3d"`） |
| 删除 | 4 | 1 | `FH_DEL` → `X` |
| 已回 | 5 | 1 | `FH_REPLIED` → `R` |
| 状态 | 6 | 1 | 未读 `N`，已读空格 |
| 发信者 | 8 | 12 | `owner` |
| 日期 | 21 | 6 | 同文章列表 |
| 附件 | 28 | 1 | `@` |
| 星 | 29 | 1 | `★`（YTHT 用它区分新信主题与 `Re:`） |
| 标题 | 31 | 47 | 标题 |

YTHT 表头尾部还有“当前信箱容量 k, 已用空间 k”，Ryst 未接配额，暂不打印。

## 5. 读帖页

| 行 | 内容 |
| --- | --- |
| 0 | `<标题>  <作者> (<filetime>)`（`ytht::reader_header()`） |
| 1… | 正文（GBK→UTF-8 解码后按 `wrap_cells` 折行） |
| 末行 | `read-hint`（`空格下一页，r 回复，d 删除，E 修改，q 返回`） |

信箱读信页同构，末行 `mail-read-hint`（`空格下一页，r 回信，f 转寄，d 删信，q 返回`）。

## 6. 与 YTHT 的有意差异（不是 bug，别“修”）

1. **无 SGR 颜色**：YTHT 用 `\033[1;44m` 一类底色高亮表头与未读，Ryst 只有列宽与字符一致。
   上色属于后续统一调色板，单独一次版式变更。
2. **无“星星”评价位**：`makedatestar()` 在日期后跟 7 格 `staravg50`/`hasvoted` 星星，
   投票数据还没接。
3. **未读列恒 `◇`**：YTHT 的未读存在每个用户自己的 `brc` 里，Ryst 还没有 per-user
   已读位图，所以不假装有。
4. **`inboard`/`score` 恒 0**：这两个数来自 SysV 共享内存的 `bcache`，单进程没有计数器，
   列宽照留。
5. **日期按本地时区**：`time` crate 的 `UtcOffset::current_local_offset()`，取不到时退 UTC。

## 7. 黄金快照

`crates/ryst-server/tests/golden/`：

| 文件 | 屏幕 |
| --- | --- |
| `board_list.txt` | 登录后版面列表（1 版 2 帖） |
| `article_list.txt` | 文章列表 |
| `reader.txt` | 读帖页第一屏 |
| `mail_list.txt` | 信箱列表（1 封未读） |

测试 `style_is_locked` 用真 TCP、真 `.PASSWDS`/`.BOARDS`/`.DIR` 起服务，抓最后一帧整屏
（`ESC[H ESC[2J` 起到 24 行）逐字节比对。屏幕任何一格变了就是红。
