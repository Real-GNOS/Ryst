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
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let mut user = UserRec {
        userid: StrField::new(b"test"),
        salt,
        // 首次登录设成“现在”：`countexp()` 里的注册天数才是 0，
        // 等级恒为「新手上路」，黄金不会随日期漂。
        firstlogin: now,
        lastlogin: now,
        // 普通站友：`PERM_DEFAULT | PERM_LOGINOK`。权限位是 0 的账号连帖都发不了
        // （`PERM_POST` 没开），fixture 必须是真实站友的样子。
        userlevel: 0o37,
        ..UserRec::default()
    };
    if des {
        user.passwd[..13].copy_from_slice(b"ab0123456789Z");
        user.salt = 0;
    } else {
        user.passwd = hash_password(salt, b"secret");
    }
    // 昵称：GBK 的「应」。
    user.username = StrField::new(&[0xd3, 0xa6]);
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

    /// 把已经到达的字节全部收下（等 250ms 没有新数据为止）。
    async fn drain(&mut self) {
        let mut buf = [0u8; 4096];
        while tokio::time::timeout(Duration::from_millis(250), self.stream.read(&mut buf))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or(0)
            > 0
        {}
    }

    /// 把已经到齐的字节全部读进 `seen`，直到 250ms 没有新数据。
    ///
    /// 和 [`Client::drain`] 的区别：`drain` 是**丢弃**（只为了把队列读空），这里要
    /// 留下来给 `last_frame()` 用。测试整屏版式必须用这个，否则拿到的是上一帧。
    async fn settle(&mut self) {
        let mut buf = [0u8; 4096];
        loop {
            let n = tokio::time::timeout(Duration::from_millis(250), self.stream.read(&mut buf))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or(0);
            if n == 0 {
                break;
            }
            self.seen.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    }

    /// 丢掉已经收到的内容：接下来只认新帧。
    fn clear(&mut self) {
        self.seen.clear();
    }

    async fn send(&mut self, text: &str) {
        self.stream.write_all(text.as_bytes()).await.unwrap();
    }

    /// 发站点编码（GBK）的输入：昵称这类字段老终端就是 GBK 字节。
    async fn send_gbk(&mut self, text: &str) {
        let (bytes, _, _) = encoding_rs::GBK.encode(text);
        self.stream.write_all(&bytes).await.unwrap();
        self.stream.write_all(b"\r").await.unwrap();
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
    client.login("test", "secret").await;

    client.expect("欢迎，test（新手上路）").await;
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
async fn post_from_session_writes_compatible_article() {
    let dir = tempdir("post");
    let bbshome = fixture(&dir, 0x0abc_def0, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表（1 个）").await;

    client.send("1\r").await;
    client.expect("测试版：2 篇").await;

    // p 发新帖：标题、两行正文、`.` 结束。
    client.send("p").await;
    client.expect("标题：").await;
    client.send("新帖标题\r").await;
    client.expect("正文").await;
    client.send("第一行\r第二行\r\x18").await;
    client.expect("已发表").await;
    client.send(" ").await;
    client.expect("测试版：3 篇").await;

    // 落盘核对：3 条记录，最后一条是刚才那篇，正文文件名与记录一致。
    let dir_file = ryst_records::article::BoardDir::open(bbshome.join("boards/Test/.DIR")).unwrap();
    assert_eq!(dir_file.len(), 3);
    let last = dir_file.get(2).unwrap();
    assert_eq!(last.real_author(), b"test");
    let body =
        std::fs::read(bbshome.join(format!("boards/Test/{}", last.body_filename()))).unwrap();
    let text = ryst_board::decode_gbk(&body);
    assert!(
        text.starts_with("发信人: test (应), 信区: Test\n标  题: 新帖标题\n"),
        "{text:?}"
    );
    assert!(text.contains("第一行\n第二行"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reply_from_reader_keeps_thread() {
    let dir = tempdir("reply");
    let bbshome = fixture(&dir, 0x0fed_cba9, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表（1 个）").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.send("1\r").await;
    client.expect("hello from article 1000").await;

    // r 回复：标题留空 = 用默认的 Re: 前缀。
    client.send("r").await;
    client.expect("标题：").await;
    client.send("\r").await;
    client.expect("正文").await;
    client.send("回复内容\r\x18").await;
    client.expect("已发表").await;
    client.send(" ").await;
    client.expect("测试版：3 篇").await;

    let dir_file = ryst_records::article::BoardDir::open(bbshome.join("boards/Test/.DIR")).unwrap();
    let reply = dir_file.get(2).unwrap();
    assert_eq!(reply.thread, 1000, "回复的 thread 指向原帖");
    let body_text = ryst_board::decode_gbk(
        &std::fs::read(bbshome.join(format!("boards/Test/{}", reply.body_filename()))).unwrap(),
    );
    assert!(body_text.contains("标  题: Re: 第一帖"), "{body_text:?}");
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
    client.login("test", "wrong").await;
    client.expect("口令不对").await;

    // 第二次换成正确口令，必须能进站。
    client.expect("用户名").await;
    client.send("test\r").await;
    client.expect("口令").await;
    client.send("secret\r").await;
    client.expect("欢迎，test（新手上路）").await;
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
        site_name: "Ryst".to_owned(),
        domain: "ryst.local".to_owned(),
        login_status: true,
        max_active: 1024,
        database_url: String::new(),
        login_timeout: 60,
        idle_timeout: 60 * 50,
    }
}

/// CRLF 行尾（真实 telnet 客户端、`nc`、脚本都可能这么发）不能多留一个空行。
///
/// 这条是回归测试：`\r\n` 只吃 `\r` 时，残留的 `\n` 会让口令行**立刻**读到空串，
/// 登录永远失败（而且错在“口令不对”上，极难查）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crlf_lines_do_not_leave_a_phantom_empty_line() {
    let dir = tempdir("crlf");
    let bbshome = fixture(&dir, 0x0f0f_0f0f, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(150)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    // banner 后不再有“任意键”这一关，直接问代号。
    client.expect("用户名").await;
    client.send("test\r\n").await;
    client.expect("口令").await;
    client.send("secret\r\n").await;
    client.expect("欢迎，test").await;
    client.expect("Test").await;
    client.send("1\r\n").await;
    client.expect("测试版").await;
    client.send("q").await;
    client.send("q").await;
    client.expect("再见").await;
}

/// 站内信：`m` 进信箱 → `s` 写信 → 落盘 → 列表里能读到并打开。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mail_send_and_read_from_session() {
    let dir = tempdir("mail");
    let bbshome = fixture(&dir, 0x2222_3333, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(150)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;

    client.send("m\r").await;
    client.expect("信箱").await;
    client.expect("信箱是空的").await; // 新用户没有信

    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("test\r").await;
    client.expect("标题").await;
    client.send("自寄一封信\r").await;
    client.expect("正文").await;
    client.send("第一行\r\x18").await;
    client.expect("已寄给 test").await;

    // 寄完回到列表：应有 1 封，标题是 GBK 写盘再读出来的。
    client.send("\r").await;
    client.expect("信箱：1 封").await;
    client.expect("自寄一封信").await;

    client.send("1\r").await;
    client.expect("第一行").await;
    client.send("q").await;
    client.expect("信箱").await;
    client.send("q").await;
    client.expect("版面列表").await;

    // 磁盘上的落点必须符合 YTHT 布局。
    let box_dir = bbshome.join("mail/T/test");
    assert!(box_dir.is_dir(), "信箱目录应为 mail/T/test");
    assert!(box_dir.join(".DIR").is_file());
    let names: Vec<String> = std::fs::read_dir(&box_dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("M.") && n.ends_with(".A")),
        "应有 M.<filetime>.A：{names:?}"
    );
}

/// 读信置已读、`r` 回信（`Re:` 标题 + 引文块）、`d` 删信。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mail_reply_and_delete_from_session() {
    let dir = tempdir("mailrw");
    let bbshome = fixture(&dir, 0x3333_4444, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(150)).await;

    // 先由会话寄一封给自己，再用第二个会话读它、回它、删它。
    let mut writer = Client::connect(addr).await;
    writer.expect("测试站").await;
    writer.login("test", "secret").await;
    writer.expect("版面列表").await;
    writer.send("m\r").await;
    writer.expect("信箱").await;
    writer.send("s\r").await;
    writer.expect("收信人").await;
    writer.send("test\r").await;
    writer.expect("标题").await;
    writer.send("原信\r").await;
    writer.expect("正文").await;
    writer.send("来信内容\r\x18").await;
    writer.expect("已寄给 test").await;

    let mut reader = Client::connect(addr).await;
    reader.expect("测试站").await;
    reader.login("test", "secret").await;
    reader.expect("封未读信件").await; // 版面列表顶行的未读提示
    reader.send("m\r").await;
    reader.expect("信箱：1 封（未读 1 封）").await;

    // 读一封 → 已读
    reader.send("1\r").await;
    reader.expect("来信内容").await;
    reader.send("q").await;
    reader.expect("信箱：1 封（未读 0 封）").await;

    // r 回信
    reader.send("1\r").await;
    reader.expect("来信内容").await;
    reader.send("r").await;
    reader.expect("标题").await;
    reader.send("\r").await; // 用默认 Re: 标题
    reader.expect("正文").await;
    reader.send("回信内容\r\x18").await;
    reader.expect("已寄给 test").await;
    reader.send("\r").await;

    // 回信进了信箱：现在 2 封
    reader.expect("信箱：2 封").await;

    // 信箱列表新信在上：1 号是刚寄出的回信，删它
    reader.send("1\r").await;
    reader.expect("Re: 原信").await;
    reader.send("d").await;
    reader.expect("删除信件 [Re: 原信]").await;
    reader.send("y").await;
    reader.expect("信箱：1 封").await;
}

/// 把累积的原始字节切成帧：每次 `draw()` 都以 `\x1b[H\x1b[2J` 开头、每行以 `\r\n` 结束。
/// 取最后一帧 = 用户此刻看到的整屏。
/// 删掉光标定位序列 `\x1b[<行>;<列>H`：它是 `draw()` 末尾把光标摆到提示行用的，
/// 不属于版式内容（版式锁定比的是可见文本）。
fn strip_cup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("\x1b[") {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos + 2..];
        let end = tail.find('H');
        match end {
            Some(end) if tail[..end].chars().all(|c| c.is_ascii_digit() || c == ';') => {
                rest = &tail[end + 1..];
            }
            _ => {
                out.push_str("\x1b[");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn last_frame(seen: &str) -> String {
    const CLEAR: &str = "\x1b[2J\x1b[H";
    let start = seen.rfind(CLEAR).expect("没有整屏绘制");
    let frame = strip_cup(&seen[start + CLEAR.len()..]);
    let mut out = String::new();
    for (index, line) in frame.split("\r\n").enumerate() {
        if index == 24 {
            break;
        }
        if index > 0 {
            out.push('\n');
        }
        out.push_str(line.trim_end());
    }
    out
}

/// 版式锁定：整屏文本与 `tests/golden/*.txt` 逐字节相同。
///
/// 这是 `docs/tui-style.md` 的可执行部分。**改版式必须同时改这两个文件**，否则这里
/// 直接红——维护者按约定回滚。`RYST_GOLDEN_UPDATE=1` 时改写黄金文件（只在确认版式
/// 变更被批准后使用）。
/// 把 `Dec 26` / `Dec  6` 这种 6 格日期抹成 `XXX XX`。
///
/// 日期取的是“现在”，而 CI 跑在 UTC、开发机跑在 `Asia/Shanghai`：
/// 差 8 小时就足以让同一份代码在两边生成 `Dec 26` / `Dec 27` 两张不一样的屏。
/// 列宽 6 cell 保持不变，所以版式（列位置）照样被锁。
fn mask_date(screen: &str) -> String {
    let chars: Vec<char> = screen.chars().collect();
    let mut out = String::with_capacity(screen.len());
    let mut index = 0;
    while index < chars.len() {
        let rest = &chars[index..];
        let looks_like_month = rest.len() >= 6
            && rest[0].is_ascii_uppercase()
            && rest[1].is_ascii_lowercase()
            && rest[2].is_ascii_lowercase()
            && rest[3] == ' '
            && (rest[4] == ' ' || rest[4].is_ascii_digit())
            && rest[5].is_ascii_digit();
        if looks_like_month {
            out.push_str("XXX XX");
            index += 6;
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// 把状态行里的 `时间【Dec 26 16:07:04】` 抹成 `时间【TIME】`：版式要锁，时钟不能锁。
fn mask_clock(screen: &str) -> String {
    let mut out = String::with_capacity(screen.len());
    let mut rest = screen;
    while let Some(at) = rest.find("时间【") {
        let head = &rest[..at + "时间【".len()];
        out.push_str(head);
        let tail = &rest[at + "时间【".len()..];
        match tail.find('】') {
            Some(end) => {
                out.push_str("TIME");
                rest = &tail[end..];
            }
            None => {
                out.push_str(tail);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn style_is_locked() {
    let dir = tempdir("style");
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
    client.login("test", "secret").await;

    client.expect("版面列表（1 个）").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let boards = last_frame(&client.seen);

    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let articles = last_frame(&client.seen);

    client.send("1\r").await;
    client.expect("hello from article 1000").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let reader = last_frame(&client.seen);

    // 信箱列表（一封信、未读 `N`）：列名 + ★ 行也要锁。
    client.send("q").await;
    client.expect("测试版：2 篇").await;
    client.send("q").await;
    client.expect("版面列表（1 个）").await;
    client.send("m\r").await;
    client.expect("信箱").await;
    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("test\r").await;
    client.expect("标题").await;
    client.send("自寄一封信\r").await;
    client.expect("正文").await;
    client.send("第一行\r\x18").await;
    client.expect("已寄给 test").await;
    client.send("\r").await;
    client.expect("信箱：1 封").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let mail = last_frame(&client.seen);

    // 正文编辑器（`rows - 1` 行正文 + 1 行状态）：标题之后直接进全屏编辑，
    // 写完两行按一次方向键，状态行就从“提示”切成 `[Ins][行,列]`。
    // `expect()` 在**累积**的 seen 里找子串，早先那几帧里就有“版面列表（1 个）”，
    // 所以这一段改用 `drain()` + `last_frame()`：整屏块只有最后一块算数。
    client.send("q").await;
    client.settle().await;
    assert!(
        last_frame(&client.seen).contains("版面列表（1 个）"),
        "{}",
        last_frame(&client.seen)
    );
    client.send("1\r").await;
    client.settle().await;
    assert!(
        last_frame(&client.seen).contains("测试版：2 篇"),
        "{}",
        last_frame(&client.seen)
    );
    client.send("p").await;
    client.settle().await;
    assert!(
        last_frame(&client.seen).contains("标题"),
        "{}",
        last_frame(&client.seen)
    );
    client.send("锁版式\r").await;
    client.send("第一行正文\r第二行正文").await;
    client.send("\x1b[D").await;
    client.settle().await;
    let editor = mask_clock(&last_frame(&client.seen));
    // 放弃这次发帖：脏了要确认，`y` 之后回到文章列表。
    client.send("\x11").await;
    client.settle().await;
    assert!(
        last_frame(&client.seen).contains("确定放弃"),
        "{}",
        last_frame(&client.seen)
    );
    client.send("y").await;
    client.settle().await;
    assert!(
        last_frame(&client.seen).contains("测试版：2 篇"),
        "{}",
        last_frame(&client.seen)
    );

    // 聊天室：顶栏（房间/话题）、两条分隔线、20 行消息区、`<代号>:` 输入行。
    client.send("q").await;
    client.expect("版面列表（1 个）").await;
    client.send("x\r").await;
    client.expect("请输入聊天代号").await;
    client.send("阿黄\r").await;
    client.expect("房间： 国际会议厅").await;
    client.send("/t 今天聊 TUI\r").await;
    client.expect("话题：今天聊 TUI").await;
    client.send("有人吗\r").await;
    // 提交后输入行是空的，所以这串只可能出现在消息区。
    client.expect("阿黄: 有人吗").await;
    client.drain().await;
    let chat = last_frame(&client.seen);

    let boards = mask_date(&boards);
    let articles = mask_date(&articles);
    let reader = mask_date(&reader);
    let mail = mask_date(&mail);
    let editor = mask_date(&editor);
    let chat = mask_date(&chat);
    for (name, screen) in [
        ("board_list.txt", &boards),
        ("article_list.txt", &articles),
        ("reader.txt", &reader),
        ("mail_list.txt", &mail),
        ("edit.txt", &editor),
        ("chat.txt", &chat),
    ] {
        check_golden(name, screen);
    }
}

/// 和 `tests/golden/<name>` 逐行比；设了 `RYST_GOLDEN_UPDATE` 就改为写入。
///
/// 版式是锁定接口（`AGENTS.md` §1.4）：改动必须同一提交改实现、`docs/tui-style.md`
/// 与这里，三级一起过。
#[track_caller]
/// 剥掉 SGR（与 `ryst_tui::sgr::strip` 同一语义，测试里不依赖 crate 内部）。
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars();
    while let Some(ch) = it.next() {
        if ch == '\x1b' {
            let mut clone = it.clone();
            if clone.next() == Some('[') {
                let mut ok = false;
                for next in clone.by_ref() {
                    if next == 'm' {
                        ok = true;
                        break;
                    }
                    if !next.is_ascii_digit() && next != ';' {
                        break;
                    }
                }
                if ok {
                    it = clone;
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

/// 逐行去尾空 + 去尾部空行：两侧必须用同一把尺子，否则"表头行尾补白"
/// 这种发送层的细节会把版式比对弄成假红。
fn tidy(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}

fn check_golden(name: &str, screen: &str) {
    // 黄金锁的是**版式**（列位置），不是颜色：先把 SGR 剥掉再比。
    // 颜色另有 `colors_are_locked` 守着，这样“只改颜色”不会被误判成版式回归。
    let screen = strip_ansi(screen);
    let screen = screen.as_str();
    let update = std::env::var("RYST_GOLDEN_UPDATE").is_ok();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    if update {
        // 逐行 trim_end 再写：行尾补白是发送层的事，不该进黄金（否则改颜色会因
        // 尾随空格产生噪音 diff）；但屏幕行数要留着，它本身是版式的一部分。
        // 逐行 trim 但保留屏幕行数：24 行本身就是版式的一部分。
        let cleaned: Vec<&str> = screen.lines().map(str::trim_end).collect();
        std::fs::write(&path, format!("{}\n", cleaned.join("\n"))).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "缺黄金文件 {}；确认版式后 RYST_GOLDEN_UPDATE=1 cargo test 生成",
            path.display()
        )
    });
    let got = tidy(screen);
    let want = tidy(&expected);
    if got != want {
        let at = got
            .chars()
            .zip(want.chars())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| got.chars().count().min(want.chars().count()));
        panic!(
            "版式变了：{name}（首个差异 @{at}）\n实际 {:?}\n期望 {:?}",
            got.chars().skip(at).take(40).collect::<String>(),
            want.chars().skip(at).take(40).collect::<String>()
        );
    }
}

/// 读帖页 `E` 改帖：同 `filetime` 重写正文与标题，`.DIR` 记录里的标题跟着变。
/// 颜色是**另一层**契约：版式锁的是列位置（上面 `style_is_locked` 剥掉 SGR 后逐字节比），
/// 这里锁的是 SGR 本身。两处都改才算改版式，见 `docs/tui-style.md` §11。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn colors_are_locked() {
    let dir = tempdir("colors");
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
    client.login("test", "secret").await;

    client.expect("版面列表（1 个）").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let boards = last_frame(&client.seen);
    // 表头：`boards.c:491` 的 `\033[1;44;37m`（这里写成 1;37;44，等价）。
    assert!(boards.contains("\x1b[1;37;44m"), "表头缺蓝底：{boards:?}");
    // 版名绿、编号青、提示行绿。
    assert!(boards.contains("\x1b[1;32m"), "版名/提示缺绿：{boards:?}");
    assert!(boards.contains("\x1b[1;36m"), "编号缺青：{boards:?}");
    // 每段都要复位，不能把颜色漏到下一行。
    assert!(boards.contains("\x1b[m"), "缺复位序列：{boards:?}");

    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let articles = last_frame(&client.seen);
    assert!(
        articles.contains("\x1b[1;37;44m"),
        "文章表头缺蓝底：{articles:?}"
    );
    assert!(articles.contains("\x1b[1;33m"), "作者缺黄：{articles:?}");
    assert!(articles.contains("\x1b[1;31m"), "未读点缺红：{articles:?}");
    assert!(articles.contains("\x1b[1;37m"), "标题缺白：{articles:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_own_article_from_reader() {
    let dir = tempdir("edit");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;

    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    // 先发一帖（作者 test），再进自己那帖改。
    client.send("p").await;
    client.expect("标题").await;
    client.send("旧标题\r").await;
    client.expect("正文").await;
    client.send("旧正文\r\x18").await;
    client.expect("已发表").await;
    client.send("\r").await;
    client.expect("测试版：3 篇").await;
    client.send("3\r").await;
    client.expect("旧正文").await;

    client.send("E").await;
    client.expect("新标题").await;
    client.send("新标题\r").await;
    client.expect("保留原正文").await;
    // 编辑器里初始内容就是原文：先回到行首、`Ctrl-K` 清两行，再写新正文。
    client.send("\x01\x0b\x0b换过的正文\r\x18").await;
    client.expect("已修改").await;
    client.send("\r").await;
    // 回到列表：标题已换，篇数不变（同一条记录原地改）。
    client.expect("测试版：3 篇").await;
    client.expect("新标题").await;

    // 磁盘上必须还是同一个 filetime 的正文文件，内容已换。
    let dir_file = BoardDir::open(bbshome.join("boards/Test/.DIR")).unwrap();
    let last = dir_file.get(dir_file.len() - 1).unwrap();
    assert_eq!(ryst_board::title_of(&last), "新标题");
    let body = std::fs::read(bbshome.join(format!("boards/Test/M.{}.A", last.filetime))).unwrap();
    let text = ryst_board::decode_gbk(&body);
    assert!(text.contains("换过的正文"), "{text}");
    assert!(!text.contains("旧正文"), "{text}");
}

/// 读帖页 `d` 删帖：原记录打 `FH_DEL`、正文文件不删不移、`<title> - <userid>` 进 `.JUNK`。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delete_own_article_from_reader() {
    let dir = tempdir("del");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;

    client.send("p").await;
    client.expect("标题").await;
    client.send("要删的帖\r").await;
    client.expect("正文").await;
    client.send("待删正文\r\x18").await;
    client.expect("已发表").await;
    client.send("\r").await;
    client.expect("测试版：3 篇").await;
    client.send("3\r").await;
    client.expect("待删正文").await;

    // 先按一次非 y 取消，确认提示与“没删”都成立。
    client.send("d").await;
    client.expect("删除文章 [要删的帖]").await;
    client.send("n").await;
    client.expect("待删正文").await;

    client.send("d").await;
    client.expect("删除文章 [要删的帖]").await;
    client.send("y").await;
    client.expect("已删除").await;
    client.send("\r").await;
    client.expect("测试版：3 篇").await;
    client.expect("要删的帖").await;

    let dir_file = BoardDir::open(bbshome.join("boards/Test/.DIR")).unwrap();
    let last = dir_file.get(dir_file.len() - 1).unwrap();
    assert!(last.is_deleted(), "原记录应打 FH_DEL");
    assert!(
        bbshome
            .join(format!("boards/Test/M.{}.A", last.filetime))
            .is_file(),
        "正文文件不删不移（article.c:279）"
    );
    // 作者自删进“纸篓”（`.JUNK`）；版主删进“回收”（`.DELETED`）——YTHT 的 `deltype` 4/5。
    let deleted = std::fs::read(bbshome.join("boards/Test/.JUNK")).unwrap();
    let text = ryst_board::decode_gbk(&deleted);
    assert!(text.contains("要删的帖 - test"), "{text}");
}

/// 别人的帖子不能删也不能改。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cannot_delete_or_edit_someone_elses_article() {
    let dir = tempdir("deldenied");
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
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.send("1\r").await;
    client.expect("hello from article 1000").await;

    client.send("d").await;
    client.expect("只能删除自己的文章").await;
    client.send("\r").await;
    client.expect("hello from article 1000").await;

    client.send("E").await;
    client.expect("只能修改自己的文章").await;
    client.send("\r").await;
    client.expect("hello from article 1000").await;
}

/// 在 `.PASSWDS` 尾部追加一个用户（`abort()` 之外的测试要多一个人对聊）。
fn add_user(bbshome: &Path, userid: &[u8], salt: i32, password: &str) {
    let path = bbshome.join(".PASSWDS");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.resize(bytes.len() + 168, 0);
    std::fs::write(&path, bytes).unwrap();
    let mut passwd = PasswdFile::open(&path).unwrap();
    let index = passwd.len() - 1;
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let mut rec = UserRec {
        userid: StrField::new(userid),
        salt,
        firstlogin: now,
        lastlogin: now,
        userlevel: 0o37,
        ..UserRec::default()
    };
    rec.passwd = hash_password(salt, password.as_bytes());
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
}

/// 站内转寄：标题加 `[转寄] `，正文是原信整份内容（连原信头）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forward_mail_keeps_prefix_and_original_text() {
    let dir = tempdir("forward");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("m\r").await;
    client.expect("信箱").await;
    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("test\r").await;
    client.expect("标题").await;
    client.send("原信\r").await;
    client.expect("正文").await;
    client.send("原始的正文\r\x18").await;
    client.expect("已寄给 test").await;
    client.send("\r").await;
    client.expect("信箱：1 封").await;
    client.send("1\r").await;
    client.expect("原始的正文").await;

    client.send("f").await;
    client.expect("转寄给").await;
    client.send("test\r").await;
    client.expect("已转寄给 test").await;
    client.send("\r").await;
    client.expect("信箱：2 封").await;

    let mails = ryst_mail::Mailbox::new(&bbshome, "test").mails().unwrap();
    let forwarded = &mails[1];
    assert_eq!(ryst_board::title_of(&forwarded.header), "[转寄] 原信");
    // 正文里旧信头还在（`doforward()` 是把整份文件搬过去）。
    assert!(forwarded.body.contains("原始的正文"), "{}", forwarded.body);
    assert!(
        forwarded.body.matches("寄信人: ").count() >= 2,
        "{}",
        forwarded.body
    );
}

/// 群发：一行多个收信人，每人一封；不存在的收信人被跳过并点名。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn group_send_reaches_every_valid_recipient() {
    let dir = tempdir("group");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"other", 7, "secret");

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("m\r").await;
    client.expect("信箱").await;
    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("test other nosuch\r").await;
    client.expect("标题").await;
    client.send("群发信\r").await;
    client.expect("正文").await;
    client.send("大家好\r\x18").await;
    client.expect("已寄给 2 人").await;
    client.expect("跳过不存在的收信人：nosuch").await;

    for who in ["test", "other"] {
        let mails = ryst_mail::Mailbox::new(&bbshome, who).mails().unwrap();
        assert_eq!(mails.len(), 1, "{who}");
        assert_eq!(ryst_board::title_of(&mails[0].header), "群发信");
    }
}

/// 撤回：自己寄出、对方未读 → 收信人那封只剩撤回说明，自己信箱多一封备份。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recall_replaces_body_with_notice_and_keeps_backup() {
    let dir = tempdir("recall");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"other", 7, "secret");

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // test 寄给 other，不读，就地撤回。
    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("m\r").await;
    client.expect("信箱").await;
    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("other\r").await;
    client.expect("标题").await;
    client.send("等一下就被撤\r").await;
    client.expect("正文").await;
    client.send("这行会被撤掉\r\x18").await;
    client.expect("已寄给 other").await;
    client.send("\r").await;
    client.expect("信箱是空的").await;

    client.send("c\r").await;
    client.expect("撤回给谁的信件").await;
    client.send("other\r").await;
    client.expect("您要撤回邮件<等一下就被撤>").await;
    client.send("y").await;
    client.expect("已撤回 1 封").await;

    // 收信人侧：正文换成撤回说明，原正文不见了；记录还在。
    let box_ = ryst_mail::Mailbox::new(&bbshome, "other");
    let mails = box_.mails().unwrap();
    assert_eq!(mails.len(), 1);
    assert!(mails[0].body.contains("本文已经于 "), "{}", mails[0].body);
    assert!(mails[0].body.contains(" 被 test 撤回"), "{}", mails[0].body);
    assert!(!mails[0].body.contains("这行会被撤掉"), "{}", mails[0].body);

    // 寄信人侧：多一封 `[系统]撤回的邮件备份`。
    let mine = ryst_mail::Mailbox::new(&bbshome, "test").mails().unwrap();
    assert!(
        mine.iter()
            .any(|mail| mail.body.contains("[系统]撤回的邮件备份")
                && mail.body.contains("这行会被撤掉")),
        "备份里应有原正文"
    );
}

/// 删信进垃圾箱，`J` 再拣回来。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delete_moves_to_junk_and_j_key_picks_it_back() {
    let dir = tempdir("junkkey");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("m\r").await;
    client.expect("信箱").await;
    client.send("s\r").await;
    client.expect("收信人").await;
    client.send("test\r").await;
    client.expect("标题").await;
    client.send("丢了又捡\r").await;
    client.expect("正文").await;
    client.send("正文还在\r\x18").await;
    client.expect("已寄给 test").await;
    client.send("\r").await;
    client.expect("信箱：1 封").await;

    // 清掉开始时的空信箱帧，后面 `信箱是空的` 必须来自删信之后。
    client.clear();
    client.send("1\r").await;
    client.expect("正文还在").await;
    client.send("d").await;
    client.expect("删除信件 [丢了又捡]").await;
    client.send("y").await;
    client.expect("信箱是空的").await;

    // 垃圾文件按 `deltree()` 的命名躺在 `mail/.junk`。
    let junk: Vec<String> = std::fs::read_dir(bbshome.join("mail/.junk"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    assert_eq!(junk.len(), 1);
    assert!(junk[0].starts_with("T:test:M."), "{junk:?}");

    client.send("J\r").await;
    client.expect("拣了 1 封垃圾回来").await;
    client.send("\r").await;
    client.expect("信箱：1 封").await;
    client.expect("丢了又捡").await;
}

/// 两个 telnet 会话进同一房间互聊：进来、说话、离开都互相看得见。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_chat_in_the_same_room() {
    let dir = tempdir("chat");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"other", 7, "secret");
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut a = Client::connect(addr).await;
    a.expect("测试站").await;
    a.login("test", "secret").await;
    a.expect("版面列表").await;
    a.send("x\r").await;
    a.expect("请输入聊天代号").await;
    a.send("阿黄\r").await;
    a.expect("房间： 国际会议厅").await;

    let mut b = Client::connect(addr).await;
    b.expect("测试站").await;
    b.login("other", "secret").await;
    b.expect("版面列表").await;
    b.send("x\r").await;
    b.expect("请输入聊天代号").await;
    b.send("阿黑\r").await;
    b.expect("房间： 国际会议厅").await;

    // A 看到 B 进来（200ms 轮询之内）。
    a.expect("* 阿黑 进入聊天室").await;
    b.send("有人在吗\r").await;
    a.expect("阿黑: 有人在吗").await;

    // 换房后老房间看得见离开，新房间看得见进入。
    b.send("/r 2\r").await;
    b.expect("房间： 咖啡红茶馆").await;
    a.expect("* 阿黑 离开聊天室").await;

    b.send("/b\r").await;
    b.expect("版面列表").await;
    a.send("/b\r").await;
    a.expect("版面列表").await;
}

/// 站内讯息：两个会话互发，收件人在版面列表看到未读、`N` 读一条、磁盘上是
/// `msgindex`/`msgindex2`/`msgcontent` 三个文件（40 字节头）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn message_between_two_sessions() {
    let dir = tempdir("msg");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"ahui", 0x2233_4455, "secret");
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut sender = Client::connect(addr).await;
    sender.expect("测试站").await;
    sender.login("ahui", "secret").await;
    sender.expect("版面列表").await;

    sender.send("M\r").await;
    sender.expect("送讯息给").await;
    sender.send("test\r").await;
    sender.expect("讯息内容").await;
    sender.send("晚上一起看内核邮件列表\r").await;
    sender.expect("讯息已送给 test").await;
    sender.send("\r").await;

    // 收件人：版面列表多一行未读提示。
    let mut reader = Client::connect(addr).await;
    reader.expect("测试站").await;
    reader.login("test", "secret").await;
    reader.expect("有 1 条未读讯息").await;

    reader.send("N\r").await;
    reader.expect("ahui 给你的讯息").await;
    reader.expect("晚上一起看内核邮件列表").await;
    reader.send("\r").await;
    // 读完就没有了。
    reader.send("N\r").await;
    reader.expect("没有未读讯息").await;
    reader.send("\r").await;

    // 磁盘：三个文件，头 40 字节，正文 GBK。
    let home = bbshome.join("home/T/test");
    assert_eq!(
        std::fs::metadata(home.join("msgindex")).unwrap().len(),
        4 + 40
    );
    let unread = std::fs::metadata(home.join("msgindex2")).unwrap();
    let bytes = std::fs::read(home.join("msgindex2")).unwrap();
    assert_eq!(unread.len(), 4 + 40);
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&bytes[0..4]);
    assert_eq!(i32::from_le_bytes(raw), 1, "读完之后已读位置应为 1");
    let head = ryst_msg::MsgHead::from_bytes(&bytes[4..]).unwrap();
    assert_eq!(head.id, "ahui");
    assert!(!head.sent);
    assert_eq!(head.mode, 2);
    let content = std::fs::read(home.join("msgcontent")).unwrap();
    let text = ryst_board::decode_gbk(&content);
    assert_eq!(text, "晚上一起看内核邮件列表");

    // 发件人自己那份是 `sent = 1` 的副本，不算未读。
    let mine = bbshome.join("home/A/ahui");
    assert_eq!(
        std::fs::metadata(mine.join("msgindex")).unwrap().len(),
        4 + 40
    );
    assert!(!mine.join("msgindex2").exists());
}

/// 对聊：A 呼叫 B、B 回车答应、A 说一句、A 按 Ctrl-D——B 依次看到呼叫提示、
/// 半屏对聊、那句话、以及“对方已离开”。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_sessions_talk_half_screen() {
    let dir = tempdir("talk");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"ahui", 0x2233_4455, "secret");
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // 被呼叫人先上线，否则 `ask` 会认为对方不在线。
    let mut callee = Client::connect(addr).await;
    callee.expect("测试站").await;
    callee.login("ahui", "secret").await;
    callee.expect("版面列表").await;

    let mut caller = Client::connect(addr).await;
    caller.expect("测试站").await;
    caller.login("test", "secret").await;
    caller.expect("版面列表").await;
    caller.send("t\r").await;
    caller.expect("跟谁聊天").await;
    caller.send("ahui\r").await;
    caller.expect("呼叫 ahui").await;

    // 被呼叫人：列表页（200ms 轮询一次）出现呼叫提示。
    callee.expect("test 正在呼叫你").await;
    callee.settle().await;
    eprintln!("=== page ===\n{}", last_frame(&callee.seen));
    callee.clear();
    // 回车就是答应（原版 `[Y]` 是默认值）。
    callee.send("\r").await;
    callee.settle().await;
    eprintln!("=== talk ===\n{}", last_frame(&callee.seen));
    callee.clear();

    caller.send("晚上一起看内核邮件列表\r").await;
    callee.expect("晚上一起看内核邮件列表").await;

    caller.send("\u{4}").await;
    callee.expect("对方已离开").await;
}

/// 对聊的两帧版式：呼叫提示、半屏对聊。版式锁在 `docs/tui-style.md` §7。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn talk_style_is_locked() {
    let dir = tempdir("talkgold");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"ahui", 0x2233_4455, "secret");
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut callee = Client::connect(addr).await;
    callee.expect("测试站").await;
    callee.login("ahui", "secret").await;
    callee.expect("版面列表").await;

    let mut caller = Client::connect(addr).await;
    caller.expect("测试站").await;
    caller.login("test", "secret").await;
    caller.expect("版面列表").await;
    caller.send("t\r").await;
    caller.expect("跟谁聊天").await;
    caller.send("ahui\r").await;
    caller.expect("呼叫 ahui").await;

    callee.expect("test 正在呼叫你").await;
    callee.settle().await;
    check_golden("talk_ask.txt", &last_frame(&callee.seen));

    callee.clear();
    callee.send("\r").await;
    callee.expect("正在畅谈中").await;
    callee.settle().await;
    check_golden("talk.txt", &mask_date(&last_frame(&callee.seen)));

    // 收尾：别把连接留在对聊里。
    caller.send("\u{4}").await;
    callee.expect("对方已离开").await;
}

/// 黑名单：`test` 把 `ahui` 写进 `home/T/test/rejects` 之后，`ahui` 既叫不动他，
/// 也发不进讯息（`isreject()` 是双向判定的）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blacklist_blocks_talk_and_message() {
    let dir = tempdir("rejects");
    let bbshome = fixture(&dir, 0x1122_3344, false);
    add_user(&bbshome, b"ahui", 0x2233_4455, "secret");
    let path = ryst_records::overrides::home_file(&bbshome, b"test", "rejects");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut rejects = ryst_records::overrides::OverrideFile::open(&path).unwrap();
    rejects.add(b"ahui");
    rejects.save().unwrap();

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("ahui", "secret").await;
    client.expect("版面列表").await;

    client.send("M\r").await;
    client.expect("送讯息给").await;
    client.send("test\r").await;
    client.expect("讯息内容").await;
    client.send("黑名单里还发\r").await;
    client.expect("对方已经拒收你的讯息").await;
    client.send("\r").await;

    client.send("t\r").await;
    client.expect("跟谁聊天").await;
    client.send("test\r").await;
    client.expect("对方已经拒收你的呼叫").await;
    client.send("\r").await;
}

/// 把 `userid` 挂到 `Test` 版第 0 个版主位（`bm[0]`，13 字节）。
fn make_board_master(bbshome: &Path, userid: &[u8]) {
    let path = bbshome.join(".BOARDS");
    let mut table = BoardTable::open(&path).unwrap();
    let mut board = table.get(0).unwrap();
    board.bm[0] = [0; ryst_records::board::BM_LEN];
    board.bm[0][..userid.len()].copy_from_slice(userid);
    table.set(0, &board).unwrap();
    table.save().unwrap();
}

/// 版主删别人的帖：`article.c cancelpost()` 允许本版版主，`board.c` 把记录打
/// `FH_DEL` 并追加进 `.DELETED`（作者自删才进 `.JUNK`）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn board_master_can_delete_someone_elses_article() {
    let dir = tempdir("deletebymaster");
    let bbshome = fixture(&dir, 0x5566_7788, false);
    make_board_master(&bbshome, b"test");
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.send("1\r").await;
    client.expect("hello from article 1000").await;

    // 作者是 yin，不是 test；版主身份把这一步放行。
    client.send("d").await;
    client.expect("删除文章").await;
    client.send("y").await;
    client.expect("已删除").await;

    // `.DELETED` 里应当多出一条 `yin` 的记录；`.JUNK` 不该被碰。
    let deleted = std::fs::read(bbshome.join("boards/Test/.DELETED")).unwrap_or_default();
    assert!(
        deleted.len() >= 128,
        "版主删帖应进 .DELETED，实得 {} 字节",
        deleted.len()
    );
    assert!(!bbshome.join("boards/Test/.JUNK").exists());
}

/// 普通用户仍然删不掉别人的帖——权限层不能把门开成所有人都进。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_master_still_denied() {
    let dir = tempdir("deleteplain");
    let bbshome = fixture(&dir, 0x1234_5678, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.send("1\r").await;
    client.expect("hello from article 1000").await;
    client.send("d").await;
    client.expect("只能删除自己的文章").await;
}

/// 真 telnet（netkit/NVT 行模式）回车发的是 `CR LF`，不是单 `CR`。
///
/// 不吞掉 `CR` 后面那个 `LF`，它会在**下一次**读取时变成一个空行：登录时口令行拿到
/// 空串、注册时刚输的代号被判不合法、一屏还没看清就自己翻页。旧测试全用 `\r`
/// 结尾，所以这个 bug 一直没被抓住 —— 这几个用例改成真 telnet 的字节序列。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crlf_input_from_real_telnet_does_not_desync() {
    let dir = tempdir("crlf");
    let bbshome = fixture(&dir, 0x5555_6666, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("test\r\n").await;
    client.expect("口令").await;
    client.send("secret\r\n").await;
    // 没吞掉 `LF` 的话，这里会先读到一个空串（= 游客），拿不到版面列表。
    client.expect("版面列表").await;
    client.expect("欢迎，test").await;
}

/// 同一条 CRLF 规则用在注册上：代号、两遍口令、昵称全是 `\r\n` 也要一次过。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crlf_registration_completes_in_one_pass() {
    let dir = tempdir("crlf-register");
    let bbshome = fixture(&dir, 0x7777_8888, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("new\r\n").await;
    client.expect("注册新账号").await;
    client.send("zoe\r\n").await;
    client.expect("口令（至少 4 位）：").await;
    client.send("zoepass1\r\n").await;
    client.expect("再输一次口令：").await;
    client.send("zoepass1\r\n").await;
    client.expect("昵称：").await;
    client.send("Zoey\r\n").await;
    // 一次过：中间不能再冒出「代号不合法」。
    client.expect("注册成功，欢迎 zoe").await;
    assert!(
        !client.seen.contains("代号不合法"),
        "不该被判代号不合法：{}",
        client.seen
    );
}

// ---------------- 投票（`vote.c` 的 user_vote）----------------

/// 造一个投票箱：`vote/<board>/control` + `desc.<opendate>`。
fn seed_ballot(
    bbshome: &Path,
    opendate: i64,
    kind: ryst_records::vote::VoteKind,
    maxtkt: i32,
    items: &[&str],
) {
    let dir = bbshome.join("vote/Test");
    std::fs::create_dir_all(&dir).unwrap();
    let mut bal = ryst_records::vote::VoteBal {
        userid: StrField::new(b"test"),
        title: StrField::new(&ryst_board::post::encode_gbk("周末去哪").unwrap()),
        kind: kind.to_byte(),
        items: [[0u8; 38]; 32],
        maxdays: 3,
        maxtkt,
        totalitems: i16::try_from(items.len()).unwrap(),
        flag: 1,
        opendate,
    };
    for (index, item) in items.iter().enumerate() {
        let bytes = ryst_board::post::encode_gbk(item).unwrap();
        bal.items[index][..bytes.len()].copy_from_slice(&bytes);
    }
    std::fs::write(dir.join("control"), bal.to_bytes()).unwrap();
    std::fs::write(
        dir.join(format!("desc.{opendate}")),
        ryst_board::post::encode_gbk("说明：随便选一个。\n").unwrap(),
    )
    .unwrap();
}

/// 给账号加站长位（开票/关箱要 `PERM_SYSOP`；fixture 里的 test 只是普通站友）。
fn make_sysop(bbshome: &Path, userid: &[u8]) {
    let path = bbshome.join(".PASSWDS");
    let mut passwd = PasswdFile::open(&path).unwrap();
    let index = passwd.find(userid).unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.userlevel |= ryst_admin::PERM_SYSOP;
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
}

/// 把某个账号的 `firstlogin` 往前挪 `days` 天（投票的"注册满 7 天"门槛要用）。
fn backdate(bbshome: &Path, userid: &[u8], days: i64) {
    let path = bbshome.join(".PASSWDS");
    let mut passwd = PasswdFile::open(&path).unwrap();
    let index = passwd.find(userid).unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.firstlogin -= days * 86400;
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
}

/// 多选投票：按 `A`、`C`、回车，盘上 `voted` 必须是 0b101，并且要记一条流水。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_cast_writes_ballot_and_public_log() {
    let dir = tempdir("vote-cast");
    let bbshome = fixture(&dir, 0x1a2b_3c4d, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 86400;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::Multi,
        2,
        &["海边", "爬山", "在家躺着"],
    );
    // 开箱前一天注册的账号没资格，这里把 test 挪到 30 天前。
    backdate(&bbshome, b"test", 30);

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("1\r").await;
    // 公开投票先提醒会公布 ID/IP/时间。
    me.expect("将公布投票ID、IP、投票时间").await;
    me.send(" ").await;
    // 选项说明 `desc.<opendate>`。
    me.expect("说明：随便选一个").await;
    me.send(" ").await;
    me.expect("投票主题是").await;
    me.expect("可投票数: 2 票").await;
    me.expect("A.  海边").await;
    me.send("A").await;
    me.send("C").await;
    me.send("\r").await;
    me.expect("已经帮您投入票箱中").await;
    me.send(" ").await;

    let vote_dir = bbshome.join("vote/Test");
    let flags = std::fs::read(vote_dir.join(format!("flag.{opendate}"))).unwrap();
    assert_eq!(flags.len(), 256, "一条 ballot 就是 256 字节");
    let ballot = ryst_records::vote::Ballot::from_bytes(&flags).unwrap();
    assert_eq!(ballot.uid.as_bytes(), b"test");
    assert_eq!(ballot.voted, 0b101, "选了 A 和 C");

    let logs = std::fs::read(vote_dir.join(format!("newlog.{opendate}"))).unwrap();
    assert_eq!(logs.len(), 48, "公开投票要记 newlog，一条 48 字节");
    let log = ryst_records::vote::VoteLog::from_bytes(&logs).unwrap();
    assert_eq!(log.uid.as_bytes(), b"test");
    assert_eq!(log.voted, 0b101);
    assert!(log.votetime > 0);
}

/// 数值投票：输 42，盘上 `voted` 就是 42。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn value_vote_stores_number() {
    let dir = tempdir("vote-value");
    let bbshome = fixture(&dir, 0x7a7a_1b1b, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 86400;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::Value,
        100,
        &[],
    );
    backdate(&bbshome, b"test", 30);

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("1\r").await;
    me.expect("将公布投票ID、IP、投票时间").await;
    me.send(" ").await;
    me.expect("说明：随便选一个").await;
    me.send(" ").await;
    me.expect("此次作答的值不能超过 100").await;
    me.send("42\r").await;
    me.expect("已经帮您投入票箱中").await;

    let flags = std::fs::read(bbshome.join("vote/Test").join(format!("flag.{opendate}"))).unwrap();
    let ballot = ryst_records::vote::Ballot::from_bytes(&flags).unwrap();
    assert_eq!(ballot.voted, 42);
}

/// 昵称从 UTF-8 终端进来（现在的终端基本都是 UTF-8），盘上必须是 GBK——磁盘契约
/// 不能因为终端换了编码就变。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn utf8_nickname_is_stored_as_gbk() {
    let dir = tempdir("utf8-nick");
    let bbshome = fixture(&dir, 0x0abc_def1, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("new\r").await;
    client.expect("注册新账号").await;
    client.send("yoyo\r\n").await;
    client.expect("口令（至少 4 位）：").await;
    client.send("yopass12\r\n").await;
    client.expect("再输一次口令：").await;
    client.send("yopass12\r\n").await;
    client.expect("昵称：").await;
    // 注意是 UTF-8 字节，不是 `send_gbk`。
    client.send("爱丽丝\r\n").await;
    client.expect("注册成功，欢迎 yoyo").await;

    let file = PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let record = file.get(file.find(b"yoyo").unwrap()).unwrap();
    assert_eq!(
        &record.username.as_bytes()[..6],
        &[0xb0, 0xae, 0xc0, 0xf6, 0xcb, 0xbf],
        "「爱丽丝」的 GBK 字节"
    );
    assert_eq!(ryst_board::decode_gbk(record.username.as_bytes()), "爱丽丝");
}

/// 没通过注册、注册不满 7 天，都投不了（原版 `user_vote` 的两道门）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_denies_unapproved_and_too_young() {
    let dir = tempdir("vote-deny");
    let bbshome = fixture(&dir, 0x5e5e_5e5e, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 86400;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::Single,
        1,
        &["赞成", "反对"],
    );
    // 新号：只有 PERM_BASIC（注册完还没审核）。
    add_user(&bbshome, b"rookie", 0x0bad_0bad, "rookie1");
    let path = bbshome.join(".PASSWDS");
    let mut passwd = PasswdFile::open(&path).unwrap();
    let index = passwd.find(b"rookie").unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.userlevel = 0o1;
    rec.firstlogin -= 30 * 86400;
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
    drop(passwd);
    // 刚注册的正式站友：7 天门槛。
    add_user(&bbshome, b"fresh", 0x0fee_0fee, "fresh1");

    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut rookie = Client::connect(addr).await;
    rookie.expect("测试站").await;
    rookie.login("rookie", "rookie1").await;
    rookie.expect("版面列表").await;
    rookie.send("1\r").await;
    rookie.expect("测试版").await;
    rookie.send("v\r").await;
    rookie.expect("投票箱列表").await;
    rookie.send("1\r").await;
    rookie.expect("还没有通过注册").await;

    let mut fresh = Client::connect(addr).await;
    fresh.expect("测试站").await;
    fresh.login("fresh", "fresh1").await;
    fresh.expect("版面列表").await;
    fresh.send("1\r").await;
    fresh.expect("测试版").await;
    fresh.send("v\r").await;
    fresh.expect("投票箱列表").await;
    fresh.send("1\r").await;
    fresh.expect("注册还没满 7 天").await;
}

// ---------------- 注册 / 进站画面 / 发帖权限 ----------------

/// `new` 注册一个新账号，注册完直接进站，并且新账号真的能再登录一次。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_new_user_writes_passwds_and_can_log_in() {
    let dir = tempdir("register");
    let bbshome = fixture(&dir, 0x2468_1357, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("new\r").await;
    client.expect("注册新账号").await;
    client.send("alice\r").await;
    client.expect("口令").await;
    client.send("pass1234\r").await;
    client.expect("再输一次口令").await;
    client.send("pass1234\r").await;
    client.expect("昵称").await;
    client.send_gbk("爱丽丝").await;
    client.expect("注册成功，欢迎 alice").await;
    client.send("\r").await;
    client.expect("欢迎，alice（新手上路）").await;

    // 盘上必须有第三条记录（fixture 已有 test + 另一条）。
    let passwds = std::fs::read(bbshome.join(".PASSWDS")).unwrap();
    assert_eq!(passwds.len() % 168, 0, "记录长必须仍是 168");
    let file = ryst_records::passwd::PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = file.find(b"alice").expect("alice 必须落在 .PASSWDS 里");
    let record = file.get(index).unwrap();
    assert_ne!(record.salt, 0, "新账号要用 MD5 + salt，不能是 DES 老格式");
    assert_eq!(record.userid.as_bytes(), b"alice");
    // 昵称是 GBK 字节，回读必须还原成原字（曾经被 `from_utf8_lossy` 毁成 U+FFFD，
    // 结果整条注册被判「昵称不合法」）。
    assert_eq!(ryst_board::decode_gbk(record.username.as_bytes()), "爱丽丝");
    // 原版 `register.c`：`userlevel = PERM_BASIC`（只有 0o1），要站长审核才转正。
    assert_eq!(record.userlevel, 0o1);
    // `flags[0] = PAGER_FLAG | BRDSORT_FLAG2`（0x11）。
    assert_eq!(record.flags[0], 0x11);
    // `userdefine = 0xffffffff & ~DEF_NOLOGINSEND`（`0o10000000` 落 0x20_0000）。
    assert_eq!(record.userdefine, 0xFFDF_FFFF);
    // `firstlogin` 必须是真时间戳，`lastlogout = 0`。
    assert!(record.firstlogin > 0);
    assert_eq!(record.lastlogout, 0);
    // `sethomepath()`：`home/<首字母大写>/<userid>`。
    assert!(
        bbshome.join("home").join("A").join("alice").is_dir(),
        "注册要建 home/A/alice"
    );

    // 第二个会话用刚注册的账号登录。
    let mut again = Client::connect(addr).await;
    again.expect("测试站").await;
    again.login("alice", "pass1234").await;
    again.expect("欢迎，alice").await;
    again.expect("版面列表").await;
}

/// 新号只有 `PERM_BASIC`：能进站看，**不能发帖**；站长在站务菜单里审核（`4`）
/// 之后才转正。这是 `register.c` + `maintain.c:scanreg` 的闭环。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_user_cannot_post_until_admin_approves() {
    let dir = tempdir("register-approve");
    let bbshome = fixture(&dir, 0x1234_5678, false);
    // 站长要有 `PERM_SYSOP`（`PERM_ADMINMENU` 的一部分）才进得了站务菜单。
    let mut passwd = PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = passwd.find(b"test").unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.userlevel |= 0o004_0000 | 0o000_0020;
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
    drop(passwd);
    // 注册须知（`ansimore("etc/register")`）：注册前必须先看到并按键。
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    // 须知是 GBK 编码的（`decode_gbk` 读），不能用 `b"…"` 字面量。
    std::fs::write(
        bbshome.join("etc").join("register"),
        ryst_board::post::encode_gbk("注册须知：新号需站长审核。\n").unwrap(),
    )
    .unwrap();
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // ① 注册：先看须知，再填三项。
    let mut alice = Client::connect(addr).await;
    alice.expect("测试站").await;
    alice.send("new\r").await;
    alice.expect("注册须知：新号需站长审核").await;
    alice.send("\r").await;
    alice.expect("注册新账号").await;
    alice.send("alice\r").await;
    alice.expect("口令").await;
    alice.send("pass1234\r").await;
    alice.expect("再输一次口令").await;
    alice.send("pass1234\r").await;
    alice.expect("昵称").await;
    alice.send_gbk("爱丽丝").await;
    alice.expect("注册成功，欢迎 alice").await;
    alice.send("\r").await;
    alice.expect("版面列表").await;

    // ② 新号能看，但一发帖就被挡。
    alice.send("1\r").await;
    alice.expect("测试版").await;
    alice.send("p").await;
    alice.expect("你没有发帖权限").await;
    alice.send("\r").await;
    alice.expect("测试版").await;
    drop(alice);

    // ③ 站长审核。
    let mut admin = Client::connect(addr).await;
    admin.expect("测试站").await;
    admin.login("test", "secret").await;
    admin.expect("版面列表").await;
    admin.send("A").await;
    admin.expect("站务菜单").await;
    admin.expect("(4) 审核注册").await;
    admin.send("4\r").await;
    admin.expect("审核注册").await;
    admin.expect("alice").await;
    admin.send("Y\r").await;
    admin.expect("审核完毕：接受了 1 个账号").await;
    admin.send("\r").await;
    admin.expect("站务菜单").await;
    admin.send("q").await;
    admin.expect("版面列表").await;
    drop(admin);

    // ④ 转正后同一个账号就能发帖了。
    let mut again = Client::connect(addr).await;
    again.expect("测试站").await;
    again.login("alice", "pass1234").await;
    again.expect("版面列表").await;
    again.send("1\r").await;
    again.expect("测试版").await;
    again.send("p").await;
    again.expect("标题：").await;

    let file = ryst_records::passwd::PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let record = file.get(file.find(b"alice").unwrap()).unwrap();
    assert_eq!(record.userlevel & 0o20, 0o20, "审核后必须置上 PERM_LOGINOK");
}

/// 重复代号要被挡，且不能把已有记录改坏。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_rejects_taken_and_bad_userid() {
    let dir = tempdir("register-bad");
    let bbshome = fixture(&dir, 0x1111_2222, false);
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let before = std::fs::read(bbshome.join(".PASSWDS")).unwrap();

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.send("new\r").await;
    client.expect("注册新账号").await;
    // 大小写不同也算占用：登录就接受大小写差异。
    client.send("TEST\r").await;
    client.expect("口令").await;
    client.send("pass1234\r").await;
    client.expect("再输一次口令").await;
    client.send("pass1234\r").await;
    client.expect("昵称").await;
    client.send("冒名\r").await;
    client.expect("注册失败").await;
    client.expect("代号已被占用").await;
    // 失败后回到「代号：」重来，而不是把用户踢回登录屏。
    client.send("\r").await;
    client.expect("注册新账号").await;
    client.expect("代号：").await;

    let after = std::fs::read(bbshome.join(".PASSWDS")).unwrap();
    assert_eq!(before.len(), after.len(), "失败不能加记录");
}

/// 登录后自动显示 `<bbshome>/Welcome2`，并且要等一个键才进版面列表。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn welcome2_is_shown_after_login_and_waits_for_a_key() {
    let dir = tempdir("welcome2");
    let bbshome = fixture(&dir, 0x1234_9999, false);
    // 站点文件是 GBK：老站搬过来就是这个编码。
    let (gbk, _, _) = encoding_rs::GBK.encode("这里是进站画面第二版");
    std::fs::write(bbshome.join("Welcome2"), &gbk[..]).unwrap();
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("这里是进站画面第二版").await;
    // 还没按键，版面列表不该出来。
    client.settle().await;
    assert!(
        !client.seen.contains("版面列表"),
        "进站画面必须等按键，不能自己滑过去：{:?}",
        client.seen
    );
    client.send("\r").await;
    client.expect("版面列表").await;
}

/// `W` 键：`etc/Welcome2` 存在时问 `[1]`/`[2]`，选 `2` 看新画面。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn welcome_menu_offers_two_screens() {
    let dir = tempdir("welcome-menu");
    let bbshome = fixture(&dir, 0x2222_3333, false);
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    let (old, _, _) = encoding_rs::GBK.encode("旧画面：欢迎老站友");
    let (new, _, _) = encoding_rs::GBK.encode("新画面：欢迎新站友");
    std::fs::write(bbshome.join("etc/Welcome"), &old[..]).unwrap();
    std::fs::write(bbshome.join("etc/Welcome2"), &new[..]).unwrap();
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("W").await;
    client.expect("观看进站画面").await;
    client.send("2").await;
    client.expect("新画面：欢迎新站友").await;
    client.send("\r").await;
    client.expect("版面列表").await;
}

/// 没有 `PERM_POST` 的账号按 `p` 要被挡，不能进编辑器。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn posting_without_perm_perm_is_refused() {
    let dir = tempdir("postdenied");
    let bbshome = fixture(&dir, 0x5555_6666, false);
    // 把 test 的发帖位摘掉：`PERM_POST` 是 0o10。
    let mut file = ryst_records::passwd::PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = file.find(b"test").unwrap();
    let mut record = file.get(index).unwrap();
    record.userlevel &= !0o10;
    file.set(index, &record).unwrap();
    file.save().unwrap();

    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("1\r").await;
    client.expect("测试版：2 篇").await;
    client.send("p").await;
    client.expect("你没有发帖权限").await;
    // 没有进标题输入。
    client.settle().await;
    assert!(!client.seen.contains("标题："), "不该进发帖流程");
}

/// `w` 打不开「环顾四方」、列标题错位、或者自己都不在列表里——都是版式级的问题。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn user_list_shows_self_and_locks_layout() {
    let dir = tempdir("userlist");
    let bbshome = fixture(&dir, 0x7777_8888, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("w").await;
    client.expect("环顾四方").await;
    // 列标题与自己的那一行都要在；`test` 此刻动态是“环顾四方”，空闲是三个空格。
    client.expect("使用者代号").await;
    client.expect("test").await;
    // `expect` 命中就返回，整屏还没读完：必须 settle 之后再取帧。
    client.settle().await;
    check_golden("user_list.txt", &last_frame(&client.seen));
    client.send("q").await;
    client.expect("版面列表").await;
}

/// `deal_key` 的其余分支：排序、查找、加好友、好友模式、踢人。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn user_list_ops_sort_search_friend_kick() {
    let dir = tempdir("userlist-ops");
    let bbshome = fixture(&dir, 0x1234_abcd, false);
    add_user(&bbshome, b"bob", 0x2345_6789, "secret2");
    // `test` 要是站长，`k` 才踢得动别人。
    let mut passwd = PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = passwd.find(b"test").unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.userlevel |= 0o040000; // PERM_SYSOP
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // bob 先上线，停在版面列表里等被踢。
    let mut bob = Client::connect(addr).await;
    bob.expect("测试站").await;
    bob.login("bob", "secret2").await;
    bob.expect("版面列表").await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("w").await;
    me.expect("环顾四方").await;

    // `a`：轮换排序（默认按代号 → 按来源）。
    me.send("a").await;
    me.expect("环顾四方").await;
    me.send("a").await;
    me.expect("环顾四方").await;
    me.send("a").await;
    me.expect("环顾四方").await;

    // `/` 查找：方式 A + 关键词 `bob`。默认顺序 bob 在 test 前，编号 1。
    me.send("/").await;
    me.expect("查找方式").await;
    me.send("A\r").await;
    me.expect("搜寻的 ID").await;
    me.send("bob\r").await;
    me.expect("环顾四方").await;

    // 选中 + 加好友 + 确认。
    me.send("1\r").await;
    me.expect("环顾四方").await;
    me.send("o\r").await;
    me.expect("加入好友名单").await;
    me.send("\r").await;
    me.expect("列入好友名单").await;

    // `c` 好友模式：列表里只剩 bob。
    me.send("c").await;
    me.expect("环顾四方").await;
    me.send("c").await;
    me.expect("环顾四方").await;

    // 踢人。
    me.send("1\r").await;
    me.expect("环顾四方").await;
    me.send("k\r").await;
    me.expect("踢出站外吗").await;
    me.send("\r").await;
    me.expect("已被踢出站外").await;

    // 被踢的会话自己发现并退出。
    bob.expect("请出本站").await;
}

/// 站务菜单：`A` 进菜单 → 改权限 → 广播 → 踢人；没权限的人进不去。
#[tokio::test]
async fn admin_menu_deny_level_wall_and_kick() {
    let dir = tempdir("admin-menu");
    let bbshome = fixture(&dir, 0x2345_6789, false);
    add_user(&bbshome, b"bob", 0x1234_5678, "secret2");
    let mut passwd = PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = passwd.find(b"test").unwrap();
    let mut rec = passwd.get(index).unwrap();
    rec.userlevel |= 0o004_0000 | 0o000_0020; // PERM_ADMINMENU 里的 PERM_SYSOP + PERM_LOGINOK
    passwd.set(index, &rec).unwrap();
    passwd.save().unwrap();
    drop(passwd);

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    // 普通用户（fixture 里的 `guest` 免密登录）进菜单要被挡。
    let mut guest = Client::connect(addr).await;
    guest.expect("测试站").await;
    guest.send("\r").await;
    guest.expect("版面列表").await;
    guest.send("A").await;
    guest.expect("不是站务").await;

    // bob 上线等着被踢。
    let mut bob = Client::connect(addr).await;
    bob.expect("测试站").await;
    bob.login("bob", "secret2").await;
    bob.expect("版面列表").await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;

    // `A` → 菜单；`1` → 改权限；输 bob；`1` = 封禁发帖。
    me.send("A").await;
    me.expect("站务菜单").await;
    me.send("1\r").await;
    me.expect("欲更改的使用者帐号").await;
    me.send("bob\r").await;
    me.expect("的基本权限").await;
    me.send("1\r").await;
    me.expect("的权限已更新").await;
    me.send(" ").await;

    let passwd = PasswdFile::open(bbshome.join(".PASSWDS")).unwrap();
    let index = passwd.find(b"bob").unwrap();
    let bob_rec = passwd.get(index).unwrap();
    assert_eq!(
        bob_rec.userlevel & ryst_admin::PERM_POST,
        0,
        "封禁发帖没写进 .PASSWDS"
    );
    drop(passwd);

    // 回到菜单，`2` 踢人。
    me.expect("站务菜单").await;
    me.send("2\r").await;
    me.expect("要踢出站外的人").await;
    me.send("bob\r").await;
    me.expect("已被请出本站").await;
    me.send(" ").await;
    bob.expect("你已被站务请出本站").await;

    // `3` 广播。
    me.expect("站务菜单").await;
    me.send("3\r").await;
    me.expect("广播的内容").await;
    me.send("关站维护\r").await;
    me.expect("已广播").await;
    me.send(" ").await;
    me.expect("站务菜单").await;
    me.send("q").await;
    me.expect("版面列表").await;
}

/// 投票箱列表：表头 + 数据行 + 未投票高亮，全部按 `vote.c` 的列宽。
#[tokio::test]
async fn vote_list_shows_ballots_with_ytht_columns() {
    let dir = tempdir("vote-list");
    let bbshome = fixture(&dir, 0x1234_5678, false);
    // 造一个投票箱：`vote/Test/control` 一条 `struct votebal`，`flag.<t>` 空。
    let vote = bbshome.join("vote").join("Test");
    std::fs::create_dir_all(&vote).unwrap();
    // 开箱时间要贴近现在：`b_closepolls()` 会把过期箱子当场开票删掉。
    let opendate = time::OffsetDateTime::now_utc().unix_timestamp() - 600;
    let mut bal = ryst_records::vote::VoteBal {
        userid: StrField::new(b"sysop"),
        // 磁盘上是 GBK（`vote.c` 里 title 就是 GBK 字节）。
        title: StrField::new(&ryst_board::post::encode_gbk("要不要关站一天").expect("GBK 编码")),
        kind: ryst_records::vote::VoteKind::Single.to_byte(),
        items: [[0u8; 38]; 32],
        maxdays: 3,
        maxtkt: 1,
        totalitems: 2,
        flag: 1,
        opendate,
    };
    bal.items[0][..1].copy_from_slice(b"A");
    bal.items[1][..1].copy_from_slice(b"B");
    std::fs::write(vote.join("control"), bal.to_bytes()).unwrap();

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("[投票箱列表]").await;
    me.expect("投票主题").await;
    me.expect("要不要关站一天").await;
    me.expect("Sing").await;
    me.expect("高亮度表示尚未投票").await;
    me.send("q\r").await;
    me.expect("测试版").await;
}

/// 没有投票的版：`v` 给一句抱歉，不画空表。
#[tokio::test]
async fn vote_list_without_ballots_says_so() {
    let dir = tempdir("vote-none");
    let bbshome = fixture(&dir, 0x1234_9999, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("没有任何投票").await;
    me.send(" ").await;
    me.expect("测试版").await;
}

/// 站点数据坏了：错误信息要在 80 列里折行，不能被截断成半句话。
#[tokio::test]
async fn site_error_is_wrapped_not_truncated() {
    let dir = tempdir("site-error-wrap");
    let bbshome = fixture(&dir, 0x2345_6789, false);
    // `.PASSWDS` 只留 8 字节，`PasswdFile::open` 会报"不是记录宽的整数倍"。
    std::fs::write(bbshome.join(".PASSWDS"), [0u8; 8]).unwrap();

    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    // 代号一进来就要查库，库坏了当场报错并结束会话（还没到问口令那一步）。
    me.send("test\r").await;
    // 头一段在原来的行，尾巴折到下一行——能看到"整数倍"就说明没被硬截断。
    me.expect("站点数据读不出来").await;
    me.expect("整数倍").await;
}

/// 游客不该被印上「（没等级）」。
#[tokio::test]
async fn guest_welcome_has_no_level() {
    let dir = tempdir("guest-welcome");
    let bbshome = fixture(&dir, 0x1234_abcd, false);
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.send("\r").await;
    me.expect("欢迎，游客。").await;
    me.expect("版面列表").await;
}

/// 开票（`o`）：统计写 `results`、`control` 里删箱、`flag.*` 一起删。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_tally_writes_results_and_removes_box() {
    let dir = tempdir("vote-tally");
    let bbshome = fixture(&dir, 0x5151_2626, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 86400;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::Multi,
        2,
        &["海边", "爬山", "在家躺着"],
    );
    backdate(&bbshome, b"test", 30);
    make_sysop(&bbshome, b"test");

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    // 先投一票（A + C），不然结果里全是 0。
    me.send("1\r").await;
    me.expect("将公布投票ID、IP、投票时间").await;
    me.send(" ").await;
    me.expect("说明：随便选一个").await;
    me.send(" ").await;
    me.expect("A.  海边").await;
    me.send("A").await;
    me.send("C").await;
    me.send("\r").await;
    me.expect("已经帮您投入票箱中").await;
    me.send(" ").await;
    me.expect("投票箱列表").await;

    // `o` 结束并开票：问箱号 → 确认问句 → 回车（是）。
    me.send("o").await;
    me.expect("要操作第几个投票箱").await;
    me.send("1\r").await;
    me.expect("确定现在结束并开票吗").await;
    me.send("\r").await;
    me.expect("已开票，这个版还剩 0 个投票箱").await;
    me.send(" ").await;
    // 版主（`test` 已被提成 sysop）留在列表里，看到的是"还没有投票箱"+`a` 入口；
    // 非版主才会被打回那句"目前并没有任何投票举行"。
    me.expect("（本版还没有投票箱）").await;

    let vote_dir = bbshome.join("vote/Test");
    let results = std::fs::read(vote_dir.join("results")).expect("开票必须写出 results");
    let text = ryst_board::decode_gbk(&results);
    assert!(text.contains("(A) 海边"), "选项行要在结果里：{text}");
    assert!(text.contains("(C) 在家躺着"), "选项行要在结果里：{text}");
    assert!(
        text.contains("投票总人数 = \x1b[1m1\x1b[m 人"),
        "投了一票就该是一个人：{text}"
    );
    assert!(text.contains("投票总票数 ="), "总票数行要在：{text}");
    assert!(
        std::fs::read(vote_dir.join("control")).unwrap().is_empty(),
        "开完票 control 里不能留着这个箱"
    );
    assert!(
        !vote_dir.join(format!("flag.{opendate}")).exists(),
        "开完票 flag.<opendate> 要删掉"
    );
    assert!(vote_dir.join("log").exists(), "公开投票要写参与情况 log");
    assert!(
        vote_dir.join("slog").exists(),
        "公开投票要写按 IP 排序的 slog"
    );
}

/// 结果页（`R`）：直接把 `vote/<board>/results` 摊出来，没有就提示。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_results_view_reads_results_file() {
    let dir = tempdir("vote-results-view");
    let bbshome = fixture(&dir, 0x6161_1717, false);
    let vote_dir = bbshome.join("vote/Test");
    std::fs::create_dir_all(&vote_dir).unwrap();
    std::fs::write(
        vote_dir.join("results"),
        ryst_board::post::encode_gbk("上一轮投票的结果先放这里\n投票总人数 = 3 人\n").unwrap(),
    )
    .unwrap();
    // `v` 要求至少有一个箱子，不然直接提示「没有投票举行」。
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    seed_ballot(
        &bbshome,
        now - 600,
        ryst_records::vote::VoteKind::Single,
        1,
        &["甲", "乙"],
    );

    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("R").await;
    me.expect("上一轮投票的结果先放这里").await;
    me.expect("投票总人数 = 3 人").await;
}

/// 强制关箱（`d`）：删箱删票，但**不**写结果。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_close_drops_box_without_result() {
    let dir = tempdir("vote-close");
    let bbshome = fixture(&dir, 0x7272_3131, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 600;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::YesNo,
        1,
        &[],
    );
    make_sysop(&bbshome, b"test");

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("d").await;
    me.expect("要操作第几个投票箱").await;
    me.send("1\r").await;
    me.expect("确定强制关闭这个投票箱吗").await;
    me.send("\r").await;
    me.expect("已关闭，这个版还剩 0 个投票箱").await;

    let vote_dir = bbshome.join("vote/Test");
    assert!(
        std::fs::read(vote_dir.join("control")).unwrap().is_empty(),
        "关箱要把它从 control 里删掉"
    );
    assert!(
        !vote_dir.join(format!("desc.{opendate}")).exists(),
        "关箱要把 desc.<opendate> 删掉"
    );
    assert!(!vote_dir.join("results").exists(), "强制关箱不该写结果文件");
}

/// 普通站友不能开票/关箱（`o`/`d` 要 `PERM_SYSOP` 或本版版主）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_tally_denied_for_plain_user() {
    let dir = tempdir("vote-denied");
    let bbshome = fixture(&dir, 0x8181_4545u32.cast_signed(), false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    seed_ballot(
        &bbshome,
        now - 600,
        ryst_records::vote::VoteKind::Single,
        1,
        &["甲", "乙"],
    );

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("o").await;
    me.expect("只有本版版主或站长才能开票、关箱").await;
    assert_eq!(
        std::fs::read(bbshome.join("vote/Test/control"))
            .unwrap()
            .len(),
        1336,
        "被拒之后 control 里那个箱必须还在"
    );
}

/// 给 fixture 追加一个版面（`.BOARDS` 没有 push，只能重建表再整体写回）。
fn add_board(bbshome: &Path, name: &[u8], title_gbk: &[u8]) -> PathBuf {
    let path = bbshome.join(".BOARDS");
    let old = BoardTable::open(&path).unwrap();
    let headers: Vec<BoardHeader> = old.iter().collect();
    let mut table = BoardTable::from_bytes(
        path.display().to_string(),
        vec![0u8; (headers.len() + 1) * ryst_records::board::BOARDHEADER_LEN],
    )
    .unwrap();
    for (index, header) in headers.iter().enumerate() {
        table.set(index, header).unwrap();
    }
    let mut board = BoardHeader::default();
    board.filename[..name.len()].copy_from_slice(name);
    board.title[..title_gbk.len()].copy_from_slice(title_gbk);
    table.set(headers.len(), &board).unwrap();
    table.save().unwrap();

    let dir = bbshome
        .join("boards")
        .join(std::str::from_utf8(name).unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    BoardDir::from_bytes(dir.join(".DIR").display().to_string(), Vec::new())
        .unwrap()
        .save()
        .unwrap();
    dir
}

/// 建箱（`a`）走完整表单：是非类三项固定，落盘一条 1336 字节记录 + `desc.<opendate>`。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_maintain_opens_a_ballot() {
    use ryst_records::vote::{VOTE_FLAG_LIMITIP, VOTE_FLAG_OPENED, VOTEBAL_LEN};

    let dir = tempdir("vote-maintain");
    let bbshome = fixture(&dir, 0x7171_3131, false);
    backdate(&bbshome, b"test", 30);
    make_sysop(&bbshome, b"test");
    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        let _ = serve_on(listener, config_of(&dir)).await;
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("（本版还没有投票箱）").await;
    me.send("a").await;
    me.expect("(1)是非").await;
    me.send("1\r").await;
    me.expect("此次投票结果是否公开").await;
    me.send("\r").await;
    me.expect("此次投票是否限制穿梭 IP").await;
    me.send("n\r").await;
    me.expect("此次投票是否限制投票人").await;
    me.send("n\r").await;
    me.expect("投票的描述").await;
    me.send("晚饭投票\r").await;
    me.send("\r").await;
    me.expect("持续几天").await;
    me.send("5\r").await;
    me.expect("投票箱的标题").await;
    me.send("晚饭吃什么\r").await;
    me.expect("投票箱开好了").await;

    let control = std::fs::read(bbshome.join("vote/Test/control")).unwrap();
    assert_eq!(control.len(), VOTEBAL_LEN, "control 里必须正好一条记录");
    let bal = ryst_records::vote::VoteBal::from_bytes(&control).unwrap();
    assert_eq!(ryst_board::decode_gbk(bal.title.as_bytes()), "晚饭吃什么");
    assert_eq!(bal.maxdays, 5);
    assert_eq!(bal.totalitems, 3, "是非投票固定三项");
    assert_eq!(bal.maxtkt, 1);
    assert_eq!(bal.flag, VOTE_FLAG_OPENED, "只选了「公开」，另两个开关是 n");
    assert_eq!(bal.flag & VOTE_FLAG_LIMITIP, 0);
}

/// 开票后要发公告：`vote` 版三篇（结果 / 参与情况 / 按 IP）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_tally_posts_announcements() {
    let dir = tempdir("vote-announce");
    let bbshome = fixture(&dir, 0x7272_4141, false);
    let vote_dir = add_board(&bbshome, b"vote", &[0xcd, 0xb6, 0xc6, 0xb1, 0xb0, 0xe6]);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 600;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::YesNo,
        1,
        &["赞成", "不赞成", "没意见"],
    );
    backdate(&bbshome, b"test", 30);
    make_sysop(&bbshome, b"test");

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        let _ = serve_on(listener, config_of(&dir)).await;
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("1\r").await;
    me.expect("将公布投票ID").await;
    me.send(" ").await;
    me.send(" ").await;
    me.send("A\r").await;
    me.expect("已经帮您投入票箱中").await;
    me.send(" ").await;
    me.expect("投票箱列表").await;
    me.send("o").await;
    me.expect("要操作第几个投票箱").await;
    me.send("1\r").await;
    me.expect("确定现在结束并开票").await;
    me.send("\r").await;
    me.expect("已开票").await;
    me.send(" ").await;

    let titles = |board: &Path| {
        let file = BoardDir::open(board.join(".DIR")).unwrap();
        (0..file.len())
            .filter_map(|index| file.get(index).ok())
            .map(|article| ryst_board::title_of(&article))
            .collect::<Vec<_>>()
    };
    let posted = titles(&vote_dir);
    assert_eq!(posted.len(), 3, "vote 版要发三篇：{posted:?}");
    assert_eq!(posted[0], "[公告] Test 版的投票结果");
    assert_eq!(posted[1], "[公告] Test 版的投票参与情况");
    assert_eq!(posted[2], "[公告] Test 版的投票参与情况(by IP)");

    // 本版也来一份（结果 + 参与情况）。
    let own = titles(&bbshome.join("boards/Test"));
    assert!(
        own.iter().any(|title| title == "[投票结果] 周末去哪"),
        "本版要发结果帖：{own:?}"
    );
    // 参与情况里的 IP 列靠登录时写的 `lasthost`。
    let log = std::fs::read(bbshome.join("vote/Test/log")).unwrap();
    assert!(
        ryst_board::decode_gbk(&log).contains("127.0.0.1"),
        "参与情况要带 IP"
    );
}

/// `VOTE_FLAG_LIMITED`/`VOTE_FLAG_LIMITIP`：白名单里的人能投，穿梭站的人投不了。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn vote_limited_and_limitip_gate_voters() {
    use ryst_records::vote::{VOTE_FLAG_LIMITED, VOTE_FLAG_LIMITIP, VOTE_FLAG_OPENED};

    let dir = tempdir("vote-gates");
    let bbshome = fixture(&dir, 0x7373_5151, false);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let opendate = now - 600;
    seed_ballot(
        &bbshome,
        opendate,
        ryst_records::vote::VoteKind::YesNo,
        1,
        &["赞成", "不赞成", "没意见"],
    );
    backdate(&bbshome, b"test", 30);
    // 白名单里只有别人 → `test` 投不了。
    std::fs::write(bbshome.join("Test.validlist"), b"someone\n").unwrap();

    let control = bbshome.join("vote/Test/control");
    let mut bal =
        ryst_records::vote::VoteBal::from_bytes(&std::fs::read(&control).unwrap()).unwrap();
    bal.flag = VOTE_FLAG_OPENED | VOTE_FLAG_LIMITED | VOTE_FLAG_LIMITIP;
    std::fs::write(&control, bal.to_bytes()).unwrap();

    let (addr, listener) = start(&dir, bbshome.clone()).await;
    tokio::spawn(async move {
        let _ = serve_on(listener, config_of(&dir)).await;
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut me = Client::connect(addr).await;
    me.expect("测试站").await;
    me.login("test", "secret").await;
    me.expect("版面列表").await;
    me.send("1\r").await;
    me.expect("测试版").await;
    me.send("v\r").await;
    me.expect("投票箱列表").await;
    me.send("1\r").await;
    // `LIMITIP` 先判：fixture 的 `etc/untrust` 没写，这一步放行；接着是白名单。
    me.expect("没有选举权").await;

    // 把自己加进白名单 → 只剩穿梭站那道门槛，此时 `etc/untrust` 里有 127.0.0.1 就该被拦。
    std::fs::write(bbshome.join("Test.validlist"), b"test\n").unwrap();
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    std::fs::write(bbshome.join("etc/untrust"), b"127.0.0.1\n").unwrap();
    me.send(" ").await;
    me.expect("投票箱列表").await;
    me.send("1\r").await;
    me.expect("从穿梭站连来").await;
}

/// 退出时若有 `etc/logout`，打的是它，并且 `$tag` 被替换成这个人的数据。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_screen_comes_from_etc_logout_and_substitutes_variables() {
    let dir = tempdir("bye-notes");
    let bbshome = fixture(&dir, 0x0b0b_0001, false);
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    std::fs::write(
        bbshome.join("etc/logout"),
        "站务留言：$userid 慢走\n本站在线 $stay 分钟\n".as_bytes(),
    )
    .unwrap();
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("测试站").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
    client.send("q").await;
    client.expect("站务留言：test").await;
    client.expect("慢走").await;
    // 单段文件不会有 `@logout@` 轮换，第一次退出就是这一段。
    client.expect("本站在线").await;
}

/// 多段 `etc/logout` 按进站次数轮换：第一次进站看第 2 段，第二次看第 1 段。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_screen_rotates_sections_by_login_count() {
    let dir = tempdir("bye-rotate");
    let bbshome = fixture(&dir, 0x0b0b_0002, false);
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    std::fs::write(
        bbshome.join("etc/logout"),
        "第一屏\n@logout@\n第二屏\n".as_bytes(),
    )
    .unwrap();
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut first = Client::connect(addr).await;
    first.expect("测试站").await;
    first.login("test", "secret").await;
    first.expect("版面列表").await;
    first.send("q").await;
    // numlogins 已经是 1：1 % 2 + 1 = 2。
    first.expect("第二屏").await;

    let mut second = Client::connect(addr).await;
    second.expect("测试站").await;
    second.login("test", "secret").await;
    second.expect("版面列表").await;
    second.send("q").await;
    // numlogins 已经是 2：2 % 2 + 1 = 1。
    second.expect("第一屏").await;
}

/// 进站画面 `etc/issue`（`main.c` 的 `login_query()`）要出现在登录屏顶，
/// 位置在 banner 之上、登录提示之前。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn etc_issue_shows_on_the_login_screen() {
    let dir = tempdir("issue");
    let bbshome = fixture(&dir, 0x0e0e_0001, false);
    std::fs::create_dir_all(bbshome.join("etc")).unwrap();
    // GBK，跟老站一致。
    std::fs::write(
        bbshome.join("etc/issue"),
        encoding_rs::GBK
            .encode("【本站公告】周六凌晨停机维护\n")
            .0
            .as_ref(),
    )
    .unwrap();
    let (addr, listener) = start(&dir, bbshome).await;
    tokio::spawn(async move {
        if let Err(error) = serve_on(listener, config_of(&dir)).await {
            eprintln!("服务端退出：{error}");
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = Client::connect(addr).await;
    client.expect("【本站公告】周六凌晨停机维护").await;
    // 提示仍在最后一行，登录照常。
    client.expect("输入代号登录").await;
    client.login("test", "secret").await;
    client.expect("版面列表").await;
}
