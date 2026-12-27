//! 进站画面（`etc/Welcome`、`Welcome2`）与它的菜单入口。
//!
//! 原版有两处，语义不一样，别混：
//!
//! 1. **登录后自动显示**：`src/main.c` 里
//!    `if (file_exist("Welcome2")) ansimore2("Welcome2", 1, 0, 24);`
//!    —— 路径相对 `bbshome` 根，不是 `etc/`，满 24 行一屏。
//! 2. **菜单「观看进站画面」**：`src/bbs.c` 的 `Welcome()`：
//!    - `etc/Welcome2` **不存在** → 直接 `ansimore("etc/Welcome", YEA)`；
//!    - 存在 → 先问 `[1]`/`[2]`，再分别显示 `etc/Welcome` / `etc/Welcome2`。
//!
//! 文件名大小写就是原版那两个：`Welcome`、`Welcome2`（大写 W）。站点文件多半是
//! GBK，一律走 `decode_gbk`，不然老站搬过来全是乱码。

use std::path::Path;

use tokio::io::{AsyncRead, AsyncWrite};

use crate::session::{Conn, SessionText};

/// 登录后自动显示的那份：`<bbshome>/Welcome2`。
pub const ROOT_WELCOME2: &str = "Welcome2";
/// 菜单里的新画面：`<bbshome>/etc/Welcome2`。
pub const ETC_WELCOME2: &str = "etc/Welcome2";
/// 菜单里的旧画面：`<bbshome>/etc/Welcome`。
pub const ETC_WELCOME: &str = "etc/Welcome";

/// 一屏一屏地显示一个文本文件，每屏末尾等一个键。
///
/// 文件不存在时静默返回（登录后自动显示那条路径不该因为缺文件就报错）。
pub(crate) async fn show_file<S>(
    conn: &mut Conn<S>,
    path: &Path,
    text: &SessionText,
) -> std::io::Result<bool>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Ok(bytes) = std::fs::read(path) else {
        return Ok(false);
    };
    // `etc/register`、`Welcome`/`Welcome2` 可能是老站搬来的 GBK，也可能是新写的
    // UTF-8；`decode_text` 两个都认。
    let body = ryst_board::decode_text(&bytes);
    let lines: Vec<String> = body.lines().map(str::to_owned).collect();
    let per_page = conn.rows.saturating_sub(1).max(1);
    let pages = lines.len().div_ceil(per_page).max(1);
    for page in 0..pages {
        let mut screen: Vec<String> = lines
            .iter()
            .skip(page * per_page)
            .take(per_page)
            .cloned()
            .collect();
        if page + 1 < pages {
            screen.push(text.welcome_more.clone());
        }
        conn.draw(&screen).await?;
        // 每一屏都等一个键——包括最后一屏：原版 `ansimore`/`ansimore2` 结尾都会
        // `pressanykey()`，否则进站画面一闪就过去了。
        if conn.read_byte().await?.is_none() {
            return Ok(true);
        }
    }
    Ok(true)
}

/// 菜单「观看进站画面」（`bbs.c` 的 `Welcome()`）。
pub(crate) async fn show_menu<S>(
    conn: &mut Conn<S>,
    root: &Path,
    text: &SessionText,
) -> std::io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if !root.join(ETC_WELCOME2).is_file() {
        if !show_file(conn, &root.join(ETC_WELCOME), text).await? {
            conn.draw(std::slice::from_ref(&text.welcome_missing))
                .await?;
            let _ = conn.read_byte().await?;
        }
        return Ok(());
    }
    // 原版 `bbs.c` 的 `Welcome()`：
    //   `stand_title("观看进站画面")` + `(1)特殊进站公布栏  (2)本站进站画面 ? : `
    //   `1` → `etc/Welcome`（特殊公布栏），`2` → `etc/Welcome2`（本站进站画面）。
    // 选别的就重问，`q` 走人——原版在同一屏里死循环到 1/2 为止。
    loop {
        conn.draw(&[text.welcome_title.clone(), text.welcome_choose.clone()])
            .await?;
        let Some(choice) = conn.read_byte().await? else {
            return Ok(());
        };
        let path = match choice {
            b'1' => root.join(ETC_WELCOME),
            b'2' => root.join(ETC_WELCOME2),
            b'q' | b'Q' | 0x1b => return Ok(()),
            _ => continue,
        };
        show_file(conn, &path, text).await?;
        return Ok(());
    }
}
