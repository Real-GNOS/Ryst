//! 版主判定：`bm[BMNUM]` 是 `char[16][13]`，空槽全零。

use ryst_admin::board_master_of;
use ryst_admin::masters_of;
use ryst_records::board::BoardHeader;

fn put(header: &mut BoardHeader, index: usize, id: &str) {
    let bytes = id.as_bytes();
    assert!(bytes.len() < 13, "{id} 超过 IDLEN+1");
    header.bm[index][..bytes.len()].copy_from_slice(bytes);
}

#[test]
fn empty_board_has_no_master() {
    let header = BoardHeader::default();
    assert!(masters_of(&header).is_empty());
    assert!(!board_master_of(&header, "ahui"));
    assert!(!board_master_of(&header, ""));
}

#[test]
fn reads_masters_in_slot_order_and_skips_holes() {
    let mut header = BoardHeader::default();
    put(&mut header, 0, "ahui");
    put(&mut header, 5, "bob");
    assert_eq!(masters_of(&header), vec!["ahui", "bob"]);
    assert!(board_master_of(&header, "ahui"));
    assert!(board_master_of(&header, "bob"));
    assert!(!board_master_of(&header, "carol"));
}

/// 空槽里可能残留旧 ID 的尾巴（YTHT 换版主是 `strcpy`，不 memset 整槽），
/// 所以判定必须以第一个 `\0` 为准。
#[test]
fn stops_at_first_nul() {
    let mut header = BoardHeader::default();
    header.bm[2][..7].copy_from_slice(b"ahui\0zz");
    assert_eq!(masters_of(&header), vec!["ahui"]);
    assert!(board_master_of(&header, "ahui"));
    assert!(!board_master_of(&header, "ahui\0zz"));
}

/// ID 在磁盘上是原样字节，`strcmp` 大小写敏感。
#[test]
fn case_sensitive() {
    let mut header = BoardHeader::default();
    put(&mut header, 1, "Ahui");
    assert!(board_master_of(&header, "Ahui"));
    assert!(!board_master_of(&header, "ahui"));
}

#[test]
fn full_13_bytes() {
    let mut header = BoardHeader::default();
    put(&mut header, 0, "abcdefghijkl"); // 12 字节 ID，第 13 字节留给 `\0`
    assert_eq!(masters_of(&header), vec!["abcdefghijkl"]);
}
