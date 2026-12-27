//! 发帖落盘：正文文件头格式、`.DIR` 追加、`filetime` 唯一性、`getlastpost` 语义。
//!
//! 断言按**字节**写死：发信头不是给人看的装饰，`bbs.c`/`edit.c`/转信脚本都靠它
//! 定位标题与作者。改一个空格就会让 YTHT 那边丢标题。

use std::path::{Path, PathBuf};

use ryst_board::post::bump_numposts;
use ryst_board::{BoardCache, Post, Site, last_post};
use ryst_records::article::{ArticleHeader, BoardDir, FILEHEADER_LEN};
use ryst_records::board::{BoardHeader, BoardTable};
use ryst_records::passwd::{PasswdFile, UserRec};
use ryst_records::sizebyte::numbyte;

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-post-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("boards/Test")).unwrap();
    dir
}

fn fixture(name: &str) -> PathBuf {
    let root = tempdir(name);
    let mut table =
        BoardTable::from_bytes(root.join(".BOARDS").display().to_string(), vec![0u8; 512]).unwrap();
    let mut header = BoardHeader {
        filename: *b"Test\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ..BoardHeader::default()
    };
    header.title[..6].copy_from_slice(&[0xb2, 0xe2, 0xca, 0xd4, 0xb0, 0xe6]);
    table.set(0, &header).unwrap();
    table.save().unwrap();
    BoardDir::from_bytes(
        root.join("boards/Test/.DIR").display().to_string(),
        Vec::new(),
    )
    .unwrap()
    .save()
    .unwrap();
    root
}

fn post<'a>(title: &'a str, body: &'a str, parent: Option<&'a ArticleHeader>) -> Post<'a> {
    Post {
        author: "yin",
        nick: "应",
        title,
        body,
        site_name: "Ryst",
        domain: "ryst.local",
        parent,
    }
}

fn body_bytes(root: &Path, filetime: i32) -> Vec<u8> {
    std::fs::read(root.join(format!("boards/Test/M.{filetime}.A"))).unwrap()
}

#[test]
fn header_block_matches_ytht_edit_c() {
    let root = fixture("header");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let posted = board.post(&post("标题", "第一行\n第二行\n", None)).unwrap();

    let raw = body_bytes(&root, posted.header.filetime);
    let text = ryst_board::decode_gbk(&raw);
    let mut lines = text.split('\n');

    assert_eq!(lines.next().unwrap(), "发信人: yin (应), 信区: Test");
    // 标题行是「标  题: 」（两个字之间两个空格），不是「标题:」。
    assert_eq!(lines.next().unwrap(), "标  题: 标题");
    let site_line = lines.next().unwrap();
    assert!(
        site_line.starts_with("发信站: Ryst (") && site_line.ends_with("), 本站(ryst.local)"),
        "发信站行格式不对：{site_line:?}"
    );
    assert_eq!(lines.next().unwrap(), "", "头部之后必须有一个空行");
    assert_eq!(lines.next().unwrap(), "第一行");
    assert_eq!(lines.next().unwrap(), "第二行");

    // 正文文件开头必须是 GBK 的「发信人」，不是 UTF-8。
    assert_eq!(&raw[..7], &[0xb7, 0xa2, 0xd0, 0xc5, 0xc8, 0xcb, 0x3a]);
}

#[test]
fn dir_record_matches_header_fields() {
    let root = fixture("dirrec");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let posted = board.post(&post("标题", "正文\n", None)).unwrap();

    let dir = BoardDir::open(root.join("boards/Test/.DIR")).unwrap();
    assert_eq!(dir.len(), 1);
    let record = dir.get(0).unwrap();
    assert_eq!(record.filetime, posted.header.filetime);
    assert_eq!(
        record.thread, posted.header.filetime,
        "顶层帖的 thread 是自己的 filetime"
    );
    assert_eq!(record.real_author(), "yin".as_bytes());
    assert_eq!(
        &record.title[..6],
        &[0xb1, 0xea, 0xcc, 0xe2, 0, 0][..6],
        "标题按 GBK 落盘（「标题」= B1EA CCE2）"
    );
    assert_eq!(dir.as_bytes().len(), FILEHEADER_LEN);
}

#[test]
fn reply_keeps_parent_thread_and_gets_new_filetime() {
    let root = fixture("reply");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let parent = board.post(&post("主题", "楼主\n", None)).unwrap();
    let reply = board
        .post(&post("Re: 主题", "回复\n", Some(&parent.header)))
        .unwrap();

    assert_ne!(reply.header.filetime, parent.header.filetime);
    assert_eq!(reply.header.thread, parent.header.filetime);
}

#[test]
fn filetime_collision_bumps_until_free() {
    let root = fixture("collision");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let first = board.post(&post("一", "a\n", None)).unwrap();
    let second = board.post(&post("二", "b\n", None)).unwrap();
    assert!(second.header.filetime > first.header.filetime);
    // 第一版正文文件不能被覆盖。
    assert!(body_bytes(&root, first.header.filetime).starts_with(&[0xb7, 0xa2]));
}

#[test]
fn getlastpost_counts_holes_and_prefers_edittime() {
    let root = fixture("lastpost");
    let path = root.join("boards/Test/.DIR");
    let mut dir = BoardDir::from_bytes(path.display().to_string(), Vec::new()).unwrap();
    // 3 槽位，中间一个洞；最后一条带 edittime。
    let first = ArticleHeader {
        filetime: 100,
        ..ArticleHeader::default()
    };
    dir.push(&first);
    dir.push(&ArticleHeader::default()); // 全零洞
    let last = ArticleHeader {
        filetime: 300,
        edittime: 999,
        ..ArticleHeader::default()
    };
    dir.push(&last);
    dir.save().unwrap();

    let (lastpost, total) = last_post(&root, "Test").unwrap();
    assert_eq!(total, 3, "total 是槽位数，含洞");
    assert_eq!(lastpost, 999, "最后一条有 edittime 就要用它");

    // `.DIR` 不存在时 C 侧返回 0/0。
    assert_eq!(last_post(&root, "Nope").unwrap(), (0, 0));
}

#[test]
fn cache_reloads_on_boards_change_and_tracks_new_posts() {
    let root = fixture("cache");
    let site = Site::new(&root);
    let mut cache = BoardCache::new(&site);
    assert_eq!(cache.refresh().unwrap().len(), 1);
    let meta = cache.find("test").unwrap().unwrap();
    assert_eq!((meta.lastpost, meta.total), (0, 0));

    let board = site.board("Test").unwrap();
    let posted = board.post(&post("新帖", "x\n", None)).unwrap();
    cache.touch_board("Test").unwrap();
    let meta = cache.find("Test").unwrap().unwrap();
    assert_eq!(meta.total, 1);
    assert_eq!(meta.lastpost, posted.header.filetime);
}

/// `sizebyte` 必须是 `numbyte(正文字节数)`，不是 0：写 0 会让 YTHT 列表把每篇帖
/// 都显示成“空”。
#[test]
fn sizebyte_encodes_body_length() {
    let root = fixture("sizebyte");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let posted = board
        .post(&Post {
            author: "yin",
            nick: "应",
            title: "长度",
            body: "一二三\n",
            site_name: "Ryst",
            domain: "ryst.local",
            parent: None,
        })
        .unwrap();
    let file_len = std::fs::metadata(
        site.root()
            .join("boards/Test")
            .join(posted.header.body_filename()),
    )
    .unwrap()
    .len();
    assert_eq!(
        posted.header.sizebyte,
        numbyte(u32::try_from(file_len).unwrap())
    );
    assert_ne!(posted.header.sizebyte, 0);
}

/// 发帖会给作者 `numposts++`（`post.c` 行为），且写回后 C 侧能读到。
#[test]
fn bump_numposts_updates_passwd_record() {
    let root = fixture("numposts");
    // 一条 168 B 的用户记录（LP64）。numposts 从 7 起。
    let mut file =
        PasswdFile::from_bytes(root.join(".PASSWDS").display().to_string(), vec![0u8; 168])
            .unwrap();
    let user = UserRec {
        userid: ryst_records::StrField::new(b"yin"),
        numposts: 7,
        ..UserRec::default()
    };
    file.set(0, &user).unwrap();
    file.save().unwrap();
    let site = Site::new(&root);
    let before = read_numposts(&site, "yin");
    let after = bump_numposts(site.root(), "yin").unwrap();
    assert_eq!(after, before + 1);
    assert_eq!(read_numposts(&site, "yin"), after);
}

/// 读回 `.PASSWDS` 里的 `numposts`。
fn read_numposts(site: &Site, userid: &str) -> u32 {
    let file = PasswdFile::open(site.root().join(".PASSWDS")).unwrap();
    let index = file.find(userid.as_bytes()).expect("用户存在");
    file.get(index).unwrap().numposts
}

/// 改帖：同一 `filetime` 重写正文，`.DIR` 的 `edittime`/`sizebyte` 跟着变。
#[test]
fn edit_rewrites_body_and_keeps_filetime() {
    let root = fixture("edit");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let posted = board
        .post(&Post {
            author: "yin",
            nick: "应",
            title: "原标题",
            body: "原正文\n",
            site_name: "Ryst",
            domain: "ryst.local",
            parent: None,
        })
        .unwrap();

    let edited = board
        .edit(&ryst_board::post::Edit {
            header: &posted.header,
            author: "yin",
            nick: "应",
            title: "新标题",
            body: "新正文\n",
            site_name: "Ryst",
            domain: "ryst.local",
        })
        .unwrap();

    assert_eq!(edited.filetime, posted.header.filetime);
    assert_ne!(edited.edittime, 0);
    // 正文文件只有一份：老内容被覆盖，不是新开 filetime。
    let body = board.body_text(&edited).unwrap();
    assert!(body.contains("新正文"));
    assert!(!body.contains("原正文"));
    assert!(body.contains("新标题"));
    // `.DIR` 里还是这一条。
    let dir = BoardDir::open(root.join("boards/Test/.DIR")).unwrap();
    assert_eq!(dir.len(), 1);
}

/// 删帖：`.DELETED` 留档（标题加 “ - 删帖人”、带 `deltime`），原记录打 `FH_DEL`，
/// 正文文件保留。
#[test]
fn cancel_archives_to_deleted_and_marks_record() {
    let root = fixture("cancel");
    let site = Site::new(&root);
    let board = site.board("Test").unwrap();
    let posted = board
        .post(&Post {
            author: "yin",
            nick: "应",
            title: "要删的帖",
            body: "正文\n",
            site_name: "Ryst",
            domain: "ryst.local",
            parent: None,
        })
        .unwrap();

    board.cancel(&posted.header, "yin", false).unwrap();

    let dir = BoardDir::open(root.join("boards/Test/.DIR")).unwrap();
    let record = dir.get(0).unwrap();
    assert_ne!(record.accessed & ryst_records::article::FH_DEL, 0);

    let archived = BoardDir::open(root.join("boards/Test/.DELETED")).unwrap();
    assert_eq!(archived.len(), 1);
    let a = archived.get(0).unwrap();
    assert_eq!(a.filetime, posted.header.filetime);
    assert!(ryst_board::title_of(&a).ends_with(" - yin"));
    // 正文文件没被删：回复链还指得到。
    assert!(
        root.join("boards/Test")
            .join(posted.header.body_filename())
            .is_file()
    );

    // 再删一次是幂等的。
    board.cancel(&posted.header, "yin", false).unwrap();
    assert_eq!(
        BoardDir::open(root.join("boards/Test/.DELETED"))
            .unwrap()
            .len(),
        1
    );
}

/// 删版之后 `.BOARDS` 会留空槽（`filename[0] == 0`）。列表必须跳过它，
/// 否则老站搬过来会冒出几行没有名字的「版面」。
#[test]
fn boards_skip_empty_slots() {
    let dir = tempdir("empty-slot");
    // 三个槽位：Test、空、vote。
    let mut table = BoardTable::from_bytes(
        dir.join(".BOARDS").display().to_string(),
        vec![0u8; 512 * 3],
    )
    .unwrap();
    let mut first = BoardHeader::default();
    first.filename[..4].copy_from_slice(b"Test");
    table.set(0, &first).unwrap();
    let mut third = BoardHeader::default();
    third.filename[..4].copy_from_slice(b"vote");
    table.set(2, &third).unwrap();
    table.save().unwrap();
    std::fs::create_dir_all(dir.join("boards/vote")).unwrap();

    let boards = Site::new(&dir).boards().unwrap();
    let names: Vec<String> = boards
        .iter()
        .map(|header| {
            let end = header
                .filename
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(header.filename.len());
            String::from_utf8_lossy(&header.filename[..end]).into_owned()
        })
        .collect();
    assert_eq!(names, vec!["Test".to_owned(), "vote".to_owned()]);
}
