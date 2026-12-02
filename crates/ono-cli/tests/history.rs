//! Persistent history that cannot be read or written (v0.7 §42.3, §45.6; ADR-1195).
//!
//! §42.3: "A corrupt optional history entry MUST NOT prevent Ono from starting." §45.6: "Warn
//! non-fatally unless user policy requires strict history durability." Each test starts a real
//! interactive shell on a pseudo-terminal over a history file the test has damaged, and asserts
//! on the screen and the exit status — what a user would see.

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
const BUDGET: Duration = Duration::from_secs(15);

/// An interactive `ono` on a pseudo-terminal whose state and configuration live in `directory`.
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
        .run_pty(&command, WindowSize::new(24, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available")
}

fn history_file(directory: &Scratch) -> std::path::PathBuf {
    directory.path().join("state/ono/history.jsonl")
}

#[test]
fn should_start_and_warn_with_a_corrupt_history_entry() {
    let directory = scratch();
    std::fs::create_dir_all(directory.path().join("state/ono")).expect("a state directory");
    std::fs::write(
        history_file(&directory),
        "{\"id\":\"h1\",\"at\":\"2026-11-30T10:00:00Z\",\"command\":\"echo kept-entry\",\"session\":\"s\"}\n\
         {\"this is not\": \n",
    )
    .expect("a history file with a torn line");

    let mut shell = session_in(&directory);
    let started = read_until(&mut shell, PROMPT, BUDGET);
    assert!(
        started.contains("warning: 1 history entry")
            && started.contains("could not be read and was skipped"),
        "§42.3: the shell says what it skipped: {started:?}"
    );
    shell.write_all(b"\x1b[A").expect("input");
    let recalled = read_until(&mut shell, "echo kept-entry", BUDGET);
    assert!(
        recalled.contains("echo kept-entry"),
        "the readable entry is still recalled: {recalled:?}"
    );
    shell.write_all(b"\x03exit\n").expect("input");
    let status = shell.wait().expect("the shell ends");
    assert!(
        status.is_success(),
        "a corrupt entry is not a failure: {status:?}"
    );
}

#[test]
fn should_warn_and_keep_running_when_history_cannot_be_written() {
    // §45.6: a flush that fails is a warning, once, and the commands keep running.
    let directory = scratch();
    let mut shell = session_in(&directory);
    let _ = read_until(&mut shell, PROMPT, BUDGET);
    shell.write_all(b"echo first-line\n").expect("input");
    let _ = read_until(&mut shell, "\nfirst-line\r\n", BUDGET);
    let _ = read_until(&mut shell, PROMPT, BUDGET);

    // The file can no longer be appended to: a directory now stands where it was.
    let file = history_file(&directory);
    std::fs::remove_file(&file).expect("the history file was written");
    std::fs::create_dir(&file).expect("a directory in its place");

    shell.write_all(b"echo second-line\n").expect("input");
    let second = read_until(&mut shell, "\nsecond-line\r\n", BUDGET);
    let second = second + &read_until(&mut shell, "warning:", BUDGET);
    let _ = read_until(&mut shell, PROMPT, BUDGET);
    shell.write_all(b"echo third-line\n").expect("input");
    let third = read_until(&mut shell, "\nthird-line\r\n", BUDGET);
    let third = third + &read_until(&mut shell, PROMPT, BUDGET);
    assert!(
        second.contains("second-line") && second.contains("warning:"),
        "§45.6: the failure is a warning and the command ran: {second:?}"
    );
    assert!(
        third.contains("third-line") && !third.contains("warning:"),
        "the warning is said once, not after every command: {third:?}"
    );
    shell.write_all(b"exit\n").expect("input");
    let status = shell.wait().expect("the shell ends");
    assert!(
        status.is_success(),
        "a history failure is not fatal: {status:?}"
    );
}

#[test]
fn should_leave_when_strict_durability_cannot_be_kept() {
    // §45.6's other half: a user who asked for durable history is not left typing into a session
    // that records nothing (ADR-1195).
    let directory = scratch();
    std::fs::create_dir_all(directory.path().join("ono")).expect("a configuration directory");
    std::fs::write(
        directory.path().join("ono/config.ono"),
        "set config history.strict_durability = true\n",
    )
    .expect("a configuration file");
    std::fs::create_dir_all(history_file(&directory)).expect("a directory where the file goes");

    let mut shell = session_in(&directory);
    let seen = read_until(&mut shell, "strict_durability", BUDGET);
    let status = shell.wait().expect("the shell ends");
    assert_eq!(
        status.code(),
        74,
        "the shell leaves with EX_IOERR when durable history cannot be kept: {seen:?}"
    );
    assert!(
        !seen.contains(PROMPT),
        "no prompt was offered for commands that would go unrecorded: {seen:?}"
    );
}

#[cfg(feature = "adapter")]
#[test]
fn should_keep_no_secret_in_any_field_of_a_history_entry() {
    // v0.7 §32.5 (ADR-1207): the reviewer's reproduction. The command text was redacted, and the
    // adapter plan beside it kept the token after expansion.
    let directory = scratch();
    let mut executor = Executor::detached();
    let home = directory.path().display().to_string();
    let command = Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", home.clone())
        .env("XDG_STATE_HOME", format!("{home}/state"))
        .env("XDG_CONFIG_HOME", format!("{home}/xdg"))
        .env("ONO_CONFIG_DIR", format!("{home}/ono"))
        .env("API_TOKEN", "hunter6")
        .current_dir(directory.path());
    let mut shell = executor
        .run_pty(&command, WindowSize::new(24, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    let _ = read_until(&mut shell, PROMPT, BUDGET);
    shell
        .write_all(b"ps -C --token=hunter5\nps -C $env.API_TOKEN\necho done-typing\n")
        .expect("input");
    let _ = read_until(&mut shell, "\ndone-typing\r\n", BUDGET);
    let _ = read_until(&mut shell, PROMPT, BUDGET);
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait().expect("the shell ends");
    let written = std::fs::read_to_string(history_file(&directory)).expect("history was written");
    assert!(
        written.contains("done-typing") && written.contains("\"plans\""),
        "the commands were recorded, an adapter plan among them: {written}"
    );
    for secret in ["hunter5", "hunter6"] {
        assert!(
            !written.contains(secret),
            "§32.5: {secret} is in no field of any entry: {written}"
        );
    }
}

#[test]
fn should_recall_the_sessions_own_lines_when_no_history_file_is_kept() {
    // v0.7 §16.4 (T-REV S15): previous/next recall is conventional history, available whether or
    // not a file keeps it — under `--no-config`, and when the file cannot be opened.
    for (arguments, damage) in [(&["--no-config"][..], false), (&[][..], true)] {
        let directory = scratch();
        if damage {
            std::fs::create_dir_all(history_file(&directory))
                .expect("a directory where the file goes");
        }
        let mut executor = Executor::detached();
        let home = directory.path().display().to_string();
        let command = Command::new(ono_testkit::ono_binary())
            .args(arguments.iter().copied())
            .env("TERM", "xterm")
            .env("NO_COLOR", "1")
            .env("HOME", home.clone())
            .env("XDG_STATE_HOME", format!("{home}/state"))
            .env("XDG_CONFIG_HOME", format!("{home}/xdg"))
            .env("ONO_CONFIG_DIR", format!("{home}/ono"))
            .current_dir(directory.path());
        let mut shell = executor
            .run_pty(&command, WindowSize::new(24, 120))
            .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
            .expect("a pseudo-terminal must be available");
        let _ = read_until(&mut shell, PROMPT, BUDGET);
        shell.write_all(b"echo recall-me\n").expect("input");
        let _ = read_until(&mut shell, "\nrecall-me\r\n", BUDGET);
        let _ = read_until(&mut shell, PROMPT, BUDGET);
        shell.write_all(b"\x1b[A").expect("input");
        let recalled = read_until(&mut shell, "> echo recall-me", BUDGET);
        assert!(
            recalled.contains("> echo recall-me"),
            "{arguments:?}, history file unusable: {damage}: Up recalls the line this session ran; \
             saw {recalled:?}"
        );
        shell.write_all(b"\x03exit\n").expect("input");
        let _ = shell.wait();
    }
}
