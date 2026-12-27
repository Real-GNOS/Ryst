//! 两人对聊：YTHT `src/talk.c` 的 `ttt_talk()` / `talkreply()` / `do_talk()` 语义。
//!
//! 原版的拓扑是**两个 telnet 进程 + 一条临时 TCP + 两个信号**：呼叫方 `bind` 一个
//! 随机端口、把端口写进自己的 `utmp`（`sockactive`/`sockaddr`/`destuid`），再
//! `kill(pid, SIGUSR1)` 把对方从 `igetkey()` 里捅醒；被呼叫人 `talkreply()` 连回
//! 那个端口，写一个字节 `y`（答应）或 `a`..`n`（八种拒绝理由）或 `m`（留言），
//! 之后双方在 `do_talk()` 里逐字符镜像。
//!
//! 单进程的 Ryst 没有“另一个 pid”可捅，也不需要有：所有会话都在同一个进程里，
//! 呼叫就是往对方的**事件队列**里塞一条 `Page`，应答就是往呼叫方的队列里塞
//! `Accepted`/`Refused`。会话层每 200ms 轮询一次自己的队列，可观察行为与原版一致
//! （对方屏幕上出现“正在呼叫你”，答应后进入半屏对聊）。
//!
//! 逐字符镜像这里退化成**按行投递**：原版镜像的意义是让对面看见你正在敲的字，
//! 而 Ryst 的每次键盘事件都要过一次 `tokio` 轮询，逐字符投递带来的实时感并不会
//! 比整行好多少，却要额外维护两套光标状态。差异记在 `docs/tui-style.md` §7。

use std::collections::{HashMap, VecDeque};

/// 一次呼叫最多响多久（秒），过了就当对方没在。原版是每 20 秒重呼、直到 Ctrl-D。
pub const PAGE_TIMEOUT: i64 = 60;

/// 呼叫器位（`include/bbs.h`）：接受所有人的呼叫。
pub const ALL_PAGER: u8 = 0x1;
/// 只接受好友的呼叫。
pub const FRIEND_PAGER: u8 = 0x2;
/// 接受所有人的讯息。
pub const ALLMSG_PAGER: u8 = 0x4;
/// 只接受好友的讯息。
pub const FRIENDMSG_PAGER: u8 = 0x8;

/// 登录后的默认：全开（原版 `t_pager()` 打开时就是 `ALL|FRIEND` 一起置位）。
pub const DEFAULT_PAGER: u8 = ALL_PAGER | FRIEND_PAGER | ALLMSG_PAGER | FRIENDMSG_PAGER;

/// `canpage()`：全开就都能叫，只对好友开则要求 `friend`。
#[must_use]
pub fn can_page(friend: bool, pager: u8) -> bool {
    pager & ALL_PAGER != 0 || (pager & FRIEND_PAGER != 0 && friend)
}

/// `canmsg()`：同上，但看讯息那两个位。
#[must_use]
pub fn can_message(friend: bool, pager: u8) -> bool {
    pager & ALLMSG_PAGER != 0 || (pager & FRIENDMSG_PAGER != 0 && friend)
}

/// 一个人在对聊里的样子（`struct user_info` 里够用的那几项）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// 站内 `userid`。
    pub userid: String,
    /// 昵称（`userec.username`）。
    pub nick: String,
    /// 来源（`user_info.from`，裸 IP）。
    pub from: String,
    /// 当前动态（`modes.h` 的 `mode`，见 [`crate::mode`]）。
    pub mode: u8,
    /// 最后一次动作的 unix 秒（`user_info.lasttime`）。
    pub lasttime: i64,
}

/// 一条挂起的呼叫：谁在叫我、什么时候开始叫的。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// 呼叫方 `userid`。
    pub from: String,
    /// 呼叫方昵称。
    pub from_nick: String,
    /// 开始呼叫的 unix 秒。
    pub at: i64,
}

/// 呼叫失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskError {
    /// 对方不在线（原版 `!uin.active` / `kill(pid, 0) == -1`）。
    Offline,
    /// 呼叫自己（原版 `tuid == usernum`）。
    Myself,
    /// 自己或对方已经在对聊、或对方已经有一条没处理的呼叫。
    Busy,
    /// 对方的呼叫器关了（`canpage()` 不过）。
    PagerOff,
}

/// 对聊期间收到的事。**不带成品文案**，显示文本由会话层按 Fluent 渲染。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TalkEvent {
    /// 对方发来一行。
    Line(String),
    /// 对方答应了。
    Accepted {
        /// 谁答应的。
        from: String,
        /// 对方昵称。
        from_nick: String,
    },
    /// 对方没答应，给了一条理由（原版 `refuse[8]` 的一个下标）。
    Refused {
        /// 谁拒绝的。
        from: String,
        /// 对方昵称。
        from_nick: String,
        /// 理由本体（会话层已按 Fluent 取好）。
        reason: String,
    },
    /// 对方挂了（Ctrl-D 或掉线）。
    Hangup,
}

#[derive(Default)]
struct Slot {
    nick: String,
    from: String,
    mode: u8,
    lasttime: i64,
    pager: u8,
    /// 被站务踢了（原版 `kick_user()` 发 `SIGHUP`，这里由会话自己发现）。
    kicked: bool,
    events: VecDeque<TalkEvent>,
    partner: Option<String>,
    page: Option<Page>,
}

/// 全站在线表 + 对聊配对表。`ryst serve` 一个进程一份，和 [`crate::Hub`] 一样由
/// 会话层用 `Arc<Mutex<_>>` 共享。
#[derive(Default)]
pub struct Talks {
    slots: HashMap<String, Slot>,
    /// `Announceall`/`wall` 广播：还没被各会话取走的一行行话。
    walls: Vec<String>,
}

impl Talks {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 上线：进在线表，呼叫器按默认全开。重复上线只更新昵称。
    pub fn enter(&mut self, userid: &str, nick: &str, from: &str, now: i64) {
        let slot = self.slots.entry(userid.to_owned()).or_default();
        slot.nick = nick.to_owned();
        slot.from = from.to_owned();
        slot.lasttime = now;
        slot.pager = DEFAULT_PAGER;
    }

    /// 全站广播（`comm_lists.c` 的 `Announceall`／`xyz.c` 的 `wall`）。
    ///
    /// 原版是往每个会话的 tty 直接 `prints`；Ryst 里各会话各在一个任务里，
    /// 所以改成入队，会话轮询时取走。
    pub fn wall(&mut self, text: &str) {
        self.walls.push(text.to_owned());
    }

    /// 取走所有待播的广播。
    pub fn take_walls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.walls)
    }

    /// 报一下“人还在、在干什么”（`w` 的空闲时间就靠这个）。
    pub fn touch(&mut self, userid: &str, mode: u8, now: i64) {
        if let Some(slot) = self.slots.get_mut(userid) {
            slot.mode = mode;
            slot.lasttime = now;
        }
    }

    /// 当前呼叫器开关。
    #[must_use]
    pub fn pager(&self, userid: &str) -> u8 {
        self.slots.get(userid).map_or(0, |slot| slot.pager)
    }

    /// 设置呼叫器开关（`t_pager()` 用；界面开关见 ROADMAP）。
    pub fn set_pager(&mut self, userid: &str, pager: u8) {
        if let Some(slot) = self.slots.get_mut(userid) {
            slot.pager = pager;
        }
    }

    /// 踢人（`killer.c` / `list.c` 的 `k`）：只置标记，会话在 200ms 轮询里自己发现。
    ///
    /// 返回 `false` 表示这人不在线。
    pub fn kick(&mut self, userid: &str) -> bool {
        match self.slots.get_mut(userid) {
            Some(slot) => {
                slot.kicked = true;
                true
            }
            None => false,
        }
    }

    /// 我是不是被踢了。
    #[must_use]
    pub fn kicked(&self, userid: &str) -> bool {
        self.slots.get(userid).is_some_and(|slot| slot.kicked)
    }

    /// 下线：解除配对（对方收到 [`TalkEvent::Hangup`]），并从在线表里删掉。
    pub fn leave(&mut self, userid: &str) {
        self.hangup(userid);
        self.slots.remove(userid);
    }

    /// 在线吗。
    #[must_use]
    pub fn online(&self, userid: &str) -> bool {
        self.slots.contains_key(userid)
    }

    /// 昵称。
    #[must_use]
    pub fn nick(&self, userid: &str) -> Option<&str> {
        self.slots.get(userid).map(|slot| slot.nick.as_str())
    }

    /// 在线的人（按 `userid` 排序，给“对方已离开”和 M3 的 `w` 用）。
    #[must_use]
    pub fn online_peers(&self) -> Vec<Peer> {
        let mut peers: Vec<Peer> = self
            .slots
            .iter()
            .map(|(userid, slot)| Peer {
                userid: userid.clone(),
                nick: slot.nick.clone(),
                from: slot.from.clone(),
                mode: slot.mode,
                lasttime: slot.lasttime,
            })
            .collect();
        peers.sort_by(|a, b| a.userid.cmp(&b.userid));
        peers
    }

    /// 正在和谁聊。
    #[must_use]
    pub fn partner(&self, userid: &str) -> Option<&str> {
        self.slots
            .get(userid)
            .and_then(|slot| slot.partner.as_deref())
    }

    /// 谁在叫我（还没答的那条）。
    #[must_use]
    pub fn pending(&self, userid: &str) -> Option<&Page> {
        self.slots.get(userid).and_then(|slot| slot.page.as_ref())
    }

    /// 呼叫 `to`。
    ///
    /// # Errors
    ///
    /// 自己不在线、呼叫自己、对方不在线、自己/对方已在对聊、对方已有一条没处理的
    /// 呼叫时返回对应的 [`AskError`]。
    pub fn ask(&mut self, from: &str, to: &str, now: i64) -> Result<(), AskError> {
        if from == to {
            return Err(AskError::Myself);
        }
        let Some(from_nick) = self.slots.get(from).map(|slot| slot.nick.clone()) else {
            return Err(AskError::Offline);
        };
        if !self.slots.contains_key(to) {
            return Err(AskError::Offline);
        }
        let busy = self
            .slots
            .get(from)
            .and_then(|s| s.partner.as_ref())
            .is_some()
            || self
                .slots
                .get(to)
                .is_some_and(|s| s.partner.is_some() || s.page.is_some());
        if busy {
            return Err(AskError::Busy);
        }
        // 呼叫器：全开才叫得动（好友豁免要 `friends` 表，见 ROADMAP 的好友名单）。
        if !self
            .slots
            .get(to)
            .is_some_and(|slot| can_page(false, slot.pager))
        {
            return Err(AskError::PagerOff);
        }
        if let Some(target) = self.slots.get_mut(to) {
            target.page = Some(Page {
                from: from.to_owned(),
                from_nick,
                at: now,
            });
        }
        Ok(())
    }

    /// 撤回自己发出的呼叫（等不到、按 Ctrl-D）。对方那条提示跟着消失。
    pub fn cancel(&mut self, from: &str, to: &str) {
        if let Some(target) = self.slots.get_mut(to)
            && target.page.as_ref().is_some_and(|page| page.from == from)
        {
            target.page = None;
        }
    }

    /// 应答：`accept` 为真就配对，否则把 `reason` 送回呼叫方。
    ///
    /// 返回被处理的那条呼叫（没有挂起的呼叫、或呼叫已超时就是 `None`）。
    pub fn answer(&mut self, userid: &str, accept: bool, reason: &str, now: i64) -> Option<Page> {
        let page = self.slots.get_mut(userid)?.page.take()?;
        if now - page.at > PAGE_TIMEOUT {
            // 超时了：呼叫方早已放弃，这条应答不再有意义。
            return None;
        }
        let my_nick = self
            .slots
            .get(userid)
            .map(|slot| slot.nick.clone())
            .unwrap_or_default();
        if accept {
            if let Some(caller) = self.slots.get_mut(&page.from) {
                caller.partner = Some(userid.to_owned());
                caller.events.push_back(TalkEvent::Accepted {
                    from: userid.to_owned(),
                    from_nick: my_nick,
                });
            }
            if let Some(me) = self.slots.get_mut(userid) {
                me.partner = Some(page.from.clone());
                // 自己也收一条，`talk_loop` 就不用特判“我是答应方”。
                me.events.push_back(TalkEvent::Accepted {
                    from: page.from.clone(),
                    from_nick: page.from_nick.clone(),
                });
            }
        } else if let Some(caller) = self.slots.get_mut(&page.from) {
            caller.events.push_back(TalkEvent::Refused {
                from: userid.to_owned(),
                from_nick: my_nick,
                reason: reason.to_owned(),
            });
        }
        Some(page)
    }

    /// 发一句给对方。没在聊就返回 `false`。
    pub fn say(&mut self, from: &str, line: &str) -> bool {
        let Some(partner) = self.slots.get(from).and_then(|s| s.partner.clone()) else {
            return false;
        };
        let Some(target) = self.slots.get_mut(&partner) else {
            return false;
        };
        target.events.push_back(TalkEvent::Line(line.to_owned()));
        true
    }

    /// 取走自己的事件（老的在前）。
    pub fn take(&mut self, userid: &str) -> Vec<TalkEvent> {
        let Some(slot) = self.slots.get_mut(userid) else {
            return Vec::new();
        };
        slot.events.drain(..).collect()
    }

    /// 挂断：对方收到 [`TalkEvent::Hangup`]。返回刚才的对手。
    pub fn hangup(&mut self, userid: &str) -> Option<String> {
        let partner = self.slots.get_mut(userid)?.partner.take()?;
        if let Some(other) = self.slots.get_mut(&partner) {
            other.partner = None;
            other.events.push_back(TalkEvent::Hangup);
        }
        Some(partner)
    }
}
