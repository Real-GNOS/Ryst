//! 进站画面 `<bbshome>/etc/issue`（`src/main.c` 的 `login_query()`）。
//!
//! 原版在**问帐号之前**放这一屏：
//!
//! ```c
//! fill_shmfile(5, "etc/endline", getBBSKey(ENDLINE_SHM));
//! ansimore2("etc/issue", NA, 0, 20);      // 从第 0 行放 20 行，不等键
//! move(t_lines - 4, 0);                   // 接着打「欢迎光临 … 上站人数 …」
//! ```
//!
//! `ansimore2(file, promptend, row, numlines)` 在 `numlines` 非 0 时走 `mmap_show()`，
//! 也就是「从 `row` 行开始、最多 `numlines` 行、不翻页、不等键」。所以 `etc/issue` 是
//! **站务自己编辑的登录公告**，占屏顶 20 行，单位是源文件的行。
//!
//! 一处刻意的差异：原版 `mem_printline()` 把整行原样吐出去，超过 80 列靠终端自己折，
//! 折出来的行会盖住下面那 4 行状态。这里是 cell 模型，先把源行按列宽折成屏行再截到
//! `numlines`——不会溢出，也不会把提示行顶掉。

use std::path::{Path, PathBuf};

/// 站点里的文件名（相对 `bbshome`）。
pub const ETC_ISSUE: &str = "etc/issue";

/// 原版给 `etc/issue` 留的行数（`ansimore2("etc/issue", NA, 0, 20)`）。
pub const ISSUE_LINES: usize = 20;

/// `etc/issue` 的路径。
#[must_use]
pub fn path(root: &Path) -> PathBuf {
    root.join(ETC_ISSUE)
}

/// 读进站画面，折成 `cols` 宽的屏行，最多 `max` 行。
///
/// 文件不存在或为空返回 `None`（调用方退回 banner）。
#[must_use]
pub fn screen_lines(root: &Path, cols: usize, max: usize) -> Option<Vec<String>> {
    let bytes = std::fs::read(path(root)).ok()?;
    if bytes.is_empty() || max == 0 {
        return None;
    }
    let text = crate::decode_site_text(&bytes);
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        for wrapped in ryst_tui::wrap_cells(line, cols) {
            if out.len() >= max {
                return Some(out);
            }
            out.push(wrapped);
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ryst-issue-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("etc")).expect("建 etc");
        dir
    }

    #[test]
    fn missing_or_empty_file_is_none() {
        let dir = tempdir("missing");
        assert!(screen_lines(&dir, 80, 20).is_none());
        std::fs::write(path(&dir), b"").expect("写空文件");
        assert!(screen_lines(&dir, 80, 20).is_none());
    }

    #[test]
    fn gbk_issue_is_decoded() {
        let dir = tempdir("gbk");
        let body = encoding_rs::GBK.encode("本站公告\n").0.into_owned();
        std::fs::write(path(&dir), &body).expect("写 issue");
        let lines = screen_lines(&dir, 80, 20).expect("有内容");
        assert_eq!(lines, vec!["本站公告".to_owned()]);
    }

    /// 原版给 20 行（`ansimore2("etc/issue", NA, 0, 20)`），多的行不再显示。
    #[test]
    fn truncates_to_the_line_budget() {
        let dir = tempdir("truncate");
        let body: String = (1..=30).map(|n| format!("第 {n} 行\n")).collect();
        std::fs::write(path(&dir), body.as_bytes()).expect("写 issue");
        let lines = screen_lines(&dir, 80, ISSUE_LINES).expect("有内容");
        assert_eq!(lines.len(), ISSUE_LINES);
        assert_eq!(lines[0], "第 1 行");
        assert_eq!(lines[ISSUE_LINES - 1], "第 20 行");
    }

    /// 超宽的行按列宽折成屏行，不靠终端自己折（那样会盖住下面的提示）。
    #[test]
    fn long_lines_are_wrapped_by_cell_width() {
        let dir = tempdir("wrap");
        // 21 个汉字 = 42 列；按 20 列折，应该折成 3 行。
        std::fs::write(
            path(&dir),
            "一二三四五六七八九十一二三四五六七八九十一\n".as_bytes(),
        )
        .expect("写 issue");
        let lines = screen_lines(&dir, 20, 20).expect("有内容");
        assert_eq!(lines.len(), 3);
        assert_eq!(ryst_tui::cell_width(&lines[0]), 20);
    }
}
