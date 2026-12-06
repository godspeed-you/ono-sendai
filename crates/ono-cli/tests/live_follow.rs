//! Following and browsing a live view in the Deck, at a real pseudo-terminal (v0.9 §1.6, §4.3–§4.6,
//! §8.2–§8.5, §10, §15.6, §16.3–§16.7, §27.2, §27.6, §36.3, §36.16; ADR-1472).
//!
//! The append source is `tail file`, the shell's own follower (`ono.file.tail`), fed by the test
//! writing lines to the file; a state source is `watch process`. What a test can see is the screen,
//! the shell's threads and its history file: a source restarted by returning to latest would be a
//! second `ono-job` thread or a second history entry.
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
use std::time::Duration;

use deck_support::{deck_with_history as deck, history_entries, job_threads, recorded, wait};
use terminal::Terminal;

const NEXT_FOCUS: &str = "\x1bo";
const PAGE_UP: &str = "\x1b[5~";
const END: &str = "\x1b[F";
const BACK_TO_COMMAND: &str = "\x07";

/// Appends `lines` lines numbered from `from` to `log.txt`.
fn write_lines(home: &Path, from: usize, lines: usize) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(home.join("log.txt"))
        .unwrap();
    for number in from..from + lines {
        writeln!(file, "record {number:04} of the follower").unwrap();
    }
}

/// The first `record NNNN` the live view shows.
fn top_record(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.find("record ").map(|at| line[at..at + 11].to_owned()))
}

/// A Deck following `tail file log.txt &` with `lines` lines written, focused on the live view.
fn following(home: &Path, lines: usize, rows: u16) -> Terminal {
    std::fs::write(home.join("log.txt"), "").unwrap();
    let mut terminal = deck(home, rows, 120);
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("job #"),
        "the follower is the primary view",
    );
    write_lines(home, 1, lines);
    let last = format!("record {lines:04}");
    wait(
        &mut terminal,
        |text| text.contains(&last) && text.contains("LIVE"),
        "the newest record is shown, following",
    );
    terminal.send(NEXT_FOCUS);
    wait(
        &mut terminal,
        |text| text.contains("Live view [focus]"),
        "the live view has the keys",
    );
    terminal
}

#[test]
fn should_browse_while_records_arrive_and_return_to_latest() {
    // §36.3: starts following; scrolling enters browsing; arriving records do not move the
    // viewport; the unseen indicator grows; returning to latest moves it without restarting the
    // source; no subscription is added.
    let home = ono_testkit::scratch();
    let mut terminal = following(home.path(), 60, 30);
    let pid = terminal.pid();
    let entries = recorded(home.path(), 1);
    assert_eq!(job_threads(pid), 1, "one follower runs");

    terminal.send(PAGE_UP);
    wait(
        &mut terminal,
        |text| text.contains("BROWSING") && text.contains("+0 updates"),
        "PageUp enters browsing",
    );
    let anchored = top_record(&terminal.screen().text()).expect("a record is shown");

    write_lines(home.path(), 61, 25);
    wait(
        &mut terminal,
        |text| text.contains("+25 updates"),
        "the unseen indicator counts the records that arrived",
    );
    let text = terminal.screen().text();
    assert_eq!(
        top_record(&text).as_deref(),
        Some(anchored.as_str()),
        "arriving records did not move the viewport:\n{text}"
    );
    assert!(
        text.contains("Live view [focus]"),
        "the focus stayed where it was:\n{text}"
    );
    assert!(
        !text.contains("record 0085"),
        "the newest record is not pushed into view:\n{text}"
    );

    terminal.send(END);
    wait(
        &mut terminal,
        |text| text.contains("record 0085") && text.contains("LIVE") && !text.contains("BROWSING"),
        "End returns to the latest records",
    );
    terminal.settle(Duration::from_millis(400));
    assert_eq!(job_threads(pid), 1, "returning to latest restarted nothing");
    assert_eq!(
        history_entries(home.path()),
        entries,
        "returning to latest ran no command"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_keep_the_anchored_record_across_a_resize() {
    // §10.4, §16.4: a resize keeps the record the person was reading, not a row number.
    let home = ono_testkit::scratch();
    let mut terminal = following(home.path(), 80, 30);
    terminal.send(PAGE_UP);
    terminal.send(PAGE_UP);
    wait(&mut terminal, |text| text.contains("BROWSING"), "browsing");
    terminal.settle(Duration::from_millis(300));
    let anchored = top_record(&terminal.screen().text()).expect("a record is shown");
    terminal.resize(44, 132);
    assert!(
        terminal.wait_for(Duration::from_secs(10), |screen| screen.lines().len() == 44
            && screen.text().contains("BROWSING")),
        "the Deck redrew at 44 rows"
    );
    terminal.settle(Duration::from_millis(300));
    let text = terminal.screen().text();
    assert_eq!(
        top_record(&text).as_deref(),
        Some(anchored.as_str()),
        "the anchored record stays first after the resize to 44 rows:\n{text}"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("exit\r");
}

#[test]
fn should_leave_the_temporal_context_alone_when_returning_to_latest() {
    // §15.6: following the latest records is not v0.5's `now`; the session's time is untouched.
    let home = ono_testkit::scratch();
    let mut terminal = following(home.path(), 40, 30);
    terminal.send(PAGE_UP);
    terminal.send(END);
    terminal.send(BACK_TO_COMMAND);
    wait(
        &mut terminal,
        |text| text.contains("Time       now"),
        "the context view says the session is at now",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("[PAST]") && !text.contains("historical"),
        "nothing moved the session's time:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_every_live_state_readable_without_colour_and_unicode() {
    // §27.2, §36.16, §42.19: LIVE, BROWSING, the truncation landmark, ENDED and the failure are
    // words in a terminal without colour and Unicode.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("log.txt"), "").unwrap();
    // The harness's shell reads its configuration from `ONO_CONFIG_DIR`, `$HOME/ono`.
    std::fs::create_dir_all(home.path().join("ono")).unwrap();
    std::fs::write(
        home.path().join("ono/config.ono"),
        "set config deck.live.max_records = 50\n",
    )
    .unwrap();
    let mut terminal = Terminal::start(
        home.path(),
        30,
        120,
        &["deck"],
        &[("NO_COLOR", "1"), ("LANG", "C"), ("LC_ALL", "C")],
    );
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("tail file log.txt &\r");
    wait(&mut terminal, |text| text.contains("LIVE"), "LIVE in words");
    write_lines(home.path(), 1, 80);
    wait(
        &mut terminal,
        |text| text.contains("record 0080"),
        "records arrive",
    );
    terminal.send(NEXT_FOCUS);
    terminal.send("\x1b[H");
    wait(
        &mut terminal,
        |text| {
            text.contains("BROWSING") && text.contains("older records were not kept by this view")
        },
        "BROWSING and the truncation landmark in words",
    );
    assert!(!colours(terminal.raw()), "no colour was written");
    let text = terminal.screen().text();
    assert!(
        text.contains("--- older records were not kept by this view"),
        "the landmark is drawn in ASCII:\n{text}"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %1\r");
    wait(
        &mut terminal,
        |text| text.contains("CANCELLED"),
        "CANCELLED in words",
    );
    terminal.send("exit\r");
}

/// Whether `raw` selects a foreground or background colour: an SGR sequence with a parameter of
/// 30–37, 38, 40–47, 48 or 90–107.
fn colours(raw: &str) -> bool {
    raw.split("\x1b[").skip(1).any(|sequence| {
        let end = sequence
            .find(|c: char| !(c.is_ascii_digit() || c == ';'))
            .unwrap_or(sequence.len());
        sequence[end..].starts_with('m')
            && sequence[..end].split(';').any(|parameter| {
                parameter
                    .parse::<u16>()
                    .is_ok_and(|code| matches!(code, 30..=38 | 40..=48 | 90..=97 | 100..=107))
            })
    })
}
