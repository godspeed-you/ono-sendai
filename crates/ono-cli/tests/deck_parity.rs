//! Semantic parity of the Deck and the normal shell (v0.8 §1.2, §2 invariants 1–3, §39.2, §44.4,
//! §45 item 3; ADR-1455).
//!
//! The same lines run in both presentations, each writing what it produced to a file of its own;
//! the files, the exit statuses and the history entries must agree. Only presentation may differ.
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

use terminal::Terminal;

/// Lines whose values and statuses a presentation must not change: a typed value, a provider's
/// answer, a pipeline over it, and a failing command.
fn lines(tag: &str) -> Vec<String> {
    vec![
        format!(
            "let r = [{{a: 1, b: \"x\"}}, {{a: 2, b: null}}]; $r | to json > values-{tag}.json"
        ),
        format!("get process | where pid == 1 | select pid | to json > provider-{tag}.json"),
        format!("get file /etc/hostname | select name | to json > file-{tag}.json"),
        "get file /no/such/path/for/parity".to_owned(),
        // Shown, not redirected: the Deck draws it where the prompt prints it, and what the
        // session retains of it is the same — read back through `@` (§7.1, §39.2).
        "let shown = [{n: 1, s: \"one\"}, {n: 2, s: null}]; $shown".to_owned(),
        format!("@-1 | to json > retained-{tag}.json"),
    ]
}

fn session(home: &Path, deck: bool, tag: &str) {
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
    let arguments: &[&str] = if deck { &["deck"] } else { &[] };
    let mut terminal = Terminal::start(home, 40, 130, arguments, &[]);
    let ready = |screen: &ono_testkit::Screen| screen.text().contains(">");
    assert!(
        terminal.wait_for(Duration::from_secs(20), ready),
        "the session starts"
    );
    for line in lines(tag) {
        let before = deck_support::history_entries(home);
        terminal.send(&line);
        terminal.send("\r");
        assert!(
            terminal.wait_for(Duration::from_secs(30), |_| deck_support::history_entries(
                home
            ) > before),
            "`{line}` ran and was recorded ({}):\n{}",
            if deck { "Deck" } else { "normal shell" },
            terminal.screen().text()
        );
    }
    terminal.send("exit\r");
    terminal.settle(Duration::from_millis(300));
}

/// The fields of history entries a presentation must not change: command, status, result.
fn recorded(home: &Path, tag: &str) -> Vec<(String, Option<u64>, Option<String>)> {
    let history = std::fs::read_to_string(home.join("state/ono/history.jsonl")).unwrap();
    history
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .map(|entry| {
            (
                entry["command"]
                    .as_str()
                    .unwrap_or_default()
                    .replace(tag, "TAG"),
                entry["status"].as_u64(),
                entry.get("result_summary").map(ToString::to_string),
            )
        })
        .collect()
}

#[test]
fn should_produce_the_same_values_statuses_and_history_in_both_presentations() {
    // §39.2: "same semantic result type/values; same exit status; same provider execution; same
    // history semantics; only presentation differs."
    let normal = ono_testkit::scratch();
    let deck = ono_testkit::scratch();
    session(normal.path(), false, "normal");
    session(deck.path(), true, "deck");
    for name in ["values", "provider", "file", "retained"] {
        let a = std::fs::read_to_string(normal.path().join(format!("{name}-normal.json"))).unwrap();
        let b = std::fs::read_to_string(deck.path().join(format!("{name}-deck.json"))).unwrap();
        assert_eq!(
            a, b,
            "`{name}` produced the same values in both presentations"
        );
    }
    assert_eq!(
        recorded(normal.path(), "normal"),
        recorded(deck.path(), "deck"),
        "history records the same commands, statuses and results in both"
    );
}
