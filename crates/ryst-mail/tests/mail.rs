//! 站内信落盘：目录规则、正文头三行、`.DIR` 记录、容量记录。
//!
//! 断言按字节写死：`mail.c` 靠 `寄信人: ` / `标  题: ` 定位字段，改一个空格就丢字段。

use std::path::{Path, PathBuf};

use ryst_mail::{Mailbox, bump_mailsize, encode_gbk, unread_count};
use ryst_records::passwd::{PasswdFile, UserRec};

/// 定长 `title` 字段去掉 NUL 尾巴。
fn cut(field: &[u8]) -> Vec<u8> {
    field[..field.iter().position(|b| *b == 0).unwrap_or(field.len())].to_vec()
}

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-mail-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 一个只含一个用户 `Test`（大写首字母用来验路径）的站点。
fn site(name: &str) -> PathBuf {
    let root = tempdir(name);
    let mut file =
        PasswdFile::from_bytes(root.join(".PASSWDS").display().to_string(), vec![0u8; 168])
            .unwrap();
    let user = UserRec {
        userid: ryst_records::StrField::new(b"Test"),
        ..UserRec::default()
    };
    file.set(0, &user).unwrap();
    file.save().unwrap();
    root
}

#[test]
fn mailbox_path_uppercases_first_letter() {
    let root = site("path");
    let mb = Mailbox::new(&root, "Test");
    // `setmailfile()` 用的是 `mytoupper(userid[0])`，目录名是**一个字符**。
    assert_eq!(mb.dir(), root.join("mail/T").join("Test"));
    assert!(!mb.dir().is_dir());
    mb.ensure_dir().unwrap();
    assert!(mb.dir().is_dir());
}

#[test]
fn sent_mail_file_matches_ytht_header() {
    let root = site("header");
    let mb = Mailbox::new(&root, "Test");
    let filing = mb
        .send("yin", "应", "第一封信", "正文内容", "Ryst", false)
        .unwrap();

    let raw = std::fs::read(mb.dir().join(format!("M.{filing}.A"))).unwrap();
    // 寄信人 / 标  题 / 发信站：YTHT 的 mail.c fprintf 原文，GBK 字节。
    let mut head = Vec::new();
    head.extend_from_slice(&encode_gbk("寄信人: ").unwrap());
    head.extend_from_slice(b"yin (");
    head.extend_from_slice(&encode_gbk("应").unwrap());
    head.extend_from_slice(b")\n");
    head.extend_from_slice(&encode_gbk("标  题: ").unwrap());
    head.extend_from_slice(&encode_gbk("第一封信").unwrap());
    head.extend_from_slice(b"\n");
    head.extend_from_slice(&encode_gbk("发信站: ").unwrap());
    head.extend_from_slice(&encode_gbk("Ryst").unwrap());
    head.extend_from_slice(b" (");
    assert!(
        raw.starts_with(&head),
        "头部不符：{:?}",
        String::from_utf8_lossy(&raw[..head.len().min(raw.len())])
    );
    assert!(raw.ends_with(&encode_gbk("正文内容\n").unwrap()));
}

#[test]
fn dir_record_has_title_owner_and_sysmail_flag() {
    let root = site("record");
    let mb = Mailbox::new(&root, "Test");
    mb.send("yin.应", "应", "通知", "看板", "Ryst", true)
        .unwrap();

    let index = mb.index().unwrap();
    assert_eq!(index.len(), 1);
    let record = index.get(0).unwrap();
    assert_eq!(cut(&record.title), encode_gbk("通知").unwrap());
    // 和版面文章一样：`owner` 只留 userid，截断到第一个 `.`。
    assert_eq!(record.owner[..3], *b"yin");
    assert_eq!(record.owner[3], 0);
    assert_eq!(
        record.accessed & ryst_records::article::FH_SYSMAIL,
        ryst_records::article::FH_SYSMAIL
    );
    assert_ne!(record.sizebyte, 0);
}

#[test]
fn mails_round_trip_in_index_order() {
    let root = site("list");
    let mb = Mailbox::new(&root, "Test");
    mb.send("a", "甲", "旧", "一", "Ryst", false).unwrap();
    mb.send("b", "乙", "新", "二", "Ryst", false).unwrap();

    let mails = mb.mails().unwrap();
    assert_eq!(mails.len(), 2);
    assert_eq!(cut(&mails[0].header.title), encode_gbk("旧").unwrap());
    assert_eq!(cut(&mails[1].header.title), encode_gbk("新").unwrap());
    assert!(mails[1].body.contains("二"));
    assert_eq!(unread_count(&root, "Test"), 2);
}

#[test]
fn mailsize_adds_kilobytes_and_saturates() {
    let root = site("size");
    let before = PasswdFile::open(root.join(".PASSWDS"))
        .unwrap()
        .get(0)
        .unwrap()
        .mailsize;
    assert_eq!(bump_mailsize(&root, "Test", 4096).unwrap(), before + 4);
    // 1 字节也算 1 KB（`mail.c` 的 `if (size == 0) size = 1;`）。
    assert_eq!(bump_mailsize(&root, "Test", 10).unwrap(), before + 5);
}

#[test]
fn missing_mailbox_reads_as_empty() {
    let root = site("empty");
    let mb = Mailbox::new(&root, "Nobody");
    assert!(mb.mails().unwrap().is_empty());
    assert_eq!(unread_count(&root, "Nobody"), 0);
    assert!(!root.join("mail").exists());
}

#[test]
fn send_creates_mail_root() {
    let root = site("mkdir");
    let mb = Mailbox::new(&root, "Test");
    mb.send("a", "甲", "t", "b", "Ryst", false).unwrap();
    assert!(Path::new(&root.join("mail/T/Test")).is_dir());
}

#[test]
fn read_flag_round_trips_and_clears_unread() {
    let root = site("read");
    let mb = Mailbox::new(&root, "Test");
    mb.send("a", "甲", "未读", "正文", "Ryst", false).unwrap();
    assert_eq!(unread_count(&root, "Test"), 1);

    let mail = mb.mails().unwrap().remove(0);
    mb.mark_read(&mail.header).unwrap();
    assert_eq!(unread_count(&root, "Test"), 0);

    // 写回的是同一条记录，标题与 filetime 不变。
    let again = mb.mails().unwrap().remove(0);
    assert_eq!(again.header.filetime, mail.header.filetime);
    assert_eq!(again.header.accessed & ryst_records::article::FH_READ, 1);
}

#[test]
fn delete_removes_record_file_and_mailsize() {
    let root = site("delete");
    let mb = Mailbox::new(&root, "Test");
    let filing = mb.send("a", "甲", "待删", "正文", "Ryst", false).unwrap();
    let mail = mb.mails().unwrap().remove(0);
    assert_eq!(bump_mailsize(&root, "Test", 4096).unwrap(), 4);
    assert!(mb.delete(&mail.header).unwrap());
    assert!(mb.mails().unwrap().is_empty());
    assert!(!mb.dir().join(format!("M.{filing}.A")).exists());
    assert_eq!(
        PasswdFile::open(root.join(".PASSWDS"))
            .unwrap()
            .get(0)
            .unwrap()
            .mailsize,
        3
    );
    // 再删一次：没有这条记录，返回 false，不报错。
    assert!(!mb.delete(&mail.header).unwrap());
}

#[test]
fn reply_title_and_quote_follow_ytht_format() {
    assert_eq!(ryst_mail::reply_title("第一封信"), "Re: 第一封信");
    assert_eq!(ryst_mail::reply_title("Re: 第一封信"), "Re: 第一封信");
    assert_eq!(ryst_mail::reply_title("re: 小写也算"), "re: 小写也算");

    let body = "寄信人: yin (应)\n标  题: 第一封信\n发信站: Ryst (Sat Dec 26 15:00:00 2026)\n\n第一行\n第二行\n";
    let quote = ryst_mail::quote_block("yin", body, 5);
    assert_eq!(quote, "\n【 在 yin 的来信中提到: 】\n: 第一行\n: 第二行\n");

    // 超过上限就截断成一行 `: ...`
    let long = "h\nh\nh\n\n1\n2\n3\n4\n5\n6\n";
    assert_eq!(
        ryst_mail::quote_block("yin", long, 2),
        "\n【 在 yin 的来信中提到: 】\n: 1\n: 2\n: ...\n"
    );
}

/// 删信进 `mail/.junk`：`deltree()` 的 `mail/.junk/<X>:<userid>:M.<filetime>.A`。
#[test]
fn delete_moves_body_into_junk_instead_of_unlinking() {
    let root = site("junk");
    let mb = Mailbox::new(&root, "Test");
    let filing = mb
        .send("yin", "应", "会被删的信", "垃圾正文", "Ryst", false)
        .unwrap();
    let mail = mb.mails().unwrap().remove(0);

    assert!(mb.delete(&mail.header).unwrap());
    let junk = root.join("mail/.junk");
    let names: Vec<String> = std::fs::read_dir(&junk)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    assert_eq!(names, vec![format!("T:Test:M.{filing}.A")]);
    let raw = std::fs::read(junk.join(format!("T:Test:M.{filing}.A"))).unwrap();
    assert!(ryst_mail::decode_gbk(&raw).contains("垃圾正文"));
    // 原位置已经没了，索引也空了。
    assert!(!mb.dir().join(format!("M.{filing}.A")).exists());
    assert!(mb.mails().unwrap().is_empty());
}

/// 翻拣垃圾：重新投回信箱（新 filetime、新信头、正文是原信整份），垃圾文件消失。
#[test]
fn pick_junk_restores_mail_into_mailbox() {
    let root = site("pick");
    let mb = Mailbox::new(&root, "Test");
    mb.send("yin", "应", "丢掉又捡回", "正文还在", "Ryst", false)
        .unwrap();
    let mail = mb.mails().unwrap().remove(0);
    mb.delete(&mail.header).unwrap();
    assert!(mb.mails().unwrap().is_empty());

    assert_eq!(mb.pick_junk("Ryst").unwrap(), 1);
    let restored = mb.mails().unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(ryst_board::title_of(&restored[0].header), "丢掉又捡回");
    assert_eq!(restored[0].header.real_author(), b"yin");
    // 正文里能同时看到新信头与旧信头（整份搬过来的）。
    assert!(
        restored[0].body.contains("正文还在"),
        "{}",
        restored[0].body
    );
    assert_eq!(restored[0].body.matches("寄信人: ").count(), 2);
    // 垃圾文件已经拿走了。
    assert!(
        std::fs::read_dir(root.join("mail/.junk"))
            .unwrap()
            .next()
            .is_none()
    );
}

/// 撤回：只对“自己寄出且对方未读”的信有效；备份进自己信箱，收信人那边只剩说明。
#[test]
fn recall_leaves_notice_and_backup() {
    let root = site("recall");
    let sender = Mailbox::new(&root, "yin");
    let receiver = Mailbox::new(&root, "Test");
    receiver
        .send("yin", "应", "要撤回的信", "原正文", "Ryst", false)
        .unwrap();
    let target = receiver.mails().unwrap().remove(0);

    // 收信人没读：可以撤回。
    let candidates = receiver.recallable("yin").unwrap();
    assert_eq!(candidates.len(), 1);

    receiver
        .recall(&target.header, "yin", &sender, "Ryst")
        .unwrap();

    // 收信人侧：头三行还在，正文换成撤回说明。
    let after = receiver.read_text(&target.header).unwrap();
    assert!(after.starts_with("寄信人: yin"), "{after}");
    assert!(after.contains("本文已经于 "), "{after}");
    assert!(after.contains(" 被 yin 撤回"), "{after}");
    assert!(!after.contains("原正文"), "{after}");

    // 寄信人侧：多了一封 `[系统]撤回的邮件备份`，正文是原信整份内容。
    let backup = sender.mails().unwrap();
    assert_eq!(backup.len(), 1);
    assert!(
        backup[0].body.contains("[系统]撤回的邮件备份"),
        "{}",
        backup[0].body
    );
    assert!(backup[0].body.contains("原正文"), "{}", backup[0].body);

    // 已经读过就撤回不了。
    receiver.mark_read(&target.header).unwrap();
    assert!(receiver.recallable("yin").unwrap().is_empty());
    assert!(
        receiver
            .recall(&target.header, "yin", &sender, "Ryst")
            .is_err()
    );
}
