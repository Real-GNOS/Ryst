//! telnet 协商的字节级测试：用真实客户端会发的字节序列打状态机。

use ryst_telnet::{
    DO, Event, IAC, OPT_BINARY, OPT_NAWS, OPT_TTYPE, SB, SE, TelnetCodec, WILL, WONT,
};

fn naws(cols: u16, rows: u16) -> Vec<u8> {
    let mut v = vec![IAC, SB, OPT_NAWS];
    v.extend_from_slice(&cols.to_be_bytes());
    v.extend_from_slice(&rows.to_be_bytes());
    v.extend_from_slice(&[IAC, SE]);
    v
}

#[test]
fn defaults_are_80x24() {
    let codec = TelnetCodec::new();
    assert_eq!((codec.cols(), codec.rows()), (80, 24));
}

#[test]
fn greeting_asks_for_binary_echo_sga_ttype_naws() {
    let codec = TelnetCodec::new();
    let g = codec.greeting();
    assert_eq!(
        g,
        vec![
            IAC, WILL, OPT_BINARY, IAC, DO, OPT_BINARY, IAC, WILL, 1, IAC, WILL, 3, IAC, DO,
            OPT_TTYPE, IAC, DO, OPT_NAWS
        ]
    );
}

#[test]
fn naws_updates_window_size() {
    let mut codec = TelnetCodec::new();
    let events = codec.feed(&naws(132, 43));
    assert_eq!(
        events,
        vec![Event::WindowSize {
            cols: 132,
            rows: 43
        }]
    );
    assert_eq!((codec.cols(), codec.rows()), (132, 43));
}

#[test]
fn naws_zero_is_ignored() {
    let mut codec = TelnetCodec::new();
    let events = codec.feed(&naws(0, 0));
    assert!(events.is_empty(), "0 尺寸不能把屏幕变成 0×0");
    assert_eq!((codec.cols(), codec.rows()), (80, 24));
}

#[test]
fn ttype_is_captured_and_send_requested() {
    let mut codec = TelnetCodec::new();
    // 客户端先同意 DO TTYPE，我们应回一次 TTYPE SEND。
    let events = codec.feed(&[IAC, DO, OPT_TTYPE]);
    assert_eq!(
        events,
        vec![Event::Option {
            command: DO,
            option: OPT_TTYPE
        }]
    );
    let replies = codec.take_replies();
    assert_eq!(replies, vec![IAC, SB, OPT_TTYPE, 1, IAC, SE]);

    // 客户端的 IS 应答：SB TTYPE 0 "XTERM-256COLOR" IAC SE
    let mut is = vec![IAC, SB, OPT_TTYPE, 0];
    is.extend_from_slice(b"XTERM-256COLOR");
    is.extend_from_slice(&[IAC, SE]);
    let events = codec.feed(&is);
    assert_eq!(
        events,
        vec![Event::TerminalType(b"XTERM-256COLOR".to_vec())]
    );
    assert_eq!(codec.terminal_type(), b"XTERM-256COLOR");
}

#[test]
fn data_is_split_around_commands_in_order() {
    let mut codec = TelnetCodec::new();
    let mut input = b"abc".to_vec();
    input.extend_from_slice(&[IAC, WILL, 1]);
    input.extend_from_slice(b"def");
    let events = codec.feed(&input);
    assert_eq!(
        events,
        vec![
            Event::Data(b"abc".to_vec()),
            Event::Option {
                command: WILL,
                option: 1
            },
            Event::Data(b"def".to_vec()),
        ]
    );
}

#[test]
fn escaped_iac_becomes_literal_255() {
    let mut codec = TelnetCodec::new();
    let events = codec.feed(&[b'a', IAC, IAC, b'b']);
    assert_eq!(events, vec![Event::Data(vec![b'a', 255, b'b'])]);
}

#[test]
fn split_across_reads_is_handled() {
    let mut codec = TelnetCodec::new();
    // 一次只拿到半个 IAC 序列也不能丢字节。
    assert!(codec.feed(&[IAC]).is_empty());
    assert!(codec.feed(&[SB, OPT_NAWS]).is_empty());
    let events = codec.feed(&[0, 100]);
    assert!(events.is_empty(), "还没收到 SE");
    let events = codec.feed(&[0, 30, IAC, SE]);
    assert_eq!(
        events,
        vec![Event::WindowSize {
            cols: 100,
            rows: 30
        }]
    );
}

#[test]
fn wont_does_not_change_size() {
    let mut codec = TelnetCodec::new();
    let events = codec.feed(&[IAC, WONT, OPT_NAWS]);
    assert_eq!(
        events,
        vec![Event::Option {
            command: WONT,
            option: OPT_NAWS
        }]
    );
    assert_eq!(codec.cols(), 80);
}

#[test]
fn unknown_command_returns_to_data_state() {
    let mut codec = TelnetCodec::new();
    let events = codec.feed(&[IAC, 99, b'x']);
    assert_eq!(events, vec![Event::Data(b"x".to_vec())]);
}
