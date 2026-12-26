//! 翻页器：`src/more.c`(1076) 的语义，按键做到位。
//!
//! YTHT 的 `--More--` 是 BBS 体验的核心（空格翻整屏、`j`/`k` 走行、`q` 退出），
//! 也是 telnet 客户端差异最容易暴露的地方。这里把它拆成可测的状态机：
//! **渲染**只读 [`Pager::visible`]，**按键**只经 [`Pager::key`]。
//!
//! 行宽按 cell 计算（[`crate::cell_width`]），因此中英混排的进度百分比与
//! `--More--(xx%)` 提示不会错位。

use crate::{Screen, cell_width};

/// 翻页器按键（已从字节解析出来）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PagerKey {
    /// 空格：翻一整屏（留一行重叠，和 `more.c` 一致，避免漏行）。
    Space,
    /// `j` / `↓` / 回车：下移一行。
    Down,
    /// `k` / `↑`：上移一行。
    Up,
    /// `b` / PageUp：上翻一屏。
    PageUp,
    /// `G`：跳到末尾。
    End,
    /// `g`：跳回顶部。
    Home,
    /// `q`：退出。
    Quit,
}

impl PagerKey {
    /// 把客户端发来的字节解析成按键；不认识的返回 `None`（调用方忽略）。
    #[must_use]
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            b' ' => Some(Self::Space),
            b'j' | b'\r' | b'\n' => Some(Self::Down),
            b'k' => Some(Self::Up),
            b'b' => Some(Self::PageUp),
            b'G' => Some(Self::End),
            b'g' => Some(Self::Home),
            b'q' | b'Q' => Some(Self::Quit),
            _ => None,
        }
    }
}

/// 翻页器状态。
#[derive(Clone, Debug)]
pub struct Pager {
    lines: Vec<String>,
    offset: usize,
    rows: usize,
    cols: usize,
    finished: bool,
}

impl Pager {
    /// 用一段正文创建翻页器。正文按 `\n` 切行，制表符展开成 8 格。
    #[must_use]
    pub fn new(text: &str, rows: usize, cols: usize) -> Self {
        let rows = rows.max(2);
        let lines = text
            .split('\n')
            .map(|l| l.replace('\t', "        "))
            .collect();
        Self {
            lines,
            offset: 0,
            rows,
            cols,
            finished: false,
        }
    }

    /// 总行数。
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.lines.len()
    }

    /// 顶部行号。
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// 是否已退出（`q`）。
    #[must_use]
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// 正文区行数：末行留作状态提示。
    fn body_rows(&self) -> usize {
        self.rows - 1
    }

    /// 最大顶部行号（保证末尾不留空白屏）。
    fn max_offset(&self) -> usize {
        self.lines.len().saturating_sub(self.body_rows())
    }

    /// 当前可见行。
    #[must_use]
    pub fn visible(&self) -> &[String] {
        let end = (self.offset + self.body_rows()).min(self.lines.len());
        if self.offset >= self.lines.len() {
            return &[];
        }
        &self.lines[self.offset..end]
    }

    /// 是否已经看到末尾（用于决定是否还显示 `--More--`）。
    #[must_use]
    pub fn at_end(&self) -> bool {
        self.offset >= self.max_offset()
    }

    /// 进度百分比（与 `more.c` 一样按 `offset / 可滚动行数`）。
    fn percent(&self) -> usize {
        if self.max_offset() == 0 {
            return 100;
        }
        (self.offset * 100 / self.max_offset()).min(100)
    }

    /// 处理一个按键，返回是否仍需要继续翻页（`false` = 退出）。
    pub fn key(&mut self, key: PagerKey) -> bool {
        if self.finished {
            return false;
        }
        match key {
            PagerKey::Space => {
                // 翻一屏但保留一行重叠，避免刚好跨过整屏时漏读。
                self.offset =
                    (self.offset + self.body_rows().saturating_sub(1)).min(self.max_offset());
            }
            PagerKey::Down => {
                self.offset = (self.offset + 1).min(self.max_offset());
            }
            PagerKey::Up => {
                self.offset = self.offset.saturating_sub(1);
            }
            PagerKey::PageUp => {
                self.offset = self
                    .offset
                    .saturating_sub(self.body_rows().saturating_sub(1));
            }
            PagerKey::End => {
                self.offset = self.max_offset();
            }
            PagerKey::Home => {
                self.offset = 0;
            }
            PagerKey::Quit => {
                self.finished = true;
                return false;
            }
        }
        !self.finished
    }

    /// 渲染到屏幕：正文 + 末行状态提示。
    pub fn render(&self, screen: &mut Screen) {
        screen.clear();
        for (i, line) in self.visible().iter().enumerate() {
            screen.put_str(0, i, line);
        }
        let hint = if self.finished {
            String::new()
        } else if self.at_end() {
            "-- 已到底 (100%) 按 q 退出 --".to_owned()
        } else {
            format!("--More--({}%)", self.percent())
        };
        if !hint.is_empty() {
            let width = cell_width(&hint);
            let col = self.cols.saturating_sub(width);
            screen.put_str(col, self.rows - 1, &hint);
        }
    }
}
