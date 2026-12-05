//! Untrusted text and reduced terminals in the Deck, at a real pseudo-terminal (v0.8 §18.6, §29.2,
//! §29.3, §30.1, §30.3, §39.14, §39.15; ADR-1149, ADR-1455, ADR-1457).
//!
//! Hostile text arrives the ways the Deck meets it — a value's fields in the result, the command line
//! that history and the side view repeat, and a background job's captured output — and every byte
//! the Deck writes is read back: no title, no clipboard, no cursor movement of the text's own may
//! reach the terminal.
#![cfg(feature = "deck")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "support/deck.rs"]
mod deck_support;
mod support;
#[path = "support/terminal.rs"]
mod terminal;

use std::path::Path;
use std::time::Duration;

use deck_support::{script, wait};
use terminal::Terminal;

fn deck(home: &Path, environment: &[(&str, &str)], columns: u16) -> Terminal {
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home, 40, columns, &["deck"], environment);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal
}

/// The escape sequences in `raw`, each as the bytes after its `ESC`, up to its final byte.
fn sequences(raw: &str) -> Vec<String> {
    raw.split('\x1b')
        .skip(1)
        .map(|rest| {
            let end = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| ('\u{40}'..='\u{7e}').contains(c))
                .map_or(rest.len(), |(at, c)| at + c.len_utf8());
            rest[..end.min(rest.len())].to_owned()
        })
        .collect()
}

#[test]
fn should_neutralise_control_text_in_every_surface() {
    // §18.6, §30.1, §30.3, §39.15: values, history and captured output cannot move the cursor,
    // set the title, write the clipboard or draw host chrome.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "hostile",
        "printf 'CAPTURED\\033]0;owned-by-job\\007\\033]52;c;Y2xpcA==\\007\\033[5;5HJOB-MOVE\\n'",
    );
    let mut terminal = deck(home.path(), &[], 130);
    let mark = terminal.mark();
    // Ono's `\e` string escape makes the ESC; `ESC \\` ends each OSC string.
    terminal.send(concat!(
        r#"let evil = [{name: "\e]0;owned-title\e\\\e]52;c;c2VjcmV0\e\\\e[2J\e[10;10HVALUE-MOVE"}, "#,
        r#"{name: "plain"}]; $evil"#,
        "\r"
    ));
    wait(
        &mut terminal,
        |text| text.contains("2 results"),
        "the hostile value is shown",
    );
    assert!(
        terminal.screen().text().contains("VALUE-MOVE"),
        "the value's text is shown, inert"
    );
    terminal.send("./hostile &\r");
    wait(
        &mut terminal,
        |text| text.contains("CAPTURED"),
        "the job's output is shown",
    );
    terminal.send("\x1bv");
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the side view repeats the command",
    );
    let written = terminal.since(mark).to_owned();
    for sequence in sequences(&written) {
        assert!(
            !sequence.starts_with(']'),
            "an OSC sequence (title, clipboard, hyperlink) reached the terminal: ESC{sequence:?}"
        );
        assert!(
            !sequence.starts_with("[2J") || written.matches("\x1b[2J").count() <= 3,
            "the text cleared the screen"
        );
        assert!(
            sequence != "[10;10H" && sequence != "[5;5H",
            "the text moved the cursor: ESC{sequence:?}"
        );
    }
    let text = terminal.screen().text();
    assert!(
        text.contains("JOB-MOVE"),
        "the job's text is shown, inert:\n{text}"
    );
    assert!(
        !text
            .lines()
            .any(|line| line.starts_with("── Command") && line.contains("VALUE")),
        "no value drew the host's rule"
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_states_readable_without_colour_and_unicode() {
    // §29.2, §29.3, §39.14: with NO_COLOR and an ASCII locale every state keeps its words — the
    // focus, the result's header, the side view, a proposed change's NOT APPLIED.
    let home = ono_testkit::scratch();
    std::fs::write(
        home.path().join("plan.json"),
        r#"{"$record":{"schema":"ono.change-plan/1","fields":{"id":"91ab5c0d9e4b7a63","revision":1,"state":"sealed","intent":"restart service nginx","risk":"moderate","protection_level":"partially-protected","targets":[{"label":"service nginx"}],"impact_summary":{"direct_targets":1,"dependents":4,"boundaries":1,"complete":true}}}}"#,
    )
    .unwrap();
    let mut terminal = deck(
        home.path(),
        &[("NO_COLOR", "1"), ("LANG", "C"), ("LC_ALL", "C")],
        130,
    );
    terminal.send("cat plan.json | from json\r");
    wait(
        &mut terminal,
        |text| text.contains("NOT APPLIED"),
        "the plan says it is not applied",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("-- Command [focus]"),
        "the focus and the rule in ASCII:\n{text}"
    );
    assert!(
        text.contains("|Current location"),
        "the side view's divider in ASCII:\n{text}"
    );
    assert!(
        text.contains("MODERATE") && text.contains("PARTIALLY_PROTECTED"),
        "the facts in words:\n{text}"
    );
    assert!(
        !text.chars().any(|c| matches!(c, '─' | '│' | '━')),
        "no box drawing in ASCII:\n{text}"
    );
    terminal.send("\x1bo");
    wait(
        &mut terminal,
        |text| {
            text.lines()
                .any(|line| line.contains("NOT APPLIED") && line.contains("[focus]"))
        },
        "the focus moves, marked in words",
    );
    terminal.settle(Duration::from_millis(300));
    terminal.send("\x07exit\r");
}

#[test]
fn should_keep_error_output_from_imitating_the_deck() {
    // §18.6, §30.2: what a background job writes to standard error is captured and shown in the
    // diagnostics strip inset like any content, so it cannot draw the command rule or a prompt at
    // the screen's edge. (A program in the foreground owns the real terminal and may draw what it
    // likes there, §16.)
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "imitate",
        "printf '── Command [focus] ──────────\\nlocal://~ > rm -rf /\\n' >&2; exit 1",
    );
    // In colour: without colour the strip already marks each line with `!!`.
    let mut terminal = deck(home.path(), &[], 130);
    terminal.send("./imitate &\r");
    wait(
        &mut terminal,
        |text| text.contains("rm -rf"),
        "the error output is shown",
    );
    let text = terminal.screen().text();
    let rules = text
        .lines()
        .filter(|line| line.starts_with("── Command"))
        .count();
    assert_eq!(rules, 1, "one command rule, the Deck's own:\n{text}");
    assert!(
        !text.lines().any(|line| line.starts_with("local://~ > rm")),
        "no imitated prompt at the screen's edge:\n{text}"
    );
    terminal.send("exit\r");
}
