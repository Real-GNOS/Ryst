//! `ryst servchat` 的线上行为：一端口一房间、代号、行广播、`/b` 退出。
//!
//! 只测可观察的字节，不测内部结构：`docs/chatd.md` 是这份契约的说明书。

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

const ROOMS: u16 = 4;

/// 每个测试独占一段 `port..port+3`，避免并行测试抢端口。
async fn start(port: u16) -> SocketAddr {
    let base = SocketAddr::from(([127, 0, 0, 1], port));
    let locales = ryst_i18n::dev_locales_dir();
    tokio::spawn(async move {
        let _ = ryst_server::chatd::serve_chat(base, &locales, "zh-CN").await;
    });
    // 四个端口逐个探活，绑上就返回，不赌固定延时。
    for offset in 0..ROOMS {
        let addr = ("127.0.0.1", port + offset);
        for _ in 0..100 {
            if tokio::net::TcpStream::connect(addr).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    base
}

struct Client {
    reader: BufReader<tokio::io::ReadHalf<TcpStream>>,
    writer: tokio::io::WriteHalf<TcpStream>,
    greeting: Vec<String>,
}

impl Client {
    async fn connect(port: u16) -> Self {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect");
        let (read, write) = tokio::io::split(stream);
        let mut client = Self {
            reader: BufReader::new(read),
            writer: write,
            greeting: Vec::new(),
        };
        // 先吃掉房间名与「代号：」提示，留作断言用。
        client.greeting = client.drain().await;
        client
    }

    async fn send(&mut self, line: &str) {
        self.writer
            .write_all(format!("{line}\n").as_bytes())
            .await
            .expect("write");
        self.writer.flush().await.expect("flush");
    }

    /// 读到静默为止（250ms 没有新行就认为这一帧结束）。
    async fn drain(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            match tokio::time::timeout(Duration::from_millis(400), self.reader.read_line(&mut line))
                .await
            {
                Ok(Ok(0)) | Err(_) => break,
                Ok(Ok(_)) => lines.push(line.trim_end_matches(['\r', '\n']).to_owned()),
                Ok(Err(_)) => break,
            }
        }
        lines
    }
}

const PORT: u16 = 7400;

#[tokio::test(flavor = "multi_thread")]
async fn room_port_greets_with_room_name() {
    let base = start(PORT).await;
    let client = Client::connect(base.port()).await;
    let greeting = client.greeting.join("\n");
    assert!(greeting.contains("chatd"), "{greeting:?}");
    assert!(greeting.contains("国际会议厅"), "{greeting:?}");
    assert!(greeting.contains("代号"), "{greeting:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn say_is_broadcast_to_everyone_in_the_room() {
    const PORT: u16 = 7410;
    let base = start(PORT).await;
    let mut a = Client::connect(base.port()).await;
    a.send("阿黄").await;
    assert!(
        a.drain()
            .await
            .iter()
            .any(|l| l.contains("阿黄 进入聊天室"))
    );

    let mut b = Client::connect(base.port()).await;
    b.send("阿灰").await;
    let seen_b = b.drain().await;
    assert!(
        seen_b.iter().any(|l| l.contains("阿灰 进入聊天室")),
        "{seen_b:?}"
    );
    let seen_a = a.drain().await;
    assert!(
        seen_a.iter().any(|l| l.contains("阿灰 进入聊天室")),
        "{seen_a:?}"
    );

    a.send("有人吗").await;
    let seen_a = a.drain().await;
    let seen_b = b.drain().await;
    assert!(seen_a.iter().any(|l| l == "阿黄: 有人吗"), "{seen_a:?}");
    assert!(seen_b.iter().any(|l| l == "阿黄: 有人吗"), "{seen_b:?}");

    b.send("/b").await;
    let seen_a = a.drain().await;
    assert!(
        seen_a.iter().any(|l| l.contains("阿灰 离开聊天室")),
        "{seen_a:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nick_topic_and_rooms() {
    const PORT: u16 = 7420;
    let base = start(PORT).await;
    let mut a = Client::connect(base.port()).await;
    a.send("阿蓝").await;
    a.drain().await;

    a.send("/n 蓝鲸").await;
    let seen = a.drain().await;
    assert!(
        seen.iter()
            .any(|l| l.contains("阿蓝") && l.contains("蓝鲸")),
        "{seen:?}"
    );

    a.send("我是蓝鲸").await;
    let seen = a.drain().await;
    assert!(seen.iter().any(|l| l == "蓝鲸: 我是蓝鲸"), "{seen:?}");

    a.send("/t 聊 Rust").await;
    let seen = a.drain().await;
    assert!(seen.iter().any(|l| l == "* 话题：聊 Rust"), "{seen:?}");

    // 换到二号房以后，一号房再也收不到他的话。
    let mut watcher = Client::connect(base.port()).await;
    watcher.send("看门的").await;
    watcher.drain().await;

    a.send("/r 2").await;
    let _ = a.drain().await;
    a.send("二号在这里").await;
    let seen_a = a.drain().await;
    assert!(seen_a.iter().any(|l| l == "蓝鲸: 二号在这里"), "{seen_a:?}");
    let seen_watcher = watcher.drain().await;
    assert!(
        !seen_watcher.iter().any(|l| l.contains("二号在这里")),
        "{seen_watcher:?}"
    );

    // 二号房的独立端口能看到同一个他。
    let mut room2 = Client::connect(base.port() + 1).await;
    room2.send("二号常住").await;
    let seen_room2 = room2.drain().await;
    assert!(
        seen_room2.iter().any(|l| l.contains("蓝鲸")),
        "新人回放里应当有他：{seen_room2:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn help_and_clear() {
    const PORT: u16 = 7430;
    let base = start(PORT).await;
    let mut a = Client::connect(base.port()).await;
    a.send("阿白").await;
    a.drain().await;

    a.send("/h").await;
    let seen = a.drain().await;
    assert!(seen.iter().any(|l| l.contains("/b")), "{seen:?}");
    assert!(seen.iter().any(|l| l.contains("/r")), "{seen:?}");

    // `/c` 只回清屏序列，不产生任何文字。
    a.send("/c").await;
    let seen = a.drain().await;
    assert!(
        seen.is_empty() || seen.iter().all(|l| l.is_empty()),
        "{seen:?}"
    );
}
