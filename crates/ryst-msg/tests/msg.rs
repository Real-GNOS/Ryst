//! `ryst-msg` 的磁盘语义：40 字节头、未读指针、自己发的副本。

use std::path::Path;

use ryst_msg::{HEAD_SIZE, Inbox, MAX_MESSAGE, MsgHead, deliver};

fn home() -> tempfile::TempDir {
    tempfile::tempdir().expect("建临时目录")
}

#[test]
fn head_is_exactly_forty_bytes_and_round_trips() {
    let head = MsgHead {
        pos: 100,
        len: 32,
        sent: false,
        mode: 2,
        id: "yin".to_owned(),
        time: 1_700_000_000,
        frompid: 0,
        topid: 7,
    };
    let bytes = head.to_bytes();
    assert_eq!(bytes.len(), HEAD_SIZE);
    assert_eq!(&bytes[10..13], b"yin");
    assert_eq!(MsgHead::from_bytes(&bytes), Some(head));
    // 不足 40 字节不许硬解。
    assert_eq!(MsgHead::from_bytes(&bytes[..39]), None);
}

#[test]
fn deliver_writes_index_and_unread_pointer() {
    let dir = home();
    let root = dir.path();
    deliver(root, "yin", "test", "吃了吗", 1_700_000_000).unwrap();

    let inbox = Inbox::new(root, "test");
    assert_eq!(inbox.unread(), 1);
    assert_eq!(inbox.total(), 1);
    assert_eq!(
        std::fs::metadata(inbox.dir().join("msgindex"))
            .unwrap()
            .len(),
        44
    );
    assert_eq!(
        std::fs::metadata(inbox.dir().join("msgindex2"))
            .unwrap()
            .len(),
        44
    );

    // 发件人自己那条 `sent = 1` 只进 `msgindex`，不算未读。
    let mine = Inbox::new(root, "yin");
    assert_eq!(mine.total(), 1);
    assert_eq!(mine.unread(), 0);
    let head = &mine.heads()[0];
    assert!(head.sent);
    assert_eq!(head.id, "test");
}

#[test]
fn next_unread_advances_pointer_and_returns_previous() {
    let dir = home();
    let root = dir.path();
    deliver(root, "yin", "test", "第一条", 1_700_000_001).unwrap();
    deliver(root, "yin", "test", "第二条", 1_700_000_002).unwrap();

    let inbox = Inbox::new(root, "test");
    assert_eq!(inbox.unread(), 2);
    let (head, text) = inbox.next_unread().unwrap();
    assert_eq!(head.id, "yin");
    assert_eq!(text, "第一条");
    assert_eq!(inbox.unread(), 1);
    let (_, text) = inbox.next_unread().unwrap();
    assert_eq!(text, "第二条");
    assert_eq!(inbox.unread(), 0);
    assert!(inbox.next_unread().is_none());
}

#[test]
fn group_of_messages_keeps_content_offsets() {
    let dir = home();
    let root = dir.path();
    for index in 0..3 {
        deliver(root, "yin", "test", &format!("正文{index}"), 1_700_000_000).unwrap();
    }
    let inbox = Inbox::new(root, "test");
    let heads = inbox.heads();
    assert_eq!(heads.len(), 3);
    // 每条正文的 len 都是 GBK 字节数 + 1（`\0`），pos 单调递增。
    assert!(heads[0].len > 0);
    assert!(heads[1].pos > heads[0].pos);
    for (index, head) in heads.iter().enumerate() {
        assert_eq!(inbox.text(head), format!("正文{index}"));
    }
}

#[test]
fn full_inbox_rejects_new_messages() {
    let dir = home();
    let root = dir.path();
    for _ in 0..=MAX_MESSAGE {
        deliver(root, "yin", "test", "塞满", 1_700_000_000).unwrap();
    }
    let error = deliver(root, "yin", "test", "再来一条", 1_700_000_000).unwrap_err();
    assert!(
        matches!(error, ryst_msg::DeliverError::Backlog),
        "{error:?}"
    );
}

/// `canmsg()` 的黑名单：对方把我列进 `rejects`（或反过来）就不给送。
#[test]
fn blacklist_refuses_the_message() {
    let dir = home();
    let root = dir.path();
    let path = ryst_records::overrides::home_file(root, b"test", "rejects");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut rejects = ryst_records::overrides::OverrideFile::open(&path).unwrap();
    rejects.add(b"yin");
    rejects.save().unwrap();

    let error = deliver(root, "yin", "test", "黑名单里还发", 1_700_000_000).unwrap_err();
    assert!(
        matches!(error, ryst_msg::DeliverError::Rejected),
        "{error:?}"
    );
    // 收件人那边一个字都没落盘。
    assert_eq!(ryst_msg::Inbox::new(root, "test").unread(), 0);
}

#[test]
fn clear_removes_all_three_files() {
    let dir = home();
    let root = dir.path();
    deliver(root, "yin", "test", "hi", 1_700_000_000).unwrap();
    let inbox = Inbox::new(root, "test");
    inbox.clear().unwrap();
    assert_eq!(inbox.unread(), 0);
    assert_eq!(inbox.total(), 0);
    assert!(!Path::new(&inbox.dir().join("msgcontent")).exists());
}

#[test]
fn uppercase_bucket_matches_sethomefile() {
    let inbox = Inbox::new(Path::new("/bbs"), "yin");
    assert!(
        inbox.dir().ends_with("home/Y/yin"),
        "{}",
        inbox.dir().display()
    );
}
