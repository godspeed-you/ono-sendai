//! Conventional history at a plain terminal (v0.7 §16.4, §46.5; ADR-1197).
//!
//! §16.4: "Previous/next recall, reverse search, persistent command history and sensitive-command
//! policy remain available according to existing shell behavior. Rich presentation may expose more
//! context but MUST NOT make conventional history navigation dependent on a TUI." The proof is a
//! real pseudo-terminal with colour off, two sessions one after the other, and what appears on the
//! screen: the second session recalls and searches what the first one ran.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_process::{Command, Executor, WindowSize};
use ono_testkit::{Scratch, scratch};

mod support;
use support::read_until;

const PROMPT: &str = "local://";
const UP: &[u8] = b"\x1b[A";
const CTRL_R: &[u8] = b"\x12";

/// An interactive `ono` on a pseudo-terminal whose state — the history file among it — lives in
/// `directory`, so two sessions started here share one history and nothing else does.
fn session_in(directory: &Scratch) -> ono_testkit::Guarded<ono_process::PtySession> {
    let mut executor = Executor::detached();
    let home = directory.path().display().to_string();
    let command = Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", home.clone())
        .env("XDG_STATE_HOME", format!("{home}/state"))
        .env("XDG_CONFIG_HOME", format!("{home}/xdg"))
        .env("ONO_CONFIG_DIR", format!("{home}/ono"))
        .current_dir(directory.path());
    executor
        .run_pty(&command, WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available")
}

#[test]
fn should_recall_and_search_history_at_a_plain_terminal() {
    let directory = scratch();
    let budget = Duration::from_secs(15);

    let mut first = session_in(&directory);
    let _ = read_until(&mut first, PROMPT, budget);
    first.write_all(b"echo alpha-one\n").expect("input");
    let _ = read_until(&mut first, "alpha-one\r\n", budget);
    let _ = read_until(&mut first, PROMPT, budget);
    first.write_all(b"echo beta-two\n").expect("input");
    let _ = read_until(&mut first, "beta-two\r\n", budget);
    let _ = read_until(&mut first, PROMPT, budget);
    first.write_all(b"exit\n").expect("input");
    let _ = first.wait();

    let mut second = session_in(&directory);
    let _ = read_until(&mut second, PROMPT, budget);

    // Up walks back through the previous session's entries — `exit`, then `echo beta-two`:
    // persistent history and recall.
    second.write_all(UP).expect("input");
    let _ = read_until(&mut second, "exit", budget);
    second.write_all(UP).expect("input");
    let recalled = read_until(&mut second, "echo beta-two", budget);
    assert!(
        recalled.contains("echo beta-two"),
        "§16.4: Up recalls what the previous session ran; the screen showed {recalled:?}"
    );
    second.write_all(b"\n").expect("input");
    let ran = read_until(&mut second, "\nbeta-two\r\n", budget);
    assert!(
        ran.contains("\nbeta-two\r\n"),
        "the recalled line runs as typed: {ran:?}"
    );
    let _ = read_until(&mut second, PROMPT, budget);

    // Ctrl-R finds an older entry by what it contains: reverse search.
    second.write_all(CTRL_R).expect("input");
    let _ = read_until(&mut second, "reverse-i-search", budget);
    second.write_all(b"alph").expect("input");
    let found = read_until(&mut second, "echo alpha-one", budget);
    assert!(
        found.contains("echo alpha-one"),
        "§16.4: reverse search finds the older entry; the screen showed {found:?}"
    );
    second.write_all(b"\n").expect("input");
    let ran = read_until(&mut second, "\nalpha-one\r\n", budget);
    assert!(
        ran.contains("\nalpha-one\r\n"),
        "the found line runs when Enter ends the search: {ran:?}"
    );
    let _ = read_until(&mut second, PROMPT, budget);
    second.write_all(b"exit\n").expect("input");
    let _ = second.wait();
}
