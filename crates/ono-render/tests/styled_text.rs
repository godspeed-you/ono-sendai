//! A line of text whose words play semantic roles (v0.7 §7.4, §44.2, §2 invariant 12; ADR-1133,
//! ADR-1237).
//!
//! A domain view lays its own lines out and names, word by word, the role a semantic word plays —
//! a risk class, a partial protection, an unknown. The role adds colour where colour is allowed and
//! nothing anywhere else: the words are the meaning, so the text with colour off is the text.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_render::{Cell, Layout, Node, Presentation, Theme, Token};

const RISK: &str = "\u{1b}[1;38;5;209m";
const UNKNOWN: &str = "\u{1b}[2;38;5;244m";
const RESET: &str = "\u{1b}[0m";

fn line() -> Cell {
    Cell::styled([
        ("risk        ", Token::Foreground),
        ("MODERATE", Token::Risk),
        ("  protection ", Token::Foreground),
        ("UNKNOWN", Token::Unknown),
    ])
}

fn drawn(cell: Cell, presentation: Presentation) -> Vec<String> {
    Layout::new(80).render_nodes_styled(&[Node::Text(vec![cell])], &Theme::default(), presentation)
}

#[test]
fn should_colour_each_role_of_a_line_and_nothing_else() {
    assert_eq!(
        drawn(line(), Presentation::Terminal),
        vec![format!(
            "risk        {RISK}MODERATE{RESET}  protection {UNKNOWN}UNKNOWN{RESET}"
        )],
        "only the words that play a role are coloured, each in its role's token"
    );
}

#[test]
fn should_read_the_same_words_without_colour() {
    let words = "risk        MODERATE  protection UNKNOWN".to_owned();
    for presentation in [
        Presentation::Plain,
        Presentation::Pipe,
        Presentation::Redirect,
    ] {
        assert_eq!(
            drawn(line(), presentation),
            vec![words.clone()],
            "{presentation:?}: a role adds no marker — the word already says it (§2 invariant 12)"
        );
    }
    assert_eq!(line().text(), words, "the cell's text is the whole line");
}

#[test]
fn should_keep_a_role_on_the_part_a_shortened_line_still_shows() {
    let shortened = line().shortened_to("risk        MODER...".to_owned());
    assert_eq!(
        drawn(shortened, Presentation::Terminal),
        vec![format!("risk        {RISK}MODER{RESET}...")],
        "the marker is not the word's, and a role past the cut is gone"
    );
}

#[test]
fn should_make_value_text_in_a_role_inert() {
    let cell = Cell::styled([("name ", Token::Foreground), ("x\u{1b}[2Jy", Token::Risk)]);
    for line in drawn(cell, Presentation::Terminal) {
        let without_theme = line.replace(RISK, "").replace(RESET, "");
        assert!(
            !without_theme.contains('\u{1b}'),
            "a control sequence a value carried is shown, never obeyed: {line:?}"
        );
    }
}
