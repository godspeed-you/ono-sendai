//! Live views bound to the executions that produce them, at a real pseudo-terminal (v0.9 §4.2,
//! §5.5–§5.7, §6.1, §6.2, §11, §21, §36.12–§36.14, §37.6; ADR-1471).
//!
//! What a test can see from outside the binary is what the person sees — the Deck's screen — and
//! what the operating system knows about the shell: its threads (a background job runs on a thread
//! named `ono-job-N`, ADR-0952), its descriptors and its history file. A re-executed watch would be
//! a second `ono-job` thread or a second history entry; a leaked one would be a thread or a
//! descriptor left behind after the job is gone.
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

use std::time::{Duration, Instant};

use deck_support::{deck_with_history as deck, recorded, wait};
use terminal::Terminal;

const F2: &str = "\x1bOQ";
const ENTER: &str = "\r";
const ESC: &str = "\x1b";
const BACK_TO_COMMAND: &str = "\x07";
const NEXT_FOCUS: &str = "\x1bo";

/// The threads of the shell that run a background job's line.
fn job_threads(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .map(|tasks| {
            tasks
                .filter_map(Result::ok)
                .filter(|task| {
                    std::fs::read_to_string(task.path().join("comm"))
                        .is_ok_and(|name| name.starts_with("ono-job-"))
                })
                .count()
        })
        .unwrap_or(0)
}

/// Waits until the shell runs `count` job threads.
fn wait_threads(pid: u32, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while job_threads(pid) != count && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        job_threads(pid),
        count,
        "the shell runs {count} job threads"
    );
}

/// The number `N` of the first `job #N` the screen shows.
fn job_number(text: &str) -> u32 {
    let at = text.find("job #").expect("the screen names a job");
    text[at + 5..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .expect("a job number")
}

/// Shows the jobs side view: F2 until its title is on the screen.
fn show_jobs(terminal: &mut Terminal) {
    for _ in 0..6 {
        if terminal.screen().text().contains("Jobs") {
            return;
        }
        terminal.send(F2);
        terminal.settle(Duration::from_millis(150));
    }
    wait(
        terminal,
        |text| text.contains("Jobs"),
        "the jobs view opens",
    );
}

#[test]
fn should_show_a_backgrounded_watch_as_the_primary_view() {
    // §11.4, §35.1, §44.1 step 2: a live line backgrounded in the Deck is its primary view, bound
    // to the job — and the command line is free meanwhile.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("watch process --every 200ms &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("job #") && text.contains("LIVE"),
        "the backgrounded watch is the primary view, named by its job",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("Ctrl-C stops it"),
        "a background job is not the foreground command:\n{text}"
    );
    assert!(
        !text.contains("Running"),
        "the command line is free while the job runs:\n{text}"
    );
    let number = job_number(&text);
    terminal.send(&format!("kill %{number}\r"));
    terminal.send("exit\r");
}

#[test]
fn should_never_show_a_backgrounded_static_line_as_live() {
    // §6.1, §6.2: liveness comes from the execution, never from the line being backgrounded.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("get process | take 2 &\r");
    terminal.settle(Duration::from_millis(1500));
    show_jobs(&mut terminal);
    terminal.settle(Duration::from_millis(1500));
    let text = terminal.screen().text();
    assert!(
        !text.contains("Live view"),
        "a static line backgrounded is not a live view:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again() {
    // The L2 gate (§40) and §36.12, §36.13, §44.1: one background watch is mounted, replaced by a
    // static result, reopened from the jobs view and cancelled — the job keeps its number, nothing
    // runs it again, and nothing stays behind.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    let pid = terminal.pid();
    terminal.send("watch process --every 200ms &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("job #"),
        "the watch is mounted",
    );
    let number = job_number(&terminal.screen().text());
    wait_threads(pid, 1);

    // Replaced: a static result becomes the primary view; the job runs on.
    terminal.send("get process | take 1\r");
    wait(
        &mut terminal,
        |text| text.contains("1 result") && !text.contains("Live view"),
        "the static result replaces the live view",
    );
    let entries = recorded(home.path(), 2);
    show_jobs(&mut terminal);
    wait(
        &mut terminal,
        |text| text.contains(&format!("#{number} watch process")),
        "the jobs view lists the background watch",
    );

    // Reopened: the same job, not a new execution.
    terminal.send(NEXT_FOCUS);
    terminal.send(NEXT_FOCUS);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains(&format!("job #{number}")),
        "Enter on the job reopens its live view",
    );
    terminal.settle(Duration::from_millis(600));
    assert_eq!(job_threads(pid), 1, "reopening started no second execution");
    assert_eq!(
        deck_support::history_entries(home.path()),
        entries,
        "reopening ran no command"
    );

    // Cancelled by the existing job control: the view stops claiming live, the job's thread ends.
    terminal.send(BACK_TO_COMMAND);
    terminal.send(&format!("kill %{number}\r"));
    wait(
        &mut terminal,
        |text| text.contains("CANCELLED") || !text.contains("LIVE"),
        "the cancelled job's view stops claiming live",
    );
    wait_threads(pid, 0);
    terminal.send(ESC);
    terminal.send("exit\r");
}

#[test]
fn should_keep_a_foreground_watch_in_the_foreground() {
    // §11.1–§11.3: a foreground watch stays the foreground command — the Deck never backgrounds
    // it, says how to stop it, and Ctrl-C ends it by the existing rules; `fg` of a live job binds
    // the job's own state in the foreground the same way (ADR-1471 decision 1).
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    let pid = terminal.pid();
    terminal.send("watch process --every 200ms\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("foreground command · Ctrl-C stops it"),
        "a foreground watch says it holds the foreground",
    );
    assert_eq!(job_threads(pid), 0, "the Deck did not make it a job");
    terminal.send("\x03");
    wait(
        &mut terminal,
        |text| text.contains("CANCELLED") && !text.contains("Ctrl-C stops it"),
        "Ctrl-C cancels it",
    );

    terminal.send("watch process --every 200ms &\r");
    wait(
        &mut terminal,
        |text| text.contains("job #") && text.contains("LIVE"),
        "the background watch is shown",
    );
    let number = job_number(&terminal.screen().text());
    terminal.send(&format!("fg %{number}\r"));
    wait(
        &mut terminal,
        |text| {
            text.contains(&format!(
                "job #{number} in the foreground · Ctrl-C stops it"
            ))
        },
        "`fg` shows the job's own live state in the foreground",
    );
    assert_eq!(job_threads(pid), 1, "`fg` ran nothing again");
    terminal.send("\x03");
    wait_threads(pid, 0);
    terminal.send("exit\r");
}
