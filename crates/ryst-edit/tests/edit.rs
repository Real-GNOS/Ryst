//! `ryst-edit` 的语义测试：软折行、拆合行、宽度、光标。

use ryst_edit::{Editor, Key};

fn ed(text: &str) -> Editor {
    Editor::new(text, 20, 5)
}

fn type_str(editor: &mut Editor, text: &str) {
    for ch in text.chars() {
        assert_eq!(editor.handle(Key::Char(ch)), ryst_edit::Action::Continue);
    }
}

#[test]
fn plain_text_round_trips() {
    let source = "第一行\n第二行\n";
    let editor = ed(source);
    // 末尾的 `\n` 会 split 出一个空行（`edit.c` 的 `parseEdit()` 同样多一行），
    // 存盘时那个空行自己不带 `br`，所以恰好还原原始字节。
    assert_eq!(editor.text(), "第一行\n第二行\n");
    assert_eq!(editor.len(), 3);
}

#[test]
fn hard_break_is_kept_and_soft_wrap_is_not() {
    // 6 个汉字 = 12 cell，宽度 20，不会折。
    let mut editor = ed("");
    type_str(&mut editor, "一二三四五六");
    assert_eq!(editor.len(), 1);
    editor.handle(Key::Enter);
    type_str(&mut editor, "七");
    assert_eq!(editor.text(), "一二三四五六\n七");
    assert_eq!(editor.len(), 2);
}

#[test]
fn long_line_wraps_at_display_width_not_bytes() {
    // 每字 2 cell，宽 20 → 一行 10 字。
    let mut editor = ed("");
    type_str(&mut editor, "一二三四五六七八九十甲乙");
    // 12 字 × 2 cell = 24 cell：第一行 10 字，尾巴 2 字落到第二行，中间**没有** `\n`。
    assert_eq!(editor.len(), 2);
    assert_eq!(editor.text(), "一二三四五六七八九十甲乙");
    let view = editor.view("status");
    assert_eq!(view[0], "一二三四五六七八九十");
    assert_eq!(view[1], "甲乙");
    assert_eq!(view[5], "status");
}

#[test]
fn backspace_at_line_head_merges_with_previous() {
    let mut editor = ed("甲\n乙");
    editor.handle(Key::Down);
    editor.handle(Key::End);
    editor.handle(Key::Backspace); // 删“乙”，留下一个空行（原版也是这么留的）
    assert_eq!(editor.text(), "甲\n");
    editor.handle(Key::Backspace); // 行首：与上一行合并
    assert_eq!(editor.text(), "甲");
    assert_eq!(editor.cursor(), (1, 2));
    editor.handle(Key::Backspace);
    assert_eq!(editor.text(), "");
    // 第一行行首再退格是空操作。
    editor.handle(Key::Backspace);
    assert_eq!(editor.text(), "");
}

#[test]
fn delete_joins_next_line_and_kill_to_end_truncates() {
    let mut editor = ed("ab\ncd");
    editor.handle(Key::End);
    editor.handle(Key::Delete); // 行尾合并下一行
    assert_eq!(editor.text(), "abcd");
    assert_eq!(editor.len(), 1);
    editor.handle(Key::Home);
    editor.handle(Key::Right);
    editor.handle(Key::KillToEnd);
    assert_eq!(editor.text(), "a");
}

#[test]
fn cursor_moves_and_save_abort_do_not_dirty() {
    let mut editor = ed("abc");
    editor.handle(Key::Right);
    editor.handle(Key::Right);
    assert_eq!(editor.cursor(), (1, 3));
    editor.handle(Key::Left);
    editor.handle(Key::Left);
    editor.handle(Key::Left);
    assert_eq!(editor.cursor(), (1, 1));
    // 到行首还能往左走：跨到上一行末尾（这里没有上一行，原地不动）。
    editor.handle(Key::Left);
    assert_eq!(editor.cursor(), (1, 1));
    assert!(!editor.dirty());
    assert_eq!(editor.handle(Key::Save), ryst_edit::Action::Save);
    assert_eq!(editor.handle(Key::Abort), ryst_edit::Action::Abort);
    type_str(&mut editor, "x");
    assert!(editor.dirty());
}

#[test]
fn page_down_scrolls_and_view_follows() {
    let mut editor = ed("");
    for index in 0..10 {
        type_str(&mut editor, &format!("{index}"));
        editor.handle(Key::Enter);
    }
    assert!(editor.len() >= 10);
    editor.handle(Key::PageDown);
    editor.follow_cursor();
    let view = editor.view("s");
    // 光标在第 6 行之后，视窗顶不再是最初的 0。
    assert_ne!(view[0], "0");
}

#[test]
fn tab_pads_to_multiple_of_eight_cells() {
    let mut editor = ed("");
    type_str(&mut editor, "ab");
    editor.handle(Key::Char('\t'));
    type_str(&mut editor, "c");
    assert_eq!(editor.text(), "ab      c");
}

#[test]
fn soft_wrap_tail_keeps_hard_break_position() {
    // 宽度 8：每行 4 个汉字。10 字 + 回车 + 尾巴。
    let mut editor = Editor::new("", 8, 4);
    type_str(&mut editor, "一二三四五六七八九十");
    editor.handle(Key::Enter);
    type_str(&mut editor, "尾");
    assert_eq!(editor.text(), "一二三四五六七八九十\n尾");
    assert_eq!(editor.len(), 4);
}
