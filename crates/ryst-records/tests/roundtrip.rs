//! 记录层 golden 测试：布局、零 diff 写回、按 `filetime` 定位、匿名作者。
//!
//! 样本是自己按 `docs/records/` 的偏移表拼出来的（真实站点样本不进仓库），
//! 因此这些测试证明的是「代码与文档一致」，YTHT 侧的真实性靠 `docs/records/abi.md`
//! 的探针输出兜住。

use ryst_records::article::{BoardDir, FILEHEADER_LEN};
use ryst_records::board::{BOARDHEADER_LEN, BoardHeader, BoardTable};
use ryst_records::passwd::{Abi, PasswdFile};
use ryst_records::{FH_ATTACHED, FH_ISDIGEST, FH_ISTOP, StrField};

fn lp64_user_bytes(userid: &[u8], name: &[u8], login: i32) -> Vec<u8> {
    let mut buf = vec![0u8; Abi::Lp64.record_len()];
    buf[..userid.len()].copy_from_slice(userid);
    buf[14..16].copy_from_slice(&[1, 0]);
    buf[16..24].copy_from_slice(&i64::from(login).to_le_bytes());
    buf[24..32].copy_from_slice(&i64::from(login + 1).to_le_bytes());
    buf[56..56 + name.len()].copy_from_slice(name);
    buf[96..98].copy_from_slice(&7u16.to_le_bytes());
    buf[140..152].copy_from_slice(b"0123456789ab");
    buf
}

#[test]
fn passwd_roundtrip_is_byte_identical() {
    let raw = lp64_user_bytes(b"yin", b"\xd2\xf4", 1_700_000_000);
    let mut file = PasswdFile::from_bytes(".PASSWDS", raw.clone()).expect("长度 168 应判为 LP64");
    assert_eq!(file.abi(), Abi::Lp64);
    assert_eq!(file.len(), 1);

    let rec = file.get(0).expect("第 0 条");
    assert_eq!(rec.userid.as_bytes(), b"yin");
    assert_eq!(rec.numdays, 7);
    assert!(rec.is_des_password(), "salt 为 0 即 DES 老口令");

    file.set(0, &rec).expect("写回同一条");
    assert_eq!(file.as_bytes(), raw.as_slice(), "读→写必须零 diff");
}

#[test]
fn passwd_edit_touches_only_edited_field() {
    let raw = lp64_user_bytes(b"yin", b"Yin Yuan", 1_699_000_000);
    let mut file = PasswdFile::from_bytes(".PASSWDS", raw.clone()).expect("LP64");
    let mut rec = file.get(0).expect("第 0 条");
    rec.numposts = 42;
    file.set(0, &rec).expect("写回");

    let mut expected = raw.clone();
    expected[104..108].copy_from_slice(&42u32.to_le_bytes());
    assert_eq!(file.as_bytes(), expected.as_slice());
}

#[test]
fn passwd_ilp32_width_is_detected_and_parsed() {
    let mut raw = vec![0u8; Abi::Ilp32.record_len()];
    raw[..3].copy_from_slice(b"old");
    raw[16..20].copy_from_slice(&100i32.to_le_bytes());
    raw[32..36].copy_from_slice(&0x7f00_0001u32.to_le_bytes());
    let file = PasswdFile::from_bytes(".PASSWDS", raw).expect("长度 128 应判为 ILP32");
    assert_eq!(file.abi(), Abi::Ilp32);

    let rec = file.get(0).expect("第 0 条");
    assert_eq!(rec.firstlogin, 100);
    assert_eq!(rec.lasthost, 0x7f00_0001, "lasthost 是网络序原值，不做转换");
}

#[test]
fn passwd_ambiguous_and_bad_lengths_are_errors() {
    // 2688 = 168*16 = 128*21，两种 ABI 都成立。
    let ambiguous = PasswdFile::from_bytes("x", vec![0u8; 2688]);
    assert!(ambiguous.is_err(), "歧义宽度必须报错而不是猜");

    let bad = PasswdFile::from_bytes("x", vec![0u8; 100]);
    assert!(bad.is_err());
}

#[test]
fn article_header_layout_matches_docs() {
    let mut buf = [0u8; FILEHEADER_LEN];
    buf[0..4].copy_from_slice(&1_700_000_123i32.to_le_bytes());
    buf[4..8].copy_from_slice(&0i32.to_le_bytes());
    buf[8..12].copy_from_slice(&1_700_000_123i32.to_le_bytes());
    buf[12..16].copy_from_slice(&(FH_ISTOP | FH_ATTACHED).to_le_bytes());
    buf[16..19].copy_from_slice(b"hi!");
    buf[76..79].copy_from_slice(b"yin");
    buf[92] = 5;

    let fh = ryst_records::ArticleHeader::parse(&buf);
    assert_eq!(fh.filetime, 1_700_000_123);
    assert!(fh.is_top() && fh.has_attachment());
    assert!(!fh.is_deleted() && !fh.is_digest());
    assert_eq!(fh.real_author(), b"yin");
    assert_eq!(fh.body_filename(), "M.1700000123.A");
    assert_eq!(fh.sizebyte, 5);
    assert_eq!(ryst_records::sizebyte::bytenum(5), 5);

    let mut out = [0u8; FILEHEADER_LEN];
    fh.write_to(&mut out);
    assert_eq!(out, buf, "解析→写回必须零 diff");
}

#[test]
fn anonymous_author_keeps_marker_byte() {
    let mut buf = [0u8; FILEHEADER_LEN];
    buf[0..4].copy_from_slice(&100i32.to_le_bytes());
    buf[76] = 0; // 匿名标记
    buf[77..80].copy_from_slice(b"abc");
    let fh = ryst_records::ArticleHeader::parse(&buf);
    assert_eq!(fh.real_author(), b"abc");

    let mut out = [0u8; FILEHEADER_LEN];
    fh.write_to(&mut out);
    assert_eq!(out[76], 0, "匿名标记位不能丢");
    assert_eq!(&out[77..80], b"abc");
}

#[test]
fn digest_body_uses_g_prefix() {
    let fh = ryst_records::ArticleHeader {
        filetime: 42,
        accessed: FH_ISDIGEST,
        ..Default::default()
    };
    assert_eq!(fh.body_filename(), "G.42.A");
}

#[test]
fn dir_finds_by_filetime_across_holes() {
    let mut dir = BoardDir::from_bytes("<test>/.DIR", Vec::new()).expect("空目录合法");
    dir.push(&ryst_records::ArticleHeader {
        filetime: 10,
        ..Default::default()
    });
    dir.push(&ryst_records::ArticleHeader::default()); // 洞
    dir.push(&ryst_records::ArticleHeader {
        filetime: 30,
        ..Default::default()
    });

    assert_eq!(dir.len(), 3);
    assert_eq!(dir.hole_count(), 1, "只有全零记录才算洞");
    assert_eq!(dir.find_by_filetime(30), Some(2));
    assert_eq!(dir.find_by_filetime(99), None);
    assert_eq!(dir.get(2).expect("第 2 条").filetime, 30);

    let err = dir.get(3).unwrap_err();
    assert!(matches!(err, ryst_records::RecordError::OutOfRange { .. }));
}

#[test]
fn dir_rejects_partial_record() {
    assert!(BoardDir::from_bytes("x", vec![0u8; FILEHEADER_LEN + 1]).is_err());
}

#[test]
fn board_header_layout_and_helpers() {
    let mut bh = BoardHeader::default();
    bh.filename[..4].copy_from_slice(b"Test");
    bh.title[..2].copy_from_slice(b"\xd6\xd0");
    bh.limitchar = 3;
    bh.bm[0][..3].copy_from_slice(b"yin");
    bh.hiretime[0] = 1_700_000_000;
    bh.bm[15][..3].copy_from_slice(b"bob");
    bh.hiretime[15] = 1_700_000_001;

    let mut buf = vec![0u8; BOARDHEADER_LEN];
    bh.write_to(&mut buf);
    let back = BoardHeader::parse(&buf);
    assert_eq!(back, bh);
    assert_eq!(back.name(), b"Test");
    assert_eq!(back.post_limit(), Some(300));
    assert_eq!(
        back.moderators(),
        vec![
            (b"yin".as_slice(), 1_700_000_000),
            (b"bob".as_slice(), 1_700_000_001)
        ]
    );

    let table = BoardTable::from_bytes(".BOARDS", buf).expect("512 字节一条");
    assert_eq!(table.len(), 1);
    assert_eq!(table.find_by_name(b"Test"), Some(0));
    assert_eq!(table.find_by_name(b"test"), None, "版面名大小写敏感");
}

#[test]
fn board_limit_zero_means_unlimited() {
    let bh = BoardHeader::default();
    assert_eq!(bh.post_limit(), None);
}

#[test]
fn strfield_truncates_and_keeps_nul() {
    let s = StrField::<8>::new(b"0123456789");
    assert_eq!(s.as_bytes(), b"0123456", "留一个字节给 NUL");
    assert_eq!(s.raw()[7], 0);
    assert!(StrField::<4>::EMPTY.is_empty());
}
