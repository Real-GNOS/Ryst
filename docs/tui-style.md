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
| (可选) | `有 <n> 条未读讯息（N 阅读）` | Fluent `msg-unread`，插在信件行之后 |
| 末行 | `回车翻页 数字进入 p发帖 m信箱 x聊天 t对聊 M讯息 N阅读 W画面 q返回` | Fluent `list-hint` |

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

## 6. 聊天室（`chat.c ent_chat()` + `printchatline()`）

原版骨架：顶栏（房间/话题）→ 分隔线 → 消息区（第 3 行滚到第 `t_lines-2` 行）→ 分隔线 →
`<代号>:` 输入行。80×24 下逐行：

| 行 | 内容 | 出处 |
| --- | --- | --- |
| 0 | ` 房间： <房间名>` 占 20 cell + 2 空格 + `话题：` 6 cell + 话题 52 cell | `ent_chat()` 的 `sprintf("\033[1;44;33m %-21s  ...")` |
| 1 | 分隔线：78 个破折号 | `msg_seperator`（见本文 §6 差异 6） |
| 2…21 | 消息区 20 行，**底部对齐**，多出来的从顶部滚掉 | `chatline` 从 2 滚到 `stop_line-1` |
| 22 | 分隔线（同上） | `move(stop_line,0); outs(msg_seperator)` |
| 23 | `<代号>: ` + 正在输入的内容 | `print_chatid()` + 从第 10 列起输入 |

消息行文本（全部走 Fluent，代码里不出现字面量）：

| 事件 | 模板 |
| --- | --- |
| 说话 | `chat-say` → `<代号>: <内容>` |
| 进入 / 离开 | `chat-enter` / `chat-leave` → `* <代号> 进入聊天室` |
| 改话题 | `chat-topic` → `* 话题：<话题>` |
| 改代号 | `chat-rename` → `* <旧> 改名为 <新>` |

列位置常量在 `ryst_tui::ytht`：`CHAT_TOP_CELLS`、`chatcol::{ROOM_W, TOPIC_LABEL, TOPIC_LABEL_W, TOPIC, TOPIC_W}`、
`CHAT_MSG_ROWS`、`CHAT_RULE_TEXT`；排版函数 `chat_top()` / `chat_rule()` / `chat_input()`。

**与 YTHT 的差异**（同上，都是有意为之）：

1. **不跑 `bbschatd`**：原版是独立进程监听 `CHATPORT1..4`（7201–7204），telnet 进程用
   `/!` 协议登录、`/b` 退出。Ryst 在 `ryst serve` 进程内共享一个 `ryst_chat::Hub`，
   同一房间的多个会话直接互通；也不再跨机连线（`etc/chatstation` 的站间聊天不做）。
2. **不保留 `→` 提示符**：原版 `printchatline()` 在最后一行末尾打 `→` 表示输入位置，
   这里输入位置由第 24 行的 `<代号>:` 唯一表达，多一个 `→` 会和锁定版式打架。
3. **分隔线 78 个 `—`**：原版是 39 个 GBK 全角破折号（2 字节/2 cell = 78 cell）；
   UTF-8 的 `U+2014` 在 `unicode-width` 里是窄字符，所以用 78 个，屏幕列宽相同。
4. **纯空白不广播**：原版只要输入框非空就发（发一串空格也算），这里 `trim()` 判空。
5. **保留最近 200 行历史**：原版进房是空白屏，退出即丢；这里新进房的人能看到最近的对话。
6. **无录音（`/set`）、无别名（`/alias`）、无 `/s` 传话**：`recflag`、`chat_aliases`、
   `sendmsg` 分别依赖文件录音、别名表与 utmp 广播，M2 不做。

## 7. 对聊（`src/talk.c` 的 `ttt_talk()` / `talkreply()` / `do_talk()`）

80×24 下 `mid = (rows - 1) / 2 = 11`：

| 行 | 内容 | 出处 |
| --- | --- | --- |
| 0…10 | 自己打的字（11 行），写满回卷到第 0 行 | `mywin.sline = 0`、`eline = i-1` |
| 11 | 分隔带：79 个 `=`，中间摆 `<我> 和 <对方> 正在畅谈中` | `printdash(mid_line)` |
| 12…22 | 对方说的话（11 行），写满回卷到第 12 行 | `itswin.sline = i+1`、`eline = t_lines-2` |
| 23 | `输入后回车，Ctrl-D 结束` | Ryst 新增（原版这行是空的） |

中线文本走 Fluent `talk-mid`，`{a}` / `{b}` 各是 `userid (昵称)`。`printdash()` 的
摆位按 **cell** 算：`start = cols/2 - width/2`，前后各留一个空格。

**与 YTHT 的差异**：

1. **不走临时 TCP + `SIGUSR1`**：原版呼叫方 `bind` 随机端口、`kill(pid, SIGUSR1)` 捅醒
   对方，被呼叫人连回端口写一个字节答复。单进程里没有别的 pid 可捅，改成共享在线表
   （`ryst_chat::talk::Talks`）+ 事件队列，会话每 200ms 轮询；可观察行为一致
   （对方屏幕上出现“正在呼叫你”，答应后进半屏对聊）。
2. **逐字符镜像退化成按行投递**：原版把每个键都过 socket 镜像到对方窗口；这里整行送到。
3. **八条 `refuse[]` 理由表不做**：只留一条默认理由（`talk-refuse-reason`），按 `n` 即拒。
4. **不重呼**：原版每 20 秒 `bell()` 再叫一次；这里等 `PAGE_TIMEOUT`（60 秒）没应答就按
   “对方不在线”收场。
5. **不做 `talklog`**：原版把对话记进 `~/talklog` 并问“是否寄回聊天纪录”，M2 不做。
6. **好友/拒绝名单（`friends`/`rejects`、`canpage()`）不在本节**：`rejects` 的**语义**已经生效
   （`isreject()` 双向判定，呼叫与讯息都会被挡，见下文），但**没有自己的界面**——原版的
   入口是 `t` 菜单里的使用者列表（`o`/`d` 加减），那依赖 M3 的 `utmp` 与 `w` 列表，不另造
   YTHT 没有的键。

## 8. 正文编辑器（`src/edit.c` 的 `editor()`）

原版是全屏编辑器：`t_lines - 1` 行正文 + 1 行 `editMsgLine()` 状态行，没有标题栏。
80×24 下逐行：

| 行 | 内容 | 出处 |
| --- | --- | --- |
| 0…22 | 正文 23 行，一屏刚好 `rows - 1` 行 | `redraw()` 的 `t_lines - 1` |
| 23 | 状态行 | `editMsgLine()` |

状态行（去颜色后的骨架，`edit-status`）：

```
【 】【   】 Ctrl-W 存盘 Ctrl-Q 放弃 状态 [Ins][行,列] 时间【Dec 26 16:07:04】
```

- `【 】` / `【   】` 是原版的未读信 / 未读 MSG 两盏灯，位置和宽度都留着（恒空）。
- `Ctrl-Q 求救` 原版就是这四个字；Ryst 换成了真正会发生的 `Ctrl-W 存盘` 与
  `Ctrl-Q 放弃`（见差异 3）。
- `[Ins]` 是插入模式（原版 `overwrite` 为假时就是 `Ins`，Ryst 不实现改写模式）。
- `[行,列]` 从 1 数，**列是字符下标**不是显示列（原版也是 `edit->col + 1`）。
- `时间【…】` 是 `ctime()` 的前 16 个字符（`Dec 26 16:07:04`）。

软折行（reflow）：一行按**显示宽度**折成多行，`br` 为假的折行**存盘时不加** `
`。
所以存回去的字节和用户看到的段落一致，不会被硬折行打断。

键位（`doEdit()` / `doEditKey()`）：

| 键 | 动作 |
| --- | --- |
| 回车 | 拆行（`br = 1`） |
| ← → ↑ ↓、`Ctrl-B F P N` | 移动 |
| PgUp / PgDn | 翻一屏（`rows` 行） |
| Home / End、`Ctrl-A E` | 行首 / 行尾 |
| 退格 / Del / `Ctrl-D` | 删字；行首退格与上一行合并，行尾 Del 与下一行合并 |
| `Ctrl-K` | 删到行尾 |
| Tab | 补到下一个 8 的倍数 |
| `Ctrl-W` / `Ctrl-X` | 存盘返回（原版 `doEdit()` 的两个出口） |
| `Ctrl-Q` | 放弃（脏了先问 `edit-abort-ask`） |

**与 YTHT 的差异**：

1. **没有 `Ctrl-Y O G S T` 与剪贴簿**：`insertToFile`/`insertFromFile`（0–7 页剪贴簿）、
   区块选择（`Ctrl-S` 起、`Ctrl-T` 止）、搜索（`ESC S`/`N`）、跳行（`ESC G`）、
   `ESC B/F/R` 彩色属性、`ESC C` 预览，M2 不做，见 `ROADMAP.md`。
2. **`ESC` 不接命令**：原版 `ESC` 是命令前缀（`doEditESCKey()` 的 C/B/F/R/Q/D/E/I/S/N/G），
   这里单独按 `ESC` 是空操作；方向键的 `ESC [ A` 一类序列照常识别。
3. **`Ctrl-Q 求救` 换成`Ctrl-W 存盘`**：原版 `Ctrl-Q` 是丢给 `editMsgLine()` 的“求救”
   提示位（重新探信/探 MSG），这里 `Ctrl-Q` 是放弃编辑，状态行如实写出来。
4. **不显示光标**：原版用 `move()` 把光标放到 `[linecur, colcur]`；Ryst 的整屏重绘不带
   ANSI 定位（版式锁定按行比对），光标位置由状态行 `[行,列]` 表达。
5. **报头在编辑器外**：`write_header()`（`发信人/标  题/发信站`、邮件版 `寄信人/来  源`）
   由 `ryst_board`/`ryst-mail` 写，编辑器只碰正文。原版是编辑器退出后 `write_file()`
   调 `write_header()` 补上，效果相同。

## 9. 与 YTHT 的有意差异（不是 bug，别“修”）

1. **颜色与 YTHT 同调但不再是“无颜色”**：YTHT 的 `\033[1;44;37m` 一类序列照抄进
   `ryst-tui::sgr`（见 §11）；差异只在“哪些格上色”的取舍，列位置与字符一律不变。
   颜色是**渲染层**：先排纯文本，再按 cell 列插 SGR，所以版式锁仍然逐字节有效
   （黄金比对前剥 SGR）。
2. **无“星星”评价位**：`makedatestar()` 在日期后跟 7 格 `staravg50`/`hasvoted` 星星，
   投票数据还没接。
3. **未读列恒 `◇`**：YTHT 的未读存在每个用户自己的 `brc` 里，Ryst 还没有 per-user
   已读位图，所以不假装有。
4. **`inboard`/`score` 恒 0**：这两个数来自 SysV 共享内存的 `bcache`，单进程没有计数器，
   列宽照留。
5. **日期按本地时区**：`time` crate 的 `UtcOffset::current_local_offset()`，取不到时退 UTC。

## 10. 黄金快照

`crates/ryst-server/tests/golden/`：

| 文件 | 屏幕 |
| --- | --- |
| `board_list.txt` | 登录后版面列表（1 版 2 帖） |
| `article_list.txt` | 文章列表 |
| `reader.txt` | 读帖页第一屏 |
| `mail_list.txt` | 信箱列表（1 封未读） |
| `chat.txt` | 聊天室（1 人、一个话题、一句发言） |
| `edit.txt` | 正文编辑器（两行正文 + 状态行，时钟抹成 `TIME`） |

编辑器那一帧的状态行带 `ctime()`，比对前用 `mask_clock()` 把 `时间【…】` 抹成
`时间【TIME】`：版式要锁，时钟不能锁。

测试 `style_is_locked` 用真 TCP、真 `.PASSWDS`/`.BOARDS`/`.DIR` 起服务，抓最后一帧整屏
（`ESC[H ESC[2J` 起到 24 行）逐字节比对。屏幕任何一格变了就是红。

## 11. 颜色（`crates/ryst-tui/src/sgr.rs`）

原版配色照 `src/boards.c` 抄：表头 `\033[1;44;37m`（481/491 行）、快捷键 `\033[1;32m`、
编号 `\033[1;36m`、删除标记与未读 `\033[1;31m`、版名 `\033[32m`、提示 `\033[1;33m`。

| 常量 | 序列 | 用途 | 原版出处 |
| --- | --- | --- | --- |
| `HEADER` | `\x1b[1;37;44m` | 列表表头（蓝底亮白） | `boards.c:491` |
| `KEY` | `\x1b[1;32m` | 底部快捷键提示 | `boards.c:489` |
| `INDEX` | `\x1b[1;36m` | 编号列 | `boards.c:1501` |
| `OWNER` | `\x1b[1;33m` | 作者 / 发信者列 | `boards.c:1491` 提示黄 |
| `UNREAD` | `\x1b[1;31m` | 未读标记、删除 `X` | `boards.c:1447` |
| `TITLE` | `\x1b[1;37m` | 标题 | 亮白 |
| `BOARD` | `\x1b[1;32m` | 版面名 | `boards.c:1341` |
| `RESET` | `\x1b[m` | 行尾复位 | — |

规则：

1. **两层分离**：`ytht::*_styled()` 先调 `render()` 拿纯文本，再用 `paint_spans()` 按
   cell 列区间叠 SGR；后出现的区间覆盖先前的。`fit_cells()` 见到 `ESC` 会自动走
   `sgr::fit_styled()`（整段跳过、不计宽度），否则 `\x1b[1;36m` 的 7 字节会被当成 7 格。
2. **开关**：`RYST_COLOR=never|always` > 标准 `NO_COLOR`（非空即关）> 默认开。
   进程级，`OnceLock` 缓存；per-user 开关（原版 `DEF_COLOR`，userflag 0x20）尚未接。
3. **锁色**：`colors_are_locked` 断言登录后两帧里出现表头/编号/作者/未读/复位序列。
   去掉颜色是回归，不是简化。
4. **测试**：`sgr::strip()` 剥序列后与原版 ASCII 逐字节等价；黄金文件本身**不含** SGR。

## 12. 登录屏与进站画面

登录屏不参与黄金（它依赖 `etc/issue`/banner 内容），但规则同样冻结：

1. **banner 一屏画完，直接问代号**，没有"按任意键继续"那一关。原版靠
   `pressanykey()` 停一下，代价是把用户打的第一个字符吃掉——实测 `guest` 变成
   `uest`，用户只看到「没有这个用户，或者口令不对」。Ryst 把提示写在 banner 末行
   （Fluent `banner-anykey`：`输入代号登录，直接回车＝游客，输入 new 注册`），
   然后立刻进用户名输入。
2. **`Conn::draw` 的最后一行不带换行**。带 `
` 的话真终端会滚一屏，屏幕顶那行
   （banner 首行）被顶掉，用户永远看不到。整屏固定 `rows` 行，最后一行只写内容。
3. `guest` 与空回车都是游客，且**不问口令**（`etc/issue` 教的："试用请输入 guest"）。
4. 进站画面两处（`src/main.c` / `src/bbs.c`）：
   - 登录后自动显示 `<bbshome>/Welcome2`（相对 bbshome 根，不是 `etc/`），每屏等一键；
   - 版面列表 `W` 键 → `etc/Welcome2` 存在则问 `[1]`/`[2]`，否则直接显示 `etc/Welcome`。
   站点文件按 GBK 解码。

## 13. 使用者列表（`w`，`list.c`）

列位置照抄 `do_userlist()` 的格式串
`" %4d%2s%s%-12.12s%s %-22.22s %s%-16.16s%s%c %c %s%-10.10s\033[m %5.5s"`，
总共 79 列，常量在 `ryst_tui::ytht::usercol`：

| 列 | 起点 | 宽 | 内容 |
| --- | --- | --- | --- |
| 编号 | 1 | 4 | 右对齐，1 起（含分页偏移） |
| 好友框 | 5 | 2 | `□` 落在第 6 格（`%2s` 右对齐） |
| 代号 | 7 | 12 | `userid` |
| 昵称 | 20 | 22 | `userec.username` |
| 来自 | 43 | 16 | 裸 IP |
| P | 59 | 1 | 呼叫器：全开 `' '`、好友 `O`、否则 `*`（`pagerchar()`） |
| M | 61 | 1 | 讯息：同上，但先判拒收 `*`（`msgchar()`） |
| 动态 | 63 | 10 | `modetype.c` 的 `ModeType()`，文案走 Fluent `mode-*` |
| 时:分 | 74 | 5 | 右对齐；`1:05` / `7` / 三个空格（`idle_str()`） |

屏幕骨架 24 行：第 0 行标题（`环顾四方`）、第 1 行空、第 2 行列标题（蓝底白字）、
第 3…22 行数据（`t_lines - 4` = 20 行）、第 23 行提示（`userlist-hint`）。

颜色：编号青、好友代号绿、动态按 `ModeColor()`（发帖绿、聊天室与 BBSNET 黄）。
黄金帧 `tests/golden/user_list.txt` 守住整屏。

**选中行**：原版在行首第 0 列画 `>`（`move(3 + num - page, 0); prints(">")`），
这里同样只在第 0 列换成 `>`，其余 78 列一个不动（别改成整行反显，那会动版式）。

**键位**（`list.c` 的 `choose()` + `deal_key()`，Ryst 没有光标，用“数字 + 回车”代替光标移动）：

| 键 | 作用 |
| --- | --- |
| 数字 + 回车 | 选中第 N 行（原版 `number` 缓冲 + `num = number - 1`） |
| 回车 | 下一页（原版 `readplan` 翻页） |
| `c` | 只看好友 / 看全部（`friendmode`），单键 |
| `a` | 轮换排序：代号 → 来源 → 动态（`change_sortmode` / `cmpuinfo`），单键 |
| `/` `?` | 向下 / 向上查找，问 `(A)ID (B)昵称 (C)IP`，单键 |
| `k` | 把选中行踢出站外（站长，或踢自己）；被踢会话自己发现后收尾 |
| `o` / `d` | 选中行加进 / 移出 `friends` 名单 |
| `q` | 返回 |

提示行：`第 { $page }/{ $pages } 页 c好友 a排序 数字选 k踢 o加 d删 /查找 q返回`（52 列）。
操作结果（踢成功、列入好友…）直接写在提示行位置，下一次输入后恢复。

数据源是在线表 —— 原版 `utmpshm` 是**共享内存**（不是磁盘契约，见 `docs/records/`），
Ryst 由 `ryst serve` 一个进程持 `Talks`，`w` 只读它；成员、来源、动态、时间都由
会话自己上报（`Talks::enter` / `Talks::touch`）。

## 14. 清屏与光标（`Conn::draw`）

每次整屏重绘的字节序列固定为：

```
ESC[2J ESC[H            ← 先清屏（ED），再归位（CUP 到 1;1）
<第 1 行 80 格> CRLF
…
<第 24 行 80 格>        ← 末行不带换行
ESC[<r>;<c>H            ← 光标摆到「最后一个有内容的行」的末尾
```

三条都是实测踩出来的，改之前先读完：

1. **`2J` 必须在 `H` 之前**。VT100 的 `ED`（`2J`）**不移动光标**，先 `H` 再 `2J` 在某些
   终端/tmux 配置下会从上一次的光标位置接着写。顺序写反时 `last_frame` 也切不出来。
2. **末行不带 `CRLF`**。`rows` 个换行会让真终端滚一屏，屏幕上 banner 第一行直接被顶掉。
3. **末尾必须显式 CUP 到「最后一个有内容的行」的提示文字之后**。末行被 `fit_cells`
   写满 80 格后，终端进入 *pending wrap* 状态，用户敲的第一个字符会先滚一行——
   屏顶那行就没了（这就是「打 `guest` 变成 `uest`」之外的第二类顶屏 bug）。
   光标不能无脑放第 24 行行首：提示行通常在第 4～6 行，放行首会把提示文字盖掉。

长文本（错误信息）走 `Conn::draw_wrapped`：先 `wrap_cells` 折到 `cols` 再画，
带 `\x1b` 的行不折（折行会把转义序列当可见字符量宽度）。

`crates/ryst-server/tests/session.rs::last_frame` 在切帧前会剥掉 `ESC[<r>;<c>H`，
因为版式黄金比的是可见文本，不含光标定位。

## 15. 输入：`CR LF` 归一化（`Conn::read_byte`）

真 telnet（netkit，NVT 行模式）按回车发的是 **`CR LF`** 两个字节，不是单个 `CR`。
行模式读到 `CR` 就认为行结束，剩下那个 `LF` 必须在 `read_byte` 里**吞掉**：

```rust
// Conn::pending_cr
if self.pending_cr {
    self.pending_cr = false;
    if byte == b'\n' || byte == 0 { continue; }   // CR LF / CR NUL
}
if byte == b'\r' { self.pending_cr = true; }
```

不吞的后果（真 telnet 实测踩到，全部已复现）：

1. **口令行拿到空串**：登录时用户名吃掉 `CR`，残留的 `LF` 让口令行立刻返回空 → 永远登不上。
2. **注册连吃三次非法代号**：`new` 的 `LF` 落进「代号」行 → 空代号 → 判不合法 →
   用户接着打的第一个字母被「按任意键」吃掉 → 剩下的半截代号又非法。
3. **一屏还没看清就自己翻页**：`ansimore` 的「按任意键」把 `LF` 当成了一次按键。

`eat_line_tail()` 只是"从已到的缓冲里顺手吃掉"，挡不住 `CR` 和 `LF` 分两个 TCP 段到达
的情况（真 telnet 逐键发送时就会分片），所以必须做在字节层。
回归测试见 `tests/session.rs::crlf_input_from_real_telnet_does_not_desync` 与
`crlf_registration_completes_in_one_pass`——这两个用例故意用 `\r\n` 结尾，
旧测试全用 `\r`，所以这个 bug 藏了很久。

## 14. 离站画面（`Q_Goodbye()`）

退出站点时不是一行「再见」，而是整屏画面，来源三级优先：

1. `~/notes`（用户设了 `DEF_OUTNOTE` 0o100000）——不分段，整份全显；
2. `~/logout`（用户设了 `DEF_LOGOUT` 0o400000）——按 `@logout@` / `@login@` 分段；
3. 全站 `<bbshome>/etc/logout`——同样分段。

段数 = 标记行数 + 1，取第 `numlogins % 段数 + 1` 段（段数为 1 时固定第 1 段），
跟原版 `countlogouts()` / `user_display()` 一致；标记行本身不显示。

版式约束（属于锁定范围，改需同改 `docs/tui-style.md` + 实现 + golden）：

- 画面就是 `Conn::draw` 的一屏，**不加边框、不加提示行**，行内容完全来自站点文件；
- `$tag` 替换**不带结尾 `$`**（原版格式），值按 **cell 宽度**右补空格到 tag 名长度，
  值比 tag 长就原样不截断（原版 `%-*.*s` 的宽度就是 tag 名长度，列对齐全靠它）；
- 认不出的 `$` 原样输出，不吞字符；
- 打完后等一个键（`read_byte`），然后才写 `stay`/`lastlogout`。

站上没有任何离站画面文件时，才退回一行 `<goodbye>再见，{user}。</goodbye>`。

## 15. 登录屏（`etc/issue` + banner）

登录屏自顶向下三段，属于锁定版式：

| 行 | 内容 |
| --- | --- |
| `0 .. N-1` | `<bbshome>/etc/issue`，最多 20 行（`main.c` 的 `ansimore2(..., 0, 20)`），且不超过 `rows - 2` |
| 接着 | banner（`/etc/ryst/banner`；缺文件用 i18n 兜底文案），最多填到倒数第二行 |
| `rows - 1` | 登录提示（「输入代号登录，直接回车＝游客，输入 new 注册」），**必须在最后一行** |

规则：

- `etc/issue` 的源行先按 `cols` 折成**屏行**再截到 20 行，不能靠终端折行（会顶掉提示）；
- 提示行固定在 `rows - 1`：`Conn::draw` 把光标停在「最后一个有内容的行」末尾，
  提示不在末行，输入就会接在 banner 后面；
- `etc/issue` 缺失/为空时整屏退回 banner，与没有这个功能时完全一致；
- 站点文本文件走 `decode_site_text`（UTF-8 优先、GBK 回退、不 trim 换行）。
