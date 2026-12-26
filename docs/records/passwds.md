# `.PASSWDS` —— 用户记录（`struct userec`）

- C 定义：`libythtbbs/user.h:5`（该文件是 **GBK 编码**，中文注释需 `iconv -f gbk -t utf-8`）
- Rust 目标：`ryst_records::UserRec`
- 文件：`<bbshome>/.PASSWDS`（`include/bbs.h:131`），定长记录数组，第 n 个用户
  位于 `n * 记录长`；用户号（uid）就是下标。

## 记录长不是常数（最容易踩的坑）

`struct userec` 里混着 `time_t` 与 `unsigned long`，所以它的尺寸随 ABI 变：

| ABI | `sizeof` | 对齐 | 说明 |
|---|---:|---:|---|
| LP64（x86_64） | **168** | 8 | 本机实测 |
| ILP32（x86_32） | **128** | 4 | 按同一字段序列手算，`tools/abi_probe.c` 加 `-m32` 可复现（本机缺 multilib，未实测） |

YTHT 自己把 `sizeof(struct userec)` 当记录长用（`local_utl/fixzapbuf.c:68`、
`local_utl/mailallmsg.c:68` 传 `new_apply_record(PASSFILE, sizeof(struct userec), …)`），
**同一份 `.PASSWDS` 不能被另一种 ABI 的二进制直接读**。Ryst 必须：

1. 打开时读 `filesize`，用 `filesize % 168 == 0` / `% 128 == 0` 判断 ABI，
   两者都成立时报错要求显式指定（真实站点文件几乎总能唯一判定）；
2. 全流程按探测到的宽度读写，不写死 168；
3. `ryst-migrate` 提供 `passwd-repack`（32→64 或反向），迁移前列出 diff。

## 字段表（LP64 实测）

| 偏移 | 宽 | C 类型 | 字段 | 含义 / 约束 |
|---:|---:|---|---|---|
| 0 | 14 | `char[IDLEN+2]` | `userid` | 用户名，IDLEN=12，NUL 补齐 |
| 14 | 2 | `char[2]` | `flags` | 会话默认开关，见下表 |
| 16 | 8 | `time_t` | `firstlogin` | 首次登录 |
| 24 | 8 | `time_t` | `lastlogin` | 最后登录 |
| 32 | 8 | `time_t` | `lastlogout` | 最后登出 |
| 40 | 1 | 位域 | `dieday:3, inprison:1, mypic:1, hasblog:1, nouse1:2` | 低位起：`dieday` 占 bit0-2，`inprison` bit3，`mypic` bit4，`hasblog` bit5，`nouse1` bit6-7 |
| 41 | 1 | `unsigned char` | `extralife5` | 附加生命值（站务/游戏扩展） |
| 42 | 2 | `char[2]` | `nouse` | 对齐填充，全零 |
| 48 | 8 | `unsigned long` | `lasthost` | 最后来源 IP，**网络序**（`src/main.c:417` 存 `in.s_addr`） |
| 56 | 40 | `char[NAMELEN]` | `username` | 昵称/真实姓名，NAMELEN=40 |
| 96 | 2 | `unsigned short` | `numdays` | 累计登录天数 |
| 98 | 2 | `short` | `mailsize` | 信箱占用（KB），`FH_SYSMAIL` 不计 |
| 100 | 4 | `unsigned int` | `numlogins` | 登录次数 |
| 104 | 4 | `unsigned int` | `numposts` | 发文数 |
| 108 | 4 | —— | （padding） | 为了 8 字节对齐 `stay` 而存在，写回必须留 0 |
| 112 | 8 | `time_t` | `stay` | 累计在线时长（秒） |
| 120 | 4 | `unsigned` | `userlevel` | 权限级别 |
| 124 | 4 | —— | （padding） | 为了 8 字节对齐 `ip` |
| 128 | 8 | `unsigned long` | `ip` | 注册/认证 IP，网络序 |
| 136 | 4 | `unsigned int` | `userdefine` | 用户自定义位（站点自定义语义，Ryst 只透传） |
| 140 | 16 | `char[MD5LEN]` | `passwd` | 口令摘要。`salt==0` 时是 **DES crypt 13 字节**串，否则是 MD5 摘要 |
| 156 | 4 | `int` | `salt` | 0 = DES 老格式；非 0 = MD5 + 该 salt |
| 160 | 8 | `time_t` | `kickout` | 强制下线时间戳，0 表示无 |

`flags[0]` 位（`libythtbbs/user.h:34-42`）：

| 位 | 名 | 语义 |
|---:|---|---|
| 0x1 | `PAGER_FLAG` | 上次会话关闭了分页器 |
| 0x2 | `CLOAK_FLAG` | 上次会话隐身 |
| 0x8 | `NOUSE_FLAG` | 保留 |
| 0x10 | `BRDSORT_FLAG2` | 版面按热度排序 |
| 0x30 | `BRDSORT_MASK` | 排序方式掩码 |
| 0x80 | `CURSOR_FLAG` | 光标模式 |
| 0x200 | `ACTIVE_BOARD` | 启用动态版面 |

## Rust 草案

```rust
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UserRec {
    pub userid: [u8; 14],
    pub flags: [u8; 2],
    pub firstlogin: i64,   // 32 位 ABI 下是 i32：见 UserRec32
    pub lastlogin: i64,
    pub lastlogout: i64,
    pub dieday_inprison_mypic_hasblog: u8,
    pub extralife5: u8,
    pub nouse: [u8; 2],
    pub _pad0: u32,        // 偏移 44..48，ILP32 下不存在
    pub lasthost: u64,     // 高 32 位恒 0；语义是网络序 IPv4
    pub username: [u8; 40],
    pub numdays: u16,
    pub mailsize: i16,
    pub numlogins: u32,
    pub numposts: u32,
    pub _pad1: u32,
    pub stay: i64,
    pub userlevel: u32,
    pub _pad2: u32,
    pub ip: u64,           // 同 lasthost：宽度是 unsigned long，不是 u32
    pub userdefine: u32,
    pub passwd: [u8; 16],
    pub salt: i32,
    pub kickout: i64,
}
```

注意 `lasthost`/`ip` 在 C 里是 8 字节的 `unsigned long` 但只装 32 位 IPv4
（`src/chat.c:678` 还做过 `& 0x0000ffff` 的截取）。Rust 侧用 `u64` 保宽度、
用访问器把它当 `Ipv4Addr` 解释，别改成 `[u8;4]`——那会破坏 `repr(C)` 布局。

## 兼容检查点（M1 golden 测试）

1. 用 C 侧 `insertuserec()` 生成的记录，Rust 读→改一个字段→写回，YTHT `getuser()`
   读到的其它字段必须一字不差（含 padding 与 `nouse`）。
2. 两种 ABI 各造一份 3 条记录的样本，验证按 `filesize` 探测宽度正确，
   并验证错配时给出明确错误而不是乱码。
3. 口令：`salt==0` 的 DES 记录只读不写（新口令一律写 `salt!=0` + Argon2id 旁挂，
   见 AGENTS.md 依赖政策）；测试覆盖「读 DES 记录 → 登录 → 升级为 MD5」这条路径。
