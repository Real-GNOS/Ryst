//! 对聊状态机：`src/talk.c` `ttt_talk()` / `talkreply()` / `do_talk()` 的语义。

use ryst_chat::talk::{AskError, PAGE_TIMEOUT, TalkEvent, Talks};

fn two_people() -> Talks {
    let mut talks = Talks::new();
    talks.enter("test", "阿黄", "10.0.0.1", 100);
    talks.enter("ahui", "阿灰", "10.0.0.2", 100);
    talks
}

#[test]
fn ask_needs_an_online_other_person() {
    let mut talks = two_people();
    assert_eq!(talks.ask("test", "test", 0), Err(AskError::Myself));
    assert_eq!(talks.ask("test", "nobody", 0), Err(AskError::Offline));
    assert_eq!(talks.ask("nobody", "test", 0), Err(AskError::Offline));
    assert!(talks.ask("test", "ahui", 0).is_ok());
    // 同一条呼叫没答之前不能再来一条。
    assert_eq!(talks.ask("test", "ahui", 0), Err(AskError::Busy));
    let page = talks.pending("ahui").unwrap();
    assert_eq!(page.from, "test");
    assert_eq!(page.from_nick, "阿黄");
    // 叫人的人自己看不到 pending。
    assert!(talks.pending("test").is_none());
}

#[test]
fn accepting_pairs_both_sides() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 100).unwrap();
    let page = talks.answer("ahui", true, "", 101).unwrap();
    assert_eq!(page.from, "test");
    assert_eq!(talks.partner("test"), Some("ahui"));
    assert_eq!(talks.partner("ahui"), Some("test"));
    // 呼叫方收到「ahui 答应了」。
    assert_eq!(
        talks.take("test"),
        vec![TalkEvent::Accepted {
            from: "ahui".into(),
            from_nick: "阿灰".into(),
        }]
    );
    // 答应方收到「test 和我开始聊」。
    assert_eq!(
        talks.take("ahui"),
        vec![TalkEvent::Accepted {
            from: "test".into(),
            from_nick: "阿黄".into(),
        }]
    );
}

#[test]
fn refusing_carries_the_reason_back() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    talks.answer("ahui", false, "现在没空", 1).unwrap();
    assert_eq!(talks.partner("test"), None);
    assert_eq!(
        talks.take("test"),
        vec![TalkEvent::Refused {
            from: "ahui".into(),
            from_nick: "阿灰".into(),
            reason: "现在没空".into(),
        }]
    );
    // 拒掉之后又可以被呼叫。
    assert!(talks.ask("test", "ahui", 2).is_ok());
}

#[test]
fn stale_page_is_dropped() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    assert!(talks.answer("ahui", true, "", PAGE_TIMEOUT + 1).is_none());
    assert_eq!(talks.partner("test"), None);
    assert!(talks.take("test").is_empty());
}

#[test]
fn lines_go_to_the_partner_only() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    talks.answer("ahui", true, "", 0).unwrap();
    let _ = talks.take("test");
    let _ = talks.take("ahui");
    assert!(talks.say("test", "晚上一起看内核邮件列表"));
    assert_eq!(
        talks.take("ahui"),
        vec![TalkEvent::Line("晚上一起看内核邮件列表".into())]
    );
    assert!(talks.take("test").is_empty());
    // 没在聊的人发不出去。
    assert!(!talks.say("nobody", "喂"));
}

#[test]
fn hangup_and_leave_reach_the_other_side() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    talks.answer("ahui", true, "", 0).unwrap();
    let _ = talks.take("test");
    let _ = talks.take("ahui");
    assert_eq!(talks.hangup("test"), Some("ahui".into()));
    assert_eq!(talks.partner("ahui"), None);
    assert_eq!(talks.take("ahui"), vec![TalkEvent::Hangup]);

    // 掉线也要通知对手，并从在线表里消失。
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    talks.answer("ahui", true, "", 0).unwrap();
    let _ = talks.take("test");
    talks.leave("ahui");
    assert!(!talks.online("ahui"));
    assert_eq!(talks.partner("test"), None);
    assert!(talks.take("test").contains(&TalkEvent::Hangup));
}

#[test]
fn cancel_removes_the_pending_page() {
    let mut talks = two_people();
    talks.ask("test", "ahui", 0).unwrap();
    talks.cancel("test", "ahui");
    assert!(talks.pending("ahui").is_none());
    // 撤销之后对方按 y 也不该配上。
    assert!(talks.answer("ahui", true, "", 1).is_none());
    assert_eq!(talks.partner("test"), None);
}

#[test]
fn online_list_is_sorted() {
    let mut talks = two_people();
    talks.enter("zzz", "老张", "10.0.0.3", 100);
    let ids: Vec<String> = talks
        .online_peers()
        .into_iter()
        .map(|peer| peer.userid)
        .collect();
    assert_eq!(ids, vec!["ahui", "test", "zzz"]);
}

#[test]
fn pager_bits_follow_canpage_and_canmsg() {
    use ryst_chat::talk::{
        ALL_PAGER, ALLMSG_PAGER, DEFAULT_PAGER, FRIEND_PAGER, FRIENDMSG_PAGER, can_message,
        can_page,
    };
    assert!(can_page(false, ALL_PAGER | FRIEND_PAGER));
    assert!(can_page(true, FRIEND_PAGER));
    assert!(!can_page(false, FRIEND_PAGER), "只对好友开，非好友叫不动");
    assert!(!can_page(false, 0), "全关");
    assert!(can_message(false, ALLMSG_PAGER));
    assert!(can_message(true, FRIENDMSG_PAGER));
    assert!(!can_message(false, FRIENDMSG_PAGER));
    assert_eq!(
        DEFAULT_PAGER,
        ALL_PAGER | FRIEND_PAGER | ALLMSG_PAGER | FRIENDMSG_PAGER
    );
}

#[test]
fn pager_off_refuses_the_call() {
    let mut talks = two_people();
    talks.set_pager("ahui", 0);
    assert_eq!(talks.ask("test", "ahui", 0), Err(AskError::PagerOff));
    // 只留好友位也不行（好友表还没做）。
    talks.set_pager("ahui", ryst_chat::talk::FRIEND_PAGER);
    assert_eq!(talks.ask("test", "ahui", 0), Err(AskError::PagerOff));
    talks.set_pager("ahui", ryst_chat::talk::ALL_PAGER);
    assert!(talks.ask("test", "ahui", 0).is_ok());
}
