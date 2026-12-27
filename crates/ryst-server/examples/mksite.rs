//! 造一个能立刻 `ryst serve` 起来实测的演示站点。
//!
//! ```text
//! cargo run -p ryst-server --example mksite -- /tmp/ryst-demo
//! ```
//!
//! 产出（全部是 YTHT 原程序能读的真二进制格式）：
//!
//! - `.PASSWDS`：`test`/`secret`（salt 1234）、`guest`（无需密码）
//! - `.BOARDS` + `boards/Test/.DIR` + 两篇 `M.<filetime>.A` 正文
//! - `etc/welcome`（当日首登）与 `etc/welcome2`（其他登录）
//!
//! 目录已存在会被清空重建，免得上一轮的帖子混进这一轮。

use std::path::{Path, PathBuf};

use ryst_records::StrField;
use ryst_records::article::{ArticleHeader, BoardDir};
use ryst_records::board::{BoardHeader, BoardTable};
use ryst_records::crypt::hash_password;
use ryst_records::passwd::{PasswdFile, UserRec};

/// `PERM_DEFAULT`（普通站友，含 `PERM_LOGINOK`）。
const PERM_DEFAULT: u32 = 0o37;
/// 站务：`test` 用，够进站务菜单与站务操作。
const PERM_SYSOP: u32 = 0o1465000;

fn main() {
    let target: PathBuf = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/ryst-demo".to_owned())
        .into();
    if let Err(error) = build(&target) {
        eprintln!("mksite 失败：{error}");
        std::process::exit(1);
    }
    println!("站点已建好：{}", target.display());
    println!("  账号 test / secret（站务）");
    println!("  账号 guest（游客，无需密码）");
}

fn build(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if root.exists() {
        std::fs::remove_dir_all(root)?;
    }
    let bbshome = root.join("bbshome");
    std::fs::create_dir_all(bbshome.join("boards/Test"))?;
    std::fs::create_dir_all(bbshome.join("etc"))?;

    let now = time::OffsetDateTime::now_utc().unix_timestamp();

    // ---- .PASSWDS：两条记录，LP64 = 168 字节 ----
    let mut passwd = PasswdFile::from_bytes(
        bbshome.join(".PASSWDS").display().to_string(),
        vec![0u8; 336],
    )?;
    let salt = 1234;
    let mut test = UserRec {
        userid: StrField::new(b"test"),
        salt,
        // 首次登录设成"现在"：注册天数 0，等级恒「新手上路」，重复跑结果稳定。
        firstlogin: now,
        lastlogin: now,
        userlevel: PERM_DEFAULT | PERM_SYSOP,
        numlogins: 1,
        ..UserRec::default()
    };
    test.passwd = hash_password(salt, b"secret");
    test.username = StrField::new(&[0xd3, 0xa6]); // GBK「应」
    passwd.set(0, &test)?;

    let mut guest = UserRec {
        userid: StrField::new(b"guest"),
        salt,
        firstlogin: now,
        lastlogin: now,
        userlevel: PERM_DEFAULT,
        ..UserRec::default()
    };
    guest.passwd = hash_password(salt, b"guest");
    passwd.set(1, &guest)?;
    passwd.save()?;

    // ---- .BOARDS：两个版面 Test /「测试版」、vote /「投票版」 ----
    let mut table = BoardTable::from_bytes(
        bbshome.join(".BOARDS").display().to_string(),
        vec![0u8; 1024],
    )?;
    let mut board = BoardHeader {
        filename: *b"Test\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ..BoardHeader::default()
    };
    board.title[..6].copy_from_slice(&[0xb2, 0xe2, 0xca, 0xd4, 0xb0, 0xe6]); // GBK「测试版」
    table.set(0, &board)?;
    // 原版站点一定有 `vote` 版（`VOTEBOARD`）：开票结果和参与情况都往这儿发公告。
    let mut vote_board = BoardHeader {
        filename: *b"vote\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ..BoardHeader::default()
    };
    vote_board.title[..6].copy_from_slice(&[0xcd, 0xb6, 0xc6, 0xb1, 0xb0, 0xe6]); // GBK「投票版」
    table.set(1, &vote_board)?;
    table.save()?;
    std::fs::create_dir_all(bbshome.join("boards/vote"))?;
    BoardDir::from_bytes(
        bbshome.join("boards/vote/.DIR").display().to_string(),
        Vec::new(),
    )?
    .save()?;

    // ---- .DIR + 正文：两篇文章 ----
    let mut dir_file = BoardDir::from_bytes(
        bbshome.join("boards/Test/.DIR").display().to_string(),
        Vec::new(),
    )?;
    for (filetime, title, tail) in [
        (1000, &[0xb5u8, 0xda, 0xd2, 0xbb, 0xcc, 0xfb][..], "第一帖"),
        (1001, &[0xb5, 0xda, 0xb6, 0xfe, 0xcc, 0xfb][..], "第二帖"),
    ] {
        let mut article = ArticleHeader {
            filetime,
            ..ArticleHeader::default()
        };
        article.owner[..3].copy_from_slice(b"yin");
        article.title[..title.len()].copy_from_slice(title);
        dir_file.push(&article);
        let mut body = format!("hello from article {filetime}\n").into_bytes();
        // 第二行 GBK「正文内容」，验证解码与折行。
        body.extend_from_slice(&[0xd5, 0xfd, 0xce, 0xc4, 0xc4, 0xda, 0xc8, 0xdd]);
        body.push(b'\n');
        std::fs::write(bbshome.join(format!("boards/Test/M.{filetime}.A")), body)?;
        println!("  文章 {filetime}：{tail}");
    }
    dir_file.save()?;

    // ---- 进站画面：登录后自动显示的根 `Welcome2`，菜单里的 `etc/Welcome` / `etc/Welcome2` ----
    // 站点文件是 GBK，跟老站搬过来时一样。
    let gbk = |text: &str| encoding_rs::GBK.encode(text).0.into_owned();
    std::fs::write(
        bbshome.join("Welcome2"),
        gbk(
            "\n  欢迎再次光临 Ryst 演示站。\n\n  这条来自 bbshome/Welcome2，登录后自动显示。\n\n  按任意键继续。\n",
        ),
    )?;
    std::fs::write(
        bbshome.join("etc/Welcome"),
        gbk("\n  欢迎光临 Ryst 演示站（旧进站画面）。\n\n  这条来自 etc/Welcome。\n\n"),
    )?;
    std::fs::write(
        bbshome.join("etc/Welcome2"),
        gbk("\n  欢迎光临 Ryst 演示站（新进站画面）。\n\n  这条来自 etc/Welcome2。\n\n"),
    )?;

    // ---- 离站画面：`etc/logout`，`@logout@` 分行。退出时按进站次数轮换 ----
    std::fs::write(
        bbshome.join("etc/logout"),
        gbk(concat!(
            "\n  再见，$userid（$username）。\n",
            "\n  你在本站在线 $stay 分钟，累计 $alltime。\n",
            "\n  注册于 $rgtday，经验 $exp（$cexp）。\n",
            "\n  按任意键离开。\n",
            "@logout@\n",
            "\n  $userid，下次再来。\n",
            "\n  本站开站自 $bbsname。\n",
            "\n  按任意键离开。\n",
        )),
    )?;

    // ---- 配置文件 ----
    std::fs::write(
        root.join("config"),
        format!(
            "bbshome = \"{}\"\nlisten = \"127.0.0.1:2324\"\nlang = \"zh-CN\"\nsite_name = \"Ryst\"\ndomain = \"demo\"\n",
            bbshome.display()
        ),
    )?;
    Ok(())
}
