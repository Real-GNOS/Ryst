# `.BOARDS` —— 版面表（`struct boardheader`）

- C 定义：`libythtbbs/board.h:8`
- Rust 目标：`ryst_records::BoardHeader`
- 文件：`<bbshome>/boards/.BOARDS`，定长 512 字节记录数组；记录数 = `filesize / 512`。
  另有 `.BOARDAUX`（`board.h:5`）存辅助数据，M1 再逆。

## 字段表（实测 512 字节，align=4）

| 偏移 | 宽 | C 类型 | 字段 | 含义 / 约束 |
|---:|---:|---|---|---|
| 0 | 24 | `char[24]` | `filename` | 版面目录名（也是 URL/命令里用的名字），NUL 补齐 |
| 24 | 24 | `char[24]` | `title` | 版面中文标题，站点编码 |
| 48 | 4 | `int` | `clubnum` | 所属俱乐部号，0 表示不属任何俱乐部 |
| 52 | 4 | `unsigned` | `level` | 读权限等级（与用户 `userlevel` 比较） |
| 56 | 1 | `char` | `flag` | 版面属性位，见下 |
| 57 | 1 | `char` | `secnumber1` | 分区号（一级） |
| 58 | 1 | `char` | `secnumber2` | 分区号（二级） |
| 59 | 5 | `char[5]` | `type` | 版面类型字符串（分类标签） |
| 64 | 208 | `char[16][13]` | `bm[BMNUM][IDLEN+1]` | 版主 ID ×16，每个 13 字节（IDLEN+1，`IDLEN=12`） |
| 272 | 64 | `int[16]` | `hiretime[BMNUM]` | 各版主任期/上任时间（与 `bm[]` 同下标） |
| 336 | 4 | `int` | `board_ctime` | 版面创建时间 |
| 340 | 4 | `int` | `board_mtime` | 版面最后修改时间 |
| 344 | 4 | `char[4]` | `sec1` | 分区相关保留（? 具体语义未核实） |
| 348 | 4 | `char[4]` | `sec2` | 同上 |
| 352 | 1 | `unsigned char` | `limitchar` | 发文上限，单位 **100 篇**（`board.h:24` 注释 `upper limit/100`） |
| 353 | 1 | `char` | `flag2` | 第二组属性位 |
| 354 | 2 | `char[2]` | `nouse` | 对齐填充 |
| 356 | 156 | `char[156]` | `unused` | 全零，写回原样保留（这 156 字节把记录撑到 512） |

`flag` / `flag2` 的具体位定义没有集中在一处头文件里，`libythtbbs/board.c` 与
`src/boards.c` 里散落使用，M1 逆完再补一张位表（当前不写，避免编造）。

## 关键不变量

1. `bm[i]` 与 `hiretime[i]` **同下标对应**，空位是全零。删除第 i 个版主时不能
   把后面的往前挪，否则任期数据错位。
2. `limitchar` 是「×100」的压缩表示：显示上限 = `limitchar * 100`，0 表示不限。
3. 版面的文章索引在 `boards/<filename>/.DIR`，与 `filename` 强绑定；改名要走
   目录重命名 + `.BOARDS` 改写，两者必须原子（YTHT 侧靠锁文件，Ryst 侧用
   `ryst-migrate` 的事务，不能一边改一边提供服务）。

## Rust 草案

```rust
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BoardHeader {
    pub filename: [u8; 24],
    pub title: [u8; 24],
    pub clubnum: i32,
    pub level: u32,
    pub flag: u8,
    pub secnumber1: u8,
    pub secnumber2: u8,
    pub type_: [u8; 5],
    pub bm: [[u8; 13]; 16],
    pub hiretime: [i32; 16],
    pub board_ctime: i32,
    pub board_mtime: i32,
    pub sec1: [u8; 4],
    pub sec2: [u8; 4],
    pub limitchar: u8,
    pub flag2: u8,
    pub nouse: [u8; 2],
    pub unused: [u8; 156],
}
// const _: () = assert!(size_of::<BoardHeader>() == 512);
```

## 兼容检查点（M1 golden 测试）

1. 造 4 条记录（普通版 / 无版主 / 满 16 版主 / `type` 与 `sec*` 非空）写盘，
   YTHT 的 `getboardbyname()` 逐字段读回一致。
2. 只改 `title` 一个字段写回，其余字节（含 `unused`、`nouse`）零 diff。
3. `limitchar`：验证 0、1、3、255 四档在两侧显示一致。
