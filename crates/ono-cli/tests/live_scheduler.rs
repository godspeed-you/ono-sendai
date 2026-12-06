//! How a live view in the Deck is painted under load, at a real pseudo-terminal (v0.9 §1.7, §4.9,
//! §12, §13.2, §29.4, §29.7, §33.4, §33.5, §36.8, §37.5; ADR-1475).
//!
//! The counters come from the shell's own presentation trace (`ONO_PRESENTATION_TRACE`, v0.7 §34):
//! `live.render` events carry the frames painted, the frames coalesced and the bytes written. The
//! semantic side is what the provenance view states the execution applied.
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
use std::time::{Duration, Instant};

use deck_support::wait;
use terminal::Terminal;

const F2: &str = "\x1bOQ";

/// The last `live.render` counters of the trace: frames painted, coalesced, bytes written.
fn render_counts(home: &Path) -> (u64, u64, u64) {
    let trace = std::fs::read_to_string(home.join("trace.jsonl")).unwrap_or_default();
    let last = trace
        .lines()
        .rfind(|line| line.contains("\"event\":\"live.render\""))
        .unwrap_or_default()
        .to_owned();
    let field = |name: &str| -> u64 {
        last.split(&format!("\"{name}\":"))
            .nth(1)
            .and_then(|rest| rest.split([',', '}']).next())
            .and_then(|number| number.parse().ok())
            .unwrap_or(0)
    };
    (
        field("frames_painted"),
        field("frames_coalesced"),
        field("bytes_written"),
    )
}

/// A Deck at 40×120 tracing its presentation, following `tail file log.txt &`.
fn traced_follower(home: &Path) -> Terminal {
    std::fs::write(home.join("log.txt"), "").unwrap();
    let trace = home.join("trace.jsonl");
    let mut terminal = Terminal::start(
        home,
        40,
        120,
        &["deck"],
        &[("ONO_PRESENTATION_TRACE", trace.to_str().unwrap())],
    );
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("LIVE"),
        "the follower is the primary view",
    );
    terminal
}

fn append(home: &Path, from: usize, count: usize) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.join("log.txt"))
        .unwrap();
    let mut text = String::new();
    for number in from..from + count {
        text.push_str(&format!("update {number:05} {}\n", "payload ".repeat(10)));
    }
    file.write_all(text.as_bytes()).unwrap();
}

/// Shows the provenance side view and waits until it states `updates` applied.
fn wait_applied(terminal: &mut Terminal, updates: usize) {
    for _ in 0..6 {
        if terminal
            .screen()
            .text()
            .contains("Where this result comes from")
        {
            break;
        }
        terminal.send(F2);
        terminal.settle(Duration::from_millis(150));
    }
    let wanted = format!("Updates applied: {updates}");
    wait(
        terminal,
        |text| text.contains(&wanted),
        "every update was applied",
    );
}

#[test]
fn should_coalesce_a_burst_into_few_frames_ending_on_the_canonical_state() {
    // §36.8: ten thousand updates in a burst are all processed, painted in far fewer frames, and
    // the last frame shows the canonical state; the diagnostics call it coalescing.
    let home = ono_testkit::scratch();
    let mut terminal = traced_follower(home.path());
    append(home.path(), 1, 10_000);
    wait(
        &mut terminal,
        |text| text.contains("update 10000"),
        "the last frame shows the newest record",
    );
    wait_applied(&mut terminal, 10_000);
    terminal.settle(Duration::from_millis(300));
    let (painted, coalesced, bytes) = render_counts(home.path());
    ono_core::diagnostic!(
        "burst of 10,000: {painted} frames painted, {coalesced} coalesced, {bytes} bytes"
    );
    assert!(painted > 0, "the live view was painted");
    assert!(
        painted < 1_000,
        "10,000 updates took far fewer frames: {painted}"
    );
    assert!(
        coalesced > 0,
        "the trace counts coalesced frames: {coalesced}"
    );
    let trace = std::fs::read_to_string(home.path().join("trace.jsonl")).unwrap();
    assert!(
        !trace.contains("dropped"),
        "nothing in the diagnostics reads as dropped data (§33.5)"
    );
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_write_nothing_while_nothing_changes() {
    // §12.8, §29.4: a live view with no new values writes no byte — no heartbeat, no ticking age.
    let home = ono_testkit::scratch();
    let mut terminal = traced_follower(home.path());
    append(home.path(), 1, 50);
    wait(
        &mut terminal,
        |text| text.contains("update 00050"),
        "records arrive",
    );
    terminal.settle(Duration::from_millis(500));
    let before = terminal.raw().len();
    let quiet = Instant::now();
    while quiet.elapsed() < Duration::from_secs(3) {
        terminal.settle(Duration::from_millis(250));
    }
    assert_eq!(
        terminal.raw().len(),
        before,
        "three idle seconds wrote nothing to the terminal"
    );
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

/// Feeds 3,000 updates in 30 bursts over three seconds, reading the terminal all the while or
/// not at all; answers the counters once every update was applied.
fn burst_run(read_meanwhile: bool) -> (u64, u64) {
    let home = ono_testkit::scratch();
    let mut terminal = traced_follower(home.path());
    terminal.settle(Duration::from_millis(300));
    for round in 0..30 {
        append(home.path(), round * 100 + 1, 100);
        let pause = Instant::now();
        while pause.elapsed() < Duration::from_millis(100) {
            if read_meanwhile {
                terminal.settle(Duration::from_millis(20));
            } else {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    wait_applied(&mut terminal, 3_000);
    terminal.settle(Duration::from_millis(300));
    let (painted, _, bytes) = render_counts(home.path());
    terminal.send("kill %1\r");
    terminal.send("exit\r");
    (painted, bytes)
}

#[test]
fn should_paint_less_on_a_slow_terminal_with_the_same_values() {
    // §12.9, §37.5: a terminal that does not take its output gets fewer frames and fewer bytes;
    // the source and what the execution applied are the same.
    let (fast_frames, fast_bytes) = burst_run(true);
    let (slow_frames, slow_bytes) = burst_run(false);
    ono_core::diagnostic!(
        "3,000 updates: fast terminal {fast_frames} frames, {fast_bytes} bytes; slow terminal \
         {slow_frames} frames, {slow_bytes} bytes"
    );
    assert!(
        slow_frames < fast_frames,
        "a slow terminal gets fewer frames: {slow_frames} against {fast_frames}"
    );
    assert!(
        slow_bytes < fast_bytes,
        "and fewer bytes: {slow_bytes} against {fast_bytes}"
    );
}
