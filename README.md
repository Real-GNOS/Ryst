# Ryst

YTHT（一塌糊涂 BBS）的 Rust 重写。保留协议与磁盘格式，删掉重复劳动。

- 开发契约（**先读这个**）：[`AGENTS.md`](AGENTS.md)
- 排期与行数预算：[`ROADMAP.md`](ROADMAP.md)
- 依赖登记：[`docs/deps.md`](docs/deps.md)
- 记录格式笔记：[`docs/records/`](docs/records/)

```sh
cargo test --workspace
cargo run -p ryst-cli -- --lang zh-TW
```

许可证：GPL-3.0-or-later。YTHT 的源码头写明 “GNU General Public License … either version 1, or any later version”，因此可以整体升到 GPLv3；仓库里也有 Apache-2.0 的 `LICENSE` 文件，但与 54 个文件的 GPL 声明冲突，不能据此认为整包是 Apache-2.0。
