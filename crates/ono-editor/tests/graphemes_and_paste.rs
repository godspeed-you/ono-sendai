//! The editor edits and measures by grapheme cluster with the renderers' one width
//! implementation (v0.7 §20.3, §10.6; ADR-1143), shows what was typed through the one
//! sanitisation boundary (v0.7 §32.1; ADR-1149), and takes a bracketed paste as text rather than
//! as keystrokes (v0.7 §20.5; ADR-1145).

mod support;

use ono_editor::{Editor, KeyCode, KeyPress, Outcome};
use ono_render::{Presentation, Theme};
use support::type_text;

fn editor_with(text: &str) -> Editor {
    let mut editor = Editor::new().with_prompt("> ");
    type_text(&mut editor, text);
    editor
}

#[test]
fn should_step_over_a_whole_combining_sequence_when_moving_left_and_right() {
    let mut editor = editor_with("ae\u{301}");
    editor.feed(KeyPress::key(KeyCode::Left));
    assert_eq!(editor.cursor(), 1, "one step back is the whole e + accent");
    editor.feed(KeyPress::key(KeyCode::Right));
    assert_eq!(editor.cursor(), "ae\u{301}".len());
}

#[test]
fn should_delete_a_whole_emoji_sequence_with_one_backspace() {
    let mut editor = editor_with("x👨\u{200d}👩\u{200d}👧");
    editor.feed(KeyPress::key(KeyCode::Backspace));
    assert_eq!(editor.line(), "x");
}

#[test]
fn should_place_the_caret_by_the_renderers_display_width() {
    for (text, cells) in [
        ("nginx", 5),
        ("½→—", 3),
        ("日本", 4),
        ("cafe\u{301}", 4),
        ("👨\u{200d}👩\u{200d}👧", 2),
        ("❤\u{fe0f}", 2),
    ] {
        let editor = editor_with(text);
        let frame = editor.frame(80, Presentation::Plain, &Theme::default());
        assert_eq!(frame.cursor_column, 2 + cells, "{text:?}");
    }
}

#[test]
fn should_show_a_typed_bidi_override_visibly_and_count_what_is_shown() {
    let editor = editor_with("a\u{202e}b");
    let frame = editor.frame(80, Presentation::Plain, &Theme::default());
    assert_eq!(frame.lines[0], "> a\\u{202e}b");
    assert_eq!(frame.cursor_column, frame.lines[0].chars().count());
}

#[test]
fn should_insert_a_paste_as_text_without_submitting_it() {
    // v0.7 §20.5: a pasted newline must not execute by itself.
    let mut editor = editor_with("");
    assert_eq!(editor.paste("echo one\r\necho two\n"), Outcome::Continue);
    assert_eq!(editor.line(), "echo one\necho two\n");
    assert_eq!(editor.cursor(), editor.line().len());
}

#[test]
fn should_submit_a_pasted_statement_only_when_enter_is_pressed_under_the_normal_rules() {
    let mut editor = editor_with("");
    editor.paste("echo one\necho two");
    assert_eq!(
        editor.feed(KeyPress::key(KeyCode::Enter)),
        Outcome::Submit("echo one\necho two".to_owned())
    );
}
