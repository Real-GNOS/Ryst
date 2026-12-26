# 等级：经验、表现、生命力（`libythtbbs/user.c`）

`ryst-admin/src/level.rs` 照抄原版三个函数。语义全部来自
`libythtbbs/user.c` 的 `cuserexp()` / `cperf()` / `countexp()` / `countperf()` / `countlife()`，
阈值与文案一个字没改（这样老用户的头衔在 Ryst 里和在 YTHT 里一样）。

## 0. 三个数不是一回事

| 数 | 算什么 | 看什么 |
| --- | --- | --- |
| 经验 `exp` | 发文 + 登录 + 注册天数 + 停留小时 | 头衔、部分权限门槛 |
| 表现 `perf` | 人均发文 + 日均登录，×10 | 评语（「优等生」「机器人！」） |
| 生命力 `life` | 距上次登录多久，折成还能活几天 | 长期不登录被删号 |

## 1. 经验

```c
int countexp(struct userec *urec)
{
	int exp;

	if (!strcmp(urec->userid, "guest"))
		return -9999;
	exp = urec->numposts + urec->numlogins / 5
	    + (time(0) - urec->firstlogin) / 86400
	    + urec->stay / 3600;
	return exp > 0 ? exp : 0;
}
```

四项相加，全整数运算：发文数、**登录数 / 5**（C 截断，`numlogins = 4` 只算 0）、
注册天数、在线小时数（`stay` 单位是秒）。游客直接 `-9999`，负数归 0。

```c
char *cuserexp(int exp)
{
	if (exp == -9999) return "没等级";
	if (exp <= 100)  return "新手上路";
	if (exp <= 450)  return "一般站友";
	if (exp <= 850)  return "中级站友";
	if (exp <= 1500) return "高级站友";
	if (exp <= 2500) return "老站友";
	if (exp <= 3000) return "长老级";
	if (exp <= 5000) return "本站元老";
	return "开国大老";
}
```

边界是 `<=`（`exp == 100` 仍是「新手上路」），且 `-9999` 优先判——所以 `NO_LEVEL = -9999`
是这个表里的合法取值，不是"异常"。

| 经验 | `ExpLevel` | Fluent id | 中文 |
| --- | --- | --- | --- |
| `-9999` | `None` | `level-exp-none` | 没等级 |
| `<= 100` | `Newbie` | `level-exp-newbie` | 新手上路 |
| `<= 450` | `Ordinary` | `level-exp-ordinary` | 一般站友 |
| `<= 850` | `Intermediate` | `level-exp-intermediate` | 中级站友 |
| `<= 1500` | `Senior` | `level-exp-senior` | 高级站友 |
| `<= 2500` | `Veteran` | `level-exp-veteran` | 老站友 |
| `<= 3000` | `Elder` | `level-exp-elder` | 长老级 |
| `<= 5000` | `Founder` | `level-exp-founder` | 本站元老 |
| `> 5000` | `Legend` | `level-exp-legend` | 开国大老 |

## 2. 表现

```c
int countperf(struct userec *urec)
{
	int perf;
	int reg_days;

	if (!strcmp(urec->userid, "guest"))
		return -9999;
	reg_days = (time(0) - urec->firstlogin) / 86400 + 1;
	perf = ((float) urec->numposts / (float) urec->numlogins +
		(float) urec->numlogins / (float) reg_days) * 10;
	return perf > 0 ? perf : 0;
}
```

**这里真是浮点**：`(人均发文 + 日均登录) * 10`，算完赋给 `int` 是截断（不是四舍五入）。
`reg_days` 加 1，所以注册当天不是除零。原版对 `numlogins == 0` 没有防护
（`0.0/0.0` → `nan` → 转 `int` 未定义），Ryst 补成返回 `0`。

```c
char *cperf(int perf)
{
	if (perf == -9999) return "没等级";
	if (perf <= 5)   return "赶快加油";
	if (perf <= 12)  return "努力中";
	if (perf <= 35)  return "还不错";
	if (perf <= 50)  return "很好";
	if (perf <= 90)  return "优等生";
	if (perf <= 140) return "太优秀了";
	if (perf <= 200) return "本站支柱";
	if (perf <= 500) return "神～～";
	return "机器人！";
}
```

`> 500` 是「机器人！」——原版用来嘲弄发帖机器，保留原意，别改成褒义词。

| 表现 | `PerfLevel` | Fluent id | 中文 |
| --- | --- | --- | --- |
| `-9999` | `None` | `level-perf-none` | 没等级 |
| `<= 5` | `HurryUp` | `level-perf-hurry-up` | 赶快加油 |
| `<= 12` | `Trying` | `level-perf-trying` | 努力中 |
| `<= 35` | `Decent` | `level-perf-decent` | 还不错 |
| `<= 50` | `Good` | `level-perf-good` | 很好 |
| `<= 90` | `Honours` | `level-perf-honours` | 优等生 |
| `<= 140` | `Excellent` | `level-perf-excellent` | 太优秀了 |
| `<= 200` | `Pillar` | `level-perf-pillar` | 本站支柱 |
| `<= 500` | `Deity` | `level-perf-deity` | 神～～ |
| `> 500` | `Robot` | `level-perf-robot` | 机器人！ |

## 3. 生命力

```c
int countlife(struct userec *urec)
{
	int value;

	if ((urec->userlevel & PERM_XEMPT) || strcmp(urec->userid, "guest") == 0)
		return 999;
	value = (time(0) - urec->lastlogin) / 60;	/* min */
	if (urec->numlogins <= 3) {
		if ((urec->userlevel & PERM_LOGINOK))
			return (30 * 1440 - value) / 1440;
		return (15 * 1440 - value) / 1440;
	}
	if (!(urec->userlevel & PERM_LOGINOK))
		return (30 * 1440 - value) / 1440;
	value = (120 * 1440 - value) / 1440 +
	    min(urec->numdays, (unsigned short) 800) + urec->extralife5 * 5;
	return min(value, 998);
}
```

读法，按判断顺序：

1. 有免死金牌（`PERM_XEMPT`）或是游客 → `999`（不死）。
2. `value` 单位是**分钟**，且是 `now - lastlogin`——**距上次登录多久**，不是"这次停留多久"。
3. 登录不超过 3 次：有 `PERM_LOGINOK` 给 30 天额度扣，没有给 15 天额度扣。
4. 登录超过 3 次但**没有** `PERM_LOGINOK`：还是 30 天额度。
5. 其余：`(120*1440 - minutes)/1440 + min(numdays, 800) + extralife5 * 5`，封 998。

`days` 列（`numdays`）是累计在线天数，`extralife5` 是管理员额外发的小命（每单位 5 天）。

Ryst 在最后一步用 `clamp(0, 998)` 而不是 `min(value, 998)`：原版在 `lastlogin` 为 0
（从没登录过）时会算出负数并原样返回，这里夹到 0。这是唯一一处**有意的**偏差。

整数除法让 `minutes` 在 `1..1439` 时少扣一天——原版行为，**不是 bug**，别"修"成浮点。
`min(value, 998)` 也让"满血"是 998，而 999 只属于不死账号。

## 4. 会话接线

登录成功时算一次经验头衔，时间取 `time::OffsetDateTime::now_utc().unix_timestamp()`：

```rust
level: ryst_admin::exp_level(ryst_admin::exp(&record, now)),
```

存进 `SessionUser::level`，欢迎行 `login-welcome` 多一个 `{ $level }` 占位：

```
欢迎，test（新手上路）。
```

**等级只在登录那一刻定**（原版也是登录时打印一次），会话内发帖不重算。

## 5. 测试

`crates/ryst-admin/src/level.rs` 8 个单测把边界两两钉死（`100/101`、`450/451` …
`5000/5001`，`5/6`、`12/13` … `500/501`），外加 `countexp` 四项相加、
`countperf` 浮点截断、`countlife` 四档 + 封 998 + 游客 `999`。

踩过的坑：

- `userlevel` 要用 `u32` 存。`PERM_XEMPT` 是 bit **31**，写成 `1i32 << 31` 会溢出成负数。
- 黄金快照含欢迎行，等级依赖 `now`。所以测试 fixture 把 `firstlogin`/`lastlogin`
  设成"现在"：注册天数 0、经验落在 `<= 100`，头衔恒「新手上路」，快照不随日期漂。

## 6. 相关

- 权限位：`docs/records/perms.md`
- `userec` 字节布局：`docs/records/passwds.md`（168 B）
