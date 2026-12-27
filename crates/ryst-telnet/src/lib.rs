//! telnet 选项协商：`IAC` 状态机 + `NAWS`/`TTYPE` 解码。
//!
//! 为什么不让 `tokio` 直接读字节流：BBS 的 80×24 假设全靠 NAWS 拿窗口大小，
//! 老客户端还可能只回一部分选项。把协商做成**纯状态机**（不碰 socket）才能用
//! 一串字节把它测穿；`ryst-server` 只管把 `feed` 的结果接进会话。
//!
//! 覆盖的选项（YTHT `src/main.c` 实际用到的）：
//!
//! | 选项 | 码 | 处理 |
//! |---|---:|---|
//! | `ECHO` | 1 | 服务端 `WILL`（由输入回显交给客户端） |
//! | `BINARY` | 0 | 双向 `WILL`/`DO`（否则客户端按 7 位截断，中文输入丢字节） |
//! | `SGA` | 3 | 服务端 `WILL`（关闭小包合并） |
//! | `TTYPE` | 24 | 服务端 `DO`，收到 `IS` 后记下终端类型 |
//! | `NAWS` | 31 | 服务端 `DO`，收到窗口大小后覆盖 80×24 |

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

/// 解析出的协议事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// 普通数据，直接交给会话层。
    Data(Vec<u8>),
    /// 窗口大小（列、行）。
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
    SubStart(u8),
    Sub(u8),
    SubIac(u8),
}

/// telnet 解码器。一次会话一个实例，喂字节、取事件、取要回写的字节。
#[derive(Clone, Debug)]
pub struct TelnetCodec {
    state: State,
    pending: Vec<u8>,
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

    /// 会话建立时要先发给客户端的协商字节。
    ///
    /// `WILL BINARY` + `DO BINARY` 放在最前：客户端一旦进了 8 位模式，
    /// 中文的 UTF-8 里那些 `0x9D`/`0x91` 才不会被当成 `Ctrl-]`/`Ctrl-Q` 吃掉。
    #[must_use]
    pub fn greeting(&self) -> Vec<u8> {
        vec![
            IAC, WILL, OPT_BINARY, IAC, DO, OPT_BINARY, IAC, WILL, OPT_ECHO, IAC, WILL, OPT_SGA,
            IAC, DO, OPT_TTYPE, IAC, DO, OPT_NAWS,
        ]
    }

    /// 取走需要回写给客户端的字节（`TTYPE SEND` 的应答等）。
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
                        self.state = State::SubStart(0);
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
                    // 客户端同意 TTYPE 时，主动要一次终端类型。
                    if command == DO && *byte == OPT_TTYPE {
                        self.replies
                            .extend_from_slice(&[IAC, SB, OPT_TTYPE, 1, IAC, SE]);
                    }
                    self.state = State::Data;
                }
                State::SubStart(_) => {
                    self.state = State::Sub(*byte);
                    self.pending.clear();
                }
                State::Sub(option) => {
                    if *byte == IAC {
                        self.state = State::SubIac(option);
                    } else {
                        self.pending.push(*byte);
                    }
                }
                State::SubIac(option) => {
                    if *byte == SE {
                        self.finish_subnegotiation(option, &mut events);
                    }
                    self.state = State::Data;
                }
            }
        }
        // 只有回到数据态才能把缓冲当成正文；子协商/命令中途的字节不是数据。
        if matches!(self.state, State::Data) {
            self.flush_data(&mut events);
        }
        events
    }

    fn flush_data(&mut self, events: &mut Vec<Event>) {
        if !self.pending.is_empty() {
            events.push(Event::Data(std::mem::take(&mut self.pending)));
        }
    }

    fn finish_subnegotiation(&mut self, option: u8, events: &mut Vec<Event>) {
        let payload = std::mem::take(&mut self.pending);
        match option {
            OPT_NAWS if payload.len() >= 4 => {
                let cols = u16::from_be_bytes([payload[0], payload[1]]);
                let rows = u16::from_be_bytes([payload[2], payload[3]]);
                // 客户端报 0 时不要照单全收：0 列屏幕上什么都画不出来。
                if cols > 0 && rows > 0 {
                    self.cols = cols;
                    self.rows = rows;
                    events.push(Event::WindowSize { cols, rows });
                }
            }
            OPT_TTYPE if payload.len() >= 2 && payload[0] == 0 => {
                let term = payload[1..].to_vec();
                self.term = term.clone();
                events.push(Event::TerminalType(term));
            }
            _ => {}
        }
    }
}
