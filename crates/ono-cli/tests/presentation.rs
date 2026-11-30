//! Ordinary output through the descriptor and the host view tree, at the real binary (v0.7 §5–§8,
//! §15.5–§15.6, §27, §43.2; ADR-1156 … ADR-1160).
//!
//! What a person reads is decided by one resolution — the user's projection, then the command's
//! hint, then the schema contract, then the values' shape — and drawn as plain text that carries
//! no terminal control, cannot be mistaken for a pipeline operation, and never changes what the
//! command did.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_process::{Command, Executor, WindowSize};
use ono_testkit::{Scratch, Shell, scratch};

mod support;
use support::read_until;

/// `script` run by `ono -c`, its standard output a pipe, with no colour asked for.
fn run(script: &str) -> ono_testkit::Run {
    Shell::new()
        .env("NO_COLOR", "1")
        .env_remove("COLUMNS")
        .args(["-c", script])
        .run()
}

#[test]
fn should_draw_the_view_family_the_user_asked_for_over_the_one_the_contract_names() {
    // `ono.execution-plan/1` names the `execution-plan` family (ADR-1157): left alone it draws as
    // spec §42.1's PIPELINE layout. `view tree` is the user's own request, which outranks the
    // contract (v0.7 §5.5, ADR-1156).
    let plain = run("let p = (explain get process); $p");
    plain.assert_success();
    assert!(
        plain.stdout().starts_with("PIPELINE"),
        "the contract's family draws a plan: {}",
        plain.stdout()
    );

    let asked = run("let p = (explain get process); $p | view tree");
    asked.assert_success();
    assert!(
        asked.stdout().starts_with("ono.execution-plan/1"),
        "the user's `view tree` draws the plan record as a tree: {}",
        asked.stdout()
    );
    assert!(!asked.stdout().contains("PIPELINE"), "{}", asked.stdout());
}

/// Everything `ono -c <script>` wrote to a pseudo-terminal as its standard output: the destination
/// a person reads, where the display preview applies.
fn at_a_terminal(home: &Scratch, script: &str) -> String {
    let mut executor = Executor::detached();
    let command = Command::new(ono_testkit::ono_binary())
        .args(["--no-config", "-c", script])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", home.path().display().to_string())
        .current_dir(home.path());
    let mut session = executor
        .run_pty(&command, WindowSize::new(40, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    // The shell exits after the script; read until the terminal closes.
    let seen = read_until(&mut session, "\u{0}never", Duration::from_secs(30));
    seen.replace("\r\n", "\n")
}

#[test]
fn should_tell_a_display_preview_from_take() {
    // v0.7 §15.6: `take 2` changes the result; a renderer showing two of many changes only the
    // display, and the two MUST look different (ADR-1159).
    let home = scratch();
    let previewed = at_a_terminal(&home, "set config render.table.max_rows = 2; get process");
    let note = previewed
        .lines()
        .find(|line| line.starts_with("showing 2 of "))
        .unwrap_or_else(|| panic!("a bounded display ends with the preview note:\n{previewed}"));
    assert!(
        note.contains("more hidden from display only"),
        "the note says the omission is display-only and how many values exist: {note:?}"
    );

    let taken = at_a_terminal(&home, "get process | take 2");
    assert!(
        !taken.contains("showing") && !taken.contains("hidden from display"),
        "`take 2` is a pipeline operation: its result is two values and nothing says otherwise:\n{taken}"
    );
    let rows = taken.lines().filter(|line| !line.trim().is_empty()).count();
    assert_eq!(rows, 3, "a header and the two values `take` kept:\n{taken}");

    // And a pipe, which is not a display, gets every value with no note.
    let piped = run("set config render.table.max_rows = 2; get process");
    piped.assert_success();
    assert!(!piped.stdout().contains("showing"), "{}", piped.stdout());
    assert!(piped.stdout().lines().count() > 3, "{}", piped.stdout());
}
