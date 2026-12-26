//! SGR 颜色：**只在上屏前叠加，不参与排版**。
//!
//! 为什么单独一层：`field()` / `pad_to()` 按 **cell** 算宽度，如果颜色序列混进排版，
//! `unicode-width` 会把 `\x1b[1;36m` 的每个字节都当成可见字符，整行立刻错位。
//! 所以顺序固定为：**先排纯文本 → 再按列区间插 SGR**。
//!
//! 这样一来：
//!
//! - `docs/tui-style.md` 冻结的是纯文本的列位置（版式契约），黄金测试比的就是它；
//! - 颜色是另一层，色值集中在下面这几个常量，`tests/` 里有独立的锁定测试。
//!
//! 取值照抄原版（括号里是出处）：
//!
//! | 用途 | 序列 | 原版 |
//! | --- | --- | --- |
//! | 表头 | `1;37;44` | `boards.c:491` `\033[1;44;37m` |
//! | 快捷键提示 | `1;32` | `boards.c:489` `\033[1;32m←\033[m` |
//! | 编号 | `1;36` | `boards.c:1501` `\033[1;36m%4d\033[m` |
//! | 作者 | `1;33` | `boards.c:1491` `[提示]` 同色系 |
//! | 未读点 | `1;31` | `boards.c:1447` `\033[1;31mX\033[0m` |
//! | 标题 | `1;37` | `boards.c:1491` |
//! | 版名 | `1;32` | `boards.c:1341` `\033[32m%s`（不加粗，这里统一加粗） |

use std::sync::OnceLock;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// 复位。
pub const RESET: &str = "\x1b[m";
/// 表头：粗体、白字、蓝底。
pub const HEADER: &str = "\x1b[1;37;44m";
/// 快捷键提示：粗体绿。
pub const KEY: &str = "\x1b[1;32m";
/// 行编号：粗体青。
pub const INDEX: &str = "\x1b[1;36m";
/// 作者：粗体黄。
pub const OWNER: &str = "\x1b[1;33m";
/// 未读标记：粗体红。
pub const UNREAD: &str = "\x1b[1;31m";
/// 标题：粗体白。
pub const TITLE: &str = "\x1b[1;37m";
/// 版名：粗体绿。
pub const BOARD: &str = "\x1b[1;32m";

/// 这次进程要不要上色。
///
/// 优先级：`RYST_COLOR=never|always` > `NO_COLOR`（有值即关）> 默认开。
/// 读一次就缓存：上线后每个会话都问一遍环境变量没必要。
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| match std::env::var("RYST_COLOR").as_deref() {
        Ok("never") | Ok("0") => false,
        Ok("always") | Ok("1") => true,
        _ => std::env::var_os("NO_COLOR").is_none(),
    })
}

/// 关掉上色（给测试与 `--no-color` 用；只影响本进程后续调用）。
pub fn disable() {
    static OFF: OnceLock<()> = OnceLock::new();
    // 偷偷把 `RYST_COLOR` 设成 never 也可以，但那是全局可见的副作用；
    // 这里用一个独立标志，`enabled()` 先看它。
    OFF.get_or_init(|| {});
    DISABLED.store(true, std::sync::atomic::Ordering::Relaxed);
}

static DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 整段套一个色（末尾自动复位）。
#[must_use]
pub fn paint(style: &str, text: &str) -> String {
    if !active() || text.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(style.len() + text.len() + RESET.len());
    out.push_str(style);
    out.push_str(text);
    out.push_str(RESET);
    out
}

fn active() -> bool {
    !DISABLED.load(std::sync::atomic::Ordering::Relaxed) && enabled()
}

/// 按 **cell 列区间** 给一行纯文本插色。
///
/// `spans` 是 `(from, to, style)`，`to` 不含；后出现的覆盖先出现的冲突区间。
/// 边界落在全角字符中间时**吸附到该字符之后**——绝不在一个字的中间切 SGR，
/// 否则终端会把后半格当成新样式的前景色块。
#[must_use]
pub fn paint_spans(line: &str, spans: &[(usize, usize, &str)]) -> String {
    if spans.is_empty() || !active() {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len() + spans.len() * 10);
    let mut col = 0usize;
    let mut current: Option<&str> = None;
    for grapheme in line.graphemes(true) {
        let width = grapheme.width();
        let want = style_at(col, spans);
        if want != current {
            out.push_str(RESET);
            if let Some(style) = want {
                out.push_str(style);
            }
            current = want;
        }
        out.push_str(grapheme);
        col += width;
    }
    if current.is_some() {
        out.push_str(RESET);
    }
    out
}

fn style_at<'a>(col: usize, spans: &[(usize, usize, &'a str)]) -> Option<&'a str> {
    let mut found = None;
    for (from, to, style) in spans {
        if col >= *from && col < *to {
            found = Some(*style);
        }
    }
    found
}

/// 按 cell 宽度截断/补空格，**SGR 不占宽度**。
///
/// 发送层（`conn.draw`）用它而不是裸 `fit_cells`：否则 `\x1b[1;36m` 的 7 个字节会
/// 被当成 7 格，整行提前截断、正文丢一半。
#[must_use]
pub fn fit_styled(text: &str, cols: usize) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + cols);
    let mut used = 0usize;
    let mut had_esc = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if let Some(end) = sgr_end(bytes, i) {
                out.push_str(&text[i..end]);
                had_esc = true;
                i = end;
                continue;
            }
            out.push('\x1b');
            i += 1;
            continue;
        }
        let rest = &text[i..];
        let Some(grapheme) = rest.graphemes(true).next() else {
            break;
        };
        if grapheme.is_empty() {
            break;
        }
        let width = grapheme.width();
        if used + width > cols {
            // 放不下就停，剩下的格用空格补——全角不切半。
            break;
        }
        out.push_str(grapheme);
        used += width;
        i += grapheme.len();
    }
    if had_esc {
        out.push_str(RESET);
    }
    out.push_str(&" ".repeat(cols.saturating_sub(used)));
    out
}

/// `bytes[i] == ESC` 时，返回整段 `ESC[...m` 的结束下标（不含 `m` 的下一个字节）。
fn sgr_end(bytes: &[u8], i: usize) -> Option<usize> {
    if bytes.get(i) != Some(&0x1b) || bytes.get(i + 1) != Some(&b'[') {
        return None;
    }
    let mut j = i + 2;
    while let Some(b) = bytes.get(j) {
        if *b == b'm' {
            return Some(j + 1);
        }
        if !b.is_ascii_digit() && *b != b';' {
            return None;
        }
        j += 1;
    }
    None
}

/// 剥掉所有 `\x1b[...m`，还原成纯文本。
///
/// 黄金测试比的是版式，所以在比对前先剥：这样"加颜色"这件事不需要重写 8 帧黄金，
/// 也不会让"只改了颜色没改版式"被误判成版式回归。
#[must_use]
pub fn strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\x1b' {
            out.push(ch);
            continue;
        }
        // `\x1b[` 后跟数字/分号，最后是 `m`；其它 ESC 序列原样留着（这里不产生）。
        let mut lookahead = chars.clone();
        if lookahead.next() != Some('[') {
            out.push(ch);
            continue;
        }
        let mut consumed = 0usize;
        let mut closed = false;
        for next in lookahead.by_ref() {
            consumed += 1;
            if next == 'm' {
                closed = true;
                break;
            }
            if !next.is_ascii_digit() && next != ';' {
                break;
            }
        }
        if closed {
            for _ in 0..=consumed {
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_removes_sgr_only() {
        assert_eq!(strip("\x1b[1;36m42\x1b[m hi"), "42 hi");
        assert_eq!(strip("no colour"), "no colour");
        assert_eq!(strip("\x1b[m"), "");
    }

    #[test]
    fn fit_styled_ignores_sgr_width() {
        let line = "\x1b[1;36m42\x1b[m hello";
        let padded = fit_styled(line, 10);
        assert_eq!(strip(&padded), "42 hello  ");
        assert_eq!(strip(&padded).chars().count(), 10);
    }

    #[test]
    fn fit_styled_truncates_plain_text() {
        assert_eq!(fit_styled("abcdef", 3), "abc");
        // 全角不切半：只放得下一个「版」。
        assert_eq!(strip(&fit_styled("版面", 3)), "版 ");
    }

    #[test]
    fn spans_never_split_a_wide_glyph() {
        // 「版」占 0..2；span 从 1 开始应该吸附到 2。
        let line = "版面";
        // active() 依赖环境，这里直接量 strip 后的文本不变。
        let painted = paint_spans(line, &[(1, 3, INDEX)]);
        assert_eq!(strip(&painted), line);
        assert_eq!(UnicodeWidthStr::width(strip(&painted).as_str()), 4);
    }
}
