//! `friends` / `rejects`：`struct override` 54 字节记录。

use ryst_records::overrides::{
    MAX_REJECTS, OVERRIDE_LEN, Override, OverrideFile, home_file, reject_between,
};

fn tempdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-overrides-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn record_is_53_bytes_with_id_then_exp() {
    let record = Override::new(b"ahui");
    let bytes = record.to_bytes();
    assert_eq!(bytes.len(), OVERRIDE_LEN);
    assert_eq!(&bytes[..4], b"ahui");
    assert_eq!(bytes[4], 0, "userid 后面必须是 NUL 填充");
    assert!(bytes[13..].iter().all(|b| *b == 0));
    let back = Override::from_bytes("x", &bytes).unwrap();
    assert_eq!(back.userid(), b"ahui");
    assert_eq!(back, record);
}

#[test]
fn add_remove_and_contains_ignore_case() {
    let dir = tempdir("add");
    let path = dir.join("rejects");
    let mut file = OverrideFile::open(&path).unwrap();
    assert!(file.is_empty(), "文件不存在当空表");
    assert!(file.add(b"ahui"));
    assert!(!file.add(b"AHUI"), "已存在就不再加");
    assert!(file.add(b"bob"));
    file.save().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 2 * 53);

    let mut file = OverrideFile::open(&path).unwrap();
    assert!(file.contains(b"Ahui"));
    assert!(file.remove(b"ahui"));
    assert!(!file.remove(b"ahui"));
    file.save().unwrap();
    // 删一条后文件变短，剩下那条前移（`delete_record()` 语义）。
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 53);
    let file = OverrideFile::open(&path).unwrap();
    assert_eq!(file.get(0).unwrap().userid(), b"bob");
    assert_eq!(MAX_REJECTS, 32);
}

#[test]
fn bad_length_is_reported() {
    let dir = tempdir("badlen");
    let path = dir.join("friends");
    std::fs::write(&path, [0u8; 54]).unwrap();
    assert!(OverrideFile::open(&path).is_err());
}

#[test]
fn reject_between_is_two_way() {
    let dir = tempdir("reject");
    let test_rejects = home_file(&dir, b"test", "rejects");
    std::fs::create_dir_all(test_rejects.parent().unwrap()).unwrap();
    let mut mine = OverrideFile::open(&test_rejects).unwrap();
    mine.add(b"ahui");
    mine.save().unwrap();
    // 我把 ahui 拉黑 → 双向都算拒。
    assert!(reject_between(&dir, b"test", b"ahui"));
    assert!(reject_between(&dir, b"ahui", b"test"));
    // 自己跟自己不算拒。
    assert!(!reject_between(&dir, b"test", b"test"));
    // 无关的人不受影响。
    assert!(!reject_between(&dir, b"test", b"bob"));
}
