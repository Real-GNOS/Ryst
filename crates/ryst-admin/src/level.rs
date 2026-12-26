//! 等级：经验、表现、生命力。逐字照抄 `libythtbbs/user.c`。
//!
//! 原版是三个独立的东西，别混：
//!
//! | 函数 | 含义 | 决定什么 |
//! | --- | --- | --- |
//! | `countexp()` → `cuserexp()` | 经验值 | 头衔（新手上路…开国大老） |
//! | `countperf()` → `cperf()` | 表现值 | 评语（赶快加油…机器人！） |
//! | `countlife()` | 生命力 | 多久不登录会被删号 |
//!
//! 注意 `userlevel` **不是**等级——那是权限位（见 [`super::perms`]）。
//!
//! 头衔与评语是**站点文案**，所以这里只返回枚举，文案在 Fluent 里
//! （`level-exp-*` / `level-perf-*`），代码里不出现面向用户的字面量。

use ryst_records::passwd::UserRec;

use super::perms::{PERM_LOGINOK, PERM_XEMPT};

/// 一天的秒数。
const DAY: i64 = 86_400;
/// 一小时的秒数。
const HOUR: i64 = 3_600;

/// `countexp()` 的返回值 `-9999` 表示"没等级"（游客）。
pub const NO_LEVEL: i32 = -9999;

/// 经验头衔。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum ExpLevel {
    /// 游客 / `-9999`。
    #[default]
    None,
    /// `<= 100` 新手上路。
    Newbie,
    /// `<= 450` 一般站友。
    Ordinary,
    /// `<= 850` 中级站友。
    Intermediate,
    /// `<= 1500` 高级站友。
    Senior,
    /// `<= 2500` 老站友。
    Veteran,
    /// `<= 3000` 长老级。
    Elder,
    /// `<= 5000` 本站元老。
    Founder,
    /// 其余 开国大老。
    Legend,
}

impl ExpLevel {
    /// 给 Fluent 用的 id（`locales/*/ryst.ftl` 里必须有同名条目）。
    #[must_use]
    pub const fn fluent_id(self) -> &'static str {
        match self {
            Self::None => "level-exp-none",
            Self::Newbie => "level-exp-newbie",
            Self::Ordinary => "level-exp-ordinary",
            Self::Intermediate => "level-exp-intermediate",
            Self::Senior => "level-exp-senior",
            Self::Veteran => "level-exp-veteran",
            Self::Elder => "level-exp-elder",
            Self::Founder => "level-exp-founder",
            Self::Legend => "level-exp-legend",
        }
    }
}

/// 表现评语。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum PerfLevel {
    /// 游客 / `-9999`。
    #[default]
    None,
    /// `<= 5` 赶快加油。
    HurryUp,
    /// `<= 12` 努力中。
    Trying,
    /// `<= 35` 还不错。
    Decent,
    /// `<= 50` 很好。
    Good,
    /// `<= 90` 优等生。
    Honours,
    /// `<= 140` 太优秀了。
    Excellent,
    /// `<= 200` 本站支柱。
    Pillar,
    /// `<= 500` 神～～。
    Deity,
    /// 其余 机器人！。
    Robot,
}

impl PerfLevel {
    /// 给 Fluent 用的 id。
    #[must_use]
    pub const fn fluent_id(self) -> &'static str {
        match self {
            Self::None => "level-perf-none",
            Self::HurryUp => "level-perf-hurry-up",
            Self::Trying => "level-perf-trying",
            Self::Decent => "level-perf-decent",
            Self::Good => "level-perf-good",
            Self::Honours => "level-perf-honours",
            Self::Excellent => "level-perf-excellent",
            Self::Pillar => "level-perf-pillar",
            Self::Deity => "level-perf-deity",
            Self::Robot => "level-perf-robot",
        }
    }
}

/// `countexp()`：`numposts + numlogins/5 + 注册天数 + 在线小时数`。
///
/// `now` 是 Unix 秒（原版用 `time(0)`）。传进来而不是内部取时间，才能写确定性的测试。
#[must_use]
pub fn exp(record: &UserRec, now: i64) -> i32 {
    if is_guest(record) {
        return NO_LEVEL;
    }
    let posts = i64::from(record.numposts);
    let logins = i64::from(record.numlogins);
    let days = (now - record.firstlogin) / DAY;
    let hours = record.stay / HOUR;
    // 原版是 `int` 运算，溢出会截；这里先算 i64 再夹到 i32。
    let total = posts + logins / 5 + days + hours;
    i32::try_from(total.max(0)).unwrap_or(i32::MAX)
}

/// `cuserexp()`：经验 → 头衔。边界是 `<=`，且 `-9999` 优先。
#[must_use]
pub fn exp_level(value: i32) -> ExpLevel {
    if value == NO_LEVEL {
        return ExpLevel::None;
    }
    match value {
        i32::MIN..=100 => ExpLevel::Newbie,
        101..=450 => ExpLevel::Ordinary,
        451..=850 => ExpLevel::Intermediate,
        851..=1500 => ExpLevel::Senior,
        1501..=2500 => ExpLevel::Veteran,
        2501..=3000 => ExpLevel::Elder,
        3001..=5000 => ExpLevel::Founder,
        _ => ExpLevel::Legend,
    }
}

/// `countperf()`：`(人均发文 + 日均登录) × 10`。
///
/// 原版是浮点算完直接赋给 `int`（截断，不是四舍五入），这里照抄。
#[must_use]
pub fn perf(record: &UserRec, now: i64) -> i32 {
    if is_guest(record) {
        return NO_LEVEL;
    }
    let reg_days = (now - record.firstlogin) / DAY + 1;
    if record.numlogins == 0 || reg_days <= 0 {
        return 0;
    }
    let posts = f64::from(record.numposts);
    let logins = f64::from(record.numlogins);
    let days = f64::from(i32::try_from(reg_days).unwrap_or(i32::MAX));
    let value = (posts / logins + logins / days) * 10.0;
    let truncated = value as i32;
    truncated.max(0)
}

/// `cperf()`：表现值 → 评语。
#[must_use]
pub fn perf_level(value: i32) -> PerfLevel {
    if value == NO_LEVEL {
        return PerfLevel::None;
    }
    match value {
        i32::MIN..=5 => PerfLevel::HurryUp,
        6..=12 => PerfLevel::Trying,
        13..=35 => PerfLevel::Decent,
        36..=50 => PerfLevel::Good,
        51..=90 => PerfLevel::Honours,
        91..=140 => PerfLevel::Excellent,
        141..=200 => PerfLevel::Pillar,
        201..=500 => PerfLevel::Deity,
        _ => PerfLevel::Robot,
    }
}

/// `countlife()`：生命力，单位是"天"。
///
/// 原版的整数除法顺序要原样保留——`(120 * 1440 - value) / 1440` 里 `value` 是
/// **分钟**，和 `1440`（一天的分钟数）混着用；这看起来像原版 bug，但它是既成行为，
/// 改了老站就会看到不一样的生命力。这里照抄并在 `docs/records/level.md` 里写明。
#[must_use]
pub fn life(record: &UserRec, now: i64) -> i32 {
    // 有 `PERM_XEMPT` 的人不会被删号，直接给满。
    if record.userlevel & PERM_XEMPT != 0 || is_guest(record) {
        return 999;
    }
    let minutes = (now - record.lastlogin) / 60;
    if record.numlogins <= 3 {
        if record.userlevel & PERM_LOGINOK != 0 {
            return i32::try_from((30 * 1440 - minutes) / 1440).unwrap_or(0);
        }
        return i32::try_from((15 * 1440 - minutes) / 1440).unwrap_or(0);
    }
    if record.userlevel & PERM_LOGINOK == 0 {
        return i32::try_from((30 * 1440 - minutes) / 1440).unwrap_or(0);
    }
    let base = (120 * 1440 - minutes) / 1440;
    let days = i64::from(record.numdays.min(800));
    let extra = i64::from(record.extralife5) * 5;
    let total = base + days + extra;
    i32::try_from(total.clamp(0, 998)).unwrap_or(998)
}

/// 原版处处用 `strcmp(userid, "guest") == 0` 判游客。
fn is_guest(record: &UserRec) -> bool {
    record.userid.as_bytes() == b"guest"
}

#[cfg(test)]
mod tests {
    use super::*;
    use ryst_records::StrField;

    const NOW: i64 = 1_700_000_000;

    fn rec() -> UserRec {
        UserRec {
            userid: StrField::new(b"test"),
            firstlogin: NOW - 100 * DAY,
            lastlogin: NOW - 60 * 60,
            numlogins: 200,
            numposts: 300,
            stay: 500 * HOUR,
            userlevel: PERM_LOGINOK,
            numdays: 100,
            ..UserRec::default()
        }
    }

    fn guest() -> UserRec {
        UserRec {
            userid: StrField::new(b"guest"),
            ..UserRec::default()
        }
    }

    #[test]
    fn guest_has_no_level() {
        assert_eq!(exp(&guest(), NOW), NO_LEVEL);
        assert_eq!(perf(&guest(), NOW), NO_LEVEL);
        assert_eq!(life(&guest(), NOW), 999);
        assert_eq!(exp_level(NO_LEVEL), ExpLevel::None);
        assert_eq!(perf_level(NO_LEVEL), PerfLevel::None);
        assert_eq!(exp_level(NO_LEVEL).fluent_id(), "level-exp-none");
    }

    #[test]
    fn exp_is_posts_plus_logins_over_five_plus_days_plus_hours() {
        // 300 + 200/5 + 100 + 500 = 940
        assert_eq!(exp(&rec(), NOW), 940);
        assert_eq!(exp_level(940), ExpLevel::Senior);
    }

    #[test]
    fn exp_boundaries_are_inclusive() {
        assert_eq!(exp_level(0), ExpLevel::Newbie);
        assert_eq!(exp_level(100), ExpLevel::Newbie);
        assert_eq!(exp_level(101), ExpLevel::Ordinary);
        assert_eq!(exp_level(450), ExpLevel::Ordinary);
        assert_eq!(exp_level(451), ExpLevel::Intermediate);
        assert_eq!(exp_level(850), ExpLevel::Intermediate);
        assert_eq!(exp_level(851), ExpLevel::Senior);
        assert_eq!(exp_level(1500), ExpLevel::Senior);
        assert_eq!(exp_level(1501), ExpLevel::Veteran);
        assert_eq!(exp_level(2500), ExpLevel::Veteran);
        assert_eq!(exp_level(2501), ExpLevel::Elder);
        assert_eq!(exp_level(3000), ExpLevel::Elder);
        assert_eq!(exp_level(3001), ExpLevel::Founder);
        assert_eq!(exp_level(5000), ExpLevel::Founder);
        assert_eq!(exp_level(5001), ExpLevel::Legend);
    }

    #[test]
    fn perf_truncates_like_c() {
        // (300/200 + 200/101) * 10 = (1.5 + 1.98) * 10 = 34.8 → 34
        assert_eq!(perf(&rec(), NOW), 34);
        assert_eq!(perf_level(34), PerfLevel::Decent);
    }

    #[test]
    fn perf_boundaries_are_inclusive() {
        assert_eq!(perf_level(5), PerfLevel::HurryUp);
        assert_eq!(perf_level(6), PerfLevel::Trying);
        assert_eq!(perf_level(12), PerfLevel::Trying);
        assert_eq!(perf_level(13), PerfLevel::Decent);
        assert_eq!(perf_level(35), PerfLevel::Decent);
        assert_eq!(perf_level(36), PerfLevel::Good);
        assert_eq!(perf_level(50), PerfLevel::Good);
        assert_eq!(perf_level(51), PerfLevel::Honours);
        assert_eq!(perf_level(90), PerfLevel::Honours);
        assert_eq!(perf_level(91), PerfLevel::Excellent);
        assert_eq!(perf_level(140), PerfLevel::Excellent);
        assert_eq!(perf_level(141), PerfLevel::Pillar);
        assert_eq!(perf_level(200), PerfLevel::Pillar);
        assert_eq!(perf_level(201), PerfLevel::Deity);
        assert_eq!(perf_level(500), PerfLevel::Deity);
        assert_eq!(perf_level(501), PerfLevel::Robot);
    }

    #[test]
    fn life_for_regular_user() {
        // 120 天基数 - 1 分钟 + 100 天累计 + 0
        let value = life(&rec(), NOW);
        assert_eq!(value, 219); // 119 + 100
    }

    #[test]
    fn life_is_capped_and_never_negative() {
        let mut old = rec();
        old.numdays = 5000;
        old.lastlogin = NOW - 400 * DAY;
        let value = life(&old, NOW);
        assert!((0..=998).contains(&value));

        let mut fresh = rec();
        fresh.extralife5 = 200;
        assert!(life(&fresh, NOW) <= 998);
    }

    #[test]
    fn xempt_gets_full_life() {
        let mut exempt = rec();
        exempt.userlevel |= PERM_XEMPT;
        assert_eq!(life(&exempt, NOW), 999);
    }
}
