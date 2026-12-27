# 建站：`ryst init`

`cargo install ryst-cli` 装出来的 `ryst` 如果只会在 `/etc/ryst/bbshome` 上喊
「没有 .PASSWDS，拒绝启动」，那它就是一个装得上、用不了的程序。`ryst init` 补的就是
这一步：把「一个站至少要有什么」写成代码，全部是真二进制格式（YTHT 原程序能直接读）。

## 1. 三条命令

```sh
cargo install ryst-cli
sudo ryst init            # 默认 /etc/ryst/bbshome，打出一个站务口令
sudo ryst serve           # 0.0.0.0:23，telnet 进去
```

`init` / `serve` / `servchat` 在非 root 下都会自己 `sudo` 重跑一遍（`--no-elevate` 跳过）。

参数：

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `--bbshome DIR` | `/etc/ryst/bbshome` | 站点数据目录 |
| `--sysop ID` | `SYSOP` | 站务代号，只允许英文字母与数字，1–13 字节 |
| `--password PW` | 随机 20 位 | 不给就生成，**只显示这一次** |
| `--site-name NAME` | `Ryst` | 画面里的 `$bbsname` |
| `--banner PATH` | `/etc/ryst/banner` | 已存在就不动，不覆盖站务改过的 |
| `--demo` | 关 | 塞两篇演示帖（跟 `mksite` 一样，评估版式用） |
| `--force` | 关 | `bbshome` 非空也清掉重建 |

## 1.5 `ryst init -i`：装站向导

不读 `--help` 的人也能装：`ryst init -i` 全屏一步一问，回车收当前值（命令行给的就是
「当前值」），`q` 在任何一步取消且**一个字节都不写**。

10 步：开场（先说清要写什么）→ 站点名 → 域名 → 数据目录 → 站务代号 → 站务口令 →
标语 → 演示帖 → 非空重建 → 汇总确认。

- 画屏走 `ryst_tui::fit_cells`（80 列 cell 模型），跟 telnet 端同一套宽度规则，
  中文不会把版式顶歪；
- 文案全部走 Fluent（`init-wizard-title` … `init-bad-id` 共 22 条，三语）；
- 站务代号在向导里就校验，非法就重画错误行重问，不等到建站才失败；
- 口令默认给一个随机的并显示出来（`init-hint-password` 明说「只显示这一次」）；
- **不读单键**，逐行读 stdin：这样 `pty` 里能被自动化驱动，也避免引 termios；
- 没有终端（管道、CI）直接报 `init-needs-tty` 并提示用参数。

Fluent 踩坑：`init-welcome-body` 原来写成

```
init-welcome-body = 会在 { $path } 写一份完整的站点：
    .PASSWDS（站务 + 游客）、...
```

行首 `.` 被 Fluent 当成 attribute 定义，整份 locale 报
`Expected one of "a-zA-Z"`。多行值的续行**不能以 `.` 开头**，改写成了
`数据：.PASSWDS（…）`。

## 2. 建出来什么

| 路径 | 内容 |
| --- | --- |
| `.PASSWDS` | 两条记录（LP64 168 字节）：站务（`PERM_DEFAULT \| PERM_SYSOP` = 0o37 \| 0o1465000）、游客 `guest`（口令 `guest`，`PERM_DEFAULT`） |
| `.BOARDS` | 三个版面：`Test`/测试版、`SYSOP`/站务版、`vote`/投票版。`vote` 必须有——开票结果和参与情况往那儿发公告 |
| `boards/<name>/.DIR` | 每个版面一份空索引 |
| `Welcome2` | 登录后自动显示的进站画面 |
| `etc/Welcome`、`etc/Welcome2` | `W` 键菜单里的两个画面 |
| `etc/register` | 注册须知（`new` 之后先看它） |
| `etc/logout` | 离站画面，两段（`@logout@` 分隔，见 `goodbye.md`） |
| `etc/badname`、`etc/badname0` | 禁用代号表，空文件 = 不禁 |
| `home/<大写首字母>/<sysop>` | 站务的 home，`~/notes`、`~/logout`、`~/friends` 都落这儿 |
| `<banner>` | 标语（GBK，跟老站一致） |

文本文件一律 GBK——老站搬过来就是这样，读写都走同一条路径，不会出现「新建的站是
UTF-8、搬来的站是 GBK」两套行为。

## 3. 拒绝覆盖与代号校验

- `bbshome` 非空且没 `--force`：报错退出，**一个字节都不动**。
- `--sysop` 只允许 `[A-Za-z0-9]`、1–13 字节。`.PASSWDS` 的 `userid` 是 14 字节定长字段，
  超了会被静默截断，截断出来的人登不进去——所以在入口就挡住。
- 口令为空直接拒绝。

## 4. 顺带修掉的 bug：banner 编码

`Banner::text()` 原来用 `String::from_utf8_lossy`，而 `ryst init` 写的 banner 是 GBK
（跟 `etc/Welcome` 一致）。结果真 telnet 一进站就是：

```
  Ryst
  ��ӭ���٣���������š�
```

改成「先按 UTF-8 试、失败再按 GBK 解」，但**不用 `decode_text`**——那个会顺手
trim 掉行尾与文末换行，而 banner 的段落空行排版靠原样的换行。

## 4.5 顺带修掉：`.BOARDS` 空槽被当成版面

`.BOARDS` 是定长数组，删版之后槽位留空（`filename[0] == 0`）。`Site::boards()`
原来直接 `table.iter().collect()`，于是 `ryst init` 建 `Test/SYSOP/vote` 三个版面、
`.BOARDS` 给了 4 条记录时，登录后列表显示 **4 个**，第 4 行是 `◇   [b]` 的无名版面。

两处都改：

- `Site::boards()` 过滤 `filename[0] == 0` 的槽位——老站搬过来一定带空洞，这是真需求；
- `create_site()` 只写精确条数（`512 * 版面数`），新站不留洞。

测试 `crates/ryst-board/tests/post.rs::boards_skip_empty_slots`：三个槽位留一个空，
列表只剩 `Test`、`vote`。

## 5. 验收

单测 `crates/ryst-server/tests/init.rs`（5 个）：

- `creates_a_site_the_record_layer_can_read` —— 记录层读回两条记录，站务过 `Perms::sysop()`、
  游客不过；三个版面的 `.DIR` 与站点文件齐全；站务 home 建好；
- `refuses_to_overwrite_a_non_empty_site` —— 非空拒绝，且原站没被删；
- `force_rebuilds_from_scratch` —— `--force` 清掉上一轮的残留；
- `rejects_an_illegal_sysop_id` —— 中文代号、14 字节代号都拒绝；
- `random_password_is_long_enough_and_changes` —— 20 位、两次不同。

向导用 `pty` 驱动实测（`ryst init -i` 十步全过、`q` 取消后目标目录不存在、
管道里跑报 `init-needs-tty`）；向导建出来的站用 GNU telnet 登录后列表是 3 个版面、
`Test` 里两篇演示帖、`A` 键进站务菜单。

真 telnet 实测（`init` → `serve` → GNU telnet 登录）：

```
=== 登录屏（banner）===
  Ryst
  欢迎光临，请输入代号。
输入代号登录，直接回车＝游客，输入 new 注册
=== 站务登录后 ===
  欢迎光临 Ryst。
  这条来自 bbshome/Welcome2，登录后自动显示。
=== 离站 ===
  再见，admin （admin   ）。
  注册于 Sun Dec 27 06:44:35 2026，经验 0  （新手上路）。
```
