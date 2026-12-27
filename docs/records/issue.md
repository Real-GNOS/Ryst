# 进站画面 `etc/issue`

原版登录屏第一件事不是画 banner，而是放站点自己的公告：`src/main.c` 的
`login_query()` 开头

```c
if (bbsinfo.utmpshm->activeuser >= MAXACTIVERUN) {
    ansimore("etc/loginfull", NA);   // 站满了
    ...
}
fill_shmfile(5, "etc/endline", getBBSKey(ENDLINE_SHM));
ansimore2("etc/issue", NA, 0, 20);
move(t_lines - 4, 0);
prints("\033[1;32m欢迎光临\033[1;33m %s\033[32m ", MY_BBS_NAME);
... 目前上站人数 / 总用户 / 系统持续运行 / 最高人数记录 ...
prints("试用请输入 'guest', 注册请输入 'new' ...");
```

## 1. `ansimore2` 的语义

```c
int ansimore2(char *filename, int promptend, int row, int numlines)
{
    int ch;
    if (numlines) ch = mmap_show(filename, row, numlines);  // 定行数，不翻页
    else          ch = mmap_more(filename, 1, NULL, NULL);  // 整屏翻页器
    if (promptend) pressanykey();
    return ch;
}
```

`mmap_show()` → `mem_show()`：

```c
mem_show(char *ptr, int size, int row, int numlines, char *fn)
{
    init_MemMoreLines(&l, ptr, size);
    move(row, 0);
    clrtobot();
    prints("\033[m");
    for (i = 0; i < t_lines - 1 - row && i < numlines; i++) {
        mem_printline(l.curr, l.currlen, fn, l.currty, ptr);
        if (next_MemMoreLines(&l) < 0) break;
    }
}
```

所以 `etc/issue` 是：**从第 `row`(0) 行起、最多 `numlines`(20) 行、清到屏底、不翻页、不等键**。
之后 `move(t_lines - 4, 0)` 在 24 行终端的第 20 行开始打状态块（4 行），最后一行问帐号。

Ryst 没有「上站人数 / 系统持续运行 / 最高人数」这套共享内存统计（`utmpshm`），
那 4 行状态块由 i18n 的登录提示代替：末行固定是「输入代号登录，直接回车＝游客，
输入 new 注册」，后面直接读代号。

## 2. Ryst 的组装顺序

`crates/ryst-server/src/session.rs` 的 `run_session`，自顶向下：

| 位置 | 内容 | 来源 |
| --- | --- | --- |
| 0 .. N-1 | `etc/issue`（最多 20 行，`rows - 2` 封顶） | `<bbshome>/etc/issue` |
| 接着 | banner | `/etc/ryst/banner`，缺了就 i18n 兜底 |
| 末行（`rows - 1`） | 登录提示 | i18n `banner-anykey` |

- banner 只能填到倒数第二行为止，**提示必须落在最后一行**——`Conn::draw` 把光标
  定位到「最后一个有内容的行」末尾，提示不在末行的话输入就会接在 banner 后面。
- `etc/issue` 占满 20 行时，banner 只剩 3 行（24 行终端：0..19 issue，20..22 banner，
  23 提示）。
- `etc/issue` 缺失或为空：整屏退回 banner（跟没有这个功能时一模一样）。

## 3. 编码

老站搬过来的 `etc/issue` 是 GBK。用 `ryst_server::decode_site_text()`：UTF-8 优先、
失败按 GBK，**不 trim**（画面文件的段落空行靠原样换行）。

不用 `String::from_utf8_lossy`（整屏中文变 `��`），也不用
`ryst_board::decode_text`（它 trim 行尾与文末换行）。

## 4. 折行的刻意差异

原版 `mem_printline()` 的默认分支是 `outns(ptr, len); outns("\n", 1);`——整行原样吐出去，
超过 80 列靠终端自己折。折出来的行会盖住下面那 4 行状态块，原版就是这样。

Ryst 是 cell 模型：先按 `cols` 用 `ryst_tui::wrap_cells` 把源行折成**屏行**，再截到
`numlines`。所以 21 个汉字（42 列）在 80 列屏上是 1 行、在 20 列屏上是 3 行，
永远不会溢出去顶掉提示行。

## 5. 实测（2026-12-27，GNU telnet）

`ryst init` 现在会写一份 `etc/issue`，实测登录屏：

```
 0 |   Ryst 站务公告
 1 |   本站为 Ryst 的测试站，请遵守站规。
 2 |   试用请输入 guest，注册请输入 new。
 4 |   Ryst
 6 |   欢迎光临。
23 | 输入代号登录，直接回车＝游客，输入 new 注册        用户名（直接回车＝游客）：
```

把 `etc/issue` 改成 25 行、**不重启服务**再连：

```
 0 | 公告第 1 行
...
19 | 公告第 20 行          <- 21..25 行不再显示（原版 20 行上限）
21 |   Ryst               <- banner 挤到剩余空间
23 | 输入代号登录，直接回车＝游客，输入 new 注册
```

`etc/issue` 是每次连接现读的，改完不用重启——跟原版 `mmap_show` 一样。

## 6. 测试

- `crates/ryst-server/src/issue.rs` 单测：缺文件/空文件返回 `None`、GBK 解码、
  30 行截到 20 行、超宽行按 cell 宽度折行；
- `crates/ryst-server/tests/session.rs::etc_issue_shows_on_the_login_screen`：
  fixture 写 GBK `etc/issue` → 登录屏能读到公告、提示仍在末行、登录照常。
