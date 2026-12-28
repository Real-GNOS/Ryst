# ROADMAP — Ryst

YTHT 最后一个上游提交是 2014 年前后的 2008-08-23 版快照，`lytsing/ytht` 的最后一次推送是 2023-11，实质停更已超过十年。Ryst 的目标是：**保留协议与数据格式，删掉所有重复劳动**。

## 0. 预算基准（实测，非估算）

在本机对 `lytsing/ytht`（`bbsdev.ytht.net` 2008-08-23 版）逐个目录统计：

| 目录 | `.c` 行 | `.h` 行 | 合计 |
|---|---:|---:|---:|
| `src/` | 50,690 | 968 | **51,658** |
| `ythtlib/` | 21,788 | 524 | **22,312** |
| 合计（v1 范围） | 72,478 | 1,492 | **73,970** |

即 Ryst 要面对的是 **73,970 行 C**，不是 7 万整。另外这些目录**不在** v1 范围内（各有替代或暂不做）：

| 目录 | 行数 | 处置 |
|---|---:|---|
| `local_utl/` | 17,519 | 按需做成 `ryst` 子命令，不整包移植 |
| `innbbsd/` | 17,451 | NNTP 转信，v1 不做 |
| `smth_sshbbsd/` | 13,640 | 换成 `russh`，零行自写 |
| `libythtbbs/` | 8,036 | 记录层的对等实现，计入 P1 |
| `atthttpd/` | 1,010 | 换成 `axum` |

`ythtlib/` 22,312 行里 **17,106 行是 GBK↔Big5 码表**（`convcode.c` 12,106 + `convtable.c` 5,000）。`encoding_rs` 自带这些码表，这部分在 Rust 里是 **0 行**。

`src/` 体量分布（前 20，决定排期顺序）：

```
7827 moneycenter.c   4105 bbs.c       2409 announce.c   2047 station.c    2017 maintain.c
1931 talk.c          1800 killer.c    1793 mail.c       1741 read.c       1699 edit.c
1679 boards.c        1609 xyz.c       1371 io.c         1370 main.c       1254 vote.c
1174 friendtest.c    1076 more.c      1070 chat.c       1044 bm.c         1029 list.c
```

**目标：73,970 行 C → 26,000–30,000 行 Rust。** 差额来自三处：码表归零（−17k）、SSH/HTTP/NNTP 用库（−31k）、C 里的样板（参数解析、字符串拼接、错误码）消失。

---

## 1. 里程碑

### M0 — 能跑的空壳（P0，约 1,500 行 Rust）

- [x] Cargo workspace、`rust-toolchain.toml`、CI 四件套（build/test/clippy/fmt）
- [x] `ryst-i18n`：Fluent 加载、locale 协商、**三语漂移测试**
- [x] `locales/{zh-CN,en-US,zh-TW}/ryst.ftl`
- [x] `AGENTS.md`（开发契约）、本文件
- [x] `docs/records/` 记录格式逆向笔记（`.PASSWDS`/`.BOARDS`/`.DIR` 逐字段表 + `abi.md` 实测偏移 + `tools/abi_probe.c`）
- [x] `docs/deps.md` 依赖登记表

验收：`cargo test --workspace` 绿；`cargo run -p ryst-cli -- --lang zh-TW` 三种语言文案正确输出。

### M0.5 — 能启动的服务壳（P0，约 400 行）

- [x] `ryst-server`（lib，不产 bin）：`serve(config)` 装配 i18n + 监听器，连上先协商再画 banner，等按键断开
- [x] `ryst-cli` 产出的 bin 固定叫 **`ryst`**，入口子命令 `ryst serve`；无子命令时打印用法
- [x] 配置层：`/etc/ryst/config`（TOML，缺失用默认值 + warn）、`--config`/`--listen` 覆盖；`bbshome` 默认 `/etc/ryst/bbshome`
- [x] banner：`/etc/ryst/banner` 按 mtime 热重读、按 cell 宽度折行、缺失回退 `ryst-banner-fallback`
- [x] 部署文档进 README（路径是公开契约，见 AGENTS.md §2.2）

验收：`target/release/ryst serve` 空配置能起来并 `telnet localhost 23` 看到 banner；改 `/etc/ryst/banner` 不重启即生效。

**已完成**：`ryst serve --config` 起服务、NAWS 生效（测到 100×30 与 60×20）、banner 中文按 cell 宽度折行、CRLF 行尾、`ryst-server` 11 个测试（含真实 socket 端到端）。

### M1 — 只读登录（P1 + P2 前半，约 5,000 行）

- [x] `ryst-records`：`.PASSWDS`（168/128 双 ABI 探测）、`.BOARDS`、`.DIR` 读写 + `sizebyte` 逐项移植
- [x] `ryst-records`：口令 `md5(le32(salt) ++ pw)`（`crypt.c:551`，三态结果含 DES 拒绝）、`home/<X>/<uid>/userdata`（256 B，写 `newuserdata` 再 rename）、`.PASSWDS.lock` 的 `flock` 语义（`fs2`）
- [x] `ryst-records`：`bcache` 语义（`src/bcache.c` 是 SysV 共享内存，**不是磁盘格式**）→ `ryst-board/src/cache.rs`：`.BOARDS` 按 mtime 重读、`find` 大小写不敏感、`lastpost/total` 复刻 `getlastpost`
- [x] `ryst-board`：`.BOARDS` → 版面、`.DIR` → 文章列表（跳过全零洞）、`.DIR` 槽位 → 正文文件、GBK→UTF-8
- [x] `ryst-tui`：80×24 cell 缓冲、全角/续格、grapheme 断行、翻页器（空格整屏留一行重叠、`j/k`、`g/G`、`q`）
- [x] `ryst-tui`：版面列表/文章列表的固定版式、转义序列输出（`crossterm` 只做适配，不接管布局）
- [x] `ryst-telnet`：`IAC` 状态机、`ECHO`/`SGA`/`TTYPE`/`NAWS`、`IAC IAC` 转义、跨 read 拼接
- [x] 会话循环（`ryst-server/src/session.rs`）：banner → 登录（三次机会、游客、DES 明确拒绝）→ 版面列表 → 文章列表 → 正文分页 → 退出；列表页 `q` 免回车
- [x] 上屏编码统一 UTF-8（站点数据照旧 GBK，显示前转换）；GBK 上屏留到 M3 的站点编码选项

- [x] **互操作验收**：`tools/read_back.c`（YTHT 自己的结构体）+ `ryst --dump` 输出同一格式清单，`tools/interop.sh` 跑 `cmp`；合成站点上两侧逐字节相同（含 Ryst 在线发表的新帖）。见 `docs/interop.md`

验收：用真实 `bbshome` 快照登录已有账号；读出的文章正文与 YTHT 原程序逐字节一致。
现状：合成站点（168 B `.PASSWDS` + `.BOARDS` + `.DIR` + `M.<t>.A`）端到端跑通且双侧互操作一致；**真实快照尚未验**（还没有拿到）。

### M2 — 发帖与通信（P3 + P4，约 9,500 行）

- [x] `ryst-board`：版面列表、文章列表、阅读、发帖、回复（`sizebyte` 按 `numbyte` 分档、`numposts` 自增）
- [ ] `ryst-board`：改帖、删帖、版主操作、精华区（`.DELETED` 链、`G`/`T` 标记）
  - [x] `Board::edit`（同 `filetime` 重写正文 + 刷 `title/edittime/sizebyte`，`edit.c write_header()` 语义）
  - [x] `Board::cancel`（`<title> - <userid>` 截 32 字节、清 `FH_MARKED|FH_SPEC|FH_DIGEST`、追加 `.DELETED`/`.JUNK`、原记录打 `FH_DEL`、正文文件不删不移）
  - [x] 会话键位：读帖页 `d` 删帖（`y` 确认、作者自删进 `.JUNK`）/ `E` 改帖（回车保留原值、`.` 保留原正文），三语 Fluent 文案齐全
- [x] `ryst-mail`：站内信件读、写、索引（`mail/<X>/<userid>/.DIR` + `M.<t>.A`，`寄信人/标  题/发信站` 三行头、`FH_SYSMAIL`、`mailsize` 累加）
- [x] `ryst-mail`：回信（`Re: ` 标题 + `【 在 X 的来信中提到: 】` 引文）、删信（记录 `memmove`+`ftruncate`、正文删除、`mailsize` 扣减）、未读标记写回（`FH_READ`/`FH_REPLIED`）
- [x] `ryst-mail`：转寄、群发、撤回、垃圾箱（`mail/.junk`）
  - 删信 = `deltree()` 式移入 `mail/.junk/<X>:<userid>:M.<filetime>.A`（重名 `+N`），不 unlink
  - 转寄 `f`：`doforward()` 站内分支——标题 `[转寄] `，正文原信整份（含旧信头）
  - 群发：收信人一行多人（空格/逗号/顿号），逐个投递并点名跳过的不存在用户
  - 撤回 `c`：只撤“自己寄出且对方未读”，给自己留 `[系统]撤回的邮件备份`，收信人侧正文换成
    `本文已经于 <ctime> 被 <userid> 撤回`
  - 拣垃圾 `J`：`mail_rjunk()`——垃圾文件整份当正文投回信箱
- [x] `ryst-chat`：多人聊天室（`chat.c` 的房间/代号/话题/行内命令；进程内 `Hub` 代替 `bbschatd`）
- [x] `ryst servchat`：独立聊天服务器（原版 `bin/bbschatd`）——`--listen` 基址起连开四个端口，
      一端口一房间；行协议、`/b` `/c` `/n` `/r` `/t` `/d` `/h`、20 行回放、200ms 拉取；
      协议与差异见 `docs/chatd.md`，4 个真 TCP 集成测试在 `crates/ryst-server/tests/chatd.rs`
  - 四个房间（国际会议厅/咖啡红茶馆/版主会议室/管理者会议室）、代号 8 cell、`/b` `/c` `/n` `/r` `/t` `/d` `/h`
  - 会话键位：版面列表 `x` 进聊天室；屏幕骨架（顶栏/分隔线/20 行消息区/输入行）冻结在 `docs/tui-style.md` §6
- [x] `ryst-chat`：两人对聊（`talk.c` 的 `ttt_talk()` / `talkreply()` / `do_talk()`）
  - `ryst_chat::talk::Talks`：全站在线表 + 呼叫表 + 配对表；`ask`/`answer`/`cancel`/`say`/`take`/`hangup`
  - 原版靠 `kill(pid, SIGUSR1)` 捅醒对方，这里靠共享表 + 会话 200ms 轮询（`read_command_paged`）
  - 半屏版式：0…10 自己 / 11 `printdash` 分隔带 / 12…22 对方 / 23 提示，冻结在 `docs/tui-style.md` §7
  - 会话键位：版面列表 `t` 呼叫；被呼叫人一行“正在呼叫你”+“想聊吗（回车答应 / n 拒绝）”
- [x] `ryst-records`：`friends` / `rejects`（`struct override` 53 字节，`docs/records/overrides.md`）
  - `OverrideFile` 读写、`add` 幂等、`remove` 前移缩短（`delete_record()` 语义）
  - `reject_between()` = `isreject()` 的**双向**判定；`tools/override_probe.c` 实测 53 字节并读回 Rust 写出的文件
- [x] 黑名单生效：呼叫（`talk-rejected`）与讯息（`msg-rejected`）都被挡；`deliver()` 改返回
  `DeliverError::{EmptyRecipient,Backlog,Rejected,Io}`，文案回到 Fluent
- [x] 呼叫器位（`ALL_PAGER`/`FRIEND_PAGER`/`ALLMSG_PAGER`/`FRIENDMSG_PAGER`）与 `can_page`/`can_message`，
  `Talks::enter` 默认全开；`AskError::PagerOff` → `talk-pager-off`
- [ ] `ryst-chat`：站内讯息跨界面即时提示（原版 `servicepage()` 的 `【MSG】` 灯）、
  好友名单（`t_friend`、`friends`）、`Ctrl-P` 呼叫器开关、上线提示（`friend_login_wall`）、
  黑名单界面（依赖 M3 的使用者列表）
- [x] **TUI 版式对齐 YTHT 并锁定**：`docs/tui-style.md` 冻结列位置与标记字符，`ryst-tui::ytht` 实现，`style_is_locked` 用真服务整屏帧对 `tests/golden/*.txt` 逐字节比对（改版式不改规格 → 回滚）
- [x] **TUI 版式对齐 YTHT 并锁定**（续）：对聊两帧加入 `style_is_locked`（`talk.txt`/`talk_ask.txt`）
- [x] `ryst-edit`：整屏正文编辑器（`edit.c` 的 `editor()` 语义）
  - 软折行（`br = 0` 存盘不加 `\n`）、按 cell 宽度折行、Tab 补 8 的倍数
  - 键位：回车拆行、方向键 / `Ctrl-B F P N`、PgUp/PgDn、Home/End（`Ctrl-A E`）、
    退格/Del（`Ctrl-D`）跨行合并、`Ctrl-K` 删到行尾、`Ctrl-W`/`Ctrl-X` 存盘、`Ctrl-Q` 放弃
  - 状态行冻结为 `【 】【   】 Ctrl-W 存盘 Ctrl-Q 放弃 状态 [Ins][行,列] 时间【ctime】`
    （`docs/tui-style.md` §7、黄金 `edit.txt`）
  - 接入四处：发帖、回帖、写信（含群发）、读帖页 `E` 改正文（自动剥信头，避免信头被写两遍）
- [ ] `ryst-edit`：区块选择（`Ctrl-S`/`Ctrl-T`）、粘贴（`Ctrl-Y`/`Ctrl-O`）、
  剪贴簿 0–7 页（`insertToFile`/`insertFromFile`）、搜索（`ESC S`/`N`）、跳行（`ESC G`）、
  `ESC B/F/R` 彩色属性、`ESC C` 预览

验收（**已达成，2026-12-26**）：两个 telnet 会话互相发信、对聊；帖子落盘后能被 YTHT
原程序读出。

- 发信/回信/转寄/群发/撤回/垃圾箱、站内讯息、两人对聊：会话级测试 + 真服务抓帧。
- 磁盘互通：`tools/read_back.c`（`.PASSWDS`/`.BOARDS`/`.DIR`）、`tools/msg_read.c`
  （`msgindex`/`msgindex2`/`msgcontent`）、`tools/override_probe.c`（`friends`/`rejects`）
  都用 YTHT 自己的结构体读回了 Ryst 写出的文件。
- 版式锁定：`board_list`/`article_list`/`reader`/`mail_list`/`chat`/`edit`/`talk`/`talk_ask`
  八帧进 `check_golden`，`docs/tui-style.md` 是规格。

M2 刻意顺延（写进未做项，不是遗漏）：编辑器区块选择/剪贴簿/搜索、MSG 跨界面 `【MSG】`
灯、好友名单与 `Ctrl-P` 呼叫器开关、黑名单界面（依赖 M3 的使用者列表）。

### M3 — 站务与对外接入（P5 + P6，约 6,000 行）

> **2026-12-27 已发布 crates.io 0.1.0**：`ryst-records`/`ryst-admin`/`ryst-tui`/`ryst-board`/
> `ryst-i18n`/`ryst-chat`/`ryst-edit`/`ryst-msg`/`ryst-mail`/`ryst-telnet`/`ryst-server`/`ryst-cli`。
> 验证方式：`cargo install ryst-cli` 干净装上并跑通 `ryst --help`。
> 以后发新版要按依赖序逐个 `cargo publish`（crates.io 对新 crate 限速约 10 分钟一个）。

- [ ] `ryst-admin`：版主/站务权限、投票、封禁（`killer.c`）、站内信公告、`station.c` 站务菜单
  - [x] **TUI 颜色**：`ryst-tui::sgr` 照抄 `boards.c` 的 SGR（表头蓝底亮白、编号青、作者黄、
        未读/删除红、快捷键绿），渲染分两层（纯文本 + 按 cell 列叠 SGR），`fit_cells` 见 `ESC`
        自动走 `fit_styled`；`colors_are_locked` 锁色，黄金剥 SGR 后仍逐字节守版式（`docs/tui-style.md` §11）
  - [x] **等级系统**：`ryst-admin::level` 逐字照抄 `countexp/countperf/countlife` +
        `cuserexp/cperf` 阈值，9 档经验 + 10 档表现，Fluent 19 条三语文案，
        `login-welcome` 带 `{ $level }`（见 `docs/records/level.md`）
  - [x] `ryst-admin` 权限位：`permissions.h` 的 31 个 `PERM_*` + 10 个组合掩码，`USERPERM()` 零通配，
        `tools/perm_probe.c` 实测、`tests/perms.rs` 逐值钉死（见 `docs/records/perms.md`）
  - [x] 版主判定 `board_master_of()`：`.BOARDS` 的 `bm[16][13]`，空槽不判主、字节比较
  - [x] 接线：读帖页 `d` 允许本版版主/站长删别人的帖（进 `.DELETED`，作者自删仍进 `.JUNK`）
  - [x] **注册系统** `ryst-server::register`：`new` → 注册须知（`etc/register`）/ 代号 / 口令两遍 / 昵称，
        `.PASSWDS.lock` 独占锁内重读→查重（大小写不敏感）→`resize` 重建→`set`→`save`；
        新记录**只有** `PERM_BASIC`（`register.c`）、`flags[0]=PAGER_FLAG|BRDSORT_FLAG2`、
        `userdefine=~DEF_NOLOGINSEND`、MD5+salt、建 `home/<大写首字母>/<userid>`；
        `is_bad_id`（`etc/badname0` 整名 + `etc/badname` 子串，大小写不敏感）；
        代号与昵称输入都 UTF-8/GBK 双收（`decode_text`），昵称落盘转 GBK 40 字节字段；
        **中文代号暂不支持**（board/mail/vote 的 ID 载体仍是 UTF-8，归 M4 `ryst-migrate`），
        中文请填昵称——`docs/records/register.md`
  - [x] **审核注册**（`maintain.c` 的 `scanreg`）：站务菜单 `4` 逐条弹新号，`Y` 给
        `PERM_DEFAULT`（原来只加 `PERM_LOGINOK` 是错的，`PERM_POST` 不在里面，转了正也发不了帖）、
        `d` 清 `PERM_DEFAULT`；新号不发帖是设计而不是 bug（`s_checkid` 其实是「调查 ID 发文」，不是审核）
  - [x] **登录屏与进站画面**：banner 一屏画完直接问代号（去掉「按任意键」吞首字符的老毛病），
        `Conn::draw` 末行不带换行（否则真终端滚屏顶掉 banner 首行）；
        登录后自动 `<bbshome>/Welcome2`，`W` 键 → `(1)特殊进站公布栏 (2)本站进站画面`（同 `bbs.c`）
  - [x] 发帖前置校验：`can_post()` 与 `limitchar * 100` 篇上限提示（`post-denied`/`post-board-full`）
  - [x] **在线表 + 使用者列表** `w`（`list.c` 的 `show_userlist`/`do_userlist`）：
        在线表由 `ryst serve` 单进程持 `Talks`（`enter`/`touch` 上报来源、动态、时间），
        `modetype.c` 的 `ModeType`/`ModeColor` 搬成 `ryst_chat::mode` + Fluent `mode-*`，
        79 列版式冻结在 `docs/tui-style.md` §13，黄金 `tests/golden/user_list.txt`
  - [x] 使用者列表的其余分支：`c` 只看好友、`a` 轮换排序（代号/来源/动态）、
        `/` `?` 查找（A/B/C）、`o`/`d` 加删好友（`addtooverride`/`deleteoverride`）、
        `k` 踢人（`PERM_SYSOP`，被踢会话在 200ms 轮询里自己发现并收尾）；
        选中行只在第 0 列画 `>`，版式其余 78 列不动（`docs/tui-style.md` §13）
  - [x] 站务菜单（`comm_lists.c` 的 `sysconf_cmdlist` + `xyz.c`）、封禁（`delete.c` 的 `kick_user` + `x_denylevel`）、全站广播（`wall`）、审核注册——`docs/admin.md`
- [x] 投票落盘格式（`vote.h` 三个结构，`tools/vote_probe.c` 实测偏移）+ 投票箱列表（`v`，`voteexp()`/`printvote()` 版式）——`docs/records/vote.md`
- [x] **投票本身**：`user_vote()`（`vote.c`）五类（是非/单选/复选/数字/问答），
      门槛 `PERM_LOGINOK` + `firstlogin >= opendate-7d`，公开箱先提示会公布 ID/IP/时间，
      选同一项再按一次即撤销、超过 `maxtkt` 自动撤销，写 `flag.N`（256B `Ballot`）+
      公开箱追加 `newlog.N`（48B `VoteLog`），改票时显示 `(修改前次投票)`；
      版式 `A.□ 标题` 左右两列对齐 `showvoteitems()` 的 `move(i+6-(i>15?16:0), …)`——
      `docs/records/vote.md`
- [x] **开票与结果**（`mk_result()`/`vote_results()`/`dele_vote()`/`b_closepolls()`）：
      `o` 结束并开票——统计写 `vote/<board>/results`（`(A) 选项 … N 票  约占 xx%▓▓`、数值投票 10 档 +
      平均值、问答只列作答），公开箱另写 `log`/`slog`（后者按 IP 排序），然后从 `control` 删箱；
      `d` 强制关箱（不生成结果，票一起删）；`R` 看 `results`；`ryst serve` 每 60 秒扫一遍，
      过期箱（`opendate + maxdays*86400 < now`）自动开票——`docs/records/vote.md`
- [x] **开票后的自动发帖**（`postfile()`）：`vote` 版发「[公告] X 版的投票结果」+ 公开箱再发
      「投票参与情况」「(by IP)」，本版发「[投票结果] 标题」同两篇；作者记成开箱人，
      昵称从 `.PASSWDS`（GBK）取——`docs/records/vote.md`
- [x] **开新投票**（`vote_maintain()`）：`a` 键，版主/站长；类型 1..5 → 是否公开 → 是否限穿梭 IP →
      站长才有「限白名单」→ 描述正文（`desc.<opendate>`，逐行读到空行）→ 天数 → 标题 → 选项/票数，
      是非类固定三项、单选 `maxtkt=1`、多选问票数、数值问上限、问答无选项——`docs/records/vote.md`
- [x] `VOTE_FLAG_LIMITED`（`<board>.validlist` 白名单，逐行 `strcmp` 大小写敏感）、
      `VOTE_FLAG_LIMITIP`（穿梭站判定：`etc/untrust`/`etc/untrust.bbsfulllist`/`etc/bbsnetA.ini`/
      `etc/bbsnet.ini` 里 `memmem` 子串匹配且前后不能是数字）；登录时写回 `lasthost`/`ip`/
      `lastlogin`/`numlogins`，否则 IP 那道门槛永远拿不到地址；
      `multivote()` 的 `strollvote`（按 `time()%totalitems` 打乱选项位置防机器人）**故意不实现**，
      它会让同一箱每次进屏顺序不同、破坏逐字节锁定的版式
- [x] **进站画面 `etc/issue`**（`main.c` 的 `login_query()` + `ansimore2(..., 0, 20)`）：
      登录前放 `<bbshome>/etc/issue` 的前 20 行（先按 cell 宽度把源行折成屏行再截，
      原版靠终端折行会顶掉提示），接着 banner，末行固定登录提示；每次连接现读，
      改完不重启；GBK/UTF-8 都能解——`docs/records/issue.md`、`docs/tui-style.md` §15
- [x] **登录屏状态块**（`main.c` 的 `login_query()`）：`etc/issue` → banner → 「上站人数 [现在/上限] 总用户」
      「系统持续运行 / 最高人数记录 / 本日最高」两行 → 末行登录提示；上站人数＝在线表 + 本次连接，
      登记提前到 `Welcome2` 之前（原版先进 `utmp` 再放欢迎画面）；`login_status = false` 关掉整块、
      `max_active` 改上限（原版 `MAXACTIVERUN`）——`docs/records/stats.md`
- [x] **PostgreSQL 旁路统计**（`database_url`）：建 `ryst_session`/`ryst_daystat`，登录 `INSERT`、
      退站 `UPDATE`、日峰值 UPSERT（`GREATEST`），启动读 `MAX(max_user)` 当历史最高，
      重启不丢「最高人数记录」；连不上只警告并退化为进程内计数，磁盘契约一字节不动 ——
      `docs/records/stats.md`
- [ ] PostgreSQL 真库路径验证（本机没有 pg，只测了连不上的降级）；一小时一次的 `Day` 定时快照
      （现在只在退站时写）
- [x] **telnet 四项按 YTHT 口径对齐**（`docs/records/telnet.md`）：
      `greeting()` 就是原版默认那五项（`WILL ECHO`/`WILL SGA`/`WILL BINARY`/`DO NAWS`/`DO BINARY`），
      不再主动 `DO TTYPE`；只有对端 `WILL TTYPE` 才按 `tmachine.c:80-89` 回 `SB TTYPE SEND`。
      `clamp_window()` 照 `do_naws()` 夹取（列 80..240 夹、行越界一律回 24）。
      子协商负载与用户输入彻底分开（`MAX_SUB=64`，超长整段作废，绝不漏进输入）。
      输出 `0xFF → IAC IAC`（`io.c:116-156`），`Conn::write_bytes` 统一走它。
      `LOGIN_TIMEOUT` 60s（`main.c:425-428`）、`IDLE_TIMEOUT` 3000s（`bbsconfig.h.in:101`，
      `PERM_NOTIMEOUT` 豁免）、`MAXACTIVERUN` 真拒绝（`main.c:486-490`，放 `etc/loginfull` 再退站）；
      进用户列表先踢超时者（`list.c:998-1009`），`board_loop` 每屏 `touch` 保证 `lasttime` 可信
- [x] **离站画面**（`Q_Goodbye()` + `goodbye.c`）：`~/notes`（`DEF_OUTNOTE` 0o100000）→
      `~/logout`（`DEF_LOGOUT` 0o400000）→ 全站 `etc/logout`，均按 `@logout@`/`@login@`
      分段、段号 `numlogins % 段数 + 1`；`$tag` 17 个变量按 cell 宽度左对齐补空格；
      等一个键后写回 `stay`/`lastlogout`——`docs/records/goodbye.md`
- [x] **建站 `ryst init`**（`ryst_server::init::create_site`）：`.PASSWDS`（站务 + 游客）+
      `.BOARDS`（`Test`/`SYSOP`/`vote`）+ 各版空 `.DIR` + `etc/{Welcome,Welcome2,register,logout,badname,badname0}` +
      根 `Welcome2` + 站务 home + `/etc/ryst/banner`（存在不动）；非空目录要 `--force`，
      代号合法性先校验（`.PASSWDS` 是 14 字节定长，超了会被静默截断）；随机口令走 `/dev/urandom`；
      `cargo install` 装完的三条命令因此能走通；`-i` 是全屏向导（10 步、`q` 任意步取消不写盘、
      逐行读 stdin 以便 pty 驱动、文案 22 条三语）。顺带修掉两个真 bug：
      banner 用 `from_utf8_lossy` 解 GBK 导致登录屏整片 `��`；
      `Site::boards()` 不过滤 `.BOARDS` 空槽导致列表多出无名版面——`docs/records/init.md`
- [x] **站务密码（`check_systempasswd`/`setsystempasswd`）+ 删账号（`d_user`）**：
      `etc/.syspasswd` 用 `$ryst$<salt>$<md5>`（原版是 DES，Ryst 不移植；读到老格式明确报错不覆盖）；
      删账号按 `.PASSWDS` 槽位语义整条清零、长度不变、家目录保留、踢下线；
      上游这两个函数其实都是坏的（`kickoutuserec()` 全仓无定义、`mcuZero()` 只清游戏币），
      本轮把死代码的真相写进 `docs/records/account-admin.md`；站务菜单 `5`/`6`
- [x] **开版/改版/删版**（`maintain.c:405 m_newbrd` / `:624 m_editbrd` / `delete.c:28 d_board`）：
      `valid_brdname()` 逐字照抄（ASCII 字母数字下划线、≤23 字节）；开版建
      `boards/<名>` + `vote/<名>` + 空 `.DIR` 并追加 `.BOARDS` 记录；改版 `None` 字段不动、
      改名把两个目录一起 rename；删版 `remove_dir_all` 两个目录后写墓碑
      （`filename` 清零、`title = " << '<名>'被 <user> 删除 >>"`、`level = PERM_SYSOP`，
      照 `delete.c:105-110`）；字段只落 filename/title/type/limitchar/ANONY，
      分区树/俱乐部/转信/1984/政治位保留原值不臆造；站务菜单 `7`/`8`/`9`
      ——`docs/records/board-admin.md`
- [x] **显示版名**（旁挂 `boards/<名>/.ryst-display`，UTF-8 单行 ≤40 字符）：
      `filename` 保持 ASCII（YTHT `valid_brdname` 与字节比较都靠它），`title` 保持
      24 字节 GBK 中文名；显示优先级 `.ryst-display → title → filename`；
      开版/改版各多一栏（回车＝不改／`-`＝清除），改名随目录 rename、删版随目录消失，
      YTHT 原程序读不到它也读不到坏字节——`docs/records/board-display.md`
- [ ] 站内游戏 `killer.c`（**不是封禁**，是"杀人游戏"；`station.c` 是 `bbschatd`，已由 `ryst servchat` 覆盖）
- [ ] `ryst-ssh`：`russh` 接入，与 telnet 共用会话层
- [ ] `ryst-http`：`axum` 只读 Web（版面列表、文章阅读）
- [ ] 迁移工具 `ryst-migrate`：`site/bbsconfig` → `/etc/ryst/config`，旧密码哈希 → argon2 惰性升级

验收：SSH 与 telnet 同屏一致；Web 端能读同一篇文章；旧账号首次登录后密码自动升级且不影响旧客户端。

### M4 — 上线（P7，约 1,000 行）

- [ ] 500 并发会话压测：单进程 CPU < 1 核，延迟 p99 < 30 ms
- [ ] 崩溃恢复：写盘中断后 `.DIR` 索引可重建
- [ ] 备份/回滚脚本

---

## 2. 模块与 crate 对照（行数预算）

| crate | 来源（YTHT） | 行数预算 | 关键依赖 |
|---|---|---:|---|
| `ryst-records` | `libythtbbs/`、`src/bcache.c`(835) | 3,000 | `memmap2` `byteorder` `walkdir` `tempfile` |
| `ryst-tui` | `bbs.c`(4105) `io.c`(1371) `more.c`(1076) `smth_screen.c`(1026) `select.c`(599) | 5,000 | `crossterm` `unicode-width` `unicode-segmentation` |
| `ryst-telnet` | `main.c`(1370) 的会话部分 | 1,200 | `tokio` `bytes` |
| `ryst-board` | `boards.c`(1679) `read.c`(1741) `edit.c`(1699) `list.c`(1029) `announce.c`(2409) `bm.c`(1044) | 5,500 | `memchr` `regex` |
| `ryst-mail` | `mail.c`(1793) | 1,800 | — |
| `ryst-chat` | `talk.c`(1931) `chat.c`(1070) `sendmsg.c`(972) `friendtest.c`(1174) `comm_lists.c`(797) | 4,000 | `dashmap` `parking_lot` |
| `ryst-edit` | `edit.c`(1699) | 900 | `unicode-width` |
| `ryst-admin` | `station.c`(2047) `maintain.c`(2017) `vote.c`(1254) `killer.c`(1800) `xyz.c`(1609) | 4,000 | — |
| `ryst-wallet` | `moneycenter.c`(7827) | 1,200 | 见下 |
| `ryst-tui` 之上的适配 | — | — | — |
| `ryst-ssh` | `smth_sshbbsd/`(13,640) | 700 | `russh` |
| `ryst-http` | `atthttpd/`(1,010) + CGI | 800 | `axum` `askama` |
| `ryst-server` | `main.c` 的进程装配部分 + 配置/监听 | 800 | `tokio` `serde` `toml` `tracing` |
| `ryst-cli`（bin=`ryst`） | `local_utl/` 按需 | 400 | `clap` |
| `ryst-migrate`（bin 同名） | `local_utl/` 迁移类 | 400 | `clap` `serde` `toml` |
| `ryst-i18n` | — | 300 | `fluent-bundle` `unic-langid` |
| 合计 | | **26,000–30,000** | |

`moneycenter.c` 是 7,827 行的虚拟经济（货币、利息、转账、彩票、商店、赌场一类玩法）。**v1 只保留账户/余额/转账/积分四个能力（约 1,200 行）**，其余玩法不移植——它不是 BBS 的核心，也不是这次重写的目标。

---

## 3. 明确不做

1. **NNTP 转信**（`innbbsd/`，17,451 行）。现代站点不需要 UUCP 式 federation；要做另立项目。
2. **整包移植 `local_utl/`**（17,519 行）。按需做成子命令，用一次写一次。
3. **自建 SSH 服务器**（`smth_sshbbsd/`）。`russh` 已经覆盖协议层。
4. **YTHT 的私有压缩格式**（`szm.c`）。换 `flate2`，旧档一次性转换。
5. **虚拟经济玩法**（见上）。
6. **站内小游戏、Web 端写操作**（v1 Web 只读）。
7. **兼容 YTHT 的 `static` 全局状态**。会话状态一律显式传递。

---

## 4. 数据兼容策略

磁盘格式是唯一不能重写的东西。三层处理：

1. **零转换层**：`PASSWD`、`USEREC`、`.DIR`、`.BOARDS`、文章正文文件，Ryst 直接按原布局读写。golden 测试用 `fixtures/` 里的构造样本做"读→写→字节相同"。
2. **旁挂层**：Ryst 需要而 YTHT 没有的元数据（会话 token、统计、索引加速）写到 `<path>.ryst`，YTHT 忽略即可。
3. **升级层**：确实要改的（密码哈希、配置格式），用 `ryst-migrate` 明确迁移，并在日志里留下可回滚点。

判断标准：**YTHT 原程序能读 Ryst 写出的数据，Ryst 能读 YTHT 写出的数据。** 任何一端做不到，就是 bug。

---

## 5. 风险

| 风险 | 影响 | 对策 |
|---|---|---|
| `.DIR` 是定长记录+偏移索引，长文/删帖会在中间留洞 | 数据损坏 | 先写"只读校验器"，能扫描并报告洞；写路径全部走事务式 rename |
| GBK/Big5 双编码历史数据 | 乱码 | `encoding_rs` 双向转换，转换失败保留原字节并标记 |
| telnet 客户端差异（Termius、SecureCRT、Windows telnet） | 界面错乱 | 协商里显式声明 `TTYPE`/`NAWS`，按 80×24 兜底 |
| 全角宽度在 emoji、组合字符上不一致 | 表格错位 | 统一 `unicode-width`，测试覆盖 emoji/组合/零宽 |
| 翻译后文案超宽 | 界面崩 | 断行按 cell 计算，`en-US` 文案进快照测试 |

---

## 6. 排期建议

单人全职的粗略估算（不含社区运营）：

| 里程碑 | 内容 | 周 |
|---|---|---:|
| M0 | 骨架、i18n、文档 | 0.5 |
| M0.5 | 服务壳 + `ryst serve` + 配置/banner | 0.5 |
| M1 | 记录层 + 屏幕 + telnet 只读 | 3 |
| M2 | 发帖 + 通信 | 5 |
| M3 | 站务 + SSH + Web | 3 |
| M4 | 压测与上线 | 1 |

合计约 12.5–13.5 周。M1 完成前不要并行开 M2——记录层改一次，上面全部重写一遍。
