//! telnet 选项协商：`IAC` 状态机 + `NAWS` 解码。
//!
//! 为什么不让 `tokio` 直接读字节流：BBS 的 80×24 假设全靠 NAWS 拿窗口大小，
//! 老客户端还可能只回一部分选项。把协商做成**纯状态机**（不碰 socket）才能用
//! 一串字节把它测穿；`ryst-server` 只管把 `feed` 的结果接进会话。
//!
//! 基线是 YTHT 的**默认构建**（`src/bbsd.c:59-71 telnet_init()`，`configure.ac` 里
//! 没有 `CAN_EXEC`）：只发 5 项 `WILL ECHO` / `WILL SGA` / `WILL BINARY` /
//! `DO NAWS` / `DO BINARY`，**不协商 TTYPE**（`DO TTYPE` 两行在源码里被注释掉了）。
//!
//! | 选项 | 码 | 处理 |
//! |---|---:|---|
//! | `BINARY` | 0 | 双向 `WILL`/`DO`（否则客户端按 7 位截断，中文输入丢字节） |
//! | `ECHO` | 1 | 服务端 `WILL`（回显交给客户端） |
//! | `SGA` | 3 | 服务端 `WILL`（关闭小包合并） |
//! | `TTYPE` | 24 | **不主动 `DO`**；对端先 `WILL TTYPE` 才回 `SB TTYPE SEND`（`src/tmachine.c:80-89`） |
//! | `NAWS` | 31 | 服务端 `DO`，收到窗口大小后按 `do_naws()` 夹取 |
//!
//! 子协商负载**绝不回灌成用户输入**：YTHT `src/io.c:201-268 telnet_machine()` 是
//! 流式逐字节丢掉 SB 里的内容，只有 `31`（NAWS）会被解析；`tmachine.c` 那边还有个
//! `sb_buf[64]` 的硬上限。

use ryst_tui::{COLS, ROWS};

/// `IAC`（Interpret As Command）。
pub const IAC: u8 = 255;
/// `DONT`。
pub const DONT: u8 = 254;
/// `DO`。
pub const DO: u8 = 253;
/// `WONT`。
pub const WONT: u8 = 252;
/// `WILL`。
pub const WILL: u8 = 251;
/// `SB`（子协商开始）。
pub const SB: u8 = 250;
/// `SE`（子协商结束）。
pub const SE: u8 = 240;
/// `SB TTYPE SEND` 的 `TELQUAL_SEND`（`tmachine.c:83` 里那个 `1`）。
pub const TELQUAL_SEND: u8 = 1;
/// `SB TTYPE IS` 的 `TELQUAL_IS`。
pub const TELQUAL_IS: u8 = 0;

/// `BINARY`（RFC 856）：不做 7 位截断，中文的 UTF-8 字节才不会被客户端 `ISTRIP` 折掉。
pub const OPT_BINARY: u8 = 0;
/// `ECHO` 选项。
pub const OPT_ECHO: u8 = 1;
/// `SGA`（Suppress Go Ahead）选项。
pub const OPT_SGA: u8 = 3;
/// `TTYPE` 选项。
pub const OPT_TTYPE: u8 = 24;
/// `NAWS` 选项。
pub const OPT_NAWS: u8 = 31;

/// 最小列数（`do_naws()`：`col < 80` 一律 80）。
pub const MIN_COLS: u16 = 80;
/// 最大列数（`do_naws()`：`col > 240` 一律 240）。
pub const MAX_COLS: u16 = 240;
/// 最小行数（`do_naws()`：`ln < 24` 一律 24）。
pub const MIN_ROWS: u16 = 24;
/// 最大行数（`MAXT_LINES`；超了也回到 24，照抄 `do_naws()`）。
pub const MAX_ROWS: u16 = 100;
/// 子协商负载上限（`tmachine.c` 的 `sb_buf[64]`）。
pub const MAX_SUB: usize = 64;

/// 按 `src/smth_screen.c:1009 do_naws()` 夹取窗口尺寸。
///
/// 原版的行为不对称，照抄：列是**夹**（`<80 → 80`、`>240 → 240`），
/// 行是**越界就退回 24**（`ln < 24 || ln > MAXT_LINES → 24`）。
#[must_use]
// 行**不是**夹：`do_naws()` 里越界一律回 24（哪怕给了 60 行也回 24），
// 所以不能用 `clamp` —— clippy 的 `manual_clamp` 在这里恰好是错的建议。
#[allow(clippy::manual_clamp)]
pub fn clamp_window(cols: u16, rows: u16) -> (u16, u16) {
    let rows = if !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
        MIN_ROWS
    } else {
        rows
    };
    let cols = cols.clamp(MIN_COLS, MAX_COLS);
    (cols, rows)
}

/// 把要写出去的字节里的 `0xFF` 翻成 `IAC IAC`（`src/io.c:116-156 ochar()/output()`）。
///
/// telnet 协议里 `0xFF` 是命令引导字节，正文里出现必须双写；否则客户端的
/// 状态机会把它后面的字节当命令吃掉。Ryst 现在只发 UTF-8（不会出现 `0xFF`），
/// 但 M3 的 GBK 站编码选项一生效就会撞上，这条先按原版补齐。
#[must_use]
pub fn escape_out(input: &[u8]) -> Vec<u8> {
    let extra = input.iter().filter(|byte| **byte == IAC).count();
    if extra == 0 {
        return input.to_vec();
    }
    let mut out = Vec::with_capacity(input.len() + extra);
    for &byte in input {
        out.push(byte);
        if byte == IAC {
            out.push(IAC);
        }
    }
    out
}

/// 解析出的协议事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// 普通数据，直接交给会话层。
    Data(Vec<u8>),
    /// 窗口大小（列、行），已按 [`clamp_window`] 夹过。
    WindowSize {
        /// 列数。
        cols: u16,
        /// 行数。
        rows: u16,
    },
    /// 终端类型（如 `XTERM-256COLOR`），已按 `IS` 之后的原始字节给出。
    TerminalType(Vec<u8>),
    /// 对端对某选项的应答（`DO`/`DONT`/`WILL`/`WONT`），会话层一般只看日志。
    Option {
        /// 命令字节（`DO` 等）。
        command: u8,
        /// 选项码。
        option: u8,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    Negotiating(u8),
    SubStart,
    Sub(u8),
    SubIac(u8),
}

/// telnet 解码器。一次会话一个实例，喂字节、取事件、取要回写的字节。
#[derive(Clone, Debug)]
pub struct TelnetCodec {
    state: State,
    /// 数据缓冲（只在 `Data` 态累积，子协商期间一个字节都不进来）。
    pending: Vec<u8>,
    /// 子协商负载，独立于数据缓冲，容量封顶 [`MAX_SUB`]。
    sub: Vec<u8>,
    /// 子协商是否因为超长已经作废。
    sub_overflow: bool,
    replies: Vec<u8>,
    cols: u16,
    rows: u16,
    term: Vec<u8>,
}

impl Default for TelnetCodec {
    fn default() -> Self {
        Self::new()
    }
}

impl TelnetCodec {
    /// 新建；窗口默认 80×24（`AGENTS.md` 的兜底尺寸）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Data,
            pending: Vec::new(),
            sub: Vec::new(),
            sub_overflow: false,
            replies: Vec::new(),
            cols: COLS as u16,
            rows: ROWS as u16,
            term: Vec::new(),
        }
    }

    /// 当前列数。
    #[must_use]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// 当前行数。
    #[must_use]
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// 已知的终端类型（原始字节）。
    #[must_use]
    pub fn terminal_type(&self) -> &[u8] {
        &self.term
    }

    /// 会话建立时要先发给客户端的协商字节（`src/bbsd.c:59-71 telnet_init()`，顺序照抄）。
    ///
    /// 只有 5 项、没有 `TTYPE`：YTHT 默认构建就不协商它，Ryst 以前主动 `DO TTYPE`
    /// 既多一次往返，又把 `SB SEND` 的方向接反了。
    #[must_use]
    pub fn greeting(&self) -> Vec<u8> {
        vec![
            IAC, WILL, OPT_ECHO, IAC, WILL, OPT_SGA, IAC, WILL, OPT_BINARY, IAC, DO, OPT_NAWS, IAC,
            DO, OPT_BINARY,
        ]
    }

    /// 取走需要回写给客户端的字节（`WILL TTYPE` 之后那次 `SB TTYPE SEND`）。
    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    /// 喂一段字节，返回解析出的事件（保持顺序：数据段按到达顺序切分）。
    pub fn feed(&mut self, input: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for byte in input {
            match self.state {
                State::Data => {
                    if *byte == IAC {
                        // 先不 flush：紧跟其后的可能是 `IAC IAC`（字面 255）。
                        self.state = State::Iac;
                    } else {
                        self.pending.push(*byte);
                    }
                }
                State::Iac => match *byte {
                    IAC => {
                        // `IAC IAC` 是字面量 255。
                        self.pending.push(IAC);
                        self.state = State::Data;
                    }
                    DO | DONT | WILL | WONT => {
                        self.flush_data(&mut events);
                        self.state = State::Negotiating(*byte);
                    }
                    SB => {
                        self.flush_data(&mut events);
                        self.state = State::SubStart;
                    }
                    _ => {
                        // 未知命令：吞掉，回到数据态。
                        self.flush_data(&mut events);
                        self.state = State::Data;
                    }
                },
                State::Negotiating(command) => {
                    self.flush_data(&mut events);
                    events.push(Event::Option {
                        command,
                        option: *byte,
                    });
                    // `tmachine.c:80-89`：**对端先 WILL TTYPE**，我们再要一次终端类型。
                    // 原版默认构建根本不做这一步，但客户端主动给的时候照这个方向回。
                    if command == WILL && *byte == OPT_TTYPE {
                        self.replies.extend_from_slice(&[
                            IAC,
                            SB,
                            OPT_TTYPE,
                            TELQUAL_SEND,
                            IAC,
                            SE,
                        ]);
                    }
                    // `WONT NAWS`：尺寸兜底回 80×24（`tmachine.c` 兜的是 80×25，Ryst 用 24）。
                    if command == WONT && *byte == OPT_NAWS {
                        let (cols, rows) = clamp_window(COLS as u16, ROWS as u16);
                        self.cols = cols;
                        self.rows = rows;
                    }
                    self.state = State::Data;
                }
                State::SubStart => {
                    self.sub.clear();
                    self.sub_overflow = false;
                    self.state = State::Sub(*byte);
                }
                State::Sub(option) => {
                    if *byte == IAC {
                        self.state = State::SubIac(option);
                    } else {
                        self.sub_push(*byte);
                    }
                }
                State::SubIac(option) => {
                    match *byte {
                        SE => {
                            self.finish_subnegotiation(option, &mut events);
                            self.state = State::Data;
                        }
                        IAC => {
                            // 子协商里的 `IAC IAC` 是字面 255（`tmachine.c` 的处理）。
                            self.sub_push(IAC);
                            self.state = State::Sub(option);
                        }
                        _ => {
                            // 原版对这里很糙：不认识就继续留在 SB 里等 SE，
                            // 反正 SB 的内容不会漏进输入。
                            self.state = State::Sub(option);
                        }
                    }
                }
            }
        }
        // 只有回到数据态才能把缓冲当成正文；子协商/命令中途的字节不是数据。
        if matches!(self.state, State::Data) {
            self.flush_data(&mut events);
        }
        events
    }

    fn sub_push(&mut self, byte: u8) {
        if self.sub.len() < MAX_SUB {
            self.sub.push(byte);
        } else {
            // 超长就整段作废：`tmachine.c` 的 `sb_buf` 满了同样丢。
            self.sub_overflow = true;
        }
    }

    fn flush_data(&mut self, events: &mut Vec<Event>) {
        if !self.pending.is_empty() {
            events.push(Event::Data(std::mem::take(&mut self.pending)));
        }
    }

    fn finish_subnegotiation(&mut self, option: u8, events: &mut Vec<Event>) {
        // `sub` 与 `pending` 是两个缓冲：这里取走的只有子协商负载，
        // 绝不可能把 SB 里的字节当成用户输入吐出去。
        let payload = std::mem::take(&mut self.sub);
        let overflow = std::mem::take(&mut self.sub_overflow);
        if overflow {
            return;
        }
        match option {
            OPT_NAWS if payload.len() >= 4 => {
                let cols = u16::from_be_bytes([payload[0], payload[1]]);
                let rows = u16::from_be_bytes([payload[2], payload[3]]);
                // 0 尺寸不照单全收（屏幕上什么都画不出来），其余按 `do_naws()` 夹。
                if cols > 0 && rows > 0 {
                    let (cols, rows) = clamp_window(cols, rows);
                    self.cols = cols;
                    self.rows = rows;
                    events.push(Event::WindowSize { cols, rows });
                }
            }
            OPT_TTYPE if payload.len() >= 2 && payload[0] == TELQUAL_IS => {
                let term = payload[1..].to_vec();
                self.term = term.clone();
                events.push(Event::TerminalType(term));
            }
            _ => {}
        }
    }
}
