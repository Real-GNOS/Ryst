//! 使用者动态（`libythtbbs/modes.h` 的 `mode` 常量 + `modetype.c` 的 `ModeType`）。
//!
//! 常量值逐字照抄 `modes.h`：在线表里存的是数字，显示时按 [`type_id`] 取 Fluent id。
//! 代码里**不放**中文——原版 `ModeType()` 的中文串全部搬进 `locales/*/ryst.ftl` 的
//! `mode-*`，这样 `zh-CN` 只是其中一份译文（`AGENTS.md` §1 第 3 条）。
//!
//! 颜色照抄 `ModeColor()`：发帖绿、聊天室黄。

/// 发呆。
pub const IDLE: u8 = 0;
/// 对聊。
pub const TALK: u8 = 1;
/// 注册。
pub const NEW: u8 = 2;
/// 览新文章。
pub const READNEW: u8 = 3;
/// 发帖。
pub const POSTING: u8 = 4;
/// 处理信笺。
pub const MAIL: u8 = 5;
/// 探视网友。
pub const LAUSERS: u8 = 6;
/// 环顾四方（使用者列表）。
pub const LUSERS: u8 = 7;
/// 寄语信鸽。
pub const SMAIL: u8 = 8;
/// 阅览信笺。
pub const RMAIL: u8 = 9;
/// 主选单。
pub const MMENU: u8 = 10;
/// 聊天选单。
pub const TMENU: u8 = 11;
/// 系统资讯。
pub const XMENU: u8 = 12;
/// 品味文章。
pub const READING: u8 = 13;
/// 呼叫。
pub const PAGE: u8 = 14;
/// 管理者选单。
pub const ADMIN: u8 = 15;
/// 览遍天下（版面列表）。
pub const READBRD: u8 = 16;
/// 选择讨论区。
pub const SELECT: u8 = 17;
/// 进入本站。
pub const LOGIN: u8 = 18;
/// 探视民情。
pub const MONITOR: u8 = 19;
/// 聊天室中（国际会议厅）。
pub const CHAT1: u8 = 20;
/// 糊涂聊天室。
pub const CHAT2: u8 = 21;
/// 版主会议室。
pub const CHAT3: u8 = 22;
/// 站务会议室。
pub const CHAT4: u8 = 23;
/// 查询网友。
pub const QUERY: u8 = 28;
/// 投票。
pub const VOTING: u8 = 30;
/// 会谈 IRC。
pub const IRCCHAT: u8 = 32;
/// BBSNET。
pub const BBSNET: u8 = 33;
/// 浏览精华区。
pub const DIGEST: u8 = 34;
/// 寻找好友。
pub const FRIEND: u8 = 35;
/// 翻查字典。
pub const DICT: u8 = 39;
/// 荧幕锁定。
pub const LOCKSCREEN: u8 = 40;
/// 讯息中。
pub const MSG: u8 = 42;
/// 修改文章。
pub const EDIT: u8 = 44;
/// 编修精华。
pub const EDITANN: u8 = 46;
/// 自订参数。
pub const USERDEF: u8 = 43;

/// 这个数字对应哪条 Fluent 文案（`None` 就是原版的 `去了那里!?`）。
#[must_use]
pub fn type_id(mode: u8) -> &'static str {
    match mode {
        IDLE => "mode-idle",
        TALK => "mode-talk",
        NEW => "mode-new",
        READNEW => "mode-readnew",
        POSTING => "mode-posting",
        MAIL => "mode-mail",
        LAUSERS => "mode-lausers",
        LUSERS => "mode-lusers",
        SMAIL => "mode-smail",
        RMAIL => "mode-rmail",
        MMENU => "mode-mmenu",
        TMENU => "mode-tmenu",
        XMENU => "mode-xmenu",
        READING => "mode-reading",
        PAGE => "mode-page",
        ADMIN => "mode-admin",
        READBRD => "mode-readbrd",
        SELECT => "mode-select",
        LOGIN => "mode-login",
        MONITOR => "mode-monitor",
        CHAT1 => "mode-chat1",
        CHAT2 => "mode-chat2",
        CHAT3 => "mode-chat3",
        CHAT4 => "mode-chat4",
        QUERY => "mode-query",
        VOTING => "mode-voting",
        IRCCHAT => "mode-ircchat",
        BBSNET => "mode-bbsnet",
        DIGEST => "mode-digest",
        FRIEND => "mode-friend",
        DICT => "mode-dict",
        LOCKSCREEN => "mode-lockscreen",
        MSG => "mode-msg",
        EDIT => "mode-edit",
        EDITANN => "mode-editann",
        USERDEF => "mode-userdef",
        _ => "mode-unknown",
    }
}

/// `ModeColor()`：发帖亮绿、聊天室与 BBSNET 亮黄，其余无色。
#[must_use]
pub fn color(mode: u8) -> Option<&'static str> {
    match mode {
        POSTING => Some("\x1b[1;32m"),
        CHAT1 | CHAT2 | CHAT3 | CHAT4 | BBSNET => Some("\x1b[1;33m"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_match_modes_h() {
        // 抽查几个：这些数字写错，在线表里就会显示成别人的动态。
        assert_eq!(IDLE, 0);
        assert_eq!(POSTING, 4);
        assert_eq!(LUSERS, 7);
        assert_eq!(READING, 13);
        assert_eq!(SELECT, 17);
        assert_eq!(CHAT1, 20);
        assert_eq!(CHAT4, 23);
        assert_eq!(MSG, 42);
    }

    #[test]
    fn every_known_mode_has_an_id() {
        for mode in [IDLE, TALK, POSTING, LUSERS, READING, CHAT1, MSG] {
            assert!(type_id(mode).starts_with("mode-"));
        }
        assert_eq!(type_id(200), "mode-unknown");
    }

    #[test]
    fn colors_follow_modecolor() {
        assert_eq!(color(POSTING), Some("\x1b[1;32m"));
        assert_eq!(color(CHAT2), Some("\x1b[1;33m"));
        assert_eq!(color(READING), None);
    }
}
