# 互操作验收（M1）

**问题**：Ryst 读写的文件，YTHT 自己读得懂吗？反过来呢？

**做法**：不用「看起来差不多」，而是让两侧各输出一份规范化清单，然后 `cmp`。

| 侧 | 程序 | 用什么读 |
|---|---|---|
| YTHT | `tools/read_back.c` → `/tmp/read_back` | 直接 `#include "article.h"`/`"board.h"`/`"user.h"`，用 YTHT 自己的结构体 |
| Ryst | `ryst --dump <bbshome>` | `ryst-records` 的 `BoardTable`/`BoardDir` |

`read_back.c` 沿用 `abi_probe.c` 的免配置路线：自带 `STRLEN`/`NAMELEN`/`IDLEN`/`OLDPASSLEN`/`PASSLEN`/`MD5LEN` 宏，绕过 `bbsconfig.h` 里的 `@MAXACTIVE@` 占位符，所以能在未 `./configure` 的源码树里直接编。

## 清单格式

```text
B|<版名>|<标题>
A|<版名>|<filetime>|<owner>|<标题>
```

- 顺序 = `.BOARDS` 里的记录顺序。
- 每个版面先一行 `B`，再按 `.DIR` 槽位顺序若干行 `A`；**洞**（`filetime`、`owner`、`title` 全是 0 的空槽）跳过。
- 字段只打印**原始字节**（`.BOARDS`/`.DIR` 里是 GBK），两侧都不转码 —— 任何一侧偷偷转成 UTF-8，`cmp` 立刻报错。

## 跑

```sh
tools/interop.sh /tmp/ryst-m2/bbshome /path/to/ytht
```

脚本会编 C 探针、跑 `ryst --dump`、`cmp` 两份输出；不一致时打印 `diff -u`。

## 已验结果

在合成站点 `/tmp/ryst-m2` 上（1 版「测试版」、2 篇 C 侧可见的帖、1 篇由 **Ryst 会话在线发表**的新帖）：

```text
B|Test|测试版
A|Test|1000|yin|第一帖
A|Test|1001|yin|第二帖
A|Test|1798297356|test|M2互操作帖
```

两侧逐字节相同（`cmp` 通过）。所以：

- **读方向**：Ryst 的 `.BOARDS`/`.DIR` 解析与 YTHT 结构体一致（含洞跳过、`owner` 截断规则）。
- **写方向**：Ryst `Board::post` 写出的 `.DIR` 记录与正文文件，YTHT 的结构体读得懂；正文头部三行是 GBK，`发信人: test (), 信区: Test` / `标  题: M2互操作帖` / `发信站: Ryst (Sat Dec 26 15:02:36 2026), 本站(ryst.local)`，与 `src/edit.c` 的 `write_header()` 同格式（「标  题」中间两个空格）。

未覆盖：真实站点数据（尚无快照）、`.PASSWDS` 写回后的 C 侧读回（M2 做 `numposts` 自增时补）、文章正文分页/删除标记（`.DELETED`）的写回。

## 信箱（M2）

信箱用同一套 128 B 记录，只是目录换成 `mail/<大写首字母>/<userid>`。C 侧加了 `@userid` 分支：

```sh
/tmp/read_back <bbshome> @test
M|test|1798297719|test|给 test 的信
```

Ryst 会话里寄出的一封（`m` → `s` → 收信人 → 标题 → 正文 → `.`）落盘为
`mail/T/test/M.1798297719.A`，头三行是 `寄信人: test ()` / `标  题: 给 test 的信` /
`发信站: Ryst (Sat Dec 26 15:08:39 2026)`，YTHT 的结构体读得出记录，正文也能按 GBK 读回。
