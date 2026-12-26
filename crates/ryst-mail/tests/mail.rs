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
