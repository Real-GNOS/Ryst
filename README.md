# Ryst — YTHT Research Project

YTHT（一塌糊涂 BBS）的 Rust 重写。保留协议与磁盘格式，删掉重复劳动。

项目定位一句话：**这不是把 2005 年的 BBS 搬进新语言，而是把 YTHT 当研究对象**——
先把它的事实（记录布局、会话状态机、终端的 80×24 约束）测清楚、写成契约，再用现代
crate 重装一遍。所以仓库里 `docs/records/` 的分量不比代码轻，`AGENTS.md` 优先于任何实现偏好。

- 开发契约（**先读这个**）：[`AGENTS.md`](AGENTS.md)
- 排期与行数预算：[`ROADMAP.md`](ROADMAP.md)
- 依赖登记：[`docs/deps.md`](docs/deps.md)
- 记录格式笔记：[`docs/records/`](docs/records/)

```sh
cargo test --workspace
cargo run -p ryst-cli -- --lang zh-TW
```

## 仓库结构

| crate | 职责 | 状态 |
|---|---|---|
| `ryst-i18n` | Fluent 加载、locale 协商、三语漂移测试 | 完成 |
| `ryst-records` | `.PASSWDS`（168/128 双 ABI）、`.BOARDS`、`.DIR`（含追加记录）、`sizebyte`、口令 MD5、`userdata`、`flock` 锁 | 完成 |
| `ryst-board` | 版面表、文章列表、正文读取（GBK→UTF-8）、发帖/回复落盘、`bcache` 语义 | 完成（M1 + M2 发帖） |
| `ryst-mail` | 站内信件：`mail/<X>/<userid>/.DIR` + `M.<filetime>.A`（`mail.c` 等价），收发/读/回信/删信/未读 | 完成（M2 通信） |
| `ryst-tui` | 80×24 cell 屏、全角续格、grapheme 断行、翻页器 | 完成（版式与输出未做） |
| `ryst-admin` | `userlevel` 权限位（`permissions.h`）、版主判定（`.BOARDS` 的 `bm[]`）、等级（`cuserexp`/`cperf`/`countlife`） | 完成 |
| `ryst-telnet` | `IAC` 协商、`NAWS`/`TTYPE` | 完成 |
| `ryst-server` | 配置、banner 热重载、监听、会话循环（登录→版面→文章→正文→发帖/回复→站内信） | 完成（M1 + M2 前半） |
| `ryst-cli` | 产 bin `ryst`；`init`、`serve`、`servchat`、`--check <bbshome>`、`--dump <bbshome>`（互操作清单） | 完成 |

## 跑起来（服务端）

面向用户的二进制只有一个：`ryst`。没有 `ryst-server` 这个可执行文件，
`ryst-server` 是库 crate，`ryst-cli` 负责产出 `ryst` 这个 bin。

装完 crate 之后是三条命令：

```sh
cargo install ryst-cli                 # 发行版装法
ryst init                              # 建站：写 /etc/ryst/bbshome，打出一个站务口令（只显示这一次）
ryst init -i                           # 同上，但是全屏向导：一步一问，回车收默认值，q 取消
ryst serve                             # 启动服务端（telnet，默认 0.0.0.0:23）
```

`ryst init` 会建 `.PASSWDS`（站务 + 游客）、`.BOARDS`（`Test`/`SYSOP`/`vote`）、`etc/issue`（登录公告）、
每个版面的空 `.DIR`、`etc/{Welcome,Welcome2,register,logout}`、根 `Welcome2`、
站务的 `home/<X>/<userid>`，以及 `/etc/ryst/banner`（已存在就不动）。
拿它打出来的站务口令登录，`A` 是站务菜单。要覆盖已有站必须显式 `--force`；
要一份带演示帖的评估站就加 `--demo`。

从源码跑也行：

```sh
cargo build --release -p ryst-cli      # 产物：target/release/ryst
target/release/ryst init --bbshome /var/lib/ryst/bbshome
target/release/ryst serve              # 启动服务端（telnet，默认 0.0.0.0:23）
target/release/ryst servchat           # 启动独立聊天服务器（7201–7204 四个房间）
```

`init`、`serve`、`servchat` 三个命令在**非 root** 下会自己 `sudo` 重跑一遍
（提示一行、等你输密码），因为要绑低段端口和读写 `/etc/ryst`。不想提权就加 `--no-elevate`；
没有终端（CI、nohup）时不会去碰 `sudo`，直接报错退出。

部署布局是公开契约（细节见 `AGENTS.md` §2.2）：

| 路径 | 作用 | 缺失时 |
|---|---|---|
| `/etc/ryst/config` | 唯一配置文件（TOML） | 用内置默认值启动并 warn |
| `/etc/ryst/banner` | 登录标语（UTF-8 纯文本，改完不重启即生效） | 回退到 i18n 文案 |
| `/etc/ryst/bbshome` | 站点数据（YTHT 目录树），默认值；可用 `bbshome =` 改到别处 | `ryst serve` 报「没有 .PASSWDS，拒绝启动」，先跑 `ryst init` |

配置文件示例：

```toml
# /etc/ryst/config
bbshome = "/etc/ryst/bbshome"   # 默认值；放到 /var/lib/ryst 也行
listen  = "0.0.0.0:23"
lang    = "zh-CN"
login_status = true             # 登录屏打「上站人数 / 持续运行 / 最高人数」，关掉就不打
max_active   = 1024             # 上站人数上限（原版 MAXACTIVERUN）
database_url = ""               # 可选：postgres://… ，把会话与每日峰值旁路记到 PostgreSQL
login_timeout = 60              # 登录屏等几秒就断（原版 LOGIN_TIMEOUT）；0＝不限
idle_timeout  = 3000            # 登录后空闲几秒就断（原版 IDLE_TIMEOUT 60*50）；0＝不限
```

状态：`ryst serve` 已可跑（M1 只读）——协商 telnet 选项、按 NAWS 拿窗口、画 banner，
然后登录（用户名 + 口令，校验 `.PASSWDS` 的 MD5 摘要）、列版面、列文章、读正文并翻页。
改 banner 文件不需要重启。上屏是 UTF-8；站点数据仍然是 GBK，读出来再转换。
`salt == 0` 的老 DES 账号会被明确拒绝（Ryst 不移植 DES），提示站长改口令。

许可证：GPL-3.0-or-later。YTHT 的源码头写明 “GNU General Public License … either version 1, or any later version”，因此可以整体升到 GPLv3；仓库里也有 Apache-2.0 的 `LICENSE` 文件，但与 54 个文件的 GPL 声明冲突，不能据此认为整包是 Apache-2.0。
