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

待引入（首次使用时登记）：

`tokio`、`bytes`、`crossterm`、`encoding_rs`、`memchr`、`regex`、`memmap2`、`byteorder`、`walkdir`、`tempfile`、`parking_lot`、`dashmap`、`russh`、`axum`、`askama`、`serde`、`toml`、`time`、`tracing`、`tracing-subscriber`、`argon2`、`des`、`md-5`、`data-encoding`、`flate2`、`anyhow`。
