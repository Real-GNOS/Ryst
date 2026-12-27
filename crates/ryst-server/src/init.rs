//! 建一个能直接 `ryst serve` 的最小站点（`ryst init`）。
//!
//! `cargo install ryst-cli` 装出来的 `ryst` 如果只会在 `/etc/ryst/bbshome` 上
//! 报「没有 .PASSWDS，拒绝启动」，那它就是个装得上、用不了的程序。这个模块把
//! 「一个站至少要有什么」写成代码：`.PASSWDS` 一条站务 + 一条游客、`.BOARDS`
//! 三个版面、进站/离站画面、注册须知、站务的 home 目录。
//!
//! 全部是 YTHT 原程序能读的真二进制格式（记录层写出来的字节，跟老站搬过来的
//! 没有区别）；文本文件照原版用 GBK。
//!
//! 这里**不**静默覆盖已有站点：`bbshome` 非空就必须显式 `force`。

use std::path::{Path, PathBuf};

use ryst_records::StrField;
use ryst_records::article::{ArticleHeader, BoardDir};
use ryst_records::board::{BoardHeader, BoardTable};
use ryst_records::crypt::hash_password;
use ryst_records::passwd::{PasswdFile, UserRec};

use crate::ServerError;

/// `PERM_DEFAULT`（普通站友，含 `PERM_LOGINOK`）。
pub const PERM_DEFAULT: u32 = 0o37;
/// 站务权限组合（`PERM_SYSOP` + 站务菜单那一串）。
pub const PERM_SYSOP: u32 = 0o1465000;

/// 建站要的参数。
#[derive(Clone, Debug)]
pub struct Options {
    /// 站点数据目录，通常是 `/etc/ryst/bbshome`。
    pub bbshome: PathBuf,
    /// 站点名（进/离站画面里的 `$bbsname`）。
    pub site_name: String,
    /// 域名。
    pub domain: String,
    /// 站务代号。
    pub sysop_id: String,
    /// 站务口令（明文，写盘前算 MD5）。
    pub sysop_password: String,
    /// 是否塞两篇演示帖（`mksite` 用；真站不要）。
    pub demo_posts: bool,
    /// `bbshome` 非空时是否清掉重建。
    pub force: bool,
    /// 标语文件；`Some` 且文件不存在时写一份默认标语。
    pub banner: Option<PathBuf>,
}

/// 建好的站。
#[derive(Clone, Debug)]
pub struct Created {
    /// 站点数据目录。
    pub bbshome: PathBuf,
    /// 站务代号。
    pub sysop_id: String,
    /// 站务口令（明文，打完就提醒用户改）。
    pub sysop_password: String,
    /// 建了哪些版面。
    pub boards: Vec<String>,
    /// 写了标语文件的话是它的路径。
    pub banner: Option<PathBuf>,
    /// 游客代号（免密）。
    pub guest_id: String,
}

fn site_error(message: impl std::fmt::Display) -> ServerError {
    ServerError::Site(message.to_string())
}

fn gbk(text: &str) -> Vec<u8> {
    encoding_rs::GBK.encode(text).0.into_owned()
}

/// 一个版面。
struct Board {
    name: &'static str,
    title: &'static str,
}

const BOARDS: [Board; 3] = [
    Board {
        name: "Test",
        title: "测试版",
    },
    Board {
        name: "SYSOP",
        title: "站务版",
    },
    // 原版站点一定有 `vote` 版（`VOTEBOARD`）：开票结果与参与情况都往这儿发公告。
    Board {
        name: "vote",
        title: "投票版",
    },
];

/// 建站。`bbshome` 非空且没有 `force` 就报错，不动用户的站。
///
/// # Errors
///
/// 目录已存在且非空（无 `force`）、记录层写失败、文本文件写失败。
pub fn create_site(options: &Options) -> Result<Created, ServerError> {
    let bbshome = options.bbshome.clone();
    // 代号进 `.PASSWDS` 的 14 字节定长字段，超了会被静默截断，先挡住。
    // 代号进 `.PASSWDS` 的 14 字节定长字段：ASCII 字母开头、字母或数字、2-13 字节。
    if !ryst_records::id::valid_userid(&options.sysop_id) {
        return Err(site_error(format!(
            "站务代号 {:?} 不合法：英文字母开头，其余字母或数字，2-13 字节（中文请填昵称）",
            options.sysop_id
        )));
    }
    let sysop_bytes = options.sysop_id.as_bytes().to_vec();
    if options.sysop_password.is_empty() {
        return Err(site_error("站务口令不能为空"));
    }
    if bbshome.as_os_str().is_empty() {
        return Err(site_error("bbshome 不能为空"));
    }
    let occupied = std::fs::read_dir(&bbshome)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false);
    if occupied {
        if !options.force {
            return Err(site_error(format!(
                "{} 不是空目录；确认要覆盖就加 --force",
                bbshome.display()
            )));
        }
        std::fs::remove_dir_all(&bbshome)
            .map_err(|error| site_error(format!("清空 {}：{error}", bbshome.display())))?;
    }
    std::fs::create_dir_all(bbshome.join("etc"))
        .map_err(|error| site_error(format!("建 {}：{error}", bbshome.display())))?;

    let now = time::OffsetDateTime::now_utc().unix_timestamp();

    // ---- `.PASSWDS`：站务 + 游客，LP64 = 168 字节 ----
    let mut passwd = PasswdFile::from_bytes(
        bbshome.join(".PASSWDS").display().to_string(),
        vec![0u8; 336],
    )
    .map_err(|error| site_error(format!(".PASSWDS：{error}")))?;
    let salt = i32::try_from(now & 0x7fff_ffff).unwrap_or(1234);
    let mut sysop = UserRec {
        userid: StrField::new(&sysop_bytes),
        salt,
        firstlogin: now,
        lastlogin: now,
        userlevel: PERM_DEFAULT | PERM_SYSOP,
        numlogins: 1,
        ..UserRec::default()
    };
    sysop.passwd = hash_password(salt, options.sysop_password.as_bytes());
    sysop.username = StrField::new(&gbk(&options.sysop_id));
    passwd
        .set(0, &sysop)
        .map_err(|error| site_error(format!(".PASSWDS：{error}")))?;
    // 游客：口令就是代号本身，登录屏上按 guest 直接进（原版老站都留着这么个号）。
    let guest_id = "guest";
    let mut guest = UserRec {
        userid: StrField::new(guest_id.as_bytes()),
        salt,
        firstlogin: now,
        lastlogin: now,
        userlevel: PERM_DEFAULT,
        ..UserRec::default()
    };
    guest.passwd = hash_password(salt, guest_id.as_bytes());
    guest.username = StrField::new(&gbk("游客"));
    passwd
        .set(1, &guest)
        .map_err(|error| site_error(format!(".PASSWDS：{error}")))?;
    passwd
        .save()
        .map_err(|error| site_error(format!(".PASSWDS：{error}")))?;

    // 站务的 home：`home/<首字节大写>/<userid>`，`~/notes`、`~/logout`、`~/friends` 都落这儿。
    // 与 `override::home_file()` 同一口径：桶名是首字节的 ASCII 大写，目录名是代号本身。
    {
        use std::os::unix::ffi::OsStringExt;
        let bucket = std::ffi::OsString::from_vec(vec![
            sysop_bytes
                .first()
                .map_or(b'_', |byte| byte.to_ascii_uppercase()),
        ]);
        let dir = std::ffi::OsString::from_vec(sysop_bytes.clone());
        std::fs::create_dir_all(bbshome.join("home").join(bucket).join(dir))
            .map_err(|error| site_error(format!("建 home：{error}")))?;
    }

    // ---- `.BOARDS` + 每个版面的空 `.DIR` ----
    let mut table = BoardTable::from_bytes(
        bbshome.join(".BOARDS").display().to_string(),
        // 精确条数：多留空槽会让列表多出无名版面（`Site::boards` 现在也过滤，
        // 但新站没必要一开始就留洞）。
        vec![0u8; 512 * BOARDS.len()],
    )
    .map_err(|error| site_error(format!(".BOARDS：{error}")))?;
    let mut created_boards = Vec::new();
    for (index, board) in BOARDS.iter().enumerate() {
        let mut header = BoardHeader::default();
        let name = board.name.as_bytes();
        header.filename[..name.len()].copy_from_slice(name);
        let title = gbk(board.title);
        header.title[..title.len()].copy_from_slice(&title);
        table
            .set(index, &header)
            .map_err(|error| site_error(format!(".BOARDS：{error}")))?;
        let dir = bbshome.join("boards").join(board.name);
        std::fs::create_dir_all(&dir).map_err(|error| site_error(format!("建版面：{error}")))?;
        BoardDir::from_bytes(dir.join(".DIR").display().to_string(), Vec::new())
            .map_err(|error| site_error(format!("{}/.DIR：{error}", board.name)))?
            .save()
            .map_err(|error| site_error(format!("{}/.DIR：{error}", board.name)))?;
        created_boards.push(board.name.to_owned());
    }
    table
        .save()
        .map_err(|error| site_error(format!(".BOARDS：{error}")))?;

    // ---- 演示帖（只有 `mksite` 要；真站开局是空的）----
    if options.demo_posts {
        let mut dir_file = BoardDir::from_bytes(
            bbshome.join("boards/Test/.DIR").display().to_string(),
            Vec::new(),
        )
        .map_err(|error| site_error(format!("Test/.DIR：{error}")))?;
        for (filetime, title, extra) in [
            (1000_i32, "第一帖", Some("正文内容")),
            (1001, "第二帖", None),
        ] {
            let mut article = ArticleHeader {
                filetime,
                ..ArticleHeader::default()
            };
            article.owner[..3].copy_from_slice(b"yin");
            let encoded = gbk(title);
            article.title[..encoded.len()].copy_from_slice(&encoded);
            dir_file.push(&article);
            let mut body = format!("hello from article {filetime}\n").into_bytes();
            if let Some(extra) = extra {
                body.extend_from_slice(&gbk(extra));
                body.push(b'\n');
            }
            std::fs::write(bbshome.join(format!("boards/Test/M.{filetime}.A")), body)
                .map_err(|error| site_error(format!("写文章：{error}")))?;
        }
        dir_file
            .save()
            .map_err(|error| site_error(format!("Test/.DIR：{error}")))?;
    }

    // ---- 进站画面：登录后自动显示的根 `Welcome2` + 菜单里的 `etc/Welcome{,2}` ----
    let name = &options.site_name;
    write_gbk(
        &bbshome.join("Welcome2"),
        &format!(
            "\n  欢迎光临 {name}。\n\n  这条来自 bbshome/Welcome2，登录后自动显示。\n\n  按任意键继续。\n"
        ),
    )?;
    write_gbk(
        &bbshome.join("etc/Welcome"),
        &format!("\n  欢迎光临 {name}（旧进站画面）。\n\n"),
    )?;
    write_gbk(
        &bbshome.join("etc/Welcome2"),
        &format!("\n  欢迎光临 {name}（新进站画面）。\n\n"),
    )?;

    // 进站画面（登录前）：原版 `ansimore2("etc/issue", NA, 0, 20)`，占屏顶 20 行。
    // 站务以后直接改这个文件就能换登录公告，不用重启。
    write_gbk(
        &bbshome.join("etc/issue"),
        &format!(
            "\n  {name} 站务公告\n\n  本站为 {name} 的测试站，请遵守站规。\n\n  试用请输入 guest，注册请输入 new。\n"
        ),
    )?;

    // 注册须知：`new` 之后先看这个，再问代号。
    write_gbk(
        &bbshome.join("etc/register"),
        &format!(
            "\n  {name} 注册须知\n\n  1. 本站为测试站，请勿发布违法内容。\n  2. 代号用英文字母开头，其余字母或数字（2-13 字节）。\n  3. 中文请写在昵称里（最多 39 字节，约 19 个汉字）。\n  4. 注册后需站务审核通过才能发帖。\n\n  按任意键继续。\n"
        ),
    )?;
    // 满员画面：`src/main.c:486-490`，`activeuser >= MAXACTIVERUN` 时放这个再退站。
    write_gbk(
        &bbshome.join("etc/loginfull"),
        &format!(
            "\n  {name} 现在人满了。\n\n  本站同时在线上限已到，请过一会儿再来。\n\n  按任意键离开。\n"
        ),
    )?;

    // 禁用代号表：原版两张（整名、子串），空文件就是不禁。
    write_gbk(&bbshome.join("etc/badname0"), "")?;
    write_gbk(&bbshome.join("etc/badname"), "")?;

    // 离站画面两段，`@logout@` 分隔；退出时按 `numlogins` 轮换。
    write_gbk(
        &bbshome.join("etc/logout"),
        concat!(
            "\n  再见，$userid（$username）。\n",
            "\n  你在本站在线 $stay 分钟，累计 $alltime。\n",
            "\n  注册于 $rgtday，经验 $exp（$cexp）。\n",
            "\n  按任意键离开。\n",
            "@logout@\n",
            "\n  $userid，下次再来。\n",
            "\n  本站开站自 $bbsname。\n",
            "\n  按任意键离开。\n",
        ),
    )?;

    // ---- 标语：只在不存在时写，别把站务自己改过的盖掉 ----
    let mut banner_written = None;
    if let Some(banner) = &options.banner {
        if !banner.exists() {
            if let Some(parent) = banner.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| site_error(format!("建 {}：{error}", parent.display())))?;
            }
            write_gbk(banner, &format!("\n  {name}\n\n  欢迎光临。\n\n"))?;
            banner_written = Some(banner.clone());
        }
    }

    Ok(Created {
        bbshome,
        sysop_id: options.sysop_id.clone(),
        sysop_password: options.sysop_password.clone(),
        boards: created_boards,
        banner: banner_written,
        guest_id: guest_id.to_owned(),
    })
}

fn write_gbk(path: &Path, text: &str) -> Result<(), ServerError> {
    std::fs::write(path, gbk(text))
        .map_err(|error| site_error(format!("写 {}：{error}", path.display())))
}

/// 生成一个能直接用的站务口令（20 位，无易混淆字符）。
#[must_use]
pub fn random_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut bytes = [0u8; 20];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut bytes))
        .is_ok();
    if !filled {
        // 没有 `/dev/urandom` 就退到时间，至少不是空口令。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::try_from((nanos as usize).wrapping_mul(i + 7) % 256).unwrap_or(0);
        }
    }
    bytes
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect()
}
