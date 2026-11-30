//! A parse diagnostic's caret stands under the text it is about, measured by the renderers' one
//! display width (v0.7 §10.6: "Caret placement MUST use the same Unicode display-width
//! implementation as the renderer"; ADR-1143).

#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::Shell;

/// The echoed source line and the caret line under it.
fn caret(source: &str) -> (String, String) {
    let run = Shell::new().env("NO_COLOR", "1").args(["-c", source]).run();
    let lines: Vec<&str> = run.stderr().lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim_start().starts_with('^'))
        .unwrap_or_else(|| panic!("a caret line: {:?}", run.stderr()));
    (lines[at - 1].to_owned(), lines[at].to_owned())
}

#[test]
fn should_place_the_caret_under_the_offending_token_after_wide_characters() {
    let (shown, marker) = caret("echo 日本語 )");
    let column = ono_render::display_width(&shown[..shown.find(')').expect("the token")]);
    assert_eq!(
        marker.find('^'),
        Some(column),
        "the caret stands under `)`:\n{shown}\n{marker}"
    );
}

#[test]
fn should_place_the_caret_under_the_offending_token_after_combining_marks() {
    let (shown, marker) = caret("echo cafe\u{301}s )");
    let column = ono_render::display_width(&shown[..shown.find(')').expect("the token")]);
    assert_eq!(marker.find('^'), Some(column), "\n{shown}\n{marker}");
}
