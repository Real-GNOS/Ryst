//! Ryst 服务端：装配配置、i18n、banner 与监听器。
//!
//! 这是一个 **lib crate，不产 bin**（`AGENTS.md` §2.1）：用户看到的可执行文件只有
//! `ryst`，由 `ryst-cli` 产出，`ryst serve` 调 `ryst_server::serve()`。
//!
//! M1 起这里装配的是真正的会话：协商 telnet 选项 → 画 banner → 登录 →
//! 版面列表 → 文章列表 → 读文章（`session.rs`）。
//!
//! 部署契约见 `AGENTS.md` §2.2：
//!
//! | 路径 | 作用 |
//! |---|---|
//! | `/etc/ryst/config` | 唯一配置文件（TOML），缺失用默认值 + warn |
//! | `/etc/ryst/banner` | 登录标语，按 mtime 热重读 |
//! | `/etc/ryst/bbshome` | 站点数据（YTHT 目录树），缺失启动失败 |

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ryst_board::Site;
use ryst_i18n::I18n;
use ryst_tui::{Cell, Screen, wrap_cells};
use thiserror::Error;

use tokio::net::TcpListener;

pub mod board_admin;
pub mod chatd;
pub mod goodbye;
pub mod init;
pub mod issue;
pub mod passwd_admin;
pub mod register;
pub mod session;
pub mod stats;
pub mod syspasswd;
pub mod welcome;

pub use session::{SessionText, SessionUser, SiteInfo, run_session};

/// 默认配置文件路径。
pub const CONFIG_PATH: &str = "/etc/ryst/config";
/// 默认 banner 路径。
pub const BANNER_PATH: &str = "/etc/ryst/banner";
/// 默认站点数据目录。
pub const BBSHOME_PATH: &str = "/etc/ryst/bbshome";

/// 服务端错误。
#[derive(Debug, Error)]
pub enum ServerError {
    /// 配置文件存在但读不动。
    #[error("{path}: {source}")]
    ConfigIo {
        /// 路径。
        path: String,
        /// 原始错误。
        #[source]
        source: std::io::Error,
    },
    /// 配置文件语法/字段错误。
    #[error("{path}: {source}")]
    ConfigParse {
        /// 路径。
        path: String,
        /// 原始错误。
        #[source]
        source: toml::de::Error,
    },
    /// `bbshome` 不像一个 YTHT 站点。
    #[error("bbshome {path} 里没有 .PASSWDS，拒绝启动")]
    BadBbshome {
        /// 被检查的路径。
        path: String,
    },
    /// locale 加载失败。
    #[error("locale: {0}")]
    I18n(String),
    /// 监听失败。
    #[error("listen: {0}")]
    Listen(#[from] std::io::Error),
    /// 建站（`ryst init`）失败。
    #[error("{0}")]
    Site(String),
}

/// 运行配置（`/etc/ryst/config` 的一对一映射，全部字段可省略）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// 站点数据目录。
    pub bbshome: PathBuf,
    /// 监听地址。
    pub listen: String,
    /// 默认语言；空串表示走 `locale` 协商 / `LANG`。
    pub lang: String,
    /// banner 文件路径（默认契约路径，测试可覆盖）。
    pub banner: PathBuf,
    /// locale 目录；空串表示用仓库内 `locales/`（开发态）。
    pub locales_dir: PathBuf,
    /// 站点名，写进发信头（YTHT 的 `MY_BBS_NAME`）。
    pub site_name: String,
    /// 站点域名（YTHT 的 `MY_BBS_DOMAIN`）。
    pub domain: String,
    /// 登录屏要不要打「上站人数 / 系统持续运行 / 最高人数」这一块（原版 `login_query()`）。
    pub login_status: bool,
    /// 在线人数上限（原版 `MAXACTIVERUN`，configure 时定的宏）。
    pub max_active: usize,
    /// 可选 PostgreSQL 连接串；空串＝不连，统计只留在进程内。
    pub database_url: String,
    /// 登录屏等待秒数（原版 `LOGIN_TIMEOUT = 60*1`）；0＝不限。
    pub login_timeout: u64,
    /// 空闲秒数（原版 `IDLE_TIMEOUT = 60*50`）；0＝不限。`PERM_NOTIMEOUT` 永远豁免。
    pub idle_timeout: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bbshome: PathBuf::from(BBSHOME_PATH),
            listen: "0.0.0.0:23".to_owned(),
            lang: String::new(),
            banner: PathBuf::from(BANNER_PATH),
            locales_dir: PathBuf::new(),
            site_name: "Ryst".to_owned(),
            domain: "ryst.local".to_owned(),
            login_status: true,
            max_active: 1024,
            database_url: String::new(),
            login_timeout: 60,
            idle_timeout: 60 * 50,
        }
    }
}

/// TOML 侧的全可选镜像：这样 `config` 里只写一个字段也不会报错。
#[derive(Debug, Default, serde::Deserialize)]
struct RawConfig {
    bbshome: Option<String>,
    listen: Option<String>,
    lang: Option<String>,
    banner: Option<String>,
    locales_dir: Option<String>,
    site_name: Option<String>,
    domain: Option<String>,
    login_status: Option<bool>,
    max_active: Option<usize>,
    database_url: Option<String>,
    login_timeout: Option<u64>,
    idle_timeout: Option<u64>,
}

impl Config {
    /// 从 TOML 文本解析（缺省字段回落到默认值）。
    pub fn from_toml(path: &str, text: &str) -> Result<Self, ServerError> {
        let raw: RawConfig = toml::from_str(text).map_err(|source| ServerError::ConfigParse {
            path: path.to_owned(),
            source,
        })?;
        let mut config = Self::default();
        if let Some(v) = raw.bbshome {
            config.bbshome = PathBuf::from(v);
        }
        if let Some(v) = raw.listen {
            config.listen = v;
        }
        if let Some(v) = raw.lang {
            config.lang = v;
        }
        if let Some(v) = raw.banner {
            config.banner = PathBuf::from(v);
        }
        if let Some(v) = raw.locales_dir {
            config.locales_dir = PathBuf::from(v);
        }
        if let Some(v) = raw.site_name {
            config.site_name = v;
        }
        if let Some(v) = raw.domain {
            config.domain = v;
        }
        if let Some(v) = raw.login_status {
            config.login_status = v;
        }
        if let Some(v) = raw.max_active {
            config.max_active = v.max(1);
        }
        if let Some(v) = raw.database_url {
            config.database_url = v;
        }
        if let Some(v) = raw.login_timeout {
            config.login_timeout = v;
        }
        if let Some(v) = raw.idle_timeout {
            config.idle_timeout = v;
        }
        Ok(config)
    }

    /// 读配置文件：**不存在不算错误**，返回默认值并给一条警告。
    ///
    /// 这是 `AGENTS.md` §2.2 的要求：空配置必须能起来。
    pub fn load(path: impl AsRef<Path>) -> Result<(Self, Vec<String>), ServerError> {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(text) => Ok((
                Self::from_toml(&path.display().to_string(), &text)?,
                Vec::new(),
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((
                Self::default(),
                vec![format!(
                    "{}: 不存在，使用内置默认值（bbshome={}, listen={}）",
                    path.display(),
                    BBSHOME_PATH,
                    "0.0.0.0:23"
                )],
            )),
            Err(source) => Err(ServerError::ConfigIo {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    /// 覆盖项（命令行优先于配置文件）。
    #[must_use]
    pub fn with_overrides(mut self, listen: Option<String>, lang: Option<String>) -> Self {
        if let Some(v) = listen {
            self.listen = v;
        }
        if let Some(v) = lang {
            self.lang = v;
        }
        self
    }

    /// 启动前检查：`bbshome/.PASSWDS` 必须存在。
    pub fn check_bbshome(&self) -> Result<(), ServerError> {
        let passwd = self.bbshome.join(".PASSWDS");
        if passwd.is_file() {
            Ok(())
        } else {
            Err(ServerError::BadBbshome {
                path: self.bbshome.display().to_string(),
            })
        }
    }
}

/// 登录标语：按 mtime 热重读，按 cell 宽度折行。
#[derive(Clone, Debug)]
pub struct Banner {
    path: PathBuf,
    cache: Option<(SystemTime, String)>,
}

impl Banner {
    /// 绑定一个 banner 文件（不要求存在）。
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            cache: None,
        }
    }

    /// 取当前 banner 文本；文件缺失或读失败返回 `None`（调用方回退 i18n 文案）。
    ///
    /// 每次调用都 `stat` 一次：改完 banner 不需要重启服务，这是 M0.5 的验收项。
    pub fn text(&mut self) -> Option<&str> {
        let meta = std::fs::metadata(&self.path).ok()?;
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if let Some((cached_mtime, _)) = &self.cache {
            if *cached_mtime == mtime {
                return self.cache.as_ref().map(|(_, text)| text.as_str());
            }
        }
        let bytes = std::fs::read(&self.path).ok()?;
        // 老站搬过来的 banner 是 GBK（跟 `etc/Welcome` 一样），新写的可以是 UTF-8。
        // 按 UTF-8 试、不行再按 GBK 解——绝不能拿 `from_utf8_lossy` 硬解，那会把整屏
        // 中文变成 `��`（真 telnet 实测踩到过）。这里不用 `decode_text`：那个会顺手
        // trim 掉行尾与文末换行，banner 的段落空行排版要靠原样的换行。
        let text = decode_site_text(&bytes);
        self.cache = Some((mtime, text));
        self.cache.as_ref().map(|(_, text)| text.as_str())
    }

    /// 折成 `cols` 宽的若干行（行宽按 cell 计算，不按字节）。
    #[must_use]
    pub fn lines(&mut self, cols: usize) -> Option<Vec<String>> {
        let text = self.text()?;
        Some(wrap_text(text, cols))
    }
}

/// banner 文本 → 折行后的行列表：行尾 `\r` 去掉，文件末尾的换行不算空行，
/// 但段落之间的空行保留（编辑 banner 的人就是靠空行排版）。
fn wrap_text(text: &str, cols: usize) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .flat_map(|line| {
            let mut wrapped = wrap_cells(line, cols);
            if wrapped.is_empty() {
                wrapped.push(String::new());
            }
            wrapped
        })
        .collect();
    if text.ends_with('\n') && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// 把 banner 行画进屏幕（顶部留一行空行）。
fn draw_banner(screen: &mut Screen, lines: &[String]) {
    screen.clear();
    for (row, line) in lines.iter().enumerate() {
        if row + 1 >= screen.rows() {
            break;
        }
        screen.put_str(0, row + 1, line);
    }
}

/// 连接入口：交给会话循环（`session::run_session`）。
///
/// 这里不再自己做协商与 banner：它们和登录、分页共用同一条流上的输入队列，
/// 拆成两处会重复读字节，把客户端发的第一行吃掉。
async fn handle(
    stream: tokio::net::TcpStream,
    peer: std::net::SocketAddr,
    banner: Banner,
    site: Site,
    text: SessionText,
    info: SiteInfo,
    shared: session::Shared,
) {
    let from = peer.ip().to_string();
    let _ = session::run_session(stream, from, site, text, banner, info, shared).await;
}

/// 加载 i18n 并把每连接文案一次渲染好。
///
/// 单独成一个**同步**函数的原因：`I18n` 内部持有 `fluent-bundle` 的 `type_map`，
/// 不是 `Send`。只要它出现在 `async fn` 的函数体里，rustc 就会把整个 future 判成
/// `!Send`，`tokio::spawn(serve_on(..))` 直接编译不过。把它挡在 async 之外，
/// future 里就只剩下 `String`。
pub(crate) fn load_session_text(
    locales_dir: &std::path::Path,
    lang: &str,
) -> Result<SessionText, ServerError> {
    let i18n =
        I18n::load(locales_dir, lang).map_err(|error| ServerError::I18n(error.to_string()))?;
    Ok(SessionText::from_i18n(&i18n))
}

/// 在已绑定的监听器上跑服务（测试用这个注入临时端口）。
pub async fn serve_on(listener: TcpListener, config: Config) -> Result<(), ServerError> {
    config.check_bbshome()?;
    let locales_dir = if config.locales_dir.as_os_str().is_empty() {
        ryst_i18n::dev_locales_dir()
    } else {
        config.locales_dir.clone()
    };
    let text = load_session_text(&locales_dir, &config.lang)?;
    let banner = Banner::new(config.banner.clone());
    let site = Site::new(config.bbshome.clone());
    // 聊天室是**全站一个**：所有连接共享同一份房间状态（原版是同机一个 `bbschatd`）。
    let hub = std::sync::Arc::new(tokio::sync::Mutex::new(ryst_chat::Hub::new()));
    // 在线表 + 对聊配对也是全站一份（原版靠 `utmp` 和信号，这里靠这张表）。
    let talks = std::sync::Arc::new(tokio::sync::Mutex::new(ryst_chat::talk::Talks::new()));
    // 可选 PostgreSQL 旁路：配了 `database_url` 才连；连不上只打一行警告，
    // 统计退化为进程内计数（原版重启就丢「最高人数记录」，这里能读回来）。
    let (pg, history_max, warning) = if config.database_url.trim().is_empty() {
        (stats::Pg::disabled(), 0, None)
    } else {
        stats::Pg::connect(&config.database_url, std::time::Duration::from_secs(5)).await
    };
    if let Some(warning) = warning {
        eprintln!("ryst: {warning}");
    } else if pg.enabled() {
        eprintln!("ryst: 统计已接入 PostgreSQL（历史最高在线 {history_max}）");
    }
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let stats = std::sync::Arc::new(tokio::sync::Mutex::new(stats::Stats::new(now, history_max)));
    let shared = session::Shared {
        hub: std::sync::Arc::clone(&hub),
        talks: std::sync::Arc::clone(&talks),
        stats,
        pg,
        max_active: config.max_active,
        show_login_status: config.login_status,
        login_timeout: config.login_timeout,
        idle_timeout: config.idle_timeout,
    };
    let info = SiteInfo {
        name: config.site_name.clone(),
        domain: config.domain.clone(),
    };
    // 过期投票箱自动开票（原版 `main.c` 定时器里的 `b_closepolls()`）。
    tokio::spawn(session::poll_closed_votes(site.clone(), info.clone()));

    loop {
        let (stream, peer) = listener.accept().await?;
        let banner = banner.clone();
        let text = text.clone();
        let site = site.clone();
        let info = info.clone();
        let shared = shared.clone();
        tokio::spawn(async move { handle(stream, peer, banner, site, text, info, shared).await });
    }
}

/// 绑定 `config.listen` 并跑服务。由 `ryst serve` 调用。
pub async fn serve(config: Config) -> Result<(), ServerError> {
    let listener = TcpListener::bind(&config.listen).await?;
    serve_on(listener, config).await
}

/// banner 里的占位符不要出现在屏幕外：给调用方一个便捷的 80 列渲染。
#[must_use]
pub fn render_banner_text(text: &str, cols: usize, rows: usize) -> Vec<String> {
    let mut screen = Screen::new(cols, rows);
    draw_banner(&mut screen, &wrap_text(text, cols));
    (0..rows).map(|r| screen.line(r)).collect()
}

/// 一屏 banner 里如果有全角字，写满整行后 `Cell::Glyph` 会占两格；
/// 这个辅助函数把屏幕内容按行取出来（供测试与日志用）。
#[must_use]
pub fn screen_lines(screen: &Screen) -> Vec<String> {
    (0..screen.rows()).map(|r| screen.line(r)).collect()
}

/// 供 `ryst-cli` 复用的“banner 缺失时的兜底文案”键名。
pub const BANNER_FALLBACK_KEY: &str = "ryst-banner-fallback";

/// 站点文本文件解码：UTF-8 优先，失败按 GBK。
///
/// 老站搬过来的 `banner`、`etc/issue`、`etc/Welcome` 都是 GBK，新写的可以是 UTF-8。
/// **不要用 `String::from_utf8_lossy`**：那会把整屏中文变成 `��`（真 telnet 实测踩到过）。
/// 也**不要用 `ryst_board::decode_text`**：它顺手 trim 掉行尾与文末换行，而画面文件的
/// 段落空行排版靠原样的换行。
#[must_use]
pub fn decode_site_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

/// 判断一个 cell 是否为空（测试里用来确认 banner 真的画出去了）。
#[must_use]
pub fn is_blank(cell: &Cell) -> bool {
    matches!(cell, Cell::Blank)
}
