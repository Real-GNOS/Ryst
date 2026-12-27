//! 登录屏的状态块（`main.c` 的 `login_query()`）+ 可选的 PostgreSQL 旁路统计。
//!
//! 原版在 `etc/issue` 下面打三行：
//!
//! ```c
//! prints("\033[1;32m欢迎光临\033[1;33m %s\033[32m ", MY_BBS_NAME);
//! prints("目前上站人数 [\033[36m%d/%d\033[32m] WWW匿名[\033[36m%d\033[32m] "
//!        "总用户[\033[36m%d\033[32m]\n", ...activeuser, MAXACTIVERUN, wwwguestnum, usersum());
//! prints("系统持续运行 [\033[36m%d天%d小时%d分钟\033[32m] ", n/(3600*24), n%(3600*24)/3600, n%3600/60);
//! prints("最高人数记录 [\033[36m%d\033[32m] ", maxuser);
//! prints("本日最高人数 [\033[36m%d\033[32m]\n", maxtoday);
//! ```
//!
//! 这些数在 YTHT 里来自共享内存 `utmpshm`（`activeuser`/`maxuser`/`maxtoday`）
//! 和 `usersum()`。Ryst 是单进程，在线数直接数 `Talks`，其余是进程内计数。
//!
//! 原版重启就把「最高人数记录」丢了（共享内存没了）。Ryst 给一个**可选**的
//! PostgreSQL 旁路：配了 `database_url` 就把会话与每日峰值写过去，启动时读回历史最高。
//! **磁盘契约不动**：`.PASSWDS`/`.BOARDS`/`.DIR` 仍是唯一权威，pg 只做统计，
//! 连不上就是少一行数字，BBS 照常跑。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc;

/// 进程内计数（原版 `utmpshm` 里那几个字段）。
#[derive(Clone, Debug)]
pub struct Stats {
    /// 服务启动时刻。
    started_at: i64,
    /// 进程内最高在线（含历史基线）。
    max_user: usize,
    /// 本日最高在线。
    max_today: usize,
    /// 本日（`now / 86400`，UTC 日界）。
    day: i64,
}

impl Stats {
    /// 从「历史最高」（pg 里读回来的）起算。
    #[must_use]
    pub fn new(now: i64, history_max: usize) -> Self {
        Self {
            started_at: now,
            max_user: history_max,
            max_today: 0,
            day: now.div_euclid(86_400),
        }
    }

    /// 记一次在线数：跨日就重置本日最高。
    pub fn observe(&mut self, active: usize, now: i64) {
        let day = now.div_euclid(86_400);
        if day != self.day {
            self.day = day;
            self.max_today = 0;
        }
        self.max_user = self.max_user.max(active);
        self.max_today = self.max_today.max(active);
    }

    /// 服务已运行秒数。
    #[must_use]
    pub fn uptime(&self, now: i64) -> i64 {
        (now - self.started_at).max(0)
    }

    /// 进程内最高在线。
    #[must_use]
    pub fn max_user(&self) -> usize {
        self.max_user
    }

    /// 本日最高在线。
    #[must_use]
    pub fn max_today(&self) -> usize {
        self.max_today
    }
}

/// 画状态块要用的一个快照。
pub struct Snapshot<'a> {
    /// 站点名（`MY_BBS_NAME`）。
    pub site: &'a str,
    /// 当前在线（含本次连接）。
    pub active: usize,
    /// 上限（原版 `MAXACTIVERUN`）。
    pub max_active: usize,
    /// `.PASSWDS` 记录数（原版 `usersum()`）。
    pub users: usize,
    /// 现在。
    pub now: i64,
}

/// 状态块的两行（第三行「试用/注册」提示由登录屏末行负责，不在这里重复）。
#[must_use]
pub fn status_lines(
    text: &crate::session::SessionText,
    stats: &Stats,
    at: &Snapshot<'_>,
) -> Vec<String> {
    let uptime = stats.uptime(at.now);
    let active = at.active.to_string();
    let max_active = at.max_active.to_string();
    let users = at.users.to_string();
    let days = (uptime / 86_400).to_string();
    let hours = (uptime % 86_400 / 3_600).to_string();
    let minutes = (uptime % 3_600 / 60).to_string();
    let max = stats.max_user().to_string();
    let today = stats.max_today().to_string();
    vec![
        text.fill(
            &text.login_stat_online,
            &[
                ("site", at.site),
                ("now", &active),
                ("max", &max_active),
                ("users", &users),
            ],
        ),
        text.fill(
            &text.login_stat_uptime,
            &[
                ("days", &days),
                ("hours", &hours),
                ("minutes", &minutes),
                ("max", &max),
                ("today", &today),
            ],
        ),
    ]
}

/// 一条要写进 pg 的事件。
#[derive(Clone, Debug)]
pub enum Event {
    /// 登录成功。
    Login {
        /// 代号。
        userid: String,
        /// 来源地址。
        host: String,
        /// 时刻。
        now: i64,
    },
    /// 退站。
    Logout {
        /// 代号。
        userid: String,
        /// 时刻。
        now: i64,
    },
    /// 每日峰值快照（一小时一次，或退站时顺手写）。
    Day {
        /// 日（`now / 86400`）。
        day: i64,
        /// 最高在线。
        max_user: i32,
        /// 本日最高。
        max_today: i32,
        /// 当前在线。
        active: i32,
        /// 总用户。
        total: i64,
    },
}

/// PostgreSQL 旁路。
///
/// 连接失败不影响 BBS：`Pg` 变成一个吞事件的空壳，只在启动时打一行警告。
#[derive(Clone)]
pub struct Pg {
    tx: Option<mpsc::UnboundedSender<Event>>,
    enabled: Arc<AtomicBool>,
}

impl Pg {
    /// 没配 `database_url` 的空实现（所有 `send` 都是空操作）。
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            tx: None,
            enabled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 是否真的连上了。
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// 投一条事件；后台任务已经放弃时静默丢弃。
    pub fn send(&self, event: Event) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(event);
        }
    }

    /// 连库、建表、读回历史最高在线。
    ///
    /// 返回 `(Pg, 历史最高, 警告)`：连不上时 `Pg` 为空壳、最高为 0、警告是要打给站务看的那句。
    pub async fn connect(url: &str, timeout: std::time::Duration) -> (Self, usize, Option<String>) {
        let config: tokio_postgres::Config = match url.parse() {
            Ok(config) => config,
            Err(error) => {
                return (
                    Self::disabled(),
                    0,
                    Some(format!("database_url 解析失败：{error}")),
                );
            }
        };
        let attempt = tokio::time::timeout(timeout, config.connect(tokio_postgres::NoTls)).await;
        let (client, connection) = match attempt {
            Ok(Ok(pair)) => pair,
            Ok(Err(error)) => {
                return (
                    Self::disabled(),
                    0,
                    Some(format!(
                        "PostgreSQL 连不上（{error}），统计退化为进程内计数"
                    )),
                );
            }
            Err(_) => {
                return (
                    Self::disabled(),
                    0,
                    Some("PostgreSQL 连接超时，统计退化为进程内计数".to_owned()),
                );
            }
        };
        let warning = match prepare(&client).await {
            Ok(history) => {
                tokio::spawn(async move {
                    if let Err(error) = connection.await {
                        eprintln!("ryst: PostgreSQL 连接断了：{error}（统计停止上报）");
                    }
                });
                let (tx, rx) = mpsc::unbounded_channel();
                let enabled = Arc::new(AtomicBool::new(true));
                let flag = Arc::clone(&enabled);
                tokio::spawn(writer(client, rx, flag));
                return (
                    Self {
                        tx: Some(tx),
                        enabled,
                    },
                    history,
                    None,
                );
            }
            Err(error) => Some(format!("PostgreSQL 建表失败（{error}），统计只留在内存里")),
        };
        (Self::disabled(), 0, warning)
    }
}

/// 建表 + 读历史最高。
async fn prepare(client: &tokio_postgres::Client) -> Result<usize, tokio_postgres::Error> {
    client
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS ryst_session (
                 id BIGSERIAL PRIMARY KEY,
                 userid TEXT NOT NULL,
                 host TEXT,
                 login_at BIGINT NOT NULL,
                 logout_at BIGINT
             );
             CREATE INDEX IF NOT EXISTS ryst_session_login_at ON ryst_session (login_at);
             CREATE TABLE IF NOT EXISTS ryst_daystat (
                 day BIGINT PRIMARY KEY,
                 max_user INT NOT NULL,
                 max_today INT NOT NULL,
                 active INT NOT NULL,
                 total_users BIGINT NOT NULL,
                 updated_at BIGINT NOT NULL
             );",
        )
        .await?;
    let row = client
        .query_one("SELECT COALESCE(MAX(max_user), 0) FROM ryst_daystat", &[])
        .await?;
    let history: i32 = row.get(0);
    Ok(usize::try_from(history).unwrap_or(0))
}

/// 后台写手：一条事件一条语句；第一次失败就打一行警告并停掉，绝不影响会话。
async fn writer(
    client: tokio_postgres::Client,
    mut rx: mpsc::UnboundedReceiver<Event>,
    enabled: Arc<AtomicBool>,
) {
    while let Some(event) = rx.recv().await {
        let result = match event {
            Event::Login { userid, host, now } => {
                client
                    .execute(
                        "INSERT INTO ryst_session (userid, host, login_at) VALUES ($1, $2, $3)",
                        &[&userid, &host, &now],
                    )
                    .await
                    .map(|_| ())
            }
            Event::Logout { userid, now } => {
                client
                    .execute(
                        "UPDATE ryst_session SET logout_at = $2
                         WHERE id = (SELECT id FROM ryst_session
                                     WHERE userid = $1 AND logout_at IS NULL
                                     ORDER BY login_at DESC LIMIT 1)",
                        &[&userid, &now],
                    )
                    .await
                    .map(|_| ())
            }
            Event::Day {
                day,
                max_user,
                max_today,
                active,
                total,
            } => {
                client
                    .execute(
                        "INSERT INTO ryst_daystat (day, max_user, max_today, active, total_users, updated_at)
                         VALUES ($1, $2, $3, $4, $5, $6)
                         ON CONFLICT (day) DO UPDATE SET
                             max_user = GREATEST(ryst_daystat.max_user, EXCLUDED.max_user),
                             max_today = GREATEST(ryst_daystat.max_today, EXCLUDED.max_today),
                             active = EXCLUDED.active,
                             total_users = EXCLUDED.total_users,
                             updated_at = EXCLUDED.updated_at",
                        &[
                            &day,
                            &max_user,
                            &max_today,
                            &active,
                            &total,
                            &time::OffsetDateTime::now_utc().unix_timestamp(),
                        ],
                    )
                    .await
                    .map(|_| ())
            }
        };
        if let Err(error) = result {
            eprintln!("ryst: PostgreSQL 写入失败：{error}（统计停止上报，BBS 不受影响）");
            enabled.store(false, Ordering::Relaxed);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_track_peaks_and_reset_daily() {
        let mut stats = Stats::new(0, 5);
        stats.observe(3, 10);
        assert_eq!(stats.max_user(), 5, "历史最高不能被更小的值压下去");
        stats.observe(9, 11);
        assert_eq!(stats.max_user(), 9);
        assert_eq!(stats.max_today(), 9);
        // 跨日：本日最高归零，进程内最高保留。
        stats.observe(2, 86_400 + 5);
        assert_eq!(stats.max_today(), 2);
        assert_eq!(stats.max_user(), 9);
    }

    #[test]
    fn uptime_is_never_negative() {
        let stats = Stats::new(100, 0);
        assert_eq!(stats.uptime(100), 0);
        assert_eq!(stats.uptime(90), 0, "时钟回拨不该给出负数");
        assert_eq!(stats.uptime(3_700), 3_600);
    }

    #[test]
    fn disabled_pg_swallows_events() {
        let pg = Pg::disabled();
        assert!(!pg.enabled());
        pg.send(Event::Logout {
            userid: "x".to_owned(),
            now: 1,
        });
    }

    #[test]
    fn status_lines_render_the_numbers() {
        let text = crate::load_session_text(&ryst_i18n::dev_locales_dir(), "zh-CN").expect("文案");
        let stats = Stats::new(1_000, 7);
        let lines = status_lines(
            &text,
            &stats,
            &Snapshot {
                site: "Site",
                active: 3,
                max_active: 1024,
                users: 9,
                now: 1_000 + 3_720,
            },
        );
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("[3/1024]"), "{}", lines[0]);
        assert!(lines[0].contains("Site"), "{}", lines[0]);
        assert!(lines[0].contains("总用户[9]"), "{}", lines[0]);
        assert!(lines[1].contains("0天1小时2分钟"), "{}", lines[1]);
        assert!(lines[1].contains("最高人数记录 [7]"), "{}", lines[1]);
        assert!(!lines[1].contains('{'), "占位符必须全部替换：{}", lines[1]);
    }
}
