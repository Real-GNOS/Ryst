//! 整屏文章编辑器：YTHT `src/edit.c` 的模型与键位语义（M2）。
//!
//! 原版是单链表 `textLine{text, len, br, selected}` + `reflow()`：`br = 0` 表示这一行是
//! **软折行**（存盘时不加 `\n`），`br = 1` 才是用户按下的回车。这里保留同一套语义，
//! 但用 `Vec<Line>` 装：行内 `text` 的**显示宽度恒 ≤ `cols`**，插入/删除后就地 `reflow`。
//!
//! 键位照 `edit.c`：
//!
//! | 键 | 动作 | 出处 |
//! |---|---|---|
//! | 回车 | 拆行（本行 `br = 1`） | `doEditKey('\n')` |
//! | ←→↑↓ / `Ctrl-B F P N` | 移动 | 同上 |
//! | PgUp / PgDn | 翻页 | 同上 |
//! | Home / End / `Ctrl-A E` | 行首 / 行尾 | 同上 |
//! | 退格 / DEL / `Ctrl-D` | 删字、合并行 | 同上 |
//! | `Ctrl-K` | 删到行尾 | `doEditKey(Ctrl-K)` |
//! | `Ctrl-K` 之外还有 `Ctrl-Y`/`Ctrl-O`/`Ctrl-G`/`Ctrl-S`/`Ctrl-T` | **未实现**（区块、粘贴、搜索、跳行） | 见 `ROADMAP.md` |
//! | `Ctrl-W` / `Ctrl-X` | 存盘并返回 | `doEdit()` |
//! | `Ctrl-Q` | 放弃（脏了要确认） | `Ctrl-Q 求救` |
//!
//! 本 crate 不含 socket、不读盘：按键进来、`view()` 出去。光标位置靠底行状态
//! `[ins][行,列]` 表达（原版也是这么显示的），所以整屏重绘不需要 ANSI 定位。

#![deny(unsafe_code)]
#![warn(missing_docs)]

use unicode_width::UnicodeWidthChar;

/// 一次按键（会话层把字节/转义序列翻成它）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 一个可打印字符。
    Char(char),
    /// 回车。
    Enter,
    /// 退格。
    Backspace,
    /// Delete。
    Delete,
    /// 左。
    Left,
    /// 右。
    Right,
    /// 上。
    Up,
    /// 下。
    Down,
    /// Home / `Ctrl-A`。
    Home,
    /// End / `Ctrl-E`。
    End,
    /// PageUp。
    PageUp,
    /// PageDown。
    PageDown,
    /// `Ctrl-K`：删到行尾。
    KillToEnd,
    /// `Ctrl-W` / `Ctrl-X`：存盘返回。
    Save,
    /// `Ctrl-Q`：放弃。
    Abort,
}

/// 处理一个键之后编辑器要做什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 继续编辑。
    Continue,
    /// 存盘返回（`Ctrl-W`/`Ctrl-X`）。
    Save,
    /// 放弃返回（`Ctrl-Q`，脏了由调用方确认）。
    Abort,
}

/// 一行：`br` 为真表示这里有一个用户敲的回车（存盘时写 `\n`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行内容（显示宽度 ≤ `cols`）。
    pub text: String,
    /// 是否硬换行。
    pub br: bool,
}

impl Line {
    fn new(text: String, br: bool) -> Self {
        Self { text, br }
    }

    fn width(&self) -> usize {
        cell_width(&self.text)
    }
}

/// 字符串的显示宽度（cell）。
#[must_use]
pub fn cell_width(text: &str) -> usize {
    text.chars().map(|ch| ch.width().unwrap_or(0)).sum()
}

/// 把一行按 `cols` 宽切成若干段（不切半个全角字）。
fn split_at_width(text: &str, cols: usize) -> (String, String) {
    let cols = cols.max(1);
    let mut width = 0usize;
    let mut cut = text.len();
    for (index, ch) in text.char_indices() {
        let next = width + ch.width().unwrap_or(0);
        if next > cols {
            cut = index;
            break;
        }
        width = next;
    }
    (text[..cut].to_owned(), text[cut..].to_owned())
}

/// 整屏编辑器。
#[derive(Clone, Debug)]
pub struct Editor {
    lines: Vec<Line>,
    /// 当前行（`edit.c` 的 `line`）。
    cur: usize,
    /// 当前行内的字符下标（`edit.c` 的 `col`，但这里是 UTF-8 字符而不是字节）。
    col: usize,
    /// 屏幕第一行对应哪一行（滚动）。
    top: usize,
    cols: usize,
    /// 正文区能显示几行（不含状态行）。
    rows: usize,
    dirty: bool,
}

impl Editor {
    /// 用一段文本开一个编辑器；`rows` 是正文行数（不含状态行）。
    #[must_use]
    pub fn new(text: &str, cols: usize, rows: usize) -> Self {
        let cols = cols.max(8);
        let rows = rows.max(1);
        let mut lines = Vec::new();
        let parts: Vec<&str> = text.split('\n').collect();
        let last = parts.len().saturating_sub(1);
        for (index, raw) in parts.iter().enumerate() {
            let raw = raw.trim_end_matches('\r');
            let (head, tail) = split_at_width(raw, cols);
            // `split('\n')` 出的段都以回车结尾，只有最后一段不是。
            lines.push(Line::new(head, index != last));
            let mut rest = tail;
            while !rest.is_empty() {
                let (head, tail) = split_at_width(&rest, cols);
                lines.push(Line::new(head, !tail.is_empty()));
                rest = tail;
            }
        }
        // 一段空文本也给一行，光标有地方站。
        if lines.is_empty() {
            lines.push(Line::new(String::new(), false));
        }
        // 最后一行不该带硬换行标记（原版靠 `!ln->next` 判断）。
        if let Some(last) = lines.last_mut() {
            last.br = false;
        }
        Self {
            lines,
            cur: 0,
            col: 0,
            top: 0,
            cols,
            rows,
            dirty: false,
        }
    }

    /// 有没有改过。
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// 光标：`(行号从 1 数, 列号从 1 数)`。
    #[must_use]
    pub fn cursor(&self) -> (usize, usize) {
        (self.cur + 1, self.col + 1)
    }

    /// 行数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// 是不是空文档。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].text.is_empty()
    }

    /// 存盘文本：软折行直接拼，硬换行写 `\n`（`saveEdit()` 的语义）。
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            out.push_str(&line.text);
            if line.br && index + 1 < self.lines.len() {
                out.push('\n');
            }
        }
        out
    }

    /// 处理一个键。
    pub fn handle(&mut self, key: Key) -> Action {
        match key {
            Key::Char(ch) => self.insert(ch),
            Key::Enter => self.enter(),
            Key::Backspace => self.backspace(),
            Key::Delete => self.delete(),
            Key::Left => self.left(),
            Key::Right => self.right(),
            Key::Up => self.up(),
            Key::Down => self.down(),
            Key::Home => self.col = 0,
            Key::End => self.col = self.lines[self.cur].text.chars().count(),
            Key::PageUp => {
                self.cur = self.cur.saturating_sub(self.rows);
                self.clamp_col();
            }
            Key::PageDown => {
                self.cur = (self.cur + self.rows).min(self.lines.len() - 1);
                self.clamp_col();
            }
            Key::KillToEnd => {
                let line = &mut self.lines[self.cur];
                let head: String = line.text.chars().take(self.col).collect();
                if head != line.text {
                    line.text = head;
                    self.dirty = true;
                }
            }
            Key::Save => return Action::Save,
            Key::Abort => return Action::Abort,
        }
        Action::Continue
    }

    /// 整屏：正文 `rows` 行 + 1 行状态（`status` 由调用方给，已经是本地化文本）。
    #[must_use]
    pub fn view(&self, status: &str) -> Vec<String> {
        let mut out = Vec::with_capacity(self.rows + 1);
        for offset in 0..self.rows {
            let index = self.top + offset;
            out.push(
                self.lines
                    .get(index)
                    .map(|line| line.text.clone())
                    .unwrap_or_default(),
            );
        }
        out.push(status.to_owned());
        out
    }

    /// 光标所在屏行（0 基，不含状态行），给调用方画反显用。
    #[must_use]
    pub fn cursor_screen_row(&self) -> usize {
        self.cur.saturating_sub(self.top)
    }

    fn insert(&mut self, ch: char) {
        if ch == '\t' {
            // `edit.c` 的 tab 是 8 的倍数（`measureLine()`），这里补到下一个 8 的倍数。
            let width = self.lines[self.cur].width();
            let pad = 8 - width % 8;
            for _ in 0..pad {
                self.insert_raw(' ');
            }
            return;
        }
        self.insert_raw(ch);
    }

    fn insert_raw(&mut self, ch: char) {
        let line = &mut self.lines[self.cur];
        let mut chars: Vec<char> = line.text.chars().collect();
        let at = self.col.min(chars.len());
        chars.insert(at, ch);
        line.text = chars.into_iter().collect();
        self.col = at + 1;
        self.reflow_from(self.cur);
        self.dirty = true;
    }

    fn enter(&mut self) {
        let line = self.lines[self.cur].clone();
        let chars: Vec<char> = line.text.chars().collect();
        let at = self.col.min(chars.len());
        let head: String = chars[..at].iter().collect();
        let tail: String = chars[at..].iter().collect();
        self.lines[self.cur].text = head;
        self.lines[self.cur].br = true;
        self.lines.insert(self.cur + 1, Line::new(tail, false));
        self.cur += 1;
        self.col = 0;
        self.reflow_from(self.cur);
        self.dirty = true;
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            let line = &mut self.lines[self.cur];
            let mut chars: Vec<char> = line.text.chars().collect();
            chars.remove(self.col - 1);
            line.text = chars.into_iter().collect();
            self.col -= 1;
            self.reflow_from(self.cur);
            self.dirty = true;
            return;
        }
        if self.cur == 0 {
            return;
        }
        let line = self.lines.remove(self.cur);
        self.cur -= 1;
        let prev = &mut self.lines[self.cur];
        let at = prev.text.chars().count();
        prev.text.push_str(&line.text);
        // 合并后这一行承接原行的硬换行标记。
        prev.br = line.br;
        self.col = at;
        self.reflow_from(self.cur);
        self.dirty = true;
    }

    fn delete(&mut self) {
        let len = self.lines[self.cur].text.chars().count();
        if self.col < len {
            let line = &mut self.lines[self.cur];
            let mut chars: Vec<char> = line.text.chars().collect();
            chars.remove(self.col);
            line.text = chars.into_iter().collect();
            self.reflow_from(self.cur);
            self.dirty = true;
            return;
        }
        if self.cur + 1 >= self.lines.len() {
            return;
        }
        let next = self.lines.remove(self.cur + 1);
        let line = &mut self.lines[self.cur];
        line.text.push_str(&next.text);
        line.br = next.br;
        self.reflow_from(self.cur);
        self.dirty = true;
    }

    fn left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.cur > 0 {
            self.cur -= 1;
            self.col = self.lines[self.cur].text.chars().count();
        }
    }

    fn right(&mut self) {
        let len = self.lines[self.cur].text.chars().count();
        if self.col < len {
            self.col += 1;
        } else if self.cur + 1 < self.lines.len() {
            self.cur += 1;
            self.col = 0;
        }
    }

    fn up(&mut self) {
        if self.cur > 0 {
            self.cur -= 1;
            self.clamp_col();
        }
    }

    fn down(&mut self) {
        if self.cur + 1 < self.lines.len() {
            self.cur += 1;
            self.clamp_col();
        }
    }

    fn clamp_col(&mut self) {
        let len = self.lines[self.cur].text.chars().count();
        self.col = self.col.min(len);
    }

    /// 把第 `from` 行开始超宽的部分往下一行推（`reflow()`）。
    fn reflow_from(&mut self, from: usize) {
        let mut index = from;
        while index < self.lines.len() {
            let (head, tail) = split_at_width(&self.lines[index].text, self.cols);
            if tail.is_empty() {
                break;
            }
            let br = self.lines[index].br;
            self.lines[index].text = head;
            self.lines[index].br = false;
            // 光标落在被推走的那一段里：跟着走到新行。
            if index == self.cur {
                let carried = self
                    .col
                    .saturating_sub(self.lines[index].text.chars().count());
                self.lines.insert(index + 1, Line::new(tail, br));
                self.cur = index + 1;
                self.col = carried;
            } else if index + 1 < self.lines.len() && !self.lines[index + 1].br {
                // 下一行本来就是软折行：把尾巴并回去再切，避免碎片。
                let merged = format!("{}{}", self.lines[index + 1].text, tail);
                self.lines[index + 1].text = merged;
            } else {
                self.lines.insert(index + 1, Line::new(tail, br));
            }
            index += 1;
        }
        if let Some(last) = self.lines.last_mut() {
            last.br = false;
        }
    }

    /// 由调用方在每次按键后调用：把 `top` 调整到光标可见。
    pub fn follow_cursor(&mut self) {
        if self.cur < self.top {
            self.top = self.cur;
            return;
        }
        while self.cur >= self.top + self.rows {
            self.top += 1;
        }
    }
}
