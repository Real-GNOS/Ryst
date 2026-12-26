# `friends` / `rejects`：`struct override`

C 定义：`libythtbbs/user.h:76`

```c
struct override {
	char id[IDLEN + 1];
	char exp[40];
};
```

`IDLEN = 12`（`libythtbbs/ythtbbs.h:7`，`include/chat.h:37` 也是 12），所以 `id` 是 13 字节。

## 实测

`tools/override_probe.c` 在真实头文件上跑出来：

```
sizeof(struct override)=53 id=13 exp=40
```

全是 `char`、对齐 1，所以记录里**没有任何填充**：`id` 在 `0..13`，`exp` 在 `13..53`。

| 偏移 | 长度 | 字段 | 说明 |
|---:|---:|---|---|
| 0 | 13 | `id` | 对方 `userid`，NUL 补齐，不保证终止 |
| 13 | 40 | `exp` | 备注，界面没有入口，只透传 |

## 文件

- 路径：`home/<userid 首字母大写>/<userid>/friends`、`…/rejects`
  （`libythtbbs/user.c` 的 `sethomefile()`）
- 内容：53 字节 × N，首尾相接，**没有文件头**。
- 两个上限（`include/bbs.h`）：`MAXFRIENDS = 200`、`MAXREJECTS = 32`，由调用方守。
- 删除：`deleteoverride()` → `search_record()` + `delete_record()`，后面的记录整体
  前移并 `ftruncate`（`libythtbbs/record.c`），所以文件长度始终是 53 的整数倍。

## Rust 侧

`crates/ryst-records/src/overrides.rs`：

- `OVERRIDE_LEN = 53`、`Override { id: StrField<13>, exp: StrField<40> }`
- `OverrideFile::{open, len, get, contains, add, remove, save}`（`add` 幂等，`remove` 前移）
- `home_file()` / `open_home_file()` 拼 `home/<X>/<userid>/<name>`
- `reject_between()` 实现 `isreject()` 的**双向**语义

## 互通验收

```sh
cargo run -q -p ryst-records --example rejects_sample -- /tmp/ryst-rejects
cc -Ilibythtbbs -o /tmp/op tools/override_probe.c
/tmp/op /tmp/ryst-rejects
```

结果：Rust 写 2 条 = 106 字节，C 用 YTHT 自己的 `struct override` 读回 `[ahui]`、`[bob]`。
