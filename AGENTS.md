# AGENTS.md — Ryst 开发契约

本文件是**所有贡献者（人和编码 Agent）的硬约束**。规则冲突时，以本文件为准；本文件未覆盖的，以 `ROADMAP.md` 为准。

Ryst 是 YTHT（一塌糊涂 BBS，C，`src/` + `ythtlib/` 共 **73,970 行**）的 Rust 重写。目标不是"移植"，是用现代库把 1990 年代的重复劳动删掉，只保留**协议、数据结构、交互语义**三样必须逐字节/逐像素等价的东西。

---

## 1. 不变式（任何改动都不得破坏）

1. **磁盘格式只读不破**：`PASSWD`、`USEREC`、每版 `.DIR`、`.BOARDS`、`bbshome/` 下信件与文章文件，字节布局必须能被 YTHT 原程序读取。新增字段一律走旁挂文件（`*.ryst`），不改原文件；改格式必须同时提交迁移工具和 golden 测试。
2. **终端是 80×24 cell 模型**：宽度按**显示宽度**计算，不是字节、不是 `chars().count()`。CJK 全角占 2 cell，组合符号占 0。全部走 `unicode-width`。
3. **中文是源语言**：用户可见文本的错误分支、帮助、提示都以 `zh-CN` 为源，其余语言是翻译。代码里不允许出现直接面向用户的字面量。
4. **版式是锁定接口（style lock）**：版面列表 / 文章列表 / 信箱列表 / 读帖页 / 聊天室 /
   对聊 / 正文编辑器的
   列位置与标记字符由 `docs/tui-style.md` 冻结，`crates/ryst-tui/src/ytht.rs` 实现，
   `crates/ryst-server/tests/golden/*.txt` 逐字节守。**改版式必须同一个提交里改这三样**；
   只改代码不改规格的，维护者直接 `git revert`。telnet 最终是给人用的，"看起来差不多"
   不算通过。
5. **不做功能扩张**：v1 不做 YTHT 没有的社交功能、算法推荐、App 客户端。裁剪清单见 `ROADMAP.md` 的"明确不做"。

#### 对外协议里哪些是契约、哪些不是

磁盘格式（§1.1）和终端版式（§1.4）是**对 YTHT 的兼容契约**，逐字节/逐列锁死。

反方向要分清：`ryst servchat` 的**线上字节不是契约**——原版 `bbschatd` 的源码
不在 `lytsing/ytht` 克隆里（`bin/` 只有启动脚本），无从逐字对齐。它的协议以
`docs/chatd.md` 为准，改协议只改那一个文件和 `crates/ryst-server/src/chatd.rs`，
不影响 `docs/tui-style.md` 的任何一列。

---

## 2. 构建与测试

```sh
cargo build --workspace
cargo test --workspace                 # 含 i18n 漂移检查、记录格式 golden 测试
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

CI（`.github/workflows/ci.yml`）只跑这四条。任何一条红，不允许合并。

`RUST_LOG=debug cargo run -p ryst-cli -- --lang zh-TW` 用于手工验界面文案。

### 2.1 二进制与服务端入口（定死，不要另开）

- 面向用户的二进制只有两个：**`ryst`**（服务端本体）与 **`ryst-migrate`**（迁移工具）。
- `crates/ryst-cli` 只产这一个 bin，名叫 `ryst`；它不实现业务，只做参数解析与分发：
  `ryst serve` → `ryst_server::serve(config)`，`ryst --lang` / `--locales` 之类的自检子命令保持可用。
- `crates/ryst-server` 是 **lib crate，不产 bin**：负责装配配置、i18n、监听器与会话循环。
- 依赖方向（单向，反向一律用 trait 下沉）：
  `ryst-records` ← `ryst-board` ← `ryst-mail` / `ryst-tui` ← `ryst-telnet`/`ryst-ssh` ← `ryst-server` ← `ryst-cli`；
  `ryst-edit` 只依赖 `unicode-width`，由 `ryst-server` 使用。
  `ryst-server` 可以依赖任何下层 crate，下层 crate **绝不**依赖 `ryst-server`。
- 启动命令固定为 `ryst serve`；不要出现 `ryst-server` 这个可执行文件名，也不要让 `ryst` 不带子命令就起服务。

**`serve` / `servchat` 的提权**：非 root 启动时自己 `sudo` 重跑（`elevate.rs`，
`RYST_ELEVATED` 防套娃，`--no-elevate` 逃生，无终端直接失败），
用户不需要记 `sudo ryst serve`。

### 2.2 部署布局（固定路径，不提供“可配置到任意位置”的旋钮）

| 路径 | 内容 | 缺失时 |
|---|---|---|
| `/etc/ryst/config` | 唯一配置文件，TOML（`serde` + `toml`） | 用内置默认值启动，并 `tracing::warn!` 一条，不退出 |
| `/etc/ryst/banner` | 登录标语，纯文本 UTF-8，纯展示 | 回退到 Fluent 消息 `ryst-banner`（该 key 在 M0.5 补进三语 ftl） |
| `/etc/ryst/bbshome`（站点数据） | YTHT 目录树，**只读格式契约**；默认值就是 `/etc/ryst/bbshome`，可在 `config` 里用 `bbshome = "…"` 改到别处 | 默认路径下的 `.PASSWDS` 不存在即启动失败；显式配置的路径缺失同样失败 |

规则：

- 配置优先级：命令行参数 > `/etc/ryst/config` > 内置默认。任何配置项都要有默认值，让空配置能起来。
- `/etc/ryst/banner` 每次登录时按 `mtime` 检查重读，改完不需要重启；内容按 **cell 宽度**折行（80 列），不截断、不做 GBK 转换（文件就是 UTF-8）。
- banner 文案**不许**写进代码或 `locales/*.ftl` 作为唯一来源；ftl 里的 `ryst-banner` 只是兜底。
- `bbshome` 默认 `/etc/ryst/bbshome`（和 `config`、`banner` 同一个 `/etc/ryst/` 根下）。按 FHS 数据放 `/etc` 不规范，这里接受这个代价换取「一个目录搬走整站」；要放到 `/var/lib/ryst` 之类的位置，在 `config` 里显式写 `bbshome` 即可，代码只认配置值。
- 配置里不存站点数据路径以外的敏感项；口令、密钥不进 `/etc/ryst/config`（后续用 root-only 的独立文件）。
- 本节路径是一份公开契约：写进 README，改路径等于破坏用户部署，必须走大版本。

---

## 3. 依赖政策：不许造轮子

**硬规则：能用成熟 crate 解决的，禁止自己写。** 迁移代码前先查这张表，表里有的必须用表里的实现：

| YTHT 原有 | C 行数 | Ryst 用什么 | 备注 |
|---|---|---|---|
| `ythtlib/convcode.c` + `convtable.c` | 17,106 | `encoding_rs` | GBK/Big5/UTF-8 全内置，17k 行直接归零 |
| `ythtlib/crypt.c`、`md5.c` | 856 | `des` + `md-5` | 只为读旧 `PASSWD`；新密码用 `argon2` |
| `ythtlib/uuencode.c`、`uudecode.c` | 313 | `data-encoding` | base64/uu 都有 |
| `ythtlib/szm.c` | 324 | `flate2` | 不做私有压缩格式 |
| `ythtlib/mgrep.c` | 338 | `memchr` + `regex` | |
| `ythtlib/fileop.c` | 397 | `std::fs` + `walkdir` + `tempfile` | 原子写用 rename |
| `smth_sshbbsd/` | 13,640 | `russh` | 自建 SSH 服务器不在 v1 范围内 |
| `atthttpd/` + CGI | 1,010 | `axum` + `askama` | |
| `local_utl/` | 17,519 | `clap` 子命令 | 按需实现，不整包移植 |
| 终端控制 | — | `crossterm` | 不手写 ANSI 转义序列 |
| 宽度/断行 | — | `unicode-width` + `unicode-segmentation` | |
| 时间 | — | `time` | 不用 `chrono`，时区需求由 `time-tz` 承担 |
| 并发共享状态 | — | `tokio` + `parking_lot` + `dashmap` | |
| 错误 | — | `thiserror`（库）/ `anyhow`（二进制） | |
| 日志 | — | `tracing` + `tracing-subscriber` | |
| 配置 | — | `serde` + `toml` | `site/bbsconfig` 用一次性迁移脚本转 TOML |

新增任何依赖必须在 `docs/deps.md` 写一行：`crate 版本 — 替代了什么 — 为什么不能复用现有依赖`。**同一功能的第二个 crate 视为错误**（例如同时引入 `chrono` 和 `time`）。

以下情况允许手写，且要在 PR 描述里说明理由：协议握手细节（telnet 选项协商、BBS 私有帧）、YTHT 私有记录格式的解析、屏幕布局算法。

---

## 4. 多语言：Fluent，不是 gettext，不是 format!

选 Fluent（`fluent-bundle` + `fluent-syntax` + `unic-langid`）的理由：中文/英文的单复数、量词、语序差异靠 `select` 表达，`format!` 拼接在翻译后必然语序错乱。

**文件布局**（唯一允许的位置）：

```
locales/
├── zh-CN/ryst.ftl     ← 源语言，先写这里
├── en-US/ryst.ftl
└── zh-TW/ryst.ftl
```

**message id 命名**：`<area>-<object>-<state>`，全小写连字符分级，2–4 段，不超过 60 字符。

> **不要用点号。** Fluent 里 `.` 是 attribute 语法：`board.unread = …` 会被解析成「消息 `board` 的属性 `unread`」，然后整份文件报 `Expected a token starting with "="`。分级只能用 `-`，这与 Firefox 的 `browser-toolbar-title` 一类 id 一致。

```ftl
# 好
board-read-denied = 你没有阅读「{ $board }」的权限。
mail-unread = { $count ->
    [0] 没有未读信件
   *[other] { $count } 封未读
}
# 坏：把句子切碎拼接
board-read-denied-prefix = 你没有阅读
```

**规则**：

1. 新增字符串先改 `zh-CN`，同一次提交内补齐 `en-US`、`zh-TW`。
2. 代码里只允许 `i18n.text("board-read-denied", args)`，不允许把 `.ftl` 的键拼进字符串，也不允许在 Rust 里回退成英文。
3. 变量名用 `$snake_case`，只传「名词性」参数（名字、数量、路径）；**不要**把整句放进参数。
4. 终端宽度相关文案必须考虑翻译后变长：需要换行的用 Fluent 的换行，不靠 `\n` 硬切。
5. `cargo test -p ryst-i18n` 会检查：所有 locale 的 id 集合与 `zh-CN` 完全一致、每个 id 的占位符集合一致、没有空值。**这条测试红了就是没干完。**
6. 界面里出现的英文命令、路径、代码不翻译。

新增语言：在 `locales/<tag>/ryst.ftl` 放入全量翻译，无需改代码。

---

## 5. 代码规范

- `edition = "2024"`，`rustfmt` 默认配置，不做个人风格化。
- `#![deny(unsafe_code)]`：需要 `unsafe` 的（如 `mmap` 读大索引）单独建 `*-sys` crate，逐处写 `// SAFETY:` 说明。
- 库 crate 错误用 `thiserror` 定义 `enum`，禁止 `Box<dyn Error>` 穿越 crate 边界；服务端路径禁止 `unwrap()`/`expect()`，测试里允许。
- 一个 crate 一个职责，crate 之间只能单向依赖：`ryst-records` ← `ryst-board` ← `ryst-mail`/`ryst-tui` ← `ryst-telnet`/`ryst-ssh` ← `ryst-server` ← `ryst-cli`；`ryst-records` ← `ryst-admin` ← `ryst-server`（权限位与版主判定，不碰会话与 TUI）；`ryst-edit` 独立（只依赖 `unicode-width`），被 `ryst-server` 使用（见 §2.1）。反向依赖用 trait 定义在更底层的 crate。
- 公开 API 必须有文档注释，包含一条能跑的例子（`cargo test --doc` 覆盖）。
- 不写"以后可能用到"的抽象。YAGNI 优先于 DRY。

---

## 6. 测试要求

| 类型 | 要求 |
|---|---|
| 记录格式 | `fixtures/` 存脱敏真实样本，读→写→再读必须字节相同（`assert_eq!` 整块 `Vec<u8>`） |
| i18n | 漂移检查（见 §4.5），新增语言自动纳入 |
| 屏幕 | 80×24 渲染快照：把 cell 矩阵序列化成文本断言，不用截图；见 `docs/tui-style.md` §7 |
| 版式锁定 | `style_is_locked`：真服务抓整屏帧，与 `tests/golden/*.txt` 逐字节比对。改版式先改 `docs/tui-style.md` |
| 会话 | telnet 端到端：脚本化按键流 → 期望屏幕文本 |
| 压力 | 单进程 ≥500 并发 telnet 会话，CPU < 1 核 |

真实数据不可提交仓库：`fixtures/` 只放构造样本或已脱敏切片，隐私字段（手机号、真实 ID）一律替换。

---

## 7. 提交与评审

提交信息：`<area>: <祈使句>`，area 取 `records` `board` `tui` `telnet` `ssh` `http` `i18n` `migrate` `build`。

```
records: keep .DIR offsets in u32 when board has < 4 GiB
i18n: add zh-TW for mail.read
```

一次提交一个逻辑改动；格式化、重命名、行为变更不混提。PR 描述写：改了什么、破坏哪个不变式（若有）、如何验证。

---

## 8. 完成定义（DoD）

一个功能算完成，必须同时满足：

- [ ] 代码 + 单元测试 + 至少一条端到端测试
- [ ] `zh-CN`/`en-US`/`zh-TW` 三语文案齐全，漂移测试绿
- [ ] 涉及磁盘格式的，有 golden 测试与迁移说明
- [ ] `cargo clippy -D warnings` 干净
- [ ] `ROADMAP.md` 对应任务勾掉，行数预算未超 20%
- [ ] 文档：公开 API 有 doc，用户可见行为有 `docs/` 说明

---

## 9. 明确禁止

- 把 YTHT 的 C 代码整段 `c2rust` 转进来"以后再整理"。翻译是一行一行读、按语义重写。
- 为了"兼容"保留 YTHT 的全局变量与 `static` 大数组。
- 在 Rust 里自己实现字符集转换、哈希、压缩、SSH、HTTP、UUID、日期格式化。
- 提交带 `TODO`/`FIXME` 无 issue 号。
- 提交 `.ftl` 只改一种语言。
- 用截图代替可断言测试。
- 未经 `docs/tui-style.md` 同改就动列宽、列位置、未读/已读/附件标记字符。
