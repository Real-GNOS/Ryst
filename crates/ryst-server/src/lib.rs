//! Ryst 服务端：装配配置、i18n、banner 与监听器。
//!
//! 这是一个 **lib crate，不产 bin**（`AGENTS.md` §2.1）：用户看到的可执行文件只有
//! `ryst`，由 `ryst-cli` 产出，`ryst serve` 调 `ryst_server::serve()`。
//!
//! M0.5 的行为刻意做小：连上来先协商 telnet 选项，把 banner 画成 80×24 屏幕，
//! 等一个按键就断开。会话循环（登录、版面列表、翻页）属于 M1 之后。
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

use ryst_i18n::I18n;
use ryst_telnet::{Event, TelnetCodec};
use ryst_tui::{Cell, Screen, wrap_cells};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bbshome: PathBuf::from(BBSHOME_PATH),
            listen: "0.0.0.0:23".to_owned(),
            lang: String::new(),
            banner: PathBuf::from(BANNER_PATH),
            locales_dir: PathBuf::new(),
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
        // 契约是 UTF-8；万一站点手滑存了 GBK，也别让登录页变成乱码崩溃。
        let text = String::from_utf8_lossy(&bytes).into_owned();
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

/// 会话：协商 telnet 选项，画 banner，等一个按键就断开。
async fn handle(mut stream: TcpStream, mut banner: Banner, hint: String) {
    let mut codec = TelnetCodec::new();
    let _ = stream.write_all(&codec.greeting()).await;

    // 先给客户端 300ms 把 NAWS/TTYPE 发过来；拿不到就按 80×24 兜底。
    let mut buf = [0u8; 512];
    let mut collected: Vec<Event> = Vec::new();
    if let Ok(Ok(n)) =
        tokio::time::timeout(std::time::Duration::from_millis(300), stream.read(&mut buf)).await
    {
        collected.extend(codec.feed(&buf[..n]));
        let replies = codec.take_replies();
        if !replies.is_empty() {
            let _ = stream.write_all(&replies).await;
        }
    }

    let (cols, rows) = (usize::from(codec.cols()), usize::from(codec.rows()));
    let mut screen = Screen::new(cols, rows);
    match banner.lines(cols) {
        Some(lines) => draw_banner(&mut screen, &lines),
        // banner 文件缺失：回退到 i18n 文案（M0.5 的兜底路径）。
        None => draw_banner(&mut screen, &wrap_cells(&hint, cols)),
    }
    let mut out = String::new();
    for row in 0..rows {
        out.push_str(&screen.line(row));
        // telnet 的行结束必须是 CRLF：只发 LF 时不少客户端会“阶梯式”排版。
        out.push_str("\r\n");
    }
    let _ = stream.write_all(out.as_bytes()).await;
    let _ = stream.flush().await;

    // 等一个按键（超时 30s 由客户端行为决定，这里不挂死连接）。
    let _ = tokio::time::timeout(std::time::Duration::from_secs(30), stream.read(&mut buf)).await;
    let _ = stream.shutdown().await;
}

/// 在已绑定的监听器上跑服务（测试用这个注入临时端口）。
pub async fn serve_on(listener: TcpListener, config: Config) -> Result<(), ServerError> {
    config.check_bbshome()?;
    let locales_dir = if config.locales_dir.as_os_str().is_empty() {
        ryst_i18n::dev_locales_dir()
    } else {
        config.locales_dir.clone()
    };
    let i18n = match I18n::load(&locales_dir, &config.lang) {
        Ok(i18n) => i18n,
        Err(error) => return Err(ServerError::I18n(error.to_string())),
    };
    let hint = i18n.text("ryst-banner-fallback", None);
    // I18n 内部持有 non-Send 的 Fluent bundle；连接处理要能 spawn 到多线程运行时，
    // 所以这里必须把它丢掉，别让 accept 循环跨 await 持有它。
    drop(i18n);
    let banner = Banner::new(config.banner.clone());

    loop {
        let (stream, _peer) = listener.accept().await?;
        let banner = banner.clone();
        let hint = hint.clone();
        tokio::spawn(async move { handle(stream, banner, hint).await });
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

/// 判断一个 cell 是否为空（测试里用来确认 banner 真的画出去了）。
#[must_use]
pub fn is_blank(cell: &Cell) -> bool {
    matches!(cell, Cell::Blank)
}
