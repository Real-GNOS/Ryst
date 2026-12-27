//! 离站画面：`src/main.c` 的 `Q_Goodbye()` + `src/goodbye.c` 的 `user_display()`。
//!
//! 原版退出时不只打一行「再见」，而是按三处优先级挑一份画面显示：
//!
//! 1. 用户设了 `DEF_OUTNOTE`（`userdefine` 0o100000）且有 `~/notes` → 显示 `notes`；
//! 2. 用户设了 `DEF_LOGOUT`（0o400000）且有 `~/logout` → 显示 `logout` 的第
//!    `numlogins % 段数` 段；
//! 3. 否则显示全站 `etc/logout` 的某一段（原版用共享内存里的 `GOODBYE_SHM` 轮换，
//!    这里用 `numlogins` 轮换——同一个用户每次看到的段不一样，且不用共享内存）。
//!
//! 分段规则就是 `countlogouts()`：文件里 `@logout@` / `@login@` 各算一个分隔，
//! 段数 = 分隔数 + 1，分隔行本身不显示。
//!
//! 每行里 `$tag` 会被替换成该用户的数据（`showstuff()`），**不带结尾的 `$`**，
//! 替换值按 tag 名长度左对齐补空格——原版拿 `%-*.*s` 补的就是这个宽度，画面里
//! 那些对齐的表格全靠它。

use std::path::Path;

use ryst_records::passwd::UserRec;

/// 全站离站画面。
pub const ETC_LOGOUT: &str = "etc/logout";
/// `DEF_OUTNOTE`：离站时显示自己的 `notes`。
pub const DEF_OUTNOTE: u32 = 0o100000;
/// `DEF_LOGOUT`：离站时显示自己的 `logout`。
pub const DEF_LOGOUT: u32 = 0o400000;

/// 段数：分隔行数 + 1（原版 `countlogouts()`）。
#[must_use]
pub fn section_count(bytes: &[u8]) -> usize {
    let body = ryst_board::decode_text(bytes);
    body.lines().filter(|line| is_separator(line)).count() + 1
}

fn is_separator(line: &str) -> bool {
    line.contains("@logout@") || line.contains("@login@")
}

/// 取第 `number` 段（1 起）的行；段号越界就退到第 1 段。
#[must_use]
pub fn section_lines(bytes: &[u8], number: usize) -> Vec<String> {
    let body = ryst_board::decode_text(bytes);
    let sections: Vec<Vec<String>> = {
        let mut out: Vec<Vec<String>> = vec![Vec::new()];
        for line in body.lines() {
            if is_separator(line) {
                out.push(Vec::new());
            } else if let Some(last) = out.last_mut() {
                last.push(line.to_owned());
            }
        }
        out
    };
    // 段号 0 或越界都退到第 1 段，别把画面打成空白。
    let index = if number == 0 || number > sections.len() {
        0
    } else {
        number - 1
    };
    sections.get(index).cloned().unwrap_or_default()
}

/// `$tag` 替换（原版 `showstuff()`）。
///
/// 值比 tag 名短就右补空格到 tag 名长度，长就原样——原版 `%-*.*s` 的宽度就是
/// tag 名长度，画面里的列靠它对齐。
#[must_use]
pub fn substitute(line: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        match vars.iter().find(|(tag, _)| rest.starts_with(tag)) {
            Some((tag, value)) => {
                let width = tag.chars().count();
                let used = ryst_tui::cell_width(value);
                out.push_str(value);
                for _ in used..width {
                    out.push(' ');
                }
                rest = &rest[tag.len()..];
            }
            // 认不出的 `$` 原样打出来，别把用户的画面吃掉。
            None => out.push('$'),
        }
    }
    out.push_str(rest);
    out
}

/// 一次退出要用的上下文。
pub struct Screen<'a> {
    /// 站点根。
    pub root: &'a Path,
    /// 退出的人。
    pub userid: &'a str,
    /// 游客没有记录，只能看全站画面。
    pub guest: bool,
    /// `.PASSWDS` 里的记录。
    pub record: Option<&'a UserRec>,
    /// 经验称号（`cexp`）。
    pub exp_name: &'a str,
    /// 站点名（`bbsname`）。
    pub bbs_name: &'a str,
    /// 现在。
    pub now: i64,
    /// 本次登录的时刻，用来算 `stay`。
    pub login_start: i64,
}

/// 挑一份要显示的画面（行已替换好变量）。`None` 表示站上根本没有离站画面文件。
#[must_use]
pub fn pick(screen: &Screen<'_>) -> Option<Vec<String>> {
    let Screen {
        root,
        userid,
        guest,
        record,
        exp_name,
        bbs_name,
        now,
        login_start,
    } = *screen;
    let clk = |value: i64| {
        if value <= 0 {
            String::new()
        } else {
            ryst_board::post::ctime_like(value)
        }
    };
    let mut vars: Vec<(&str, String)> = vec![
        ("userid", userid.to_owned()),
        ("username", String::new()),
        ("lasthost", String::new()),
        ("ip", String::new()),
        ("rgtday", String::new()),
        ("log", "0".to_owned()),
        ("pst", "0".to_owned()),
        ("lastlogin", String::new()),
        ("lastlogout", String::new()),
        ("now", clk(now)),
        ("bbsname", bbs_name.to_owned()),
        // 本次在线分钟数。
        ("stay", ((now - login_start).max(0) / 60).to_string()),
        ("alltime", "0小时0分钟".to_owned()),
        ("exp", "0".to_owned()),
        ("cexp", exp_name.to_owned()),
        ("perf", "0".to_owned()),
        ("cperf", String::new()),
    ];
    let mut section = 1usize;
    if let Some(record) = record {
        let nick = ryst_board::decode_gbk(record.username.as_bytes());
        vars[1].1 = nick.trim_end_matches('\0').trim().to_owned();
        // 索引跟上面 `vars` 的顺序严格对齐：2 lasthost / 3 ip / 4 rgtday /
        // 5 log / 6 pst / 7 lastlogin / 8 lastlogout / 12 alltime。
        vars[2].1 = ip_text(record.lasthost);
        vars[3].1 = ip_text(record.ip);
        vars[4].1 = clk(record.firstlogin);
        vars[5].1 = record.numlogins.to_string();
        vars[6].1 = record.numposts.to_string();
        vars[7].1 = clk(record.lastlogin);
        vars[8].1 = clk(record.lastlogout);
        vars[12].1 = format!("{}小时{}分钟", record.stay / 3600, (record.stay / 60) % 60);
        vars[13].1 = ryst_admin::exp(record, now).to_string();
        section = usize::try_from(record.numlogins).unwrap_or(0);
    }

    // 1) 自己的 `notes`（不分段）。
    if let Some(record) = record {
        let userdefine = record.userdefine;
        if userdefine & DEF_OUTNOTE != 0 {
            let path = ryst_records::overrides::home_file(root, userid.as_bytes(), "notes");
            if let Ok(bytes) = std::fs::read(path) {
                if !bytes.is_empty() {
                    return Some(
                        ryst_board::decode_text(&bytes)
                            .lines()
                            .map(|line| substitute(line, &vars))
                            .collect(),
                    );
                }
            }
        }
        // 2) 自己的 `logout`（分段，按 `numlogins` 轮换）。
        if userdefine & DEF_LOGOUT != 0 {
            let path = ryst_records::overrides::home_file(root, userid.as_bytes(), "logout");
            if let Ok(bytes) = std::fs::read(path) {
                if !bytes.is_empty() {
                    let count = section_count(&bytes).max(1);
                    // 原版：段数只有 1 就固定第 1 段，否则 `numlogins % 段数 + 1`。
                    let number = if count == 1 { 1 } else { section % count + 1 };
                    return Some(
                        section_lines(&bytes, number)
                            .iter()
                            .map(|line| substitute(line, &vars))
                            .collect(),
                    );
                }
            }
        }
    }

    // 3) 全站 `etc/logout`。
    let bytes = std::fs::read(root.join(ETC_LOGOUT)).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let count = section_count(&bytes).max(1);
    let number = if count == 1 { 1 } else { section % count + 1 };
    let _ = guest;
    Some(
        section_lines(&bytes, number)
            .iter()
            .map(|line| substitute(line, &vars))
            .collect(),
    )
}

/// `lasthost`/`ip` 是 32 位地址按主机序存的。
fn ip_text(value: u64) -> String {
    let value = u32::try_from(value & 0xffff_ffff).unwrap_or(0);
    match value {
        0 => String::new(),
        _ => format!(
            "{}.{}.{}.{}",
            value >> 24,
            (value >> 16) & 0xff,
            (value >> 8) & 0xff,
            value & 0xff
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_split_on_markers() {
        let bytes = "第一段\n@logout@\n第二段\n@login@\n第三段\n".as_bytes();
        assert_eq!(section_count(bytes), 3);
        assert_eq!(section_lines(bytes, 1), vec!["第一段"]);
        assert_eq!(section_lines(bytes, 2), vec!["第二段"]);
        assert_eq!(section_lines(bytes, 3), vec!["第三段"]);
        // 段号越界退到第 1 段，别把画面打成空白。
        assert_eq!(section_lines(bytes, 9), vec!["第一段"]);
    }

    #[test]
    fn no_marker_means_one_section() {
        let bytes = "只有一段\n".as_bytes();
        assert_eq!(section_count(bytes), 1);
        assert_eq!(section_lines(bytes, 1), vec!["只有一段"]);
    }

    #[test]
    fn tags_are_replaced_and_padded_to_tag_width() {
        let vars = vec![
            ("userid", "test".to_owned()),
            ("bbsname", "站点".to_owned()),
        ];
        // `$userid` 六列宽，`test` 四列 → 右补两个空格；`$bbsname` 七列宽。
        assert_eq!(substitute("你好 $userid|", &vars), "你好 test  |");
        assert_eq!(substitute("$bbsname", &vars), "站点   ");
        // 认不出的 `$` 原样留着，不要把用户的画面吃掉。
        assert_eq!(substitute("价格 $5", &vars), "价格 $5");
        assert_eq!(substitute("没有变量", &vars), "没有变量");
    }
}
