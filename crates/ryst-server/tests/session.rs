//! 会话循环端到端：真 TCP、真 `.PASSWDS`/`.BOARDS`/`.DIR`/正文文件。
//!
//! 断言全部落在“客户端屏幕上出现了什么”，因为这就是用户唯一能感知的东西：
//! 登录是否成功、版面名是否可读（GBK→UTF-8）、文章标题与正文是否原样出现、
//! 翻页提示与退出语是否正确。

use std::path::{Path, PathBuf};
use std::time::Duration;

use ryst_records::StrField;
use ryst_records::article::{ArticleHeader, BoardDir};
use ryst_records::board::{BoardHeader, BoardTable};
use ryst_records::crypt::hash_password;
use ryst_records::passwd::{PasswdFile, UserRec};
use ryst_server::{Config, serve_on};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ryst-session-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 造一个能真正登录的站点：1 个用户（test/secret）、1 个版面 `Test`、2 篇文章。
fn fixture(dir: &Path, salt: i32, des: bool) -> PathBuf {
    let bbshome = dir.join("bbshome");
    std::fs::create_dir_all(bbshome.join("boards/Test")).unwrap();

    // .PASSWDS：一条 LP64 记录。
    let mut passwd = PasswdFile::from_bytes(
        bbshome.join(".PASSWDS").display().to_string(),
        vec![0u8; 168],
    )
    .unwrap();
    let mut user = UserRec {
        userid: StrField::new(b"test"),
        salt,
        ..UserRec::default()
    };
    if des {
        user.passwd[..13].copy_from_slice(b"ab0123456789Z");
        user.salt = 0;
    } else {
        user.passwd = hash_password(salt, b"secret");
    }
    passwd.set(0, &user).unwrap();
    passwd.save().unwrap();

    // .BOARDS：一条 512 字节版面头，标题是 GBK 的「测试版」。
    let mut table = BoardTable::from_bytes(
        bbshome.join(".BOARDS").display().to_string(),
        vec![0u8; 512],
    )
    .unwrap();
    let mut board = BoardHeader {
        filename: *b"Test\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ..BoardHeader::default()
    };
    board.title[..6].copy_from_slice(&[0xb2, 0xe2, 0xca, 0xd4, 0xb0, 0xe6]);
    table.set(0, &board).unwrap();
    table.save().unwrap();

    // .DIR：两篇文章，标题 GBK「第一帖」「第二帖」，作者 yin。
    let mut dir_file = BoardDir::from_bytes(
        bbshome.join("boards/Test/.DIR").display().to_string(),
        Vec::new(),
    )
    .unwrap();
    for (filetime, title) in [
        (1000, &[0xb5u8, 0xda, 0xd2, 0xbb, 0xcc, 0xfb][..]),
        (1001, &[0xb5, 0xda, 0xb6, 0xfe, 0xcc, 0xfb][..]),
    ] {
        let mut article = ArticleHeader {
            filetime,
            ..ArticleHeader::default()
        };
        article.owner[..3].copy_from_slice(b"yin");
        article.title[..title.len()].copy_from_slice(title);
        dir_file.push(&article);
        // 正文：第一行 ASCII，第二行 GBK「正文内容」，足够验证解码与分页。
        let mut body = format!("hello from article {filetime}\n").into_bytes();
        body.extend_from_slice(&[0xd5, 0xfd, 0xce, 0xc4, 0xc4, 0xda, 0xc8, 0xdd]);
        body.push(b'\n');
        std::fs::write(bbshome.join(format!("boards/Test/M.{filetime}.A")), body).unwrap();
    }
    dir_file.save().unwrap();

    bbshome
}

struct Client {
    stream: TcpStream,
    seen: String,
}

impl Client {
    async fn connect(addr: std::net::SocketAddr) -> Self {
        let mut stream = TcpStream::connect(addr).await.expect("连接");
        // 报 80×24，让分页行为可预测。
        let mut naws = vec![255u8, 250, 31];
        naws.extend_from_slice(&80u16.to_be_bytes());
        naws.extend_from_slice(&24u16.to_be_bytes());
        naws.extend_from_slice(&[255, 240]);
        stream.write_all(&naws).await.unwrap();
        Self {
            stream,
            seen: String::new(),
        }
    }

    async fn send(&mut self, text: &str) {
        self.stream.write_all(text.as_bytes()).await.unwrap();
    }

    /// 读到出现 `needle` 为止；超时把已收到的内容原样打进 panic，方便定位。
    async fn expect(&mut self, needle: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut buf = [0u8; 4096];
        while tokio::time::Instant::now() < deadline {
            if self.seen.contains(needle) {
                return;
            }
            let n = tokio::time::timeout(Duration::from_millis(200), self.stream.read(&mut buf))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or(0);
            if n == 0 {
                continue;
            }
            self.seen.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        panic!("等不到 {needle:?}；已收到：{:?}", tail(&self.seen));
    }

    async fn login(&mut self, userid: &str, password: &str) {
        self.expect("用户名").await;
        self.send(&format!("{userid}\r")).await;
        self.expect("口令").await;
        self.send(&format!("{password}\r")).await;
    }
}

fn tail(text: &str) -> String {
    let start = text.len().saturating_sub(600);
    text[start..].to_owned()
}

async fn start(dir: &Path, bbshome: PathBuf) -> (std::net::SocketAddr, TcpListener) {
    let banner = dir.join("banner");
    std::fs::write(&banner, "测试站\n第二行\n").unwrap();
    let _ = bbshome;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (addr, listener)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_board_list_article_and_quit() {
    let dir = tempdir("happy");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("\r").await;
    client.login("test", "secret").await;

    client.expect("欢迎，test。").await;
    client.expect("版面列表（1 个）").await;
    client.expect("Test").await;
    // GBK 标题必须被解成中文，而不是乱码。
    client.expect("测试版").await;

    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.expect("yin").await;
    client.expect("第一帖").await;

    client.send("1\r").await;
    client.expect("hello from article 1000").await;
    client.expect("正文内容").await;

    // q 退出阅读 → 回到文章列表 → q 回到版面列表 → q 退出站点
    client.send("q").await;
    client.expect("测试版：2 篇").await;
    client.send("q").await;
    client.expect("版面列表（1 个）").await;
    client.send("q").await;
    client.expect("再见，test。").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_password_is_reported_and_retry_works() {
    let dir = tempdir("wrongpw");
    let bbshome = fixture(&dir, 7, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("\r").await;
    client.login("test", "wrong").await;
    client.expect("口令不对").await;

    // 第二次换成正确口令，必须能进站。
    client.expect("用户名").await;
    client.send("test\r").await;
    client.expect("口令").await;
    client.send("secret\r").await;
    client.expect("欢迎，test。").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_account_is_refused_explicitly() {
    let dir = tempdir("des");
    let bbshome = fixture(&dir, 0, true);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("\r").await;
    client.login("test", "secret").await;
    client.expect("DES 口令").await;
}

fn config_of(dir: &Path) -> Config {
    Config {
        bbshome: dir.join("bbshome"),
        listen: "127.0.0.1:0".to_owned(),
        lang: "zh-CN".to_owned(),
        banner: dir.join("banner"),
        locales_dir: ryst_i18n::dev_locales_dir(),
    }
}
