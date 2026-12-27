//! telnet 协商的字节级测试：用真实客户端会发的字节序列打状态机。

use ryst_telnet::{
    DO, Event, IAC, MAX_COLS, MAX_ROWS, MAX_SUB, OPT_BINARY, OPT_ECHO, OPT_NAWS, OPT_SGA,
    OPT_TTYPE, SB, SE, TELQUAL_SEND, TelnetCodec, WILL, WONT, clamp_window, escape_out,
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

/// `src/bbsd.c:59-71 telnet_init()`：五项，不带 `DO TTYPE`。
#[test]
fn greeting_is_the_five_options_ytht_sends() {
    let codec = TelnetCodec::new();
    assert_eq!(
        codec.greeting(),
        vec![
            IAC, WILL, OPT_ECHO, IAC, WILL, OPT_SGA, IAC, WILL, OPT_BINARY, IAC, DO, OPT_NAWS, IAC,
            DO, OPT_BINARY,
        ]
    );
}

#[test]
fn greeting_never_asks_for_ttype() {
    let greeting = TelnetCodec::new().greeting();
    assert!(
        !greeting.windows(3).any(|w| w == [IAC, DO, OPT_TTYPE]),
        "默认构建不主动 DO TTYPE"
    );
}

#[test]
fn naws_updates_window_size() {
    let mut codec = TelnetCodec::new();
    assert_eq!(
        codec.feed(&naws(132, 43)),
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
    assert!(
        codec.feed(&naws(0, 0)).is_empty(),
        "0 尺寸不能把屏幕变成 0×0"
    );
    assert_eq!((codec.cols(), codec.rows()), (80, 24));
}

/// `do_naws()`：列夹到 80..240，行越界退回 24。
#[test]
fn naws_is_clamped_like_do_naws() {
    let mut codec = TelnetCodec::new();
    assert_eq!(
        codec.feed(&naws(20, 999)),
        vec![Event::WindowSize { cols: 80, rows: 24 }]
    );
    assert_eq!(
        codec.feed(&naws(300, 50)),
        vec![Event::WindowSize {
            cols: MAX_COLS,
            rows: 50
        }]
    );
    assert_eq!(
        codec.feed(&naws(100, MAX_ROWS)),
        vec![Event::WindowSize {
            cols: 100,
            rows: MAX_ROWS
        }]
    );
    assert_eq!(clamp_window(65535, 65535), (MAX_COLS, 24));
}

/// 远大于上限的窗口不许原样落到 `Conn::draw`（那会把一屏撑成几十万格）。
#[test]
fn huge_window_cannot_blow_up_the_screen() {
    let mut codec = TelnetCodec::new();
    codec.feed(&naws(300, 200));
    assert_eq!((codec.cols(), codec.rows()), (MAX_COLS, 24));
}

/// 子协商里的 `IAC IAC` 也是字面 0xFF：窗口宽 255 编码成 `00 FF`，那个 FF 必须双写。
#[test]
fn naws_payload_may_contain_escaped_iac() {
    let mut codec = TelnetCodec::new();
    let input = vec![
        IAC, SB, OPT_NAWS, 0x00, IAC, IAC, // 高字节 0x00、低字节 0xFF（转义）
        0x00, 0x18, IAC, SE,
    ];
    assert_eq!(
        codec.feed(&input),
        vec![Event::WindowSize {
            cols: MAX_COLS,
            rows: 24
        }]
    );
}

/// `SB TTYPE SEND` 只在**对端先 WILL TTYPE** 时才回（`tmachine.c:80-89`）。
#[test]
fn ttype_is_only_answered_when_client_offers_it() {
    let mut codec = TelnetCodec::new();
    assert_eq!(
        codec.feed(&[IAC, DO, OPT_TTYPE]),
        vec![Event::Option {
            command: DO,
            option: OPT_TTYPE
        }]
    );
    assert!(codec.take_replies().is_empty(), "方向反了就不该回 SEND");

    codec.feed(&[IAC, WILL, OPT_TTYPE]);
    assert_eq!(
        codec.take_replies(),
        vec![IAC, SB, OPT_TTYPE, TELQUAL_SEND, IAC, SE]
    );

    let mut is = vec![IAC, SB, OPT_TTYPE, 0];
    is.extend_from_slice(b"XTERM-256COLOR");
    is.extend_from_slice(&[IAC, SE]);
    assert_eq!(
        codec.feed(&is),
        vec![Event::TerminalType(b"XTERM-256COLOR".to_vec())]
    );
    assert_eq!(codec.terminal_type(), b"XTERM-256COLOR");
}

/// 子协商里的字节绝不能变成用户输入（这是 Ryst 以前自己的 bug）。
#[test]
fn subnegotiation_payload_never_leaks_into_input() {
    let mut codec = TelnetCodec::new();
    let mut input = b"ab".to_vec();
    input.extend_from_slice(&[IAC, SB, 99, b'x', b'y', IAC, SE]);
    input.extend_from_slice(b"cd");
    assert_eq!(
        codec.feed(&input),
        vec![Event::Data(b"ab".to_vec()), Event::Data(b"cd".to_vec())],
        "SB 里的 x y 不能出现在 Data 里"
    );

    let mut codec = TelnetCodec::new();
    let events = codec.feed(&[IAC, SB, 99, b'l', b'e', b'a', b'k']);
    assert!(events.is_empty(), "还在 SB 里：{events:?}");
}

/// `sb_buf[64]`：超长整段作废，不会无限攒内存。
#[test]
fn oversized_subnegotiation_is_dropped() {
    let mut codec = TelnetCodec::new();
    let mut input = vec![IAC, SB, OPT_NAWS];
    input.extend(std::iter::repeat_n(b'Z', MAX_SUB + 10));
    input.extend_from_slice(&[IAC, SE]);
    assert!(codec.feed(&input).is_empty(), "超长的 SB 直接丢");
    assert_eq!((codec.cols(), codec.rows()), (80, 24));
    assert_eq!(codec.feed(b"ok"), vec![Event::Data(b"ok".to_vec())]);
}

#[test]
fn data_is_split_around_commands_in_order() {
    let mut codec = TelnetCodec::new();
    let mut input = b"abc".to_vec();
    input.extend_from_slice(&[IAC, WILL, 1]);
    input.extend_from_slice(b"def");
    assert_eq!(
        codec.feed(&input),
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
    assert_eq!(
        codec.feed(&[b'a', IAC, IAC, b'b']),
        vec![Event::Data(vec![b'a', 255, b'b'])]
    );
}

#[test]
fn split_across_reads_is_handled() {
    let mut codec = TelnetCodec::new();
    assert!(codec.feed(&[IAC]).is_empty());
    assert!(codec.feed(&[SB, OPT_NAWS]).is_empty());
    assert!(codec.feed(&[0, 100]).is_empty(), "还没收到 SE");
    assert_eq!(
        codec.feed(&[0, 30, IAC, SE]),
        vec![Event::WindowSize {
            cols: 100,
            rows: 30
        }]
    );
}

#[test]
fn wont_naws_falls_back_to_80x24() {
    let mut codec = TelnetCodec::new();
    codec.feed(&naws(132, 43));
    assert_eq!(
        codec.feed(&[IAC, WONT, OPT_NAWS]),
        vec![Event::Option {
            command: WONT,
            option: OPT_NAWS
        }]
    );
    assert_eq!((codec.cols(), codec.rows()), (80, 24));
}

#[test]
fn unknown_command_returns_to_data_state() {
    let mut codec = TelnetCodec::new();
    assert_eq!(
        codec.feed(&[IAC, 99, b'x']),
        vec![Event::Data(b"x".to_vec())]
    );
}

/// `io.c:116-156`：输出里的 `0xFF` 必须写成 `IAC IAC`。
#[test]
fn output_escapes_iac() {
    assert_eq!(escape_out(b"abc"), b"abc");
    assert_eq!(escape_out(&[1, 255, 2]), vec![1, 255, 255, 2]);
    assert_eq!(escape_out(&[255, 255]), vec![255, 255, 255, 255]);
}
