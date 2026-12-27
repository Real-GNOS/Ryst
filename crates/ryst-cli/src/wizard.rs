//! `ryst init -i`：装站向导。
//!
//! 装完 `cargo install ryst-cli` 的人不一定会读 `--help`，所以给一个全屏、一步一问的
//! 向导：清屏、画标题、显示默认值，回车即收默认值，`q` 在任何一步都能取消且**什么都不写**。
//!
//! 画屏沿用 [`ryst_tui::fit_cells`]（80 列 cell 模型），跟 telnet 端是同一套宽度规则，
//! 中文不会把框线顶歪。文案全部走 Fluent（`AGENTS.md` §1.3：代码里不留面向用户的字面量）。
//!
//! 这里**不读单键**：逐行读 stdin 就够，而且能在 `printf` 管道里被自动化测试驱动。

use std::io::{BufRead, IsTerminal, Write};

use ryst_i18n::{FluentArgs, I18n};

use crate::InitArgs;

/// 向导跑完的答案。
pub struct Answers {
    /// 站点数据目录。
    pub bbshome: String,
    /// 站点名。
    pub site_name: String,
    /// 域名。
    pub domain: String,
    /// 站务代号。
    pub sysop: String,
    /// 站务口令。
    pub password: String,
    /// 标语文件。
    pub banner: String,
    /// 塞演示帖。
    pub demo: bool,
    /// 非空也重建。
    pub force: bool,
}

/// 用户中途取消。
pub enum Outcome {
    /// 收齐了答案。
    Done(Answers),
    /// 用户按了 `q`。
    Cancelled,
    /// 没有终端。
    NoTty,
}

fn screen(lines: &[String]) {
    let mut out = String::from("\x1b[2J\x1b[H");
    for line in lines {
        out.push_str(&ryst_tui::fit_cells(line, 80));
        out.push_str("\r\n");
    }
    print!("{out}");
    let _ = std::io::stdout().flush();
}

fn frame(i18n: &I18n, step: usize, total: usize, title: &str, body: &[String], hint: &str) {
    let mut args = FluentArgs::new();
    args.set("now", i64::try_from(step).unwrap_or(0));
    args.set("total", i64::try_from(total).unwrap_or(0));
    let mut lines = vec![
        String::new(),
        format!("  {}", i18n.text("init-wizard-title", None)),
        format!("  {}", i18n.text("init-step", Some(&args))),
        String::new(),
        format!("  {title}"),
        String::new(),
    ];
    lines.extend(body.iter().map(|line| format!("  {line}")));
    lines.push(String::new());
    lines.push(format!("  {hint}"));
    screen(&lines);
}

fn read_line() -> std::io::Result<String> {
    let mut buffer = String::new();
    // 一行都读不到（EOF）就当取消，别在向导里转圈。
    let read = std::io::stdin().lock().read_line(&mut buffer)?;
    if read == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "stdin closed",
        ));
    }
    Ok(buffer.trim_end_matches(['\r', '\n']).trim().to_owned())
}

/// 一步一问；返回 `None` 表示用户取消。
fn ask(
    i18n: &I18n,
    step: usize,
    total: usize,
    title_key: &str,
    default: &str,
    hint_key: &str,
) -> Option<String> {
    let title = i18n.text(title_key, None);
    let mut args = FluentArgs::new();
    args.set("value", default);
    let body = if default.is_empty() {
        Vec::new()
    } else {
        vec![i18n.text("init-default", Some(&args))]
    };
    let hint = i18n.text(hint_key, None);
    loop {
        frame(i18n, step, total, &title, &body, &hint);
        let line = match read_line() {
            Ok(line) => line,
            Err(_) => return None,
        };
        if line == "q" || line == "Q" {
            return None;
        }
        let value = if line.is_empty() {
            default.to_owned()
        } else {
            line
        };
        if value.is_empty() {
            continue;
        }
        return Some(value);
    }
}

/// 是/否；回车＝默认。
fn ask_bool(
    i18n: &I18n,
    step: usize,
    total: usize,
    title_key: &str,
    default: bool,
) -> Option<bool> {
    let default_text = if default { "Y" } else { "N" };
    let title = i18n.text(title_key, None);
    let mut args = FluentArgs::new();
    args.set("value", default_text);
    let body = vec![i18n.text("init-default", Some(&args))];
    let hint = i18n.text("init-yes-no", None);
    loop {
        frame(i18n, step, total, &title, &body, &hint);
        let line = match read_line() {
            Ok(line) => line,
            Err(_) => return None,
        };
        match line.trim().to_lowercase().as_str() {
            "" => return Some(default),
            "q" => return None,
            "y" | "yes" => return Some(true),
            "n" | "no" => return Some(false),
            _ => {}
        }
    }
}

/// 跑一遍向导。`base` 是命令行已经给了的答案（`-i` 时当作默认值）。
pub fn run(i18n: &I18n, base: &InitArgs) -> Outcome {
    if !std::io::stdin().is_terminal() {
        return Outcome::NoTty;
    }
    // 开场 1 + 八问 + 汇总 1。
    let total = 10;

    // 0) 开场：先说清这一步要往磁盘上写什么，同意再往下走。
    let mut args = FluentArgs::new();
    args.set(
        "path",
        base.bbshome
            .clone()
            .unwrap_or_else(|| ryst_server::BBSHOME_PATH.to_owned()),
    );
    let welcome = i18n.text("init-welcome-body", Some(&args));
    let body: Vec<String> = welcome.lines().map(str::to_owned).collect();
    loop {
        frame(
            i18n,
            1,
            total,
            &i18n.text("init-welcome-title", None),
            &body,
            &i18n.text("init-continue", None),
        );
        match read_line() {
            Ok(line) if line.is_empty() => break,
            Ok(line) if line == "q" || line == "Q" => return Outcome::Cancelled,
            Ok(_) => {}
            Err(_) => return Outcome::Cancelled,
        }
    }

    let site_name = match ask(
        i18n,
        2,
        total,
        "init-ask-sitename",
        base.site_name.as_str(),
        "init-hint-value",
    ) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    let domain = match ask(
        i18n,
        3,
        total,
        "init-ask-domain",
        base.domain.as_str(),
        "init-hint-value",
    ) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    let default_home = base
        .bbshome
        .clone()
        .unwrap_or_else(|| ryst_server::BBSHOME_PATH.to_owned());
    let bbshome = match ask(
        i18n,
        4,
        total,
        "init-ask-bbshome",
        &default_home,
        "init-hint-value",
    ) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    // 代号合法性在向导里就挡，别等建站时报错。
    let sysop = loop {
        let value = match ask(
            i18n,
            5,
            total,
            "init-ask-sysop",
            base.sysop.as_str(),
            "init-hint-id",
        ) {
            Some(value) => value,
            None => return Outcome::Cancelled,
        };
        if !value.is_empty()
            && value.len() <= 13
            && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            break value;
        }
        let mut args = FluentArgs::new();
        args.set("value", value.as_str());
        frame(
            i18n,
            5,
            total,
            &i18n.text("init-ask-sysop", None),
            &[i18n.text("init-bad-id", Some(&args))],
            &i18n.text("init-continue", None),
        );
        let _ = read_line();
    };
    let random = ryst_server::init::random_password();
    let suggested = base.password.clone().unwrap_or_else(|| random.clone());
    let password = match ask(
        i18n,
        6,
        total,
        "init-ask-password",
        &suggested,
        "init-hint-password",
    ) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    let default_banner = base
        .banner
        .clone()
        .unwrap_or_else(|| ryst_server::BANNER_PATH.to_owned());
    let banner = match ask(
        i18n,
        7,
        total,
        "init-ask-banner",
        &default_banner,
        "init-hint-value",
    ) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    let demo = match ask_bool(i18n, 8, total, "init-ask-demo", base.demo) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };
    let force = match ask_bool(i18n, 9, total, "init-ask-force", base.force) {
        Some(value) => value,
        None => return Outcome::Cancelled,
    };

    // 汇总：把要写进去的每一条摊开，确认了才动手。
    let summary = [
        ("init-ask-bbshome", bbshome.clone()),
        ("init-ask-sitename", site_name.clone()),
        ("init-ask-domain", domain.clone()),
        ("init-ask-sysop", sysop.clone()),
        ("init-ask-password", password.clone()),
        ("init-ask-banner", banner.clone()),
        (
            "init-ask-demo",
            if demo { "y".to_owned() } else { "n".to_owned() },
        ),
        (
            "init-ask-force",
            if force {
                "y".to_owned()
            } else {
                "n".to_owned()
            },
        ),
    ];
    loop {
        let mut lines = Vec::new();
        for (key, value) in &summary {
            let mut args = FluentArgs::new();
            args.set("key", i18n.text(key, None));
            args.set("value", value.as_str());
            lines.push(i18n.text("init-summary-line", Some(&args)));
        }
        frame(
            i18n,
            10,
            total,
            &i18n.text("init-summary-title", None),
            &lines,
            &i18n.text("init-confirm", None),
        );
        match read_line() {
            Ok(line) if line.is_empty() || line.eq_ignore_ascii_case("y") => break,
            Ok(line) if line == "q" || line == "Q" => return Outcome::Cancelled,
            Ok(_) => {}
            Err(_) => return Outcome::Cancelled,
        }
    }

    Outcome::Done(Answers {
        bbshome,
        site_name,
        domain,
        sysop,
        password,
        banner,
        demo,
        force,
    })
}
