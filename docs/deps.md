# 依赖登记表

规则见 `AGENTS.md` §3：新增一个 crate 就在这里加一行，写清它替代了什么、为什么不能复用已有依赖。**同一功能的第二个 crate 视为错误。**

| crate | 版本 | 替代的 YTHT 部分 | 为什么必须用它 |
|---|---|---|---|
| `fluent-bundle` | 0.15 | 原项目的 `i18n` 空壳 | 单复数/语序靠 select 表达，`format!` 拼不出正确译文 |
| `fluent-syntax` | 0.11 | — | 仅 dev-dependency：漂移测试要读 AST，不能用正则解析 .ftl |
| `unic-langid` | 0.9 | — | BCP-47 解析，`zh-TW`/`zh_HK` 归并规则不自己写 |
| `thiserror` | 2 | 各处的 `errno` 返回码 | 库边界要有类型化错误 |
| `clap` | 4 | `local_utl/` 的手写 `argv` 解析 | 子命令、帮助、补全不自己造 |
| `unicode-width` | 0.2 | `bbs.c`/`io.c` 里的 CJK 宽度判断 | 全角=2 的宽度表有上千码点区间，自己抄必然漏；`unistr` 之类的替代品不需要 |
| `unicode-segmentation` | 1 | — | 断行必须按 grapheme cluster，emoji/组合符按 `chars()` 切会拆坏；`unicode-width` 只给宽度不给边界 |
| `tokio` | 1 | `smth_sshbbsd` 的 select 循环 + telnet 会话 | 每连接一个任务、accept 不阻塞、超时读 NAWS；自己写 epoll 循环等于重造有 bug 的轮子。features 只要 `rt-multi-thread,net,io-util,time,macros` |
| `serde` | 1 | `site/bbsconfig` 的手写解析 | `/etc/ryst/config` 是 TOML，derive 是标准做法 |
| `toml` | 0.8 | 同上 | 与 `serde` 配套，同功能不再引第二套 TOML 库 |
| `md-5` | 0.10 | `ythtlib/md5.c` 的 `MD5Init/Update/Final` | `.PASSWDS` 里的老口令是 `md5(le32(salt) ++ pw)`，必须逐位复现才能让老账号登得上；RustCrypto 的实现是唯一被广泛审计的选择 |
| `fs2` | 0.4 | `lock_passwd()` 的 `flock(LOCK_EX)` | `#![deny(unsafe_code)]` 下不能直接调 `libc::flock`；`fs2` 就是这层薄封装，没有更小的替代（`rustix` 体积大且要开 feature） |
| `tokio-postgres` | 0.7 | `utmpshm` 那几块共享内存统计（可选旁路） | 「最高人数记录」要能跨重启保住、还想在站点外用 SQL 查会话与日峰值，就只剩「连一个真库」这一条路；纯协议客户端（`default-features = false, features = ["runtime"]`）不带 TLS、不带连接池，体积最小。不配 `database_url` 时这个依赖不产生任何运行时行为 |
| `encoding_rs` | 0.8 | `convcode.c`/`gbk` 转码 | 站点数据全是 GBK，显示层必须转 UTF-8；自己写 GBK 表既不可能正确也没必要 |

待引入（首次使用时登记）：

`bytes`、`crossterm`、`memchr`、`regex`、`memmap2`、`byteorder`、`walkdir`、`tempfile`、`parking_lot`、`dashmap`、`russh`、`axum`、`askama`、`time`、`tracing`、`tracing-subscriber`、`argon2`、`des`、`data-encoding`、`flate2`、`anyhow`。
