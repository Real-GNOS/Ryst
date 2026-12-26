# `.DIR` —— 版面文章索引（`struct fileheader`）

- C 定义：`libythtbbs/article.h:5`
- Rust 目标：`ryst_records::ArticleHeader`（`#[repr(C)]`，128 字节，LP64/ILP32 同长）
- 文件：`<bbshome>/boards/<版>/.DIR`，就是 `struct fileheader` 的**定长数组**，
  没有头部、没有偏移索引、没有魔数。记录数 = `filesize / 128`
  （`libythtbbs/article.c:557`）。
- 正文：每篇文章一个文件，名为 `M.<filetime>.A`；已收入精华区的合订用
  `G.<filetime>.A`（`libythtbbs/article.c:9` `fh2fname()`，`FH_ISDIGEST` 决定首字母）。

## 字段表（LP64 实测）

| 偏移 | 宽 | C 类型 | 字段 | 含义 / 约束 |
|---:|---:|---|---|---|
| 0 | 4 | `int` | `filetime` | 发帖时间（秒）。**同时是身份**：正文文件名与 `.DIR` 定位都靠它（`article.c:110` 用 `filetime` 匹配记录、`article.c:9` 用它命名正文），因此单版内必须唯一。 |
| 4 | 4 | `int` | `edittime` | 最后修改时间，0 表示未编辑（`fh2modifytime()`：0 则取 `filetime`） |
| 8 | 4 | `int` | `thread` | 同主题首帖的 `filetime`；顶层帖填自己的 `filetime` |
| 12 | 4 | `unsigned` | `accessed` | 位掩码，见下表 |
| 16 | 60 | `char[60]` | `title` | 标题，站点编码（GBK/Big5），NUL 补齐 |
| 76 | 14 | `char[14]` | `owner` | 作者。**匿名帖 `owner[0]=='\0'`，真名从 `owner+1` 开始**且被截断到第一个 `.`/`@`/空格（`fh_setowner()`/`fh2realauthor()`，`article.c:39-73`） |
| 90 | 2 | `unsigned short` | `viewtime` | ? 用途未核实（不是阅读计数，阅读靠 `FH_READ`） |
| 92 | 1 | `unsigned char` | `sizebyte` | 正文长度，**非线性编码**，见下 |
| 93 | 1 | `unsigned char` | `staravg50` | 评分 × 50（`staravg50 = totalstar*50/hasvoted`） |
| 94 | 1 | `unsigned char` | `oldhasvoted` | 旧版投票计数（保留） |
| 95 | 1 | `char` | `deltime` | 丢进废纸篓的时间，压缩为 `now_t/(3600*24) % 100` |
| 96 | 2 | `unsigned short` | `hasvoted` | 参与评分人数 |
| 98 | 30 | `char[30]` | `unused` | 全零，写回时必须原样保留 |

`accessed` 位（`libythtbbs/article.h:28-48`，原样抄）：

| 位 | 名 | 语义 |
|---:|---|---|
| 0x1 | `FH_READ` | 已读（对信件有意义） |
| 0x2 | `FH_HIDE` | 在文摘/回溯里隐藏 |
| 0x4 | `FH_MARKED` | 被标记 |
| 0x8 | `FH_DIGEST` | 已入文摘 |
| 0x10 | `FH_NOREPLY` | 禁止回复 |
| 0x20 | `FH_ATTACHED` | 带附件 |
| 0x40 | `FH_DEL` | 标记删除 |
| 0x80 | `FH_SPEC` | 待转入 0Announce（转后清零） |
| 0x100 | `FH_INND` | 已写入 innd/out.bntp |
| 0x200 | `FH_ANNOUNCE` | 已进 0Announce |
| 0x400 | `FH_1984` | 已做过「1984」检查 |
| 0x800 | `FH_ISDIGEST` | 该记录指向合订本（文件名 `G.*`） |
| 0x1000 | `FH_REPLIED` | 信件已回 |
| 0x2000 | `FH_ALLREPLY` | 允许所有人回复 |
| 0x4000 | `FH_MATH` | 正文含 itex 数学 |
| 0x8000 | `FH_DANGEROUS` | 危险内容（未核实具体判定） |
| 0x10000 | `FH_ISTOP` | 置顶 |
| 0x20000 | `FH_SYSMAIL` | 全站群发信，不计入 `mailsize` |

## `sizebyte`：对数分档的字节数

`sizebyte` 不是字节数，是 `numbyte()` 的分档号（`ythtlib/numbyte.c:54`）：
`bytenum(c)` 查一张 255 项表 `numtable[c-1]` 得到上界字节数，`0` 表示空。
表从 1 字节起按约 6% 递增到 `21196124`（约 20 MiB），超过就饱和。
实现要点：

- 必须**逐项抄那张表**（`ythtlib/numbyte.c:2-52`），别用公式近似：分档边界不规则
  （前 50 项是 1..50 逐字节，之后 `53,55,56,57,59,61,63,65,67,69,71,74…` 有跳号，
  第 52 项直接到 55，53 处缺 54）。
- `numbyte(n)` 里循环写的是 `i < 254`（表长 255），因此能返回的最大档号是 254；
  Ryst 生成时沿用同一循环边界，否则会出现 YTHT 读不懂的 `sizebyte`。

## Rust 草案

```rust
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArticleHeader {
    pub filetime: i32,
    pub edittime: i32,
    pub thread: i32,
    pub accessed: u32,
    pub title: [u8; 60],
    pub owner: [u8; 14],
    pub viewtime: u16,
    pub sizebyte: u8,
    pub staravg50: u8,
    pub oldhasvoted: u8,
    pub deltime: u8,
    pub hasvoted: u16,
    pub unused: [u8; 30],
}
// const _: () = assert!(size_of::<ArticleHeader>() == 128);
```

`owner` 的匿名语义不要建模成 `Option<String>` 就完事：写回时必须能还原
「首字节 0 + 真名从 1 起」的原始布局，否则 YTHT 显示作者会错。

## 兼容检查点（M1 golden 测试）

1. 造 3 条记录（普通帖 / 匿名单 / 合订 `G.`）写成 `.DIR`，用 `fh2fname()` 的规则
   生成正文文件名，再用 YTHT 的 `_get_fileheader_records()` 读回，字段逐一相等。
2. `sizebyte`：对 `numbyte()` 的 0..=255 全定义域跑一次，Rust 与 C 的输出表必须完全相同。
3. 洞：在记录间留全零记录，确认按 `filetime` 搜索仍定位正确（YTHT 走的是线性/二分
   匹配，不看下标与 `filetime` 是否相等）。
