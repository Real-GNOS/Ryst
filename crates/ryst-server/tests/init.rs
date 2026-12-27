//! `ryst init`：装完 crate 之后的第一条命令，得真的能建出能登录的站。

use std::path::PathBuf;

use ryst_records::passwd::PasswdFile;
use ryst_server::init::{Options, create_site, random_password};

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-init-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

fn options(dir: &std::path::Path, force: bool) -> Options {
    Options {
        bbshome: dir.join("bbshome"),
        site_name: "测试站".to_owned(),
        domain: "test.local".to_owned(),
        sysop_id: "SYSOP".to_owned(),
        sysop_password: "initpw".to_owned(),
        demo_posts: false,
        force,
        banner: Some(dir.join("banner")),
    }
}

#[test]
fn creates_a_site_the_record_layer_can_read() {
    let dir = tempdir("basic");
    let created = create_site(&options(&dir, false)).expect("建站");

    // `.PASSWDS` 两条：站务带 SYSOP，游客没有。
    let passwd = PasswdFile::open(created.bbshome.join(".PASSWDS")).expect("读 .PASSWDS");
    assert_eq!(passwd.len(), 2);
    let sysop = passwd.get(0).expect("站务记录");
    assert_eq!(sysop.userid.as_bytes(), b"SYSOP");
    assert!(
        ryst_admin::Perms::new(sysop.userlevel).sysop(),
        "站务必须过 PERM_SYSOP"
    );
    let guest = passwd.get(1).expect("游客记录");
    assert_eq!(guest.userid.as_bytes(), b"guest");
    assert!(!ryst_admin::Perms::new(guest.userlevel).sysop());

    // 版面：Test / SYSOP / vote，每个都有自己的空 `.DIR`。
    for board in ["Test", "SYSOP", "vote"] {
        assert!(
            created
                .bbshome
                .join("boards")
                .join(board)
                .join(".DIR")
                .is_file(),
            "{board} 缺 .DIR"
        );
    }
    assert!(created.bbshome.join(".BOARDS").is_file());

    // 站点文件：进站/离站画面、注册须知、标语、站务的 home。
    for name in [
        "Welcome2",
        "etc/Welcome",
        "etc/Welcome2",
        "etc/register",
        "etc/logout",
    ] {
        assert!(created.bbshome.join(name).is_file(), "{name} 没写出来");
    }
    assert!(dir.join("banner").is_file(), "标语没写出来");
    assert!(
        created.bbshome.join("home/S/SYSOP").is_dir(),
        "站务的 home 没建"
    );
    assert_eq!(created.sysop_id, "SYSOP");
    assert_eq!(created.guest_id, "guest");
}

#[test]
fn refuses_to_overwrite_a_non_empty_site() {
    let dir = tempdir("occupied");
    create_site(&options(&dir, false)).expect("第一次建站");
    let error = create_site(&options(&dir, false)).expect_err("非空目录要拒绝");
    let message = error.to_string();
    assert!(
        message.contains("不是空目录") && message.contains("--force"),
        "错误要说清怎么覆盖：{message}"
    );
    // 拒绝的时候不能把原来的站删了。
    assert!(options(&dir, false).bbshome.join(".PASSWDS").is_file());
}

#[test]
fn force_rebuilds_from_scratch() {
    let dir = tempdir("force");
    create_site(&options(&dir, false)).expect("第一次建站");
    let marker = options(&dir, false).bbshome.join("上次留下的");
    std::fs::write(&marker, b"x").expect("写标记");
    create_site(&options(&dir, true)).expect("force 重建");
    assert!(!marker.exists(), "force 要把旧站清掉");
    assert!(options(&dir, false).bbshome.join(".PASSWDS").is_file());
}

#[test]
fn rejects_an_illegal_sysop_id() {
    let dir = tempdir("bad-id");
    let mut opts = options(&dir, false);
    opts.sysop_id = "站务".to_owned();
    let error = create_site(&opts).expect_err("中文代号要拒绝");
    assert!(error.to_string().contains("不合法"), "{error}");

    let mut opts = options(&dir, false);
    opts.sysop_id = "a".repeat(14);
    assert!(create_site(&opts).is_err(), "超过 13 字节要拒绝");
}

#[test]
fn random_password_is_long_enough_and_changes() {
    let first = random_password();
    let second = random_password();
    assert_eq!(first.len(), 20);
    assert!(first.chars().all(|c| c.is_ascii_alphanumeric()));
    assert_ne!(first, second, "两次生成的不能一样");
}
