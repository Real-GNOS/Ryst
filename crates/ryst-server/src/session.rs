//! 会话循环：登录 → 版面列表 → 文章列表 → 读文章，全程 80×24 cell 全屏重绘。
//!
//! 这一层只做**交互外壳**，磁盘语义全在 `ryst-records` / `ryst-board`：
//!
//! - 登录只认 `.PASSWDS` 里的 `salt`+`passwd`（`ryst_records::crypt`）；DES 老账号
//!   明确拒绝并提示，不猜、不降级。
//! - 显示宽度的唯一依据是 `ryst_tui::cell_width`；每行用 `fit_cells` 补满定长，
//!   所以全屏重绘不需要“清到行尾”。
//! - 站点数据是 GBK，显示前统一转 UTF-8；**上屏就是 UTF-8**（见下方“已知偏差”）。
//!
//! ## 已知偏差（M1 刻意接受，记在 ROADMAP 风险表）
//!
//! YTHT 往终端发的是 GBK 字节。Ryst 现在发 UTF-8：现代客户端（Windows Terminal、
//! iTerm2、手机 telnet 客户端）默认都是 UTF-8，GBK 上屏反而是乱码。等 M3 做
//! “站点编码”配置项时再让老客户端能选 GBK 输出。
//!
//! ## 为什么会话层自己管输入
//!
//! `TelnetCodec` 只把“数据”和“协商”分开，不认行、不认键。这里加一层最小的
//! `Conn`：从 codec 取数据字节进队列，行模式读 `\r`/`\n`（带退格），键模式读单字节。
//! 这样分页器（键）和登录（行）能共用同一条流，测试也只需要一个 `TcpStream`。

use std::io;
use std::time::Duration;

use ryst_board::Site;
use ryst_i18n::I18n;
use ryst_records::crypt::{PasswordCheck, check_password};
use ryst_records::passwd::PasswdFile;
use ryst_telnet::{Event, TelnetCodec};
use ryst_tui::{PagerKey, fit_cells, wrap_cells};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::Banner;

/// 会话里所有要显示给用户的固定文案，**在进程启动时按语言渲染好**。
///
/// 为什么不在会话里直接查 Fluent：`I18n` 内部持有 `fluent-bundle` 的 `type_map`，
/// 不是 `Send`，而每个连接都被 `tokio::spawn` 到多线程运行时。把文案预渲染成
/// `String` 是最省事的解（也顺手把每连接一次 Fluent 查找的开销去掉了）。
#[derive(Clone, Debug)]
pub struct SessionText {
    /// 站点标题。
    pub title: String,
    /// 用户名提示。
    pub login_userid: String,
    /// 口令提示。
    pub login_password: String,
    /// 用户名/口令不对。
    pub login_failed: String,
    /// DES 老账号。
    pub login_des: String,
    /// 欢迎语模板，`{user}` 会被替换。
    pub welcome: String,
    /// 游客显示名。
    pub guest_name: String,
    /// 版面列表标题模板，`{count}`。
    pub board_list_title: String,
    /// 站点没有版面。
    pub board_list_empty: String,
    /// 文章列表标题模板，`{board}`、`{count}`。
    pub article_list_title: String,
    /// 版面没有文章。
    pub article_list_empty: String,
    /// 正文读不出来。
    pub article_missing: String,
    /// 列表底部操作提示。
    pub list_hint: String,
    /// 阅读页底部操作提示。
    pub read_hint: String,
    /// 站点数据错误模板，`{error}`。
    pub site_error: String,
    /// “按任意键继续”。
    pub enter_hint: String,
    /// 退出语模板，`{user}`。
    pub goodbye: String,
    /// banner 缺失时的兜底文案。
    pub banner_fallback: String,
}

impl SessionText {
    /// 从已加载的 i18n 渲染一份（每进程一次）。
    #[must_use]
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            title: i18n.text("ryst-title", None),
            login_userid: i18n.text("login-userid", None),
            login_password: i18n.text("login-password", None),
            login_failed: i18n.text("login-failed", None),
            login_des: i18n.text("login-des", None),
            welcome: i18n.text("login-welcome", Some(&placeholder("user"))),
            guest_name: i18n.text("guest-name", None),
            board_list_title: i18n.text("board-list-title", Some(&placeholder("count"))),
            board_list_empty: i18n.text("board-list-empty", None),
            article_list_title: i18n.text(
                "article-list-title",
                Some(&args(&[("board", "{board}"), ("count", "{count}")])),
            ),
            article_list_empty: i18n.text("article-list-empty", None),
            article_missing: i18n.text("article-missing", None),
            list_hint: i18n.text("list-hint", None),
            read_hint: i18n.text("read-hint", None),
            site_error: i18n.text("site-error", Some(&placeholder("error"))),
            enter_hint: i18n.text("enter-hint", None),
            goodbye: i18n.text("session-goodbye", Some(&placeholder("user"))),
            banner_fallback: i18n.text(crate::BANNER_FALLBACK_KEY, None),
        }
    }

    /// 把 `{name}` 占位符替换成实际值。
    fn fill(&self, template: &str, pairs: &[(&str, &str)]) -> String {
        let mut out = template.to_owned();
        for (key, value) in pairs {
            out = out.replace(&format!("{{{key}}}"), value);
        }
        out
    }
}

/// 让 Fluent 把 `{ $user }` 渲染成字面量 `{user}`，运行期再替换成真名。
///
/// 这样每个连接的文案不用再碰 `I18n`（它 `!Send`），语言差异也留在 Fluent 里。
fn placeholder(name: &'static str) -> fluent_bundle::FluentArgs<'static> {
    let literal: &'static str = match name {
        "user" => "{user}",
        "count" => "{count}",
        "error" => "{error}",
        _ => "{value}",
    };
    args(&[(name, literal)])
}

fn args(pairs: &[(&'static str, &'static str)]) -> fluent_bundle::FluentArgs<'static> {
    let mut args = fluent_bundle::FluentArgs::new();
    for (key, value) in pairs {
        args.set(*key, *value);
    }
    args
}

/// 带 telnet 解码的读端：数据字节进队列，窗口大小随 `NAWS` 更新。
struct Conn<S> {
    stream: S,
    codec: TelnetCodec,
    queue: Vec<u8>,
    cols: usize,
    rows: usize,
    eof: bool,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Conn<S> {
    fn new(stream: S) -> Self {
        Self {
            stream,
            codec: TelnetCodec::new(),
            queue: Vec::new(),
            cols: ryst_tui::COLS,
            rows: ryst_tui::ROWS,
            eof: false,
        }
    }

    async fn write_str(&mut self, text: &str) -> io::Result<()> {
        self.stream.write_all(text.as_bytes()).await?;
        self.stream.flush().await
    }

    /// 读一轮字节。返回 `false` 表示对端已关闭。
    async fn pump(&mut self) -> io::Result<bool> {
        let mut buf = [0u8; 1024];
        let n = self.stream.read(&mut buf).await?;
        if n == 0 {
            self.eof = true;
            return Ok(false);
        }
        for event in self.codec.feed(&buf[..n]) {
            match event {
                Event::Data(bytes) => self.queue.extend_from_slice(&bytes),
                Event::WindowSize { cols, rows } => {
                    self.cols = usize::from(cols).max(20);
                    self.rows = usize::from(rows).max(6);
                }
                Event::TerminalType(_) | Event::Option { .. } => {}
            }
        }
        let replies = self.codec.take_replies();
        if !replies.is_empty() {
            self.stream.write_all(&replies).await?;
            self.stream.flush().await?;
        }
        Ok(true)
    }

    async fn read_byte(&mut self) -> io::Result<Option<u8>> {
        while self.queue.is_empty() {
            if !self.pump().await? {
                return Ok(None);
            }
        }
        Ok(Some(self.queue.remove(0)))
    }

    /// 行模式：读到 `\r`/`\n` 为止。`echo` 为真时回显（口令行必须关掉）。
    async fn read_line(&mut self, echo: bool) -> io::Result<Option<Vec<u8>>> {
        let mut line = Vec::new();
        loop {
            let Some(byte) = self.read_byte().await? else {
                return Ok(if line.is_empty() { None } else { Some(line) });
            };
            match byte {
                b'\r' | b'\n' => {
                    if echo {
                        self.write_str("\r\n").await?;
                    }
                    return Ok(Some(line));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() && echo {
                        self.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    if echo {
                        self.stream.write_all(&[other]).await?;
                        self.stream.flush().await?;
                    }
                }
            }
        }
    }

    /// 命令模式：行为同 [`Conn::read_line`]，但 `q` **不用回车**就立即生效。
    ///
    /// YTHT 的列表页就是这个手感：`q` 是“退出”，按下去就该走，而不是等一个回车。
    async fn read_command(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut line = Vec::new();
        loop {
            let Some(byte) = self.read_byte().await? else {
                return Ok(if line.is_empty() { None } else { Some(line) });
            };
            match byte {
                b'q' | b'Q' if line.is_empty() => return Ok(Some(vec![b'q'])),
                b'\r' | b'\n' => {
                    self.write_str("\r\n").await?;
                    return Ok(Some(line));
                }
                0x7f | 0x08 => {
                    if line.pop().is_some() {
                        self.write_str("\x08 \x08").await?;
                    }
                }
                other => {
                    line.push(other);
                    self.stream.write_all(&[other]).await?;
                    self.stream.flush().await?;
                }
            }
        }
    }

    /// 全屏重绘：清屏 + `rows` 行定长。
    async fn draw(&mut self, lines: &[String]) -> io::Result<()> {
        let mut out = String::from("\x1b[H\x1b[2J");
        for row in 0..self.rows {
            let line = lines.get(row).map_or("", String::as_str);
            out.push_str(&fit_cells(line, self.cols));
            out.push_str("\r\n");
        }
        self.write_str(&out).await
    }
}

/// 一个连接的完整生命周期。`banner` 是按 mtime 热重读的登录标语。
pub async fn run_session<S>(
    stream: S,
    site: Site,
    text: SessionText,
    mut banner: Banner,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut conn = Conn::new(stream);
    conn.stream.write_all(&conn.codec.greeting()).await?;
    // 给客户端 300ms 把 NAWS/TTYPE 送过来；拿不到就按 80×24。
    let _ = tokio::time::timeout(Duration::from_millis(300), conn.pump()).await;

    // banner + 等一键
    let cols = conn.cols;
    let lines = banner
        .lines(cols)
        .unwrap_or_else(|| wrap_cells(&text.banner_fallback, cols));
    conn.draw(&lines).await?;
    if conn.read_byte().await?.is_none() {
        return Ok(());
    }

    let Some(user) = login(&mut conn, &site, &text).await? else {
        return Ok(());
    };
    let display = if user.is_empty() {
        text.guest_name.clone()
    } else {
        String::from_utf8_lossy(&user).into_owned()
    };

    board_loop(&mut conn, &site, &text, &display).await?;

    let bye = text.fill(&text.goodbye, &[("user", &display)]);
    conn.draw(&[bye]).await?;
    let _ = conn.stream.shutdown().await;
    Ok(())
}

/// 登录：最多三次。返回 `Some(空 Vec)` 表示游客，`None` 表示放弃/断开。
async fn login<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
) -> io::Result<Option<Vec<u8>>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    for _ in 0..3 {
        // 清屏后再问用户名：不要把上一次的提示和错误信息越堆越高。
        conn.draw(std::slice::from_ref(&text.title)).await?;
        conn.write_str(&text.login_userid).await?;
        let Some(line) = conn.read_line(true).await? else {
            return Ok(None);
        };
        let userid = trim(&line);
        if userid.is_empty() {
            return Ok(Some(Vec::new()));
        }

        let passwd_path = site.root().join(".PASSWDS");
        let file = match PasswdFile::open(&passwd_path) {
            Ok(file) => file,
            Err(error) => {
                let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                conn.draw(&[message]).await?;
                return Ok(None);
            }
        };
        let Some(index) = find_user(&file, &userid) else {
            conn.draw(&[text.title.clone(), text.login_failed.clone()])
                .await?;
            continue;
        };
        let Ok(record) = file.get(index) else {
            conn.draw(&[text.title.clone(), text.login_failed.clone()])
                .await?;
            continue;
        };

        conn.write_str(&text.login_password).await?;
        let Some(password) = conn.read_line(false).await? else {
            return Ok(None);
        };
        conn.write_str("\r\n").await?;
        match check_password(&record.passwd, record.salt, &password) {
            PasswordCheck::Ok => return Ok(Some(record.userid.as_bytes().to_vec())),
            PasswordCheck::Wrong => {
                conn.draw(&[text.title.clone(), text.login_failed.clone()])
                    .await?;
            }
            PasswordCheck::LegacyDes => {
                conn.draw(&[text.title.clone(), text.login_des.clone()])
                    .await?;
            }
        }
    }
    Ok(None)
}

/// `.PASSWDS` 查找：先精确，再 ASCII 大小写不敏感（YTHT 的登录也接受大小写差异）。
fn find_user(file: &PasswdFile, userid: &[u8]) -> Option<usize> {
    if let Some(index) = file.find(userid) {
        return Some(index);
    }
    (0..file.len()).find(|index| {
        file.get(*index)
            .is_ok_and(|rec| rec.userid.as_bytes().eq_ignore_ascii_case(userid))
    })
}

fn trim(line: &[u8]) -> Vec<u8> {
    let start = line
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |p| p + 1);
    line[start..end].to_vec()
}

/// 版面列表 → 版面。
async fn board_loop<S>(
    conn: &mut Conn<S>,
    site: &Site,
    text: &SessionText,
    user: &str,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let boards = match site.boards() {
        Ok(boards) => boards,
        Err(error) => {
            let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
            conn.draw(&[message]).await?;
            return Ok(());
        }
    };

    if boards.is_empty() {
        conn.draw(std::slice::from_ref(&text.board_list_empty))
            .await?;
        let _ = conn.read_line(true).await?;
        return Ok(());
    }

    let mut page = 0usize;
    loop {
        let names: Vec<String> = boards
            .iter()
            .map(|header| String::from_utf8_lossy(header.name()).into_owned())
            .collect();
        let titles: Vec<String> = boards
            .iter()
            .map(|header| ryst_board::decode_gbk(header.title_bytes()))
            .collect();
        let rows = page_rows(conn.rows);
        let pages = names.len().div_ceil(rows);
        let mut lines = vec![
            text.fill(&text.welcome, &[("user", user)]),
            text.fill(
                &text.board_list_title,
                &[("count", &names.len().to_string())],
            ),
        ];
        let start = page * rows;
        for (offset, index) in (start..names.len()).take(rows).enumerate() {
            lines.push(format!(
                "{:>3}. {} {}",
                offset + 1,
                names[index],
                titles[index]
            ));
        }
        lines.push(text.list_hint.clone());
        conn.draw(&lines).await?;

        let Some(line) = conn.read_command().await? else {
            return Ok(());
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        if entry.eq_ignore_ascii_case("q") {
            return Ok(());
        }
        if entry.is_empty() {
            page = (page + 1) % pages;
            continue;
        }
        let Ok(choice) = entry.parse::<usize>() else {
            continue;
        };
        let index = page * rows + choice.saturating_sub(1);
        if choice == 0 || index >= names.len() {
            continue;
        }
        let board = match site.board(&names[index]) {
            Ok(board) => board,
            Err(error) => {
                let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
                conn.draw(&[message]).await?;
                let _ = conn.read_byte().await?;
                continue;
            }
        };
        board_view(conn, &board, text).await?;
    }
}

/// 一个版面：文章列表 → 正文。
async fn board_view<S>(
    conn: &mut Conn<S>,
    board: &ryst_board::Board,
    text: &SessionText,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let articles = match board.articles() {
        Ok(articles) => articles,
        Err(error) => {
            let message = text.fill(&text.site_error, &[("error", &error.to_string())]);
            conn.draw(&[message]).await?;
            let _ = conn.read_byte().await?;
            return Ok(());
        }
    };
    let title = board.title();
    if articles.is_empty() {
        conn.draw(&[
            text.fill(
                &text.article_list_title,
                &[("board", &title), ("count", "0")],
            ),
            text.article_list_empty.clone(),
        ])
        .await?;
        let _ = conn.read_line(true).await?;
        return Ok(());
    }

    let mut page = 0usize;
    loop {
        let rows = page_rows(conn.rows);
        let pages = articles.len().div_ceil(rows);
        let mut lines = vec![text.fill(
            &text.article_list_title,
            &[("board", &title), ("count", &articles.len().to_string())],
        )];
        let start = page * rows;
        for (offset, article) in articles[start..].iter().take(rows).enumerate() {
            let mut mark = ' ';
            if article.is_deleted() {
                mark = 'D';
            } else if article.is_digest() {
                mark = 'G';
            } else if article.is_top() {
                mark = 'T';
            }
            lines.push(format!(
                "{:>3}{mark} {} {}",
                offset + 1,
                ryst_board::author_of(article),
                ryst_board::title_of(article)
            ));
        }
        lines.push(text.list_hint.clone());
        conn.draw(&lines).await?;

        let Some(line) = conn.read_command().await? else {
            return Ok(());
        };
        let input = trim(&line);
        let entry = String::from_utf8_lossy(&input).into_owned();
        if entry.eq_ignore_ascii_case("q") {
            return Ok(());
        }
        if entry.is_empty() {
            page = (page + 1) % pages;
            continue;
        }
        let Ok(choice) = entry.parse::<usize>() else {
            continue;
        };
        let index = page * rows + choice.saturating_sub(1);
        if choice == 0 || index >= articles.len() {
            continue;
        }
        read_article(conn, board, &articles[index], text).await?;
    }
}

/// 正文阅读：`more.c` 的分页语义（空格整屏减一行、`q` 返回）。
async fn read_article<S>(
    conn: &mut Conn<S>,
    board: &ryst_board::Board,
    article: &ryst_records::article::ArticleHeader,
    text: &SessionText,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let body = match board.body_text(article) {
        Ok(body) => body,
        Err(_) => text.article_missing.clone(),
    };
    let cols = conn.cols;
    let mut lines = Vec::new();
    for line in body.split('\n') {
        let line = line.trim_end_matches('\r');
        let wrapped = wrap_cells(line, cols);
        if wrapped.is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(wrapped);
        }
    }

    let header = format!(
        "{}  {} ({})",
        ryst_board::title_of(article),
        ryst_board::author_of(article),
        article.filetime
    );
    let body_rows = conn.rows.saturating_sub(2).max(1);
    let max_offset = lines.len().saturating_sub(body_rows);
    let mut offset = 0usize;
    loop {
        let mut screen = vec![header.clone()];
        screen.extend(lines[offset..].iter().take(body_rows).cloned());
        let hint = if offset >= max_offset {
            text.read_hint.clone()
        } else {
            let percent = offset
                .checked_mul(100)
                .and_then(|value| value.checked_div(max_offset))
                .unwrap_or(100);
            format!("--More--({percent}%)")
        };
        screen.push(hint);
        conn.draw(&screen).await?;

        let Some(byte) = conn.read_byte().await? else {
            return Ok(());
        };
        let Some(key) = PagerKey::from_byte(byte) else {
            continue;
        };
        match key {
            PagerKey::Space => {
                offset = (offset + body_rows.saturating_sub(1)).min(max_offset);
            }
            PagerKey::Down => offset = (offset + 1).min(max_offset),
            PagerKey::Up => offset = offset.saturating_sub(1),
            PagerKey::PageUp => offset = offset.saturating_sub(body_rows.saturating_sub(1)),
            PagerKey::End => offset = max_offset,
            PagerKey::Home => offset = 0,
            PagerKey::Quit => return Ok(()),
        }
    }
}

/// 列表一屏能放几行条目（标题行 + 提示行各占一行）。
fn page_rows(rows: usize) -> usize {
    rows.saturating_sub(3).max(1)
}

/// 供测试断言：一屏里可见的条目数。
#[must_use]
pub fn visible_rows(rows: usize) -> usize {
    page_rows(rows)
}
