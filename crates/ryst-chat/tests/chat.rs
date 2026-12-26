//! `ryst-chat` 的房间/代号/命令语义。

use ryst_chat::{Command, Event, Hub, JoinError, Peer, fix_chatid, parse};

fn peer(chatid: &str, userid: &str) -> Peer {
    Peer {
        chatid: chatid.to_owned(),
        userid: userid.to_owned(),
        nick: userid.to_owned(),
    }
}

#[test]
fn slash_b_is_quit_and_unknown_slashes_stay_speech() {
    assert_eq!(parse("/b"), Command::Quit);
    assert_eq!(parse("/B"), Command::Quit);
    assert_eq!(parse("/c"), Command::Clear);
    assert_eq!(parse("/n 阿黄"), Command::Nick("阿黄".to_owned()));
    assert_eq!(
        parse("/t 今天聊什么"),
        Command::Topic("今天聊什么".to_owned())
    );
    assert_eq!(parse("/r 2"), Command::Room(2));
    // 房间号非法 / 认不出的命令：`chat_cmd()` 返回 0，原样当发言。
    assert_eq!(parse("/r 9"), Command::Unknown("/r 9".to_owned()));
    assert_eq!(parse("/zzz"), Command::Unknown("/zzz".to_owned()));
    // 单个 `/` 什么都不算命令。
    assert_eq!(parse("/"), Command::Say("/".to_owned()));
    // `/b` 只看前两个字节（`strncmp(inbuf, "/b", 2)`），后面带字照样退出。
    assert_eq!(parse("/b 不是命令"), Command::Quit);
    // 不加斜杠永远是发言。
    assert_eq!(parse("b 不是命令"), Command::Say("b 不是命令".to_owned()));
}

#[test]
fn chatid_is_truncated_and_bad_chars_turned_into_underscore() {
    assert_eq!(fix_chatid("a b"), "a_b");
    assert_eq!(fix_chatid("a:/b*c"), "a__b_c");
    // 8 cell 上限：8 个 ASCII，或 4 个汉字（原版按字节算，汉字 2 字节/字）。
    assert_eq!(fix_chatid("abcdefghij"), "abcdefgh");
    assert_eq!(fix_chatid("一二三四"), "一二三四");
    assert_eq!(fix_chatid("一二三四五"), "一二三四");
}

#[test]
fn duplicate_chatid_is_refused() {
    let mut hub = Hub::new();
    assert_eq!(hub.enter(1, peer("阿黄", "a")), Ok("阿黄".to_owned()));
    assert_eq!(hub.enter(1, peer("阿黄", "b")), Err(JoinError::Exists));
    // 别的房间可以用同名代号（原版每个 chatd 只管一个房间）。
    assert_eq!(hub.enter(2, peer("阿黄", "b")), Ok("阿黄".to_owned()));
    // 空代号（全是坏字符也算空）。
    assert_eq!(hub.enter(1, peer("", "c")), Err(JoinError::Empty));
    assert_eq!(hub.enter(9, peer("x", "c")), Err(JoinError::BadRoom));
}

#[test]
fn say_reaches_everyone_in_the_room_and_nobody_outside() {
    let mut hub = Hub::new();
    hub.enter(1, peer("阿黄", "a")).unwrap();
    hub.enter(1, peer("阿黑", "b")).unwrap();
    hub.enter(2, peer("路人", "c")).unwrap();

    let before = hub.last_seq(1);
    assert!(hub.say(1, "阿黄", "有人吗"));
    let lines = hub.room(1).unwrap().after(before);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].event,
        Event::Say {
            chatid: "阿黄".to_owned(),
            text: "有人吗".to_owned()
        }
    );
    // 房间 2 里只有“路人”自己进来的系统行，没有这句发言。
    assert!(
        hub.room(2)
            .unwrap()
            .after(0)
            .iter()
            .all(|line| !matches!(line.event, Event::Say { .. }))
    );

    // 不在房间里的人不能替它说话，空发言也不广播。
    assert!(!hub.say(1, "路人", "我不是这个房间的"));
    assert!(!hub.say(1, "阿黄", "   "));
}

#[test]
fn enter_and_leave_leave_system_lines() {
    let mut hub = Hub::new();
    hub.enter(1, peer("阿黄", "a")).unwrap();
    hub.leave(1, "阿黄");
    let lines = hub.room(1).unwrap().after(0);
    assert_eq!(lines[0].event, Event::Enter("阿黄".to_owned()));
    assert_eq!(lines[1].event, Event::Leave("阿黄".to_owned()));
    assert!(hub.who(1).is_empty());
}

#[test]
fn topic_rename_and_room_move() {
    let mut hub = Hub::new();
    hub.enter(1, peer("阿黄", "a")).unwrap();
    hub.enter(1, peer("阿黑", "b")).unwrap();

    hub.set_topic(1, "  今天聊 TUI  ");
    assert_eq!(hub.room(1).unwrap().topic(), "今天聊 TUI");
    assert!(
        hub.room(1)
            .unwrap()
            .after(0)
            .iter()
            .any(|line| line.event == Event::Topic("今天聊 TUI".to_owned()))
    );

    assert_eq!(hub.rename(1, "阿黄", "黄药师"), Ok("黄药师".to_owned()));
    assert!(hub.who(1).iter().any(|peer| peer.chatid == "黄药师"));
    // 改成别人已经用掉的代号：拒绝，原名不变。
    assert_eq!(hub.rename(1, "黄药师", "阿黑"), Err(JoinError::Exists));
    assert!(hub.who(1).iter().any(|peer| peer.chatid == "黄药师"));

    hub.move_room(1, 3, "黄药师").unwrap();
    assert_eq!(hub.room_of("黄药师"), Some(3));
    assert_eq!(hub.who(1).len(), 1);
    assert_eq!(hub.who(3).len(), 1);
}

#[test]
fn history_is_capped_and_tail_keeps_the_newest() {
    let mut hub = Hub::new();
    hub.enter(1, peer("阿黄", "a")).unwrap();
    for index in 0..(ryst_chat::HISTORY_LINES + 20) {
        hub.say(1, "阿黄", &format!("第 {index} 行"));
    }
    let room = hub.room(1).unwrap();
    assert_eq!(room.lines().len(), ryst_chat::HISTORY_LINES);
    let tail = room.tail(3);
    assert_eq!(tail.len(), 3);
    assert!(matches!(&tail[2].event, Event::Say { text, .. } if text.ends_with("第 219 行")));
}
