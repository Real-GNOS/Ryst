//! 聊天室：YTHT `src/chat.c` 的房间、代号、话题与行内命令语义（M2）。
//!
//! 原版的拓扑是**两个进程 + 一条 TCP**：telnet 进程（`chat.c` `ent_chat()`）连到
//! 独立守护进程 `bin/bbschatd` 的 `CHATPORT1..4`（7201–7204），登录发 `/!`，
//! 退出发 `/b`，其余行原样广播。`bbschatd` 的源码不在本仓库的克隆里，服务端
//! 行格式无从逐字对齐，所以这里只复刻**客户端可观察的语义**：
//!
//! | 原版 | 这里 |
//! |---|---|
//! | 四个固定房间，名字见 `include/chat.h` `CHATNAME1..4` | [`ROOM_NAMES`] |
//! | 代号 8 字节，`BADCIDCHARS " *:/"` 换成 `_` | [`fix_chatid`] |
//! | `/n` 改代号、`/r` 换房、`/t` 话题、`/c` 清屏、`/b` 退出、`/d` 时间 | [`Command`] |
//! | 同一房间内广播，进入/离开有系统行 | [`Hub`] |
//! | 一个进程一个房间、跨机连线 | 单进程多房间，会话直连（见 `docs/tui-style.md` §6） |
//!
//! 本 crate 不含任何 IO 与界面：房间状态、命令解析、可见行都在这里，
//! 屏幕由 `ryst-server` 的会话按 `ryst_tui::ytht` 的聊天室版式绘制。

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod mode;
pub mod talk;

use std::collections::VecDeque;

use unicode_width::UnicodeWidthChar;

/// 房间名字，下标即房间号减一（`include/chat.h` 的 `CHATNAME1..4`）。
pub const ROOM_NAMES: [&str; 4] = ["国际会议厅", "咖啡红茶馆", "版主会议室", "管理者会议室"];

/// 聊天代号的**显示宽度**上限（`CHAT_IDLEN = 9`，留一个 `\0`；原版按字节算，
/// 这里按 cell 算，所以 4 个汉字、8 个 ASCII 字符都放得下）。
pub const CHAT_IDLEN: usize = 8;

/// 代号里不许出现的字符（`BADCIDCHARS " *:/"`），会被换成 `_`。
pub const BAD_CHAT_ID_CHARS: [char; 4] = [' ', '*', ':', '/'];

/// 一句发言的字符上限（`chat.c` 输入框 `currchar < 68`）。
pub const MAX_SAY_CHARS: usize = 68;

/// 每个房间保留的历史行数（够翻一屏还富余；YTHT 不保留历史，见文档“有意差异”）。
pub const HISTORY_LINES: usize = 200;

/// 进房间的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// 这个代号已经有人用了（`CHAT_LOGIN_EXISTS`）。
    Exists,
    /// 修完还是空代号（`CHAT_LOGIN_INVALID`）。
    Empty,
    /// 房间号超出 1..=4。
    BadRoom,
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists => f.write_str("这个代号已经有人用了"),
            Self::Empty => f.write_str("这个代号是错误的"),
            Self::BadRoom => f.write_str("没有这个房间"),
        }
    }
}

/// 一个在线的人。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// 聊天代号（8 字节以内，已过 [`fix_chatid`]）。
    pub chatid: String,
    /// 站内 `userid`。
    pub userid: String,
    /// 昵称（GBK 已解码成 UTF-8）。
    pub nick: String,
}

/// 房间里发生的事。**不带任何成品文案**：显示文本由会话层按 Fluent 渲染
/// （`AGENTS.md` §1.3 禁止代码里出现面向用户的字面量）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// 有人进来。
    Enter(String),
    /// 有人离开。
    Leave(String),
    /// 话题被改。
    Topic(String),
    /// 有人改了代号：旧 → 新。
    Rename(String, String),
    /// 有人说话。
    Say {
        /// 说话人的聊天代号。
        chatid: String,
        /// 说的内容。
        text: String,
    },
}

/// 房间里的一行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 全局递增序号；客户端拿它“从我看到的最后一行之后取”。
    pub seq: u64,
    /// 这一行是什么事。
    pub event: Event,
}

/// 一个房间。
#[derive(Clone, Debug, Default)]
pub struct Room {
    topic: String,
    peers: Vec<Peer>,
    lines: VecDeque<Line>,
}

impl Room {
    /// 房间话题（`buftopic`），空串表示没设。
    #[must_use]
    pub fn topic(&self) -> &str {
        &self.topic
    }

    /// 房间里的人，按进来的先后。
    #[must_use]
    pub fn peers(&self) -> &[Peer] {
        &self.peers
    }

    /// 房间里已有的行（老的在前）。
    #[must_use]
    pub fn lines(&self) -> &VecDeque<Line> {
        &self.lines
    }

    /// 最近 `rows` 行，给刚进来的人铺满屏幕。
    #[must_use]
    pub fn tail(&self, rows: usize) -> Vec<Line> {
        let skip = self.lines.len().saturating_sub(rows);
        self.lines.iter().skip(skip).cloned().collect()
    }

    /// 序号大于 `after` 的行。
    #[must_use]
    pub fn after(&self, after: u64) -> Vec<Line> {
        self.lines
            .iter()
            .filter(|line| line.seq > after)
            .cloned()
            .collect()
    }

    /// 最后一行序号；空房间为 0。
    #[must_use]
    pub fn last_seq(&self) -> u64 {
        self.lines.back().map_or(0, |line| line.seq)
    }
}

/// 行内命令（`chat.c chat_cmd()`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// 普通发言。
    Say(String),
    /// `/b`：离开聊天室。
    Quit,
    /// `/c`：清屏（只清自己屏幕，不动别人的）。
    Clear,
    /// `/n <代号>`：改代号。
    Nick(String),
    /// `/r <房间号>`：换房间。
    Room(u8),
    /// `/t <话题>`：改房间话题。
    Topic(String),
    /// `/d`：报时间。
    Date,
    /// `/h`：帮助。
    Help,
    /// 认不出的 `/xxx`：原样当发言发（`chat_cmd()` 返回 0 的语义）。
    Unknown(String),
}

/// 解析一行输入。以 `/` 开头且能认出才当命令，否则一律是发言。
#[must_use]
pub fn parse(line: &str) -> Command {
    let line = line.trim_end_matches(['\r', '\n']);
    let Some(rest) = line.strip_prefix('/') else {
        return Command::Say(line.to_owned());
    };
    let (name, arg) = match rest.find(char::is_whitespace) {
        Some(index) => (&rest[..index], rest[index..].trim()),
        None => (rest, ""),
    };
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "b" => Command::Quit,
        "c" => Command::Clear,
        "d" => Command::Date,
        "h" => Command::Help,
        "n" if !arg.is_empty() => Command::Nick(arg.to_owned()),
        "t" if !arg.is_empty() => Command::Topic(arg.to_owned()),
        "r" if !arg.is_empty() => match arg.parse::<u8>() {
            Ok(room) if (1..=ROOM_NAMES.len() as u8).contains(&room) => Command::Room(room),
            _ => Command::Unknown(line.to_owned()),
        },
        "" => Command::Say(line.to_owned()),
        _ => Command::Unknown(line.to_owned()),
    }
}

/// 把代号规整成 YTHT 的样子：`BADCIDCHARS` 换 `_`，按显示宽度截到 8 cell 以内。
#[must_use]
pub fn fix_chatid(raw: &str) -> String {
    let mut out = String::new();
    let mut used = 0usize;
    for ch in raw.chars().take(MAX_SAY_CHARS) {
        let ch = if BAD_CHAT_ID_CHARS.contains(&ch) {
            '_'
        } else {
            ch
        };
        let width = ch.width().unwrap_or(0);
        if used + width > CHAT_IDLEN {
            break;
        }
        used += width;
        out.push(ch);
    }
    out
}

/// 截发言长度（按字符，不切半个汉字）。
#[must_use]
pub fn truncate_say(text: &str) -> String {
    text.chars().take(MAX_SAY_CHARS).collect()
}

/// 多房间的聊天室。
#[derive(Clone, Debug)]
pub struct Hub {
    rooms: Vec<Room>,
    seq: u64,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    /// 四个空房间。
    #[must_use]
    pub fn new() -> Self {
        Self {
            rooms: (0..ROOM_NAMES.len()).map(|_| Room::default()).collect(),
            seq: 0,
        }
    }

    /// 房间（1..=4）。
    #[must_use]
    pub fn room(&self, id: u8) -> Option<&Room> {
        let index = usize::from(id).checked_sub(1)?;
        self.rooms.get(index)
    }

    /// 房间名；房间号非法时返回空串。
    #[must_use]
    pub fn room_name(id: u8) -> &'static str {
        usize::from(id)
            .checked_sub(1)
            .and_then(|index| ROOM_NAMES.get(index).copied())
            .unwrap_or("")
    }

    /// 进房间。代号重名 / 空代号 / 房间号不对都会被拒。
    pub fn enter(&mut self, room: u8, peer: Peer) -> Result<String, JoinError> {
        let index = usize::from(room)
            .checked_sub(1)
            .filter(|index| *index < self.rooms.len())
            .ok_or(JoinError::BadRoom)?;
        let chatid = fix_chatid(&peer.chatid);
        if chatid.is_empty() {
            return Err(JoinError::Empty);
        }
        if self.rooms[index]
            .peers
            .iter()
            .any(|other| other.chatid == chatid)
        {
            return Err(JoinError::Exists);
        }
        let mut peer = peer;
        peer.chatid = chatid.clone();
        self.rooms[index].peers.push(peer);
        self.push(index, Event::Enter(chatid.clone()));
        Ok(chatid)
    }

    /// 离开房间，留一行系统消息。
    pub fn leave(&mut self, room: u8, chatid: &str) {
        let Some(index) = usize::from(room).checked_sub(1) else {
            return;
        };
        let Some(room_ref) = self.rooms.get_mut(index) else {
            return;
        };
        let before = room_ref.peers.len();
        room_ref.peers.retain(|peer| peer.chatid != chatid);
        if room_ref.peers.len() != before {
            self.push(index, Event::Leave(chatid.to_owned()));
        }
    }

    /// 说一句：广播给同房间所有人（含自己），返回是否真的发出去了。
    pub fn say(&mut self, room: u8, chatid: &str, text: &str) -> bool {
        let Some(index) = usize::from(room).checked_sub(1) else {
            return false;
        };
        let Some(room_ref) = self.rooms.get(index) else {
            return false;
        };
        if !room_ref.peers.iter().any(|peer| peer.chatid == chatid) {
            return false;
        }
        let text = truncate_say(text.trim_end_matches(['\r', '\n']));
        // 纯空白不广播（原版只要有字符就发，这里收紧，见 `docs/tui-style.md` §6）。
        if text.trim().is_empty() {
            return false;
        }
        self.push(
            index,
            Event::Say {
                chatid: chatid.to_owned(),
                text,
            },
        );
        true
    }

    /// 改话题（`/t`）：YTHT 里谁都能改，这里也一样。
    pub fn set_topic(&mut self, room: u8, topic: &str) {
        let Some(index) = usize::from(room).checked_sub(1) else {
            return;
        };
        let Some(room_ref) = self.rooms.get_mut(index) else {
            return;
        };
        room_ref.topic = topic.trim().chars().take(40).collect();
        let topic = room_ref.topic.clone();
        self.push(index, Event::Topic(topic));
    }

    /// 改代号（`/n`）；重名或空代号会被拒，原代号保持不变。
    pub fn rename(&mut self, room: u8, old: &str, new: &str) -> Result<String, JoinError> {
        let Some(index) = usize::from(room).checked_sub(1) else {
            return Err(JoinError::BadRoom);
        };
        let Some(room_ref) = self.rooms.get_mut(index) else {
            return Err(JoinError::BadRoom);
        };
        let chatid = fix_chatid(new);
        if chatid.is_empty() {
            return Err(JoinError::Empty);
        }
        if room_ref.peers.iter().any(|peer| peer.chatid == chatid) {
            return Err(JoinError::Exists);
        }
        let Some(peer) = room_ref.peers.iter_mut().find(|peer| peer.chatid == old) else {
            return Err(JoinError::Empty);
        };
        peer.chatid = chatid.clone();
        self.push(index, Event::Rename(old.to_owned(), chatid.clone()));
        Ok(chatid)
    }

    /// 换房间（`/r`）：老房间留一行，新房间留一行。
    pub fn move_room(&mut self, from: u8, to: u8, chatid: &str) -> Result<(), JoinError> {
        let to_index = usize::from(to)
            .checked_sub(1)
            .filter(|index| *index < self.rooms.len())
            .ok_or(JoinError::BadRoom)?;
        let from_index = usize::from(from)
            .checked_sub(1)
            .filter(|index| *index < self.rooms.len())
            .ok_or(JoinError::BadRoom)?;
        if from_index == to_index {
            return Ok(());
        }
        let position = self.rooms[from_index]
            .peers
            .iter()
            .position(|peer| peer.chatid == chatid)
            .ok_or(JoinError::Empty)?;
        let mut peer = self.rooms[from_index].peers.remove(position);
        peer.chatid = chatid.to_owned();
        self.push(from_index, Event::Leave(chatid.to_owned()));
        self.rooms[to_index].peers.push(peer);
        self.push(to_index, Event::Enter(chatid.to_owned()));
        Ok(())
    }

    /// 同房间的名单（按进来的先后）。
    #[must_use]
    pub fn who(&self, room: u8) -> Vec<Peer> {
        self.room(room)
            .map(|room| room.peers.clone())
            .unwrap_or_default()
    }

    /// 某个代号在哪个房间（1..=4）。
    #[must_use]
    pub fn room_of(&self, chatid: &str) -> Option<u8> {
        (1..=ROOM_NAMES.len() as u8).find(|room| {
            self.room(*room)
                .is_some_and(|room| room.peers.iter().any(|peer| peer.chatid == chatid))
        })
    }

    /// 收到新行之后，把序号推到的位置（客户端自己记录，用来增量取行）。
    #[must_use]
    pub fn last_seq(&self, room: u8) -> u64 {
        self.room(room).map_or(0, Room::last_seq)
    }

    /// 追加一行并裁到 [`HISTORY_LINES`]。
    fn push(&mut self, index: usize, event: Event) {
        self.seq += 1;
        let line = Line {
            seq: self.seq,
            event,
        };
        if let Some(room) = self.rooms.get_mut(index) {
            room.lines.push_back(line);
            while room.lines.len() > HISTORY_LINES {
                room.lines.pop_front();
            }
        }
    }
}
