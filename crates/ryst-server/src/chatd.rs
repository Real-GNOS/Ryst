//! `ryst servchat`：独立的聊天服务器，等价于原版 `bin/bbschatd`。
//!
//! ## 原版拓扑
//!
//! `chat.c` 的 `ent_chat()` 在 telnet 进程里跑，登录时用 `/!` 连到**独立守护进程**
//! `bbschatd` 的 `CHATPORT1..4`（7201–7204），一个端口一个房间；退出用 `/b`。
//! 也就是说：聊天状态不在 telnet 进程里，聊天进程挂了所有房间一起空。
//!
//! **`bbschatd` 的源码不在 `lytsing/ytht` 的克隆里**（`bin/` 下只有脚本），所以
//! 它的线上格式无从逐字对齐。这里按“端口定房间、行广播、`/b` 退出”的客户端可观察
//! 行为实现，协议写在 `docs/chatd.md`。
//!
//! ## 和 `ryst serve` 内置聊天室的关系
//!
//! `ryst serve` 里 `x` 进的聊天室用的是**进程内** `ryst_chat::Hub`（见
//! `docs/tui-style.md` §6 的差异 1）。`servchat` 是同一个 `Hub` 的**跨进程**用法：
//! 给外部客户端（另一台机器、脚本、将来 M3 的 `ryst-ssh`）用。两者各自持有自己的
//! `Hub`，一个站同时开两个入口时，两个入口的人看不到对方 —— 这一点在
//! `docs/chatd.md` 里写明了，接线的取舍留给 M3。

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::session::SessionText;
use crate::{ServerError, load_session_text};

/// 每个房间保留并回放给新人的历史行数（够一屏）。
const REPLAY_LINES: usize = 20;

/// 轮询间隔：原版是 socket 直接推，这里按 200ms 拉（与会话层同款）。
const POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// 起聊天服务器：`base` 起 `CHATPORT1..4` 四个端口，一个端口一个房间。
///
/// # Errors
///
/// 端口绑定失败、locale 加载失败。
pub async fn serve_chat(
    base: SocketAddr,
    locales_dir: &std::path::Path,
    lang: &str,
) -> Result<(), ServerError> {
    let text = load_session_text(locales_dir, lang)?;
    let hub = Arc::new(Mutex::new(ryst_chat::Hub::new()));
    let mut tasks = Vec::new();
    for room in 1..=ryst_chat::ROOM_NAMES.len() {
        let room = u8::try_from(room).unwrap_or(1);
        let addr = SocketAddr::new(base.ip(), base.port() + u16::from(room) - 1);
        let listener = TcpListener::bind(addr).await?;
        let hub = Arc::clone(&hub);
        let text = text.clone();
        tasks.push(tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    break;
                };
                let hub = Arc::clone(&hub);
                let text = text.clone();
                tokio::spawn(async move {
                    let _ = handle(stream, room, hub, text).await;
                });
            }
        }));
    }
    for task in tasks {
        let _ = task.await;
    }
    Ok(())
}

/// 一个连上来的聊天客户端：先报代号，然后行广播，`/b` 走人。
async fn handle(
    stream: TcpStream,
    room: u8,
    hub: Arc<Mutex<ryst_chat::Hub>>,
    text: SessionText,
) -> std::io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);

    // 协议是行导向的（`docs/chatd.md`），所以提示行也带 `\r\n`，客户端不必猜。
    let hello = format!(
        "ryst chatd — {}\r\n代号：\r\n",
        ryst_chat::Hub::room_name(room)
    );
    write.write_all(hello.as_bytes()).await?;
    write.flush().await?;

    let mut line = String::new();
    if reader.read_line(&mut line).await? == 0 {
        return Ok(());
    }
    let wanted = line.trim().to_owned();
    if wanted.is_empty() {
        return Ok(());
    }
    let peer = ryst_chat::Peer {
        chatid: wanted.clone(),
        userid: wanted,
        nick: String::new(),
    };
    let mut room = room;
    let mut chatid = {
        let mut hub = hub.lock().await;
        match hub.enter(room, peer) {
            Ok(chatid) => chatid,
            Err(error) => {
                write.write_all(format!("{error}\r\n").as_bytes()).await?;
                write.flush().await?;
                return Ok(());
            }
        }
    };

    // 先把最近的对话铺给他（原版进房是空白屏，这里与 `ryst serve` 一致保留历史）。
    let mut last_seq = {
        let hub = hub.lock().await;
        let Some(room_ref) = hub.room(room) else {
            return Ok(());
        };
        let tail = room_ref.tail(REPLAY_LINES);
        for line in &tail {
            write
                .write_all(format!("{}\r\n", render(&text, line)).as_bytes())
                .await?;
        }
        room_ref.last_seq()
    };
    write.flush().await?;

    let result = loop {
        tokio::select! {
            read = reader.read_line(&mut line) => {
                let Ok(size) = read else { break Ok(()) };
                if size == 0 {
                    break Ok(());
                }
                match ryst_chat::parse(&line) {
                    ryst_chat::Command::Quit => break Ok(()),
                    ryst_chat::Command::Say(said) => {
                        hub.lock().await.say(room, &chatid, &said);
                    }
                    ryst_chat::Command::Topic(topic) => {
                        hub.lock().await.set_topic(room, &topic);
                    }
                    ryst_chat::Command::Date => {
                        let now = time::OffsetDateTime::now_utc();
                        let stamp = format!(
                            "{:02}:{:02}:{:02}",
                            now.hour(),
                            now.minute(),
                            now.second()
                        );
                        let out = text.fill(&text.chat_time, &[("time", &stamp)]);
                        write.write_all(format!("{out}\r\n").as_bytes()).await?;
                        write.flush().await?;
                    }
                    ryst_chat::Command::Nick(new) => {
                        let outcome = hub.lock().await.rename(room, &chatid, &new);
                        match outcome {
                            Ok(renamed) => chatid = renamed,
                            Err(error) => {
                                write.write_all(format!("{error}\r\n").as_bytes()).await?;
                                write.flush().await?;
                            }
                        }
                    }
                    ryst_chat::Command::Room(dest) => {
                        let moved = hub.lock().await.move_room(room, dest, &chatid);
                        match moved {
                            Ok(()) => {
                                room = dest;
                                // 换房后旧房的序号对不上，重新对齐并铺一遍新房的历史。
                                let hub = hub.lock().await;
                                if let Some(dest_ref) = hub.room(room) {
                                    last_seq = dest_ref.last_seq();
                                    let tail = dest_ref.tail(REPLAY_LINES);
                                    for line in &tail {
                                        write
                                            .write_all(
                                                format!("{}\r\n", render(&text, line)).as_bytes(),
                                            )
                                            .await?;
                                    }
                                }
                                write.flush().await?;
                            }
                            Err(error) => {
                                write.write_all(format!("{error}\r\n").as_bytes()).await?;
                                write.flush().await?;
                            }
                        }
                    }
                    // `/c` 只清自己这块屏，不动别人的。
                    ryst_chat::Command::Clear => {
                        write.write_all(b"\x1b[H\x1b[2J").await?;
                        write.flush().await?;
                    }
                    ryst_chat::Command::Help | ryst_chat::Command::Unknown(_) => {
                        for help in &text.chat_help {
                            write.write_all(format!("{help}\r\n").as_bytes()).await?;
                        }
                        write.flush().await?;
                    }
                }
                line.clear();
            }
            () = tokio::time::sleep(POLL) => {
                let fresh = {
                    let hub = hub.lock().await;
                    hub.room(room).map(|r| r.after(last_seq)).unwrap_or_default()
                };
                if fresh.is_empty() {
                    continue;
                }
                for item in &fresh {
                    last_seq = item.seq;
                    write
                        .write_all(format!("{}\r\n", render(&text, item)).as_bytes())
                        .await?;
                }
                write.flush().await?;
            }
        }
    };

    hub.lock().await.leave(room, &chatid);
    result
}

/// 把一条 [`ryst_chat::Line`] 按 Fluent 渲染成一行文本。
fn render(text: &SessionText, line: &ryst_chat::Line) -> String {
    match &line.event {
        ryst_chat::Event::Enter(chatid) => text.fill(&text.chat_enter, &[("chatid", chatid)]),
        ryst_chat::Event::Leave(chatid) => text.fill(&text.chat_leave, &[("chatid", chatid)]),
        ryst_chat::Event::Topic(topic) => text.fill(&text.chat_topic, &[("topic", topic)]),
        ryst_chat::Event::Rename(old, new) => {
            text.fill(&text.chat_rename, &[("old", old), ("new", new)])
        }
        ryst_chat::Event::Say { chatid, text: said } => {
            text.fill(&text.chat_say, &[("chatid", chatid), ("text", said)])
        }
    }
}
