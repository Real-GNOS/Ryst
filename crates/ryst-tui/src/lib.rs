//! YTHT 的终端模型：**80×24 cell**，不是“字符”。
//!
//! 为什么单独一个 crate：`bbs.c`/`io.c`/`more.c`/`smth_screen.c` 一共 8,100 行，几乎全在
//! 处理“一个汉字的显示宽度是 2”这件事。Rust 侧不需要重写那堆游标算术，但必须把
//! 宽度语义钉死：宽度一律用 `unicode-width`（全角 2、组合符 0），断行/换行按
//! grapheme cluster（`unicode-segmentation`），绝不按字节或 `chars().count()`。
//!
//! 三个不变量（与 `AGENTS.md` 一致）：
//!
//! 1. 屏幕固定 `cols × rows`（默认 80×24，由 telnet NAWS 覆盖）。
//! 2. 一个全角字符占两格，第二格是**续格**（[`Cell::Continuation`]），不能独立写内容。
//! 3. 越界写入要折行（YTHT 的行为），不是丢弃也不是覆盖。

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub mod pager;
pub mod sgr;
pub mod ytht;

pub use pager::{Pager, PagerKey};

/// 默认列数。
pub const COLS: usize = 80;
/// 默认行数。
pub const ROWS: usize = 24;

/// 一个 cell 的内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// 空（空格）。
    Blank,
    /// 一个可见字符簇，占 1 或 2 列。
    Glyph {
        /// 字符簇（可能是多码点，如 emoji 组合）。
        text: String,
        /// 显示宽度：1 或 2。
        width: usize,
    },
    /// 全角字符的第二列，不可独立写入。
    Continuation,
}

impl Cell {
    /// 显示宽度。
    #[must_use]
    pub fn width(&self) -> usize {
        match self {
            Self::Blank => 1,
            Self::Glyph { width, .. } => *width,
            Self::Continuation => 0,
        }
    }
}

/// 定长屏幕。
#[derive(Clone, Debug)]
pub struct Screen {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new(COLS, ROWS)
    }
}

impl Screen {
    /// 新建空白屏。
    #[must_use]
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            cells: vec![Cell::Blank; cols * rows],
        }
    }

    /// 列数。
    #[must_use]
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// 行数。
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// 清屏。
    pub fn clear(&mut self) {
        self.cells.fill(Cell::Blank);
    }

    fn index(&self, col: usize, row: usize) -> Option<usize> {
        if col < self.cols && row < self.rows {
            Some(row * self.cols + col)
        } else {
            None
        }
    }

    /// 读一格。
    #[must_use]
    pub fn cell(&self, col: usize, row: usize) -> Option<&Cell> {
        self.index(col, row).map(|i| &self.cells[i])
    }

    /// 写一格（覆盖续格时把前一个全角字符降级成空格，避免半字残留）。
    pub fn set(&mut self, col: usize, row: usize, cell: Cell) {
        let Some(i) = self.index(col, row) else {
            return;
        };
        // 目标格原本是全角字符的后半：清掉前半。
        if matches!(self.cells[i], Cell::Continuation) && col > 0 {
            if let Some(prev) = self.index(col - 1, row) {
                self.cells[prev] = Cell::Blank;
            }
        }
        // 目标格原本是全角字符的前半：清掉后半。
        if let Cell::Glyph { width: 2, .. } = self.cells[i] {
            if let Some(next) = self.index(col + 1, row) {
                self.cells[next] = Cell::Blank;
            }
        }
        self.cells[i] = cell;
    }

    /// 在 `(col, row)` 写一段文本，超出右边折到下一行；返回写完后的光标位置。
    ///
    /// 折行规则与 YTHT 一致：写满一行就换行，不截断长文本。
    pub fn put_str(&mut self, mut col: usize, mut row: usize, text: &str) -> (usize, usize) {
        for grapheme in text.graphemes(true) {
            let width = grapheme.width();
            if width == 0 {
                // 组合符：贴到前一格上（终端里语序仍正确），没有前一格就丢弃。
                if let Some(Cell::Glyph { text, .. }) = col
                    .checked_sub(1)
                    .and_then(|c| self.index(c, row))
                    .map(|i| &mut self.cells[i])
                {
                    text.push_str(grapheme);
                }
                continue;
            }
            if col + width > self.cols {
                col = 0;
                row += 1;
                if row >= self.rows {
                    break;
                }
            }
            self.set(
                col,
                row,
                Cell::Glyph {
                    text: grapheme.to_owned(),
                    width,
                },
            );
            if width == 2 {
                self.set(col + 1, row, Cell::Continuation);
            }
            col += width;
        }
        (col, row)
    }

    /// 整屏序列化成文本（每行右侧补空格、行尾去尾随空白），用于快照测试与日志。
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(self.cols * self.rows);
        for row in 0..self.rows {
            let mut line = String::new();
            for col in 0..self.cols {
                match &self.cells[row * self.cols + col] {
                    Cell::Blank => line.push(' '),
                    // 续格不产出任何字符：全角字已经在前一格写过了。
                    Cell::Continuation => {}
                    Cell::Glyph { text, .. } => line.push_str(text),
                }
            }
            out.push_str(line.trim_end());
            if row + 1 != self.rows {
                out.push('\n');
            }
        }
        out
    }

    /// 一行去掉尾随空白后的文本。
    #[must_use]
    pub fn line(&self, row: usize) -> String {
        if row >= self.rows {
            return String::new();
        }
        let mut line = String::new();
        for col in 0..self.cols {
            match &self.cells[row * self.cols + col] {
                Cell::Blank => line.push(' '),
                Cell::Continuation => {}
                Cell::Glyph { text, .. } => line.push_str(text),
            }
        }
        line.trim_end().to_owned()
    }
}

/// 按 cell 宽度折行（不截断、不补空格），供 banner 与长文本使用。
#[must_use]
pub fn wrap_cells(text: &str, cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut width = 0usize;
    for grapheme in text.graphemes(true) {
        let w = grapheme.width();
        if width + w > cols && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
            width = 0;
        }
        current.push_str(grapheme);
        width += w;
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// 文本的 cell 宽度（不是字节数、不是字符数）。
#[must_use]
pub fn cell_width(text: &str) -> usize {
    text.width()
}

/// 按 cell 宽度截断，**不补空格**。列表行、标题栏用它，避免长标题把整行挤出去。
#[must_use]
pub fn truncate_cells(text: &str, cols: usize) -> String {
    let mut out = String::new();
    let mut width = 0usize;
    for grapheme in text.graphemes(true) {
        let w = grapheme.width();
        if width + w > cols {
            break;
        }
        out.push_str(grapheme);
        width += w;
    }
    out
}

/// 截断到 `cols` 再用空格补满，得到**恰好 `cols` 格**的一行。
///
/// 全屏重绘时每行定长可以省掉“清到行尾”的转义序列，也让逐行 diff 的测试好写。
#[must_use]
pub fn fit_cells(text: &str, cols: usize) -> String {
    if text.contains('\x1b') {
        // 带 SGR 的行不能按字节宽截断，交给 `sgr` 走"ESC 不占格"的路径。
        return sgr::fit_styled(text, cols);
    }
    let mut out = truncate_cells(text, cols);
    let width = cell_width(&out);
    out.push_str(&" ".repeat(cols.saturating_sub(width)));
    out
}
