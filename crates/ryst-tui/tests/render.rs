//! 80×24 cell 模型与翻页器的快照测试。

use ryst_tui::{COLS, Pager, PagerKey, ROWS, Screen, cell_width, pager, wrap_cells};

#[test]
fn full_width_char_takes_two_cells() {
    let mut screen = Screen::default();
    screen.put_str(0, 0, "中文abc");
    assert_eq!(
        screen.cell(0, 0),
        Some(&ryst_tui::Cell::Glyph {
            text: "中".into(),
            width: 2
        })
    );
    assert_eq!(screen.cell(1, 0), Some(&ryst_tui::Cell::Continuation));
    assert_eq!(screen.line(0), "中文abc");
    assert_eq!(cell_width("中文abc"), 7, "2+2+3");
}

#[test]
fn writing_second_half_of_wide_char_clears_first_half() {
    let mut screen = Screen::default();
    screen.put_str(0, 0, "中");
    screen.set(
        1,
        0,
        ryst_tui::Cell::Glyph {
            text: "x".into(),
            width: 1,
        },
    );
    assert_eq!(screen.line(0), " x", "半字必须被清掉，不能留一个残破的全角");
}

#[test]
fn long_line_wraps_instead_of_truncating() {
    let mut screen = Screen::new(10, 3);
    let (col, row) = screen.put_str(0, 0, "abcdefghijkl");
    assert_eq!(screen.line(0), "abcdefghij");
    assert_eq!(screen.line(1), "kl");
    assert_eq!((col, row), (2, 1));
}

#[test]
fn wide_char_that_does_not_fit_moves_to_next_line() {
    let mut screen = Screen::new(4, 2);
    // 3 个 ASCII 后只剩 1 列，全角字塞不下，应整字换行（不劈开）。
    screen.put_str(0, 0, "abc中");
    assert_eq!(screen.line(0), "abc");
    assert_eq!(screen.line(1), "中");
}

#[test]
fn combining_marks_attach_to_previous_glyph() {
    let mut screen = Screen::default();
    // 组合符归到前一个字素里（宽度仍算 1）；不做 NFC 归一化，字节原样保留。
    screen.put_str(0, 0, "e\u{301}x");
    assert_eq!(screen.line(0), "e\u{301}x");
    assert_eq!(cell_width("e\u{301}"), 1);
}

#[test]
fn default_screen_is_80x24() {
    let screen = Screen::default();
    assert_eq!((screen.cols(), screen.rows()), (COLS, ROWS));
    assert_eq!(
        screen.to_text().split('\n').count(),
        ROWS,
        "空白行也要算一行"
    );
}

#[test]
fn wrap_cells_respects_width() {
    let lines = wrap_cells("一二三四五", 6);
    assert_eq!(lines, vec!["一二三", "四五"]);
}

#[test]
fn pager_space_moves_one_screen_minus_overlap() {
    let text = (1..=100)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut pager = Pager::new(&text, 24, 80);
    assert_eq!(pager.visible().len(), 23);
    assert_eq!(pager.visible()[0], "line 1");

    pager.key(PagerKey::Space);
    assert_eq!(pager.offset(), 22, "23 行一屏，留 1 行重叠");
    assert_eq!(pager.visible()[0], "line 23");
}

#[test]
fn pager_line_keys_and_home_end() {
    let text = (1..=50)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let mut pager = Pager::new(&text, 10, 80);
    pager.key(PagerKey::Down);
    pager.key(PagerKey::Down);
    assert_eq!(pager.offset(), 2);
    pager.key(PagerKey::Up);
    assert_eq!(pager.offset(), 1);

    pager.key(PagerKey::End);
    assert!(pager.at_end());
    assert_eq!(pager.offset(), 50 - 9);
    assert_eq!(pager.visible().last().map(String::as_str), Some("50"));

    pager.key(PagerKey::Home);
    assert_eq!(pager.offset(), 0);
    assert!(!pager.at_end());
}

#[test]
fn pager_quit_stops_further_keys() {
    let mut pager = Pager::new("a\nb\nc", 24, 80);
    assert!(!pager.key(PagerKey::Quit));
    assert!(pager.finished());
    assert!(!pager.key(PagerKey::Down), "退出后不再响应");
}

#[test]
fn pager_keys_parse_from_bytes() {
    assert_eq!(PagerKey::from_byte(b' '), Some(PagerKey::Space));
    assert_eq!(PagerKey::from_byte(b'j'), Some(PagerKey::Down));
    assert_eq!(PagerKey::from_byte(b'\r'), Some(PagerKey::Down));
    assert_eq!(PagerKey::from_byte(b'q'), Some(PagerKey::Quit));
    assert_eq!(PagerKey::from_byte(b'z'), None);
}

#[test]
fn pager_render_puts_hint_on_last_line() {
    let text = (1..=30)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let pager = Pager::new(&text, 5, 20);
    let mut screen = Screen::new(20, 5);
    pager.render(&mut screen);
    assert_eq!(screen.line(0), "1");
    assert_eq!(screen.line(3), "4");
    let hint = screen.line(4);
    assert!(hint.contains("More"), "状态行应有 --More--，实际：{hint}");
    assert_eq!(
        cell_width(&hint),
        20.min(cell_width(&hint)),
        "提示右对齐后不超过屏宽"
    );
}

#[test]
fn pager_at_end_shows_end_marker() {
    let pager = Pager::new("a\nb", 4, 40);
    let mut screen = Screen::new(40, 4);
    pager.render(&mut screen);
    assert!(screen.line(3).contains("到底"));
}

#[test]
fn pager_expands_tabs() {
    let pager = Pager::new("a\tb", 5, 40);
    assert_eq!(pager.visible()[0], "a        b");
}

#[test]
fn pager_module_is_reachable() {
    // 保证 `pager` 模块对外可见（ryst-telnet 会直接用）。
    let _ = pager::PagerKey::from_byte(b'q');
}
