//! YTHT 列表版式的**冻结规格**（对照 `src/boards.c` 的 `printboardmain()` 与 `readdoent()`）。
//!
//! 这个模块只产出字符串，不碰 socket、不读盘：版式是给人看的固定形状，必须能用纯函数
//! 逐字符断言。**改这个文件之前先看 `docs/tui-style.md`**：版式是锁定项，没同步改规格
//! 文档与黄金测试的样式改动一律回滚。
//!
//! 列宽一律按 **cell** 计算（全角 2 格），所以不能用 `format!("{:<12}")`——那数的是
//! `char`，一个汉字就把整列顶歪。所有列位置由 [`Col`] 常量给出，行与表头都从同一组
//! 常量排版，物理上不可能错位。
//!
//! 与原版的差别（有意为之，逐条写在 `docs/tui-style.md`）：
//!
//! - 颜色：`render()` 出纯文本（版式契约、黄金比对用），`render_styled()` 在纯文本上
//!   按列区间叠 SGR（见 [`crate::sgr`]）。两者共用同一份排版代码，不会漂。
//! - 日期只有 `Mmm DD`：`makedatestar()` 后面还跟 7 格星星（`staravg50`/`hasvoted`），
//!   投票数据还没有，星星位留空。
//! - 未读列恒 `◇`：YTHT 的未读是每个用户自己的 `brc`，Ryst 还没有 per-user 已读位图。
//! - `inboard`（本版在线）与 `score`（人气）来自共享内存缓存，单进程没有计数器，按 0 打。

use crate::{cell_width, truncate_cells};

/// 版面列表每行宽度（cell）。
pub const BOARD_LINE_CELLS: usize = 75;
/// 文章列表每行宽度（cell）。
pub const ARTICLE_LINE_CELLS: usize = 75;

/// 按 **cell 宽度**截断后左对齐补空格。
#[must_use]
pub fn field(text: &str, cells: usize) -> String {
    let cut = truncate_cells(text, cells);
    let pad = cells.saturating_sub(cell_width(&cut));
    let mut out = cut;
    out.push_str(&" ".repeat(pad));
    out
}

/// 右对齐定宽（编号、计数用）。
#[must_use]
pub fn field_right(text: &str, cells: usize) -> String {
    let cut = truncate_cells(text, cells);
    let pad = cells.saturating_sub(cell_width(&cut));
    format!("{}{cut}", " ".repeat(pad))
}

/// 往行缓冲里补齐空格，直到它正好占 `col` 个 cell。
fn pad_to(line: &mut String, col: usize) {
    while cell_width(line) < col {
        line.push(' ');
    }
}

/// 版面列表的列位置（cell 列号）。
pub mod boardcol {
    /// 编号列起点。
    pub const INDEX: usize = 0;
    /// 编号列宽。
    pub const INDEX_W: usize = 4;
    /// 未读标记列（`boards.c` 是 `%4d` + 两空格，标记落在第 7 格）。
    pub const FLAG: usize = 7;
    /// 版名列。
    pub const NAME: usize = 9;
    /// 版名列宽。
    pub const NAME_W: usize = 13;
    /// 投票标记列。
    pub const VOTE: usize = 22;
    /// `[类别] 标题` 列。
    pub const LABEL: usize = 23;
    /// `[类别] 标题` 列宽。
    pub const LABEL_W: usize = 28;
    /// 状态列（`ptr->status`，Ryst 还没接只读/写保护，留空）。
    pub const STATUS: usize = 51;
    /// 版主列。
    pub const BM: usize = 52;
    /// 版主列宽。
    pub const BM_W: usize = 12;
    /// 文章数列（右对齐 4 格）。
    pub const TOTAL: usize = 65;
    /// 人气列（右对齐 6 格）。
    pub const SCORE: usize = 69;
}

/// 文章列表的列位置（cell 列号）。
pub mod articlecol {
    /// 编号列起点。
    pub const INDEX: usize = 0;
    /// 类型标记列（危险 + 类型 + 精华 三格）。
    pub const KIND: usize = 4;
    /// 作者列。
    pub const OWNER: usize = 7;
    /// 作者列宽。
    pub const OWNER_W: usize = 12;
    /// 日期列（`Mmm DD`）。
    pub const DATE: usize = 20;
    /// 日期列宽。
    pub const DATE_W: usize = 6;
    /// 附件列（`@`）。
    pub const ATTACH: usize = 27;
    /// 帖子标记 `●`。
    pub const MARK: usize = 28;
    /// 标题列。
    pub const TITLE: usize = 30;
    /// 标题列宽。
    pub const TITLE_W: usize = 45;
}

/// 版面列表表头。文案与 YTHT 一致：`编号 未 讨论区名称 V 类别 … 管理员 …`。
#[must_use]
pub fn board_header() -> String {
    use boardcol::*;
    let mut s = String::new();
    s.push_str(&field_right("编号", INDEX_W));
    // YTHT 的表头把“未”放在第 6 格（比数据行的标记早一格），版名仍与数据行对齐在 9。
    pad_to(&mut s, FLAG - 1);
    s.push('未');
    pad_to(&mut s, NAME);
    s.push_str(&field("讨论区名称", NAME_W));
    pad_to(&mut s, VOTE);
    s.push('V');
    pad_to(&mut s, LABEL);
    s.push_str("类别");
    pad_to(&mut s, BM);
    s.push_str(&field("管理员", BM_W));
    pad_to(&mut s, TOTAL);
    s.push_str(&field_right("文章", 4));
    pad_to(&mut s, SCORE);
    s.push_str(&field_right("人气", 6));
    s
}

/// 版面列表的一行。
pub struct BoardRow<'a> {
    /// 序号（1 起）。
    pub index: usize,
    /// 版名（`boardheader.filename`）。
    pub name: &'a str,
    /// 版面类别字符（`boardheader.type`）。
    pub kind: char,
    /// 版面标题（已转 UTF-8）。
    pub title: &'a str,
    /// 版主 userid（空则显示“诚征版主中”）。
    pub bm: &'a str,
    /// 文章数（`getlastpost()` 的 `total`，含洞，与 C 侧一致）。
    pub total: u32,
    /// 人气（Ryst 暂无，恒 0）。
    pub score: i64,
    /// 有未读（Ryst 暂无 per-user 已读位图，恒 `false`）。
    pub unread: bool,
}

impl BoardRow<'_> {
    /// 渲染成一行，列位置见 [`boardcol`]。
    #[must_use]
    pub fn render(&self) -> String {
        use boardcol::*;
        let label = format!("[{}] {}", self.kind, self.title);
        let bm = if self.bm.is_empty() {
            "诚征版主中"
        } else {
            self.bm
        };
        let mut s = String::new();
        s.push_str(&field_right(&self.index.to_string(), INDEX_W));
        pad_to(&mut s, FLAG);
        s.push(if self.unread { '◆' } else { '◇' });
        pad_to(&mut s, NAME);
        s.push_str(&field(self.name, NAME_W));
        pad_to(&mut s, LABEL);
        s.push_str(&field(&label, LABEL_W));
        pad_to(&mut s, BM);
        s.push_str(&field(bm, BM_W));
        pad_to(&mut s, TOTAL);
        s.push_str(&field_right(&self.total.to_string(), 4));
        pad_to(&mut s, SCORE);
        s.push_str(&field_right(&self.score.to_string(), 6));
        s
    }

    /// 同 [`Self::render`]，但按列叠色：编号青、版名绿、标题白。
    #[must_use]
    pub fn render_styled(&self) -> String {
        use crate::sgr;
        use boardcol::*;
        crate::sgr::paint_spans(
            &self.render(),
            &[
                (0, INDEX_W, sgr::INDEX),
                (NAME, NAME + NAME_W, sgr::BOARD),
                (LABEL + 4, LABEL + LABEL_W, sgr::TITLE),
            ],
        )
    }
}

/// 版面列表表头，带颜色（整行蓝底白字，`boards.c:491`）。
#[must_use]
pub fn board_header_styled() -> String {
    crate::sgr::paint(crate::sgr::HEADER, &board_header())
}

/// 文章列表表头，带颜色。
#[must_use]
pub fn article_header_styled(board_title: &str) -> String {
    crate::sgr::paint(crate::sgr::HEADER, &article_header(board_title))
}

/// 文章列表表头。
#[must_use]
pub fn article_header(board_title: &str) -> String {
    use articlecol::*;
    let mut s = String::new();
    s.push_str(&field_right("编号", 4));
    pad_to(&mut s, OWNER);
    s.push_str(&field("刊 登 者", OWNER_W));
    pad_to(&mut s, DATE);
    s.push_str(&field("日  期", DATE_W));
    pad_to(&mut s, TITLE);
    s.push_str(&field("标  题", TITLE_W));
    let _ = board_title; // 版名在上方标题行，表头不重复占列
    s
}

/// 文章列表的一行。
pub struct ArticleRow<'a> {
    /// 序号（1 起）。
    pub index: usize,
    /// 作者（`owner`）。
    pub owner: &'a str,
    /// 日期 `Mmm DD`（取自 `filetime`，对应 `makedatestar` 的 6 字节）。
    pub date: &'a str,
    /// 标题（已转 UTF-8）。
    pub title: &'a str,
    /// 类型字符：文摘 `g`/`G`、删除 `X`、未读 `*`、普通空格。
    pub kind: char,
    /// 有附件（`FH_ATTACHED`），显示 `@`。
    pub attached: bool,
}

impl ArticleRow<'_> {
    /// 渲染成一行，列位置见 [`articlecol`]。
    #[must_use]
    pub fn render(&self) -> String {
        use articlecol::*;
        let mut s = String::new();
        s.push_str(&field_right(&self.index.to_string(), 4));
        pad_to(&mut s, KIND);
        s.push_str(&format!(" {} ", self.kind));
        pad_to(&mut s, OWNER);
        s.push_str(&field(self.owner, OWNER_W));
        pad_to(&mut s, DATE);
        s.push_str(&field(self.date, DATE_W));
        pad_to(&mut s, ATTACH);
        s.push(if self.attached { '@' } else { ' ' });
        pad_to(&mut s, MARK);
        s.push('●');
        pad_to(&mut s, TITLE);
        s.push_str(&field(self.title, TITLE_W));
        s
    }

    /// 同 [`Self::render`]，但按列叠色：编号青、作者黄、未读点红、标题白。
    #[must_use]
    pub fn render_styled(&self) -> String {
        use crate::sgr;
        use articlecol::*;
        crate::sgr::paint_spans(
            &self.render(),
            &[
                (0, 4, sgr::INDEX),
                (OWNER, OWNER + OWNER_W, sgr::OWNER),
                (MARK, MARK + 1, sgr::UNREAD),
                (TITLE, TITLE + TITLE_W, sgr::TITLE),
            ],
        )
    }
}

/// 信箱列表的列位置（`mail.c` 的 `mailtitle()` / `maildoent()`）。
pub mod mailcol {
    /// 编号列（`" %3d"`，右对齐 3 格）。
    pub const INDEX: usize = 1;
    /// 删除标记列（`FH_DEL` → `X`）。
    pub const DEL: usize = 4;
    /// 已回标记列（`FH_REPLIED` → `R`）。
    pub const REPLY: usize = 5;
    /// 已读状态列（未读 `N`、标记未读 `M`、标记已读 `m`、普通空格）。
    pub const STATUS: usize = 6;
    /// 发信者列。
    pub const OWNER: usize = 8;
    /// 发信者列宽。
    pub const OWNER_W: usize = 12;
    /// 日期列。
    pub const DATE: usize = 21;
    /// 日期列宽。
    pub const DATE_W: usize = 6;
    /// 附件列（`@`）。
    pub const ATTACH: usize = 28;
    /// `★` 列（YTHT 用它区分新信主题与 Re 信）。
    pub const STAR: usize = 29;
    /// 标题列。
    pub const TITLE: usize = 31;
    /// 标题列宽（`%.47s`）。
    pub const TITLE_W: usize = 47;
}

/// 信箱列表表头（`mailtitle()`）：`编号   发信者       日  期  标  题`。
#[must_use]
pub fn mail_header_styled() -> String {
    crate::sgr::paint(crate::sgr::HEADER, &mail_header())
}

pub fn mail_header() -> String {
    use mailcol::*;
    let mut s = String::new();
    s.push_str(&field_right("编号", 4));
    pad_to(&mut s, OWNER);
    s.push_str(&field("发信者", OWNER_W));
    pad_to(&mut s, DATE);
    s.push_str(&field("日  期", DATE_W));
    pad_to(&mut s, TITLE);
    s.push_str(&field("标  题", TITLE_W));
    s
}

/// 信箱列表的一行。
pub struct MailRow<'a> {
    /// 序号（1 起）。
    pub index: usize,
    /// 发信者 userid。
    pub owner: &'a str,
    /// 日期 `Mmm DD`，见 [`date_field`]。
    pub date: &'a str,
    /// 标题。
    pub title: &'a str,
    /// 已读（`FH_READ`）。
    pub read: bool,
    /// 已回（`FH_REPLIED`）。
    pub replied: bool,
    /// 已删（`FH_DEL`）。
    pub deleted: bool,
    /// 带附件（`FH_ATTACHED`）。
    pub attached: bool,
}

impl MailRow<'_> {
    /// 渲染成一行。
    #[must_use]
    pub fn render(&self) -> String {
        use mailcol::*;
        let status = if self.read { ' ' } else { 'N' };
        let mut s = String::new();
        s.push_str(&field_right(&self.index.to_string(), 4));
        pad_to(&mut s, DEL);
        s.push(if self.deleted { 'X' } else { ' ' });
        pad_to(&mut s, REPLY);
        s.push(if self.replied { 'R' } else { ' ' });
        pad_to(&mut s, STATUS);
        s.push(status);
        pad_to(&mut s, OWNER);
        s.push_str(&field(self.owner, OWNER_W));
        pad_to(&mut s, DATE);
        s.push_str(&field(self.date, DATE_W));
        pad_to(&mut s, ATTACH);
        s.push(if self.attached { '@' } else { ' ' });
        pad_to(&mut s, STAR);
        s.push('★');
        pad_to(&mut s, TITLE);
        s.push_str(&field(self.title, TITLE_W));
        s
    }

    /// 渲染成带颜色的一行（列位置与 [`Self::render`] 完全一致）。
    ///
    /// 配色照 `src/boards.c` / `src/mail.c`：编号青、`X`/`N` 红、发信者黄、标题亮白。
    #[must_use]
    pub fn render_styled(&self) -> String {
        use crate::sgr;
        use mailcol::*;
        let plain = self.render();
        let mut spans: Vec<(usize, usize, &'static str)> = vec![
            (INDEX, INDEX + 4, sgr::INDEX),
            (OWNER, OWNER + OWNER_W, sgr::OWNER),
            (TITLE, TITLE + TITLE_W, sgr::TITLE),
        ];
        if self.deleted {
            spans.push((DEL, DEL + 1, sgr::UNREAD));
        }
        if !self.read {
            spans.push((STATUS, STATUS + 1, sgr::UNREAD));
        }
        sgr::paint_spans(&plain, &spans)
    }
}

/// 日期列：`makedatestar()` 里 `strncpy(str + 1, ctime(&filetime) + 4, 6)` 的等价物。
///
/// `ctime` 给的是 `"Sat Dec 26 15:18:29 2026"`，从第 4 个字符取 6 个 → `"Dec 26"`；
/// 个位数日会带前导空格（`"Dec  6"`），所以这里用 `padding:space` 而不是 `zero`。
/// `filetime <= 740000000` 是 YTHT 用来表示“没有时间”的哨兵，打印 6 个空格。
#[must_use]
pub fn date_field(filetime: i32) -> String {
    const NO_TIME: &str = "      ";
    if filetime <= 740_000_000 {
        return NO_TIME.to_owned();
    }
    let Ok(stamp) = time::OffsetDateTime::from_unix_timestamp(i64::from(filetime)) else {
        return NO_TIME.to_owned();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = stamp.to_offset(offset);
    let format = time::macros::format_description!("[month repr:short] [day padding:space]");
    local.format(&format).unwrap_or_else(|_| NO_TIME.to_owned())
}

/// 聊天室顶部横幅宽度（cell）：正好一屏 80 列。
pub const CHAT_TOP_CELLS: usize = 80;

/// 聊天室的分隔线：`chat.c` 的 `msg_seperator`。
///
/// 原版是 39 个 GBK 全角破折号（2 字节 / 2 cell = 78 cell）。UTF-8 的 `U+2014`
/// 在 `unicode-width` 里是窄字符（1 cell），所以这里写 **78 个**，让屏幕上的列宽
/// 和原版一模一样；字面量长度不同，占位相同。
pub const CHAT_RULE_TEXT: &str =
    "——————————————————————————————————————————————————————————————————————————————";

/// 聊天室屏的列位置（cell 列号）。
pub mod chatcol {
    /// 顶部横幅里 `房间： X` 的宽度。
    pub const ROOM_W: usize = 20;
    /// 顶栏到 `话题：` 之间的两格。
    pub const TOPIC_LABEL: usize = ROOM_W + 2;
    /// `话题：` 本身的宽度。
    pub const TOPIC_LABEL_W: usize = 6;
    /// 话题正文起点。
    pub const TOPIC: usize = TOPIC_LABEL + TOPIC_LABEL_W;
    /// 话题正文宽度（把剩下的一直铺到第 80 格）。
    pub const TOPIC_W: usize = super::CHAT_TOP_CELLS - TOPIC;
}

/// 聊天室消息区行数：`chat.c` 的 `chatline` 从第 3 行（0 基第 2 行）滚到
/// `stop_line = t_lines - 2`（24 行屏即第 23 行、0 基第 22 行），中间 20 行。
pub const CHAT_MSG_ROWS: usize = 20;

/// 聊天室顶栏：`房间： <名字>` + `话题：<字符串>`（`ent_chat()` 的 `sprintf` 版式）。
///
/// 原版还在这行右侧放 6 格 `录音中`（`recflag`）；录音没实现，那 6 格并进话题宽度，
/// 见 `docs/tui-style.md` §6。
#[must_use]
pub fn chat_top(room_name: &str, topic: &str) -> String {
    let mut line = String::from(" ");
    line.push_str(&field(&format!("房间： {room_name}"), chatcol::ROOM_W - 1));
    line.push_str("  ");
    line.push_str(&field("话题：", chatcol::TOPIC_LABEL_W));
    line.push_str(&field(topic, chatcol::TOPIC_W));
    field(&line, CHAT_TOP_CELLS)
}

/// 聊天室分隔线（顶栏下、消息区上、输入行上各一条）。
#[must_use]
pub fn chat_rule() -> String {
    CHAT_RULE_TEXT.to_owned()
}

/// 聊天室输入行：`<代号>:` + 空格 + 正在输入的内容（超宽截断）。
#[must_use]
pub fn chat_input(chatid: &str, buffer: &str) -> String {
    let head = format!("{chatid}: ");
    let room = CHAT_TOP_CELLS.saturating_sub(cell_width(&head));
    format!("{head}{}", truncate_cells(buffer, room))
}

/// 读帖页标题行：`标题  作者 (filetime)`。
#[must_use]
pub fn reader_header(title: &str, author: &str, filetime: i32) -> String {
    format!("{}  {} ({filetime})", title, author)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(index: usize, name: &str, bm: &str, unread: bool) -> String {
        BoardRow {
            index,
            name,
            kind: 'b',
            title: "测试版",
            bm,
            total: 3,
            score: 0,
            unread,
        }
        .render()
    }

    fn article(index: usize, owner: &str, title: &str) -> String {
        ArticleRow {
            index,
            owner,
            date: "Dec 26",
            title,
            kind: ' ',
            attached: false,
        }
        .render()
    }

    #[test]
    fn board_lines_are_75_cells() {
        assert_eq!(cell_width(&board_header()), BOARD_LINE_CELLS);
        assert_eq!(
            cell_width(&board(1, "Test", "yin", false)),
            BOARD_LINE_CELLS
        );
        assert_eq!(
            cell_width(&board(1234, "LongBoardName", "", true)),
            BOARD_LINE_CELLS
        );
    }

    #[test]
    fn board_columns_are_at_declared_cells() {
        let line = board(12, "Test", "yin", true);
        let col = |needle: &str| {
            let at = line.find(needle).unwrap();
            cell_width(&line[..at])
        };
        // 编号右对齐：起点 = 列宽 − 数字宽度
        assert_eq!(col("12"), boardcol::INDEX + boardcol::INDEX_W - 2);
        assert_eq!(col("◆"), boardcol::FLAG);
        assert_eq!(col("Test"), boardcol::NAME);
        assert_eq!(col("[b] 测试版"), boardcol::LABEL);
        assert_eq!(col("yin"), boardcol::BM);
        assert_eq!(col("3"), boardcol::TOTAL + 4 - 1);
        assert_eq!(col("0"), boardcol::SCORE + 6 - 1);
    }

    #[test]
    fn empty_bm_says_recruiting() {
        let line = board(2, "Empty", "", false);
        assert!(line.contains("诚征版主中"), "{line:?}");
        assert!(line.contains("◇"), "{line:?}");
    }

    #[test]
    fn article_columns_are_at_declared_cells() {
        let line = article(7, "yin", "第一帖");
        assert_eq!(cell_width(&line), ARTICLE_LINE_CELLS);
        let col = |needle: &str| {
            let at = line.find(needle).unwrap();
            cell_width(&line[..at])
        };
        assert_eq!(col("7"), articlecol::INDEX + 4 - 1);
        assert_eq!(col("yin"), articlecol::OWNER);
        assert_eq!(col("Dec 26"), articlecol::DATE);
        assert_eq!(col("●"), articlecol::MARK);
        assert_eq!(col("第一帖"), articlecol::TITLE);
    }

    #[test]
    fn article_header_is_aligned_with_rows() {
        let h = article_header("Test");
        let r = article(1, "yin", "x");
        assert_eq!(cell_width(&h), cell_width(&r), "{h:?} / {r:?}");
        let hcol = cell_width(&h[..h.find('标').unwrap()]);
        let rcol = cell_width(&r[..r.find('x').unwrap()]);
        assert_eq!(hcol, rcol);
        let hcol = cell_width(&h[..h.find('刊').unwrap()]);
        assert_eq!(hcol, articlecol::OWNER);
    }

    #[test]
    fn mail_row_columns_are_at_declared_cells() {
        let line = MailRow {
            index: 12,
            owner: "yin",
            date: "Dec 26",
            title: "给 test 的信",
            read: false,
            replied: true,
            deleted: false,
            attached: false,
        }
        .render();
        assert_eq!(cell_width(&line), 78, "{line:?}");
        let col = |needle: &str| cell_width(&line[..line.find(needle).unwrap()]);
        // `" %3d"`：编号右对齐在 4 格里，两位数从第 2 格起。
        assert_eq!(col("12"), 2);
        assert_eq!(col("R"), mailcol::REPLY);
        assert_eq!(col("N"), mailcol::STATUS);
        assert_eq!(col("yin"), mailcol::OWNER);
        assert_eq!(col("Dec 26"), mailcol::DATE);
        assert_eq!(col("★"), mailcol::STAR);
        assert_eq!(col("给 test 的信"), mailcol::TITLE);
        assert_eq!(cell_width(&mail_header()), cell_width(&line));
    }

    #[test]
    fn date_field_is_six_cells() {
        assert_eq!(date_field(0), "      ");
        // 1798297719 = 2026 年附近；宽度必须稳定是 6，否则列会漂。
        assert_eq!(
            cell_width(&date_field(1_798_297_719)),
            6,
            "{}",
            date_field(1_798_297_719)
        );
    }

    #[test]
    fn wide_fields_pad_by_cells_not_chars() {
        let out = field("测试版面", 13); // 8 cells
        assert_eq!(cell_width(&out), 13);
        assert_eq!(out.chars().filter(|c| *c == ' ').count(), 5);
    }

    #[test]
    fn long_title_cut_by_cells() {
        let line = article(1, "yin", &"汉".repeat(40));
        assert_eq!(cell_width(&line), ARTICLE_LINE_CELLS);
    }

    #[test]
    fn chat_top_is_80_cells_and_keeps_columns() {
        let top = chat_top("国际会议厅", "今天聊 TUI");
        assert_eq!(cell_width(&top), CHAT_TOP_CELLS);
        let col = |needle: &str| {
            let at = top.find(needle).unwrap();
            cell_width(&top[..at])
        };
        assert_eq!(col("房间："), 1);
        assert_eq!(col("话题："), chatcol::TOPIC_LABEL);
        assert_eq!(col("今天聊"), chatcol::TOPIC);
        // 空话题也要把整行铺满。
        assert_eq!(cell_width(&chat_top("咖啡红茶馆", "")), CHAT_TOP_CELLS);
    }

    #[test]
    fn chat_rule_and_input_follow_the_frozen_shape() {
        assert_eq!(cell_width(&chat_rule()), 78);
        assert_eq!(chat_input("阿黄", "有人吗"), "阿黄: 有人吗");
        // 长输入按 cell 截断，不把行顶出 80 列。
        let long = "字".repeat(60);
        assert_eq!(cell_width(&chat_input("阿黄", &long)), CHAT_TOP_CELLS);
    }
}

// ---------------- 使用者列表（`list.c` 的 `print_user_info_title` / `do_userlist`）----------------

/// 使用者列表的列位置，照抄 `list.c` 的格式串
/// `" %4d%2s%s%-12.12s%s %-22.22s %s%-16.16s%s%c %c %s%-10.10s\033[m %5.5s"`。
pub mod usercol {
    /// 编号列宽。
    pub const NUM: usize = 4;
    /// 好友框（`□`）占的 2 格。
    pub const FLAG: usize = 2;
    /// `userid` 起点。
    pub const USERID: usize = 7;
    /// `userid` 列宽。
    pub const USERID_W: usize = 12;
    /// 昵称起点。
    pub const NICK: usize = 20;
    /// 昵称列宽。
    pub const NICK_W: usize = 22;
    /// 来源起点。
    pub const FROM: usize = 43;
    /// 来源列宽。
    pub const FROM_W: usize = 16;
    /// 呼叫器标记所在格。
    pub const PAGER: usize = 59;
    /// 讯息标记所在格。
    pub const MSG: usize = 61;
    /// 动态起点。
    pub const MODE: usize = 63;
    /// 动态列宽。
    pub const MODE_W: usize = 10;
    /// 空闲时间起点（右对齐）。
    pub const IDLE: usize = 74;
    /// 空闲时间列宽。
    pub const IDLE_W: usize = 5;
}

/// 使用者列表表头：` 编号  使用者代号 使用者昵称 来自 … P M 动态 时:分`。
///
/// 文案取自 `print_user_info_title()`，但走 Fluent，所以这里只排位置。
#[must_use]
pub fn user_header() -> String {
    user_header_of("编号", "使用者代号", "使用者昵称", "来自", "动态", "时:分")
}

/// 表头的可译版本（会话层传 Fluent 文案进来）。
#[must_use]
pub fn user_header_of(
    index: &str,
    userid: &str,
    nick: &str,
    from: &str,
    mode: &str,
    idle: &str,
) -> String {
    use usercol::*;
    let mut s = String::new();
    // `" 编号  "`：1 + 4 + 2，正好压住数据行的 " %4d%2s"。
    s.push(' ');
    s.push_str(&field_right(index, NUM));
    s.push_str("  ");
    s.push_str(&field(userid, USERID_W));
    s.push(' ');
    s.push_str(&field(nick, NICK_W));
    s.push(' ');
    s.push_str(&field(from, FROM_W));
    s.push('P');
    s.push(' ');
    s.push('M');
    s.push(' ');
    s.push_str(&field(mode, MODE_W));
    s.push(' ');
    s.push_str(&field_right(idle, IDLE_W));
    s
}

/// 使用者列表的一行。
pub struct UserRow<'a> {
    /// 序号（1 起，含分页偏移）。
    pub index: usize,
    /// `userid`。
    pub userid: &'a str,
    /// 昵称。
    pub nick: &'a str,
    /// 来源 IP。
    pub from: &'a str,
    /// 是不是自己的好友（决定好友框与标记）。
    pub friend: bool,
    /// 呼叫器标记（`pagerchar()`）。
    pub pager: char,
    /// 讯息标记（`msgchar()`）。
    pub msg: char,
    /// 动态文字（已按 Fluent 取好）。
    pub mode: &'a str,
    /// 动态颜色（`ModeColor()`）。
    pub mode_color: Option<&'a str>,
    /// 空闲时间（`idle_str()`：`1:05` / `7` / 三个空格）。
    pub idle: &'a str,
}

impl UserRow<'_> {
    /// 渲染成一行（纯文本，列位置见 [`usercol`]）。
    #[must_use]
    pub fn render(&self) -> String {
        use usercol::*;
        let mut s = String::new();
        s.push(' ');
        s.push_str(&field_right(&self.index.to_string(), NUM));
        // `%2s` 右对齐：框落在第二格。
        s.push(' ');
        s.push(if self.friend { '□' } else { ' ' });
        s.push_str(&field(self.userid, USERID_W));
        s.push(' ');
        s.push_str(&field(self.nick, NICK_W));
        s.push(' ');
        s.push_str(&field(self.from, FROM_W));
        s.push(self.pager);
        s.push(' ');
        s.push(self.msg);
        s.push(' ');
        s.push_str(&field(self.mode, MODE_W));
        s.push(' ');
        s.push_str(&field_right(self.idle, IDLE_W));
        s
    }

    /// 同 [`Self::render`]，但按列叠色：编号青、好友代号绿、动态按 `ModeColor()`
    /// （发帖绿、聊天室黄）——和 `do_userlist()` 里那三处 `\033[..m` 一一对应。
    #[must_use]
    pub fn render_styled(&self) -> String {
        use crate::sgr;
        use usercol::*;
        let mut spans: Vec<(usize, usize, &str)> = vec![(1, 1 + NUM, sgr::INDEX)];
        if self.friend {
            spans.push((USERID, USERID + USERID_W, sgr::BOARD));
        }
        if let Some(color) = self.mode_color {
            spans.push((MODE, MODE + MODE_W, color));
        }
        crate::sgr::paint_spans(&self.render(), &spans)
    }
}

/// 使用者列表表头，带颜色（整行蓝底白字，和版面、文章列表一致）。
#[must_use]
pub fn user_header_styled_of(header: &str) -> String {
    crate::sgr::paint(crate::sgr::HEADER, header)
}

// ---------------- 投票箱列表（`vote.c` 的 `voteexp()` / `printvote()`）----------------
//
// 两张表的列宽逐列对齐原版 sprintf：
//   表头 `"编号 开启投票箱者 开启日 %-37s   类别 天数 人数"`（79 列）
//   数据 `" %s%3d %-12.12s %-6.6s %-37.37s %c %-4.4s %3d  %4d"`（79 列）
// 中文按 cell 算，所以用 `pad_cells` 而不是 Rust 的 `{:<37}`。

/// 按 cell 宽度左对齐补满 `cols` 列（超长先截断）。
#[must_use]
pub fn pad_cells(text: &str, cols: usize) -> String {
    let mut out = crate::truncate_cells(text, cols);
    let width = crate::cell_width(&out);
    out.push_str(&" ".repeat(cols.saturating_sub(width)));
    out
}

/// 投票箱列表的表头：蓝底、37 列的主题列里写「投票主题」。
#[must_use]
pub fn paint_vote_header() -> String {
    format!(
        "\x1b[1;44m编号 开启投票箱者 开启日 {}   类别 天数 人数\x1b[m",
        pad_cells("投票主题", 37)
    )
}

/// 投票箱列表的一行。
///
/// `bold` = 还没投过（原版用高亮度表示），`open` = `VOTE_FLAG_OPENED`（`O`／空格）。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn vote_row(
    index: usize,
    userid: &str,
    date: &str,
    title: &str,
    open: bool,
    kind: &str,
    maxdays: i32,
    voted: usize,
    bold: bool,
) -> String {
    let lead = if bold { "\x1b[1m" } else { "" };
    format!(
        " {lead}{index:>3} {} {} {} {} {} {:>3}  {:>4}\x1b[m",
        pad_cells(userid, 12),
        pad_cells(date, 6),
        pad_cells(title, 37),
        if open { 'O' } else { ' ' },
        pad_cells(kind, 4),
        maxdays,
        voted,
    )
}

#[cfg(test)]
mod vote_layout_tests {
    use super::*;

    /// 只看可见格数：`cell_width` 会把转义序列当成字符算。
    fn visible(line: &str) -> usize {
        let mut out = String::new();
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                if chars.peek() == Some(&'[') {
                    chars.next();
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                continue;
            }
            out.push(c);
        }
        crate::cell_width(&out)
    }

    #[test]
    fn header_is_79_cells() {
        assert_eq!(visible(&paint_vote_header()), 79);
    }

    #[test]
    fn row_is_79_cells_with_and_without_bold() {
        let plain = vote_row(
            1,
            "sysop",
            "Nov 24",
            "要不要关站一天",
            true,
            "Sing",
            3,
            12,
            false,
        );
        assert_eq!(visible(&plain), 79);
        let bold = vote_row(2, "alice", "Dec 01", "test", false, "Yn", 7, 0, true);
        assert_eq!(visible(&bold), 79);
        assert!(bold.contains("\x1b[1m"));
    }
}
