# 开版 / 改版 / 删版（`m_newbrd` / `m_editbrd` / `d_board`）

三个函数分别在 `src/maintain.c:405`、`src/maintain.c:624`、`src/delete.c:28`。
共同点：只动 `.BOARDS`（512 字节定长记录）与两个目录 `boards/<名>`、`vote/<名>`，
不碰文章正文。

## 1. 原版语义

### 开版 `m_newbrd()`

| 顺序 | 动作 | 注释 |
| --- | --- | --- |
| 1 | `valid_brdname()` 校验名称 | 首字符 `isalnum` 或 `_`，其余同；C locale 下只管 ASCII |
| 2 | `new_search_record(BOARDS, …, cmpbnames)` 查重 | 重名直接报「此讨论区已经存在」 |
| 3 | `mkdir` 三段：`boards/<名>`、`vote/<名>`、`ftphome/root/boards/<名>` | 任一失败就 `rmdir` 回滚 |
| 4 | 问分区（`setsecstr`，`etc/boardref` 参考图）、分类 4 字、`limitchar` | `limitchar = atoi(输入)/100` |
| 5 | 一堆 `askyn`：俱乐部/匿名/`cn.bbs` 转信/点对点转信/有人盯/1984 内容检查/政治相关 | `flag` 0x4/0x8/0x10/0x20/0x40/0x80，`flag2` 0x1/0x2 |
| 6 | `board_ctime = board_mtime = time(NULL)` | |
| 7 | 找空槽 `getbnum("")` 则 `substitute_record`，否则 `append_record` | 追加会加长 `.BOARDS` |
| 8 | `reload_boards()` + `update_postboards()` + 放进精华区（`add_grp`） | |

### 改版 `m_editbrd()`

先整屏显示现况（名称/说明/匿名/俱乐部/转信/上限/权限/1984/政治），`askyn` 确认要不要改；
之后每栏「直接回车不修改」（`getdata` 返回空串就跳过）；改名会 `rename` 三处：
`boards/<旧>→<新>`、`boards/.backnumbers/<旧>→<新>`、`vote/<旧>→<新>`，
并同步 `etc/junkboards`、`0Announce/.Search`、精华区目录。

### 删版 `d_board()`

门槛 `PERM_BLEVELS` + 系统密码 → 查版 → `askyn` 确认 → 记 `securityreport`
→ 移除精华区/`etc/junkboards`/`.Search` 条目 → `deltree("boards/<名>")`、
`deltree("vote/<名>")` → **记录改成墓碑**：

```c
memset(&binfo, 0, sizeof(binfo));
strsncpy(binfo.title, " << '<名>'被 <userid> 删除 >>", sizeof(binfo.title));
binfo.level = PERM_SYSOP;
substitute_record(BOARDS, &binfo, sizeof(binfo), bid);
```

`filename` 留在 0 → 版面列表里看不见（`Site::boards()` 过滤 `filename[0] == 0`，
和 `ryst init` 修过的那条空槽 bug 是同一处语义）。**文章随目录一起消失**，没有回收站。

## 2. Ryst 的实现（`crates/ryst-server/src/board_admin.rs`）

| 能力 | 实现 |
| --- | --- |
| `valid_brdname` | 逐字照抄：ASCII 字母/数字/下划线，非空，≤23 字节（`filename[24]` 要留结尾） |
| 开版 | 查重（记录 + 目录残留）→ `mkdir boards/<名>`、`vote/<名>`、空 `.DIR` → 追加一条记录 |
| 改版 | `None` 字段不动；改名先 `rename` 两个目录再写记录；`board_mtime` 刷新 |
| 删版 | `remove_dir_all` 两个目录（不存在也不报错，和 `deltree` 同义）→ 写墓碑（GBK、24 字节内、不切半个汉字） |
| 写入 | 全部走 `BoardTable::save()`（整份覆盖，512 的倍数不变） |

**字段裁剪（有意，不是漏）**：只落 `filename`、`title`、`type[0]`、`limitchar`、
`ANONY_FLAG` 五个。不落的分区树（`secnumber1/sec1/secnumber2/sec2`）、俱乐部三兄弟
（`clubnum`、`CLOSECLUB`、`CLUBLEVEL`）、转信两位（`INNBBSD`/`NJUINN`）、
`IS1984`（内容检查器）、`POLITICAL`——Ryst 没有对应子系统，写 0 或保留原值，
但一个字节都不臆造。`flags` 常量表按 `include/bbs.h:160-178` 逐位抄在
`board_admin::flags` 里，将来接哪一项直接用。

## 3. 站务菜单键位

| 键 | 项 | 原版 |
| --- | --- | --- |
| `7` | 开启新讨论区 | `m_newbrd()` |
| `8` | 修改讨论区资讯 | `m_editbrd()` |
| `9` | 删除讨论区 | `d_board()` |

交互按 Ryst 的「一屏一问」风格重做（原版是多屏 `move()` 硬定位 + `askyn`）：
开版问 6 栏、改版先显示现况再问 6 栏（回车＝不改）、删版一句确认。

**第 6 栏是「显示版名」**：原版没有这一项，是 Ryst 的旁挂扩展——`filename` 必须 ASCII、
`title` 只有 24 字节 GBK，想给版面一个带符号/emoji/长名字的外显名只能另开文件
（`boards/<名>/.ryst-display`，`*.ryst` 旁挂约定，`.BOARDS` 一个字节不动）。
细节见 `docs/records/board-display.md`。

## 4. 实测（真 telnet）

| 场景 | 结果 |
| --- | --- |
| `7` → `Music` / `音乐版` / `b` / `3000` / `n` | 「新讨论区「Music」已建立。」；`.BOARDS` 从 3 条到 4 条，`title` 落 GBK `\xd2\xf4\xc0\xd6\xb0\xe6`，`boards/Music/.DIR` 0 字节，`vote/Music/` 建好 |
| `8` → `Music`，现况屏 | 「现在：名称 Music／中文名 音乐版／分类 b／上限 3000／匿名 否」 |
| 改中文名 `音乐天地`、分类 `t`、上限 `1000`、匿名 `y` | 「讨论区已更新。」；记录里 `type='t'`、`flag=0x8`、`limitchar=10`、`board_mtime` 已刷新 |
| `9` → `Music` → `y` | 「本讨论区已经删除。」；`boards/Music`、`vote/Music` 都不在了；记录变成 `name=``（空）、`title= << 'Music'被 test 删除`、`level=0x4000`（`PERM_SYSOP`） |
| 删不存在的版 | 「不正确的讨论区。」 |

单元测试 4 条钉住这三条路径（`valid_brdname` 边界、开版落盘 + 重名冲突、
改版改名带文章一起搬、删版墓碑 + 24 字节截断不切断汉字）。测试数 282 → 286。

## 5. 没做的

- 精华区（`0Announce/`）与 `etc/junkboards` / `.Search` 的同步：Ryst 没有精华区子系统，
  这三个文件也不读，所以既不改也不建。
- 俱乐部（`clubnum` / `freeclubnum()` / `clubmember_num()` 的「请先清空俱乐部成员」）：
  没有俱乐部界面，不落位。
- `boards/.backnumbers/`：没有回数功能，不建空目录。
- 分区树（`sectree`）：Ryst 的版面列表是平铺的，没有分区这一层。
