# YTHT 磁盘记录格式（只读契约的取材地）

Ryst 的不变式 ① 是「磁盘格式只读不破」。要守住它，先把 YTHT 的记录结构逐字节
写清楚。本目录每份文档都对应一批真实文件，字段表来自**实测**而不是推断：

- 定义位置：给出 YTHT 源码里的 `文件:行`，可直接对照；
- 偏移/尺寸：由 `tools/abi_probe.c` 在真实头文件上编译运行得到（见 `abi.md`）；
- Rust 侧：给出 `#[repr(C)]` 草案，M1 直接抄进 `ryst-records`。

| 文件 | 记录结构 | C 定义 | 记录长（LP64） | 文档 |
|---|---|---|---:|---|
| `.PASSWDS` | `struct userec` | `libythtbbs/user.h:5` | 168 | [passwds.md](passwds.md) |
| `.BOARDS` | `struct boardheader` | `libythtbbs/board.h:8` | 512 | [boards.md](boards.md) |
| `<board>/.DIR` | `struct fileheader` | `libythtbbs/article.h:5` | 128 | [dir.md](dir.md) |
| 正文 `M.<t>.A` | 无结构，纯字节 | `libythtbbs/article.c:9` | 变长 | [dir.md](dir.md) |
| `home/<X>/<uid>/friends`、`rejects` | `struct override` | `libythtbbs/user.h:76` | 53 | [overrides.md](overrides.md) |
| `userec.userlevel` 位 | `#define PERM_*` | `libythtbbs/permissions.h:4` | 32 位 | [perms.md](perms.md) |
| —— | 探针原始输出 | —— | —— | [abi.md](abi.md) |

早期提纲里写的 `bbshome/PASSWD`、`.DIR` 的「偏移索引」都不对，已按实测改正：
实际文件名是 `.PASSWDS`（`include/bbs.h:131`），`.DIR` 是**定长数组**，没有偏移索引。

尚未逐字段整理的（M1 边写边补）：`struct userdata`（`user.h:44`，登录资料）、
`struct mail_t`、`struct bcacheheader`。

## 全局约定（三份文档共用）

1. **字节序**：YTHT 只跑 x86，磁盘上是原生小端。Ryst 按原生端序读，并在
   `ryst-records` 里加显式断言（大端目标直接编译失败，别让它悄悄跑起来）。
2. **字符串**：固定宽度字符数组，NUL 补齐，**不保证** NUL 终止。读取时按整宽度
   取出再按第一个 NUL 截断；写入时先整体填 NUL 再拷内容。绝不能 `strlen` 越过字段边界。
3. **编码**：内容按站点编码解释（大陆站 GBK、部分台站 Big5）。文件里没有编码标记，
   编码来自站点配置。Ryst 一律保留原始字节，解码只在呈现层做（`encoding_rs`）。
4. **时间**：`time_t` 直接落盘 → 记录长度随 ABI 变化。`.PASSWDS` 在 LP64 是 168 字节，
   在 ILP32 是 128 字节（见 `abi.md`）。这不是理论差异：`local_utl/fixzapbuf.c:68`
   与 `local_utl/mailallmsg.c:68` 直接把 `sizeof(struct userec)` 当记录长传给
   `new_apply_record()`。**Ryst 读 `.PASSWDS` 必须先按 `filesize / 记录长` 推断 ABI**，
   不要写死 168；写回时保持探测到的宽度。
5. **IP 字段**：`lasthost` / `ip` 存的是 `struct in_addr.s_addr` 原值，即**网络序**
   （`src/main.c:417` 取 `in.s_addr` 直接赋值，`src/goodbye.c:142` 反向赋回再 `inet_ntoa`）。
   读出后按大端解释，不要 `ntohl` 之后再存盘。
6. **记录号寻址**：记录号就是序号，第 n 条位于 `n * sizeof(record)`，中间可以有洞
   （全零记录）。`libythtbbs/article.c:121` 的 `lseek(fd, size * newent, SEEK_SET)` 即此语义。

## 复现字段表

```sh
# 在 YTHT 源码树根目录
cc -Ilibythtbbs -o /tmp/abi_probe /path/to/Ryst/tools/abi_probe.c
/tmp/abi_probe
```

输出必须与 `abi.md` 的 LP64 段逐行一致；不一致说明头文件换了 fork，先查再动代码。

## 写法要求

- 每张表必须带「C 定义位置」和「实测偏移」，不许出现来源不明的字段。
- 位掩码（`FH_*`、`PAGER_FLAG` 等）原样抄自 YTHT，并注明语义来源 `文件:行`。
- 涉及「写」的地方写明与谁兼容（YTHT 读得懂才算数），以及 golden 测试怎么造样本。
- 不确定的字段标 `?`，不要用推测的词填满。
