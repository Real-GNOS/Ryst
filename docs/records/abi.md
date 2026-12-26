# 探针原始输出（`tools/abi_probe.c`）

字段表的唯一来源。编译方式：在 YTHT 源码树根目录执行

```sh
cc -Ilibythtbbs -o /tmp/abi_probe /path/to/Ryst/tools/abi_probe.c && /tmp/abi_probe
```

探针只 `#include` 三个真实头文件（`article.h` / `user.h` / `board.h`），常量
`IDLEN/NAMELEN/STRLEN/MD5LEN` 抄自 `libythtbbs/ythtbbs.h:5-9` 与 `ythtlib/crypt.h:4`，
并在输出首行回显，漂移会立刻暴露。

## LP64（x86_64，本机实测）

```text
constants: IDLEN=12 NAMELEN=40 STRLEN=80 MD5LEN=16 PASSLEN=32 BMNUM=16
pointer=8 time_t=8 long=8

[userec] sizeof=168 align=8  (.PASSWDS 一条记录)
  0   14   userec       userid
  14  2    userec       flags
  16  8    userec       firstlogin
  24  8    userec       lastlogin
  32  8    userec       lastlogout
  40  1    userec       (bitfield byte)
  41  1    userec       extralife5
  42  2    userec       nouse
  48  8    userec       lasthost
  56  40   userec       username
  96  2    userec       numdays
  98  2    userec       mailsize
  100 4    userec       numlogins
  104 4    userec       numposts
  112 8    userec       stay
  120 4    userec       userlevel
  128 8    userec       ip
  136 4    userec       userdefine
  140 16   userec       passwd
  156 4    userec       salt
  160 8    userec       kickout

[boardheader] sizeof=512 align=4  (.BOARDS 一条记录)
  0   24   boardheader  filename
  24  24   boardheader  title
  48  4    boardheader  clubnum
  52  4    boardheader  level
  56  1    boardheader  flag
  57  1    boardheader  secnumber1
  58  1    boardheader  secnumber2
  59  5    boardheader  type
  64  208  boardheader  bm
  272 64   boardheader  hiretime
  336 4    boardheader  board_ctime
  340 4    boardheader  board_mtime
  344 4    boardheader  sec1
  348 4    boardheader  sec2
  352 1    boardheader  limitchar
  353 1    boardheader  flag2
  354 2    boardheader  nouse
  356 156  boardheader  unused

[fileheader] sizeof=128 align=4  (.DIR 一条记录)
  0   4    fileheader   filetime
  4   4    fileheader   edittime
  8   4    fileheader   thread
  12  4    fileheader   accessed
  16  60   fileheader   title
  76  14   fileheader   owner
  90  2    fileheader   viewtime
  92  1    fileheader   sizebyte
  93  1    fileheader   staravg50
  94  1    fileheader   oldhasvoted
  95  1    fileheader   deltime
  96  2    fileheader   hasvoted
  98  30   fileheader   unused
```

## ILP32（x86_32，手算，未实测）

本机没有 32 位 glibc（`gcc -m32` 缺 `bits/libc-header-start.h`，即没装 multilib），
因此下表是按 LP64 字段序列 + ILP32 规则（`time_t=4`、`long=4`）推出的，**没有实机验证**。
要实测：装 `gcc-multilib` 后用 `cc -m32 -Ilibythtbbs …` 跑同一探针，并与本表比对。

`userec`：`userid 0`、`flags 14`、`firstlogin 16`、`lastlogin 20`、`lastlogout 24`、
位域 `28`、`extralife5 29`、`nouse 30`、`lasthost 32`、`username 36`、`numdays 76`、
`mailsize 78`、`numlogins 80`、`numposts 84`、`stay 88`、`userlevel 92`、`ip 96`、
`userdefine 100`、`passwd 104`、`salt 120`、`kickout 124`，`sizeof = 128`，`align = 4`。

`boardheader` 与 `fileheader` 全部字段都是 4 字节及以下，两种 ABI 下**布局与尺寸完全相同**
（512 / 128），无需分叉。

## 结论

1. 只有 `.PASSWDS` 受 ABI 影响（168 / 128），必须在 `ryst-records` 里做成
   「探测宽度 → 两种布局之一」的联合，而不是单一 `repr(C)`。
2. 其余记录格式稳定，可以放心 `#[repr(C)]` + 编译期 `size_of` 断言。
3. 探针以后要重跑：任何头文件改动、换 fork、或加新记录结构时。
