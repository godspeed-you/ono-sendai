//! The bounded display buffer of a live view in the Deck, at a real pseudo-terminal (v0.9 §4.7,
//! §4.8, §8.6–§8.8, §15.3, §16.8, §22, §28.4, §32.4, §36.6; ADR-1473).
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

use std::io::Write;
use std::path::Path;

use deck_support::wait;
use terminal::Terminal;

const NEXT_FOCUS: &str = "\x1bo";
const HOME: &str = "\x1b[H";
const F2: &str = "\x1bOQ";
const BACK_TO_COMMAND: &str = "\x07";

/// A Deck whose live views keep at most `records` records, following `tail file log.txt &`.
fn deck_keeping(home: &Path, records: usize) -> Terminal {
    std::fs::write(home.join("log.txt"), "").unwrap();
    // The harness's shell reads its configuration from `ONO_CONFIG_DIR`, `$HOME/ono`.
    std::fs::create_dir_all(home.join("ono")).unwrap();
    std::fs::write(
        home.join("ono/config.ono"),
        format!("set config deck.live.max_records = {records}\n"),
    )
    .unwrap();
    let mut terminal = Terminal::start(home, 30, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("job #"),
        "the follower is the primary view",
    );
    terminal
}

fn write_lines(home: &Path, lines: impl IntoIterator<Item = String>) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.join("log.txt"))
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

#[test]
fn should_mark_view_truncation_and_never_call_it_a_gap() {
    // §36.6: with a tiny limit older records are let go; at the oldest retained record the view
    // says it let them go, in words that are not a coverage gap; no gap is made of it.
    let home = ono_testkit::scratch();
    let mut terminal = deck_keeping(home.path(), 30);
    write_lines(home.path(), (1..=200).map(|n| format!("entry {n:04}")));
    wait(
        &mut terminal,
        |text| text.contains("entry 0200"),
        "the newest entry is shown",
    );
    terminal.send(NEXT_FOCUS);
    terminal.send(HOME);
    wait(
        &mut terminal,
        |text| text.contains("older records were not kept by this view (170 let go)"),
        "the truncation landmark stands above the oldest retained record",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("entry 0171"),
        "the oldest retained record follows it:\n{text}"
    );
    assert!(
        !text.contains("entry 0170"),
        "nothing older is shown:\n{text}"
    );
    let lowered = text.to_lowercase();
    assert!(
        !lowered.contains("gap") && !lowered.contains("coverage"),
        "view truncation is never called a gap (§4.8, §42.3):\n{text}"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_retain_only_redacted_values() {
    // §16.8, §28.4: what the view keeps passed the history policy first — the secret is not on
    // the screen, now or after scrolling back over it.
    let home = ono_testkit::scratch();
    let mut terminal = deck_keeping(home.path(), 100);
    write_lines(
        home.path(),
        (1..=60).map(|n| format!("login {n:03} password=hunter{n:03} accepted")),
    );
    wait(
        &mut terminal,
        |text| text.contains("login 060"),
        "the records arrive",
    );
    terminal.send(NEXT_FOCUS);
    terminal.send(HOME);
    wait(
        &mut terminal,
        |text| text.contains("login 001"),
        "scrolled back to the first",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("password=<redacted>"),
        "the secret is replaced:\n{text}"
    );
    assert!(
        !terminal.raw().contains("hunter"),
        "no secret was ever written to the terminal"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_show_the_retention_limits_and_counts() {
    // §8.6, §22.5, §33.2: the limits and what the view holds against them are inspectable, in the
    // provenance side view — counts and limits, never a record's value (§33.3).
    let home = ono_testkit::scratch();
    let mut terminal = deck_keeping(home.path(), 40);
    write_lines(
        home.path(),
        (1..=100).map(|n| format!("secretless line {n:03}")),
    );
    wait(
        &mut terminal,
        |text| text.contains("line 100"),
        "the records arrive",
    );
    for _ in 0..6 {
        if terminal
            .screen()
            .text()
            .contains("Where this result comes from")
        {
            break;
        }
        terminal.send(F2);
        terminal.settle(std::time::Duration::from_millis(150));
    }
    wait(
        &mut terminal,
        |text| {
            text.contains("Display history: 40 of 40 records")
                && text.contains("deck.live.max_records")
                && text.contains("Let go by this view: 60")
        },
        "the provenance view states the limits and the counts",
    );
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_show_the_records_a_followed_file_already_had() {
    // §8.2, §35.4, parity with the prompt: `tail file` emits the file's last lines before it
    // follows it; in the Deck the view shows them — foreground and backgrounded alike — and does
    // not claim that earlier records were let go.
    for line in ["tail file app.log", "tail file app.log &"] {
        let home = ono_testkit::scratch();
        std::fs::write(
            home.path().join("app.log"),
            (1..=10)
                .map(|n| format!("existing {n:02}\n"))
                .collect::<String>(),
        )
        .unwrap();
        let mut terminal = Terminal::start(home.path(), 30, 120, &["deck"], &[]);
        wait(
            &mut terminal,
            |text| text.contains("No result yet"),
            "the Deck opens",
        );
        terminal.send(&format!("{line}\r"));
        wait(
            &mut terminal,
            |text| text.contains("Live view") && text.contains("existing 10"),
            &format!("`{line}` shows the lines the file already had"),
        );
        let text = terminal.screen().text();
        assert!(
            text.contains("existing 01"),
            "`{line}`: the first of them too:\n{text}"
        );
        assert!(
            !text.contains("not kept"),
            "`{line}`: nothing was let go, and the view does not say so:\n{text}"
        );
        if line.ends_with('&') {
            terminal.send("kill %1\r");
        } else {
            terminal.send("\x03");
        }
        terminal.send("exit\r");
    }
}
