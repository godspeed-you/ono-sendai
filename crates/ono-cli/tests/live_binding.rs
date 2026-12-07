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

use std::path::Path;
use std::time::{Duration, Instant};

use deck_support::{deck_with_history as deck, job_threads, recorded, wait};
use terminal::Terminal;

const F2: &str = "\x1bOQ";
const ENTER: &str = "\r";
const ESC: &str = "\x1b";
const BACK_TO_COMMAND: &str = "\x07";
const NEXT_FOCUS: &str = "\x1bo";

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
    // The line that backgrounds the watch runs for a moment itself — the status line says so and
    // how to stop it — and the view may be mounted before it returns. Once it has, the status line
    // counts the job, and then nothing may say a command holds the command line.
    wait(
        &mut terminal,
        |text| {
            text.contains("Live view")
                && text.contains("job #")
                && text.contains("LIVE")
                && text.contains("1 job")
        },
        "the backgrounded watch is the primary view, named by its job, and the line has returned",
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
fn should_not_call_a_job_live_when_fg_brings_it_back_and_it_is_not() {
    // §6.1, ADR-1472: `fg` of a job whose line is finite — a count of what a step at a time produced — is the v0.8
    // foreground wait, not a live view that waits for values that never come as updates.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("get process | each { sleep 0.3 } | count &\r");
    terminal.settle(Duration::from_millis(1000));
    terminal.send("fg %1\r");
    terminal.settle(Duration::from_millis(2000));
    let text = terminal.screen().text();
    assert!(
        !text.contains("Live view") && !text.contains("LIVE"),
        "a job that is not live is not shown as live:\n{text}"
    );
    terminal.send("\x03");
    terminal.settle(Duration::from_millis(500));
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
        |text| text.contains(&format!("#{number} running · live watch process")),
        "the jobs view lists the background watch as running and live",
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

#[test]
fn should_say_that_earlier_display_history_is_gone_after_a_reopen() {
    // §11.7, §22.6: a view that is no longer shown lets its display buffer go; reopened, the view
    // starts from what arrives now and says that earlier records were not kept for display.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("log.txt"), "").unwrap();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("LIVE"),
        "the follower is shown",
    );
    std::fs::write(home.path().join("log.txt"), "first 1\nfirst 2\n").unwrap();
    wait(
        &mut terminal,
        |text| text.contains("first 2"),
        "the first records arrive",
    );
    terminal.send("get process | take 1\r");
    wait(
        &mut terminal,
        |text| text.contains("1 result"),
        "a static result replaces it",
    );
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.path().join("log.txt"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"while hidden 3\n").unwrap();
    show_jobs(&mut terminal);
    terminal.send(NEXT_FOCUS);
    terminal.send(NEXT_FOCUS);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("earlier records of the job were not kept for display"),
        "the reopened view says its earlier display history is gone",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("first 1"),
        "nothing from before is shown as if kept:\n{text}"
    );
    std::io::Write::write_all(&mut file, b"after reopen 4\n").unwrap();
    wait(
        &mut terminal,
        |text| text.contains("after reopen 4"),
        "new records arrive",
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_keep_a_static_result_unchanged_while_the_system_changes() {
    // §6.2, §14.10, §36.14: a static result mounted for a while, while the system it describes
    // changes, stays what it was when it was captured — and says when that was.
    let home = ono_testkit::scratch();
    let watched = home.path().join("dir");
    std::fs::create_dir_all(&watched).unwrap();
    std::fs::write(watched.join("before.txt"), "x").unwrap();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send(&format!("get file {}/*\r", watched.display()));
    wait(
        &mut terminal,
        |text| text.contains("before.txt") && text.contains("captured"),
        "the static result is shown with the time it was captured",
    );
    let shown = terminal.screen().text();
    assert!(
        shown.contains("captured"),
        "it says when it was captured:\n{shown}"
    );
    std::fs::write(watched.join("after.txt"), "y").unwrap();
    terminal.settle(Duration::from_millis(3_000));
    let text = terminal.screen().text();
    assert!(!text.contains("after.txt"), "nothing refreshed it:\n{text}");
    assert!(
        !text.contains("Live view"),
        "a static result is never a live view:\n{text}"
    );
    terminal.send("exit\r");
}

/// The records of a jsonl file with the clock taken out: the semantic values, in their order.
fn semantic_lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
            for clock in ["at", "accessed", "modified", "changed", "created"] {
                strip(&mut value, clock);
            }
            value.to_string()
        })
        .collect()
}

fn strip(value: &mut serde_json::Value, field: &str) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove(field);
            for inner in map.values_mut() {
                strip(inner, field);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|item| strip(item, field)),
        _ => {}
    }
}

#[test]
fn should_carry_the_same_values_in_every_presentation() {
    // §2 invariant 25, §36.2, §45.2: the same deterministic watch — three files watched — carries
    // the same values in the same order whether it runs in the Deck, at the normal prompt or
    // without a terminal; only presentation differs.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(watched.join(name), name).unwrap();
    }
    let line = |out: &str| {
        format!(
            "watch file {} | take 3 | to jsonl > {}",
            watched.display(),
            home.path().join(out).display()
        )
    };

    let piped = support::ono_at_home(&home, &line("piped.jsonl"));
    piped.assert_success();

    let mut prompt = Terminal::start(home.path(), 30, 120, &["--no-config"], &[]);
    wait(&mut prompt, |text| text.contains('>'), "the normal prompt");
    // A line typed while the shell still probes its terminal can be read as the probe's answer;
    // an empty line answered with a new prompt shows the editor reads keys.
    let mark = prompt.mark();
    prompt.send("\r");
    assert!(
        prompt.wait_for_prompt_after(mark, Duration::from_secs(20), |_| true),
        "the prompt answers a line"
    );
    prompt.send(&format!("{}\r", line("prompt.jsonl")));
    wait_file(&mut prompt, &home.path().join("prompt.jsonl"), 3);
    prompt.send("exit\r");

    let mut terminal = deck(home.path(), 30, 140);
    terminal.settle(Duration::from_millis(500));
    terminal.send(&format!("{}\r", line("deck.jsonl")));
    wait_file(&mut terminal, &home.path().join("deck.jsonl"), 3);
    terminal.send("exit\r");

    let reference = semantic_lines(&home.path().join("piped.jsonl"));
    assert_eq!(reference.len(), 3, "three snapshot events: {reference:?}");
    assert_eq!(semantic_lines(&home.path().join("prompt.jsonl")), reference);
    assert_eq!(semantic_lines(&home.path().join("deck.jsonl")), reference);
}

/// Waits until `path` holds `lines` lines, reading the terminal meanwhile: the shell's questions
/// to its terminal are answered only while it is read.
fn wait_file(terminal: &mut Terminal, path: &Path, lines: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while std::fs::read_to_string(path).map_or(0, |text| text.lines().count()) < lines {
        assert!(
            Instant::now() < deadline,
            "{} holds {lines} lines; the screen:\n{}",
            path.display(),
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(50));
    }
}

/// The shell's open descriptors.
fn descriptors(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/fd")).map_or(0, Iterator::count)
}

#[test]
fn should_reopen_a_live_job_a_thousand_times_without_growing() {
    // §30.5, §37.6: a running live job's view closed and reopened a thousand times — by opening a
    // retained result in its place and the job again, neither of which runs anything — adds no
    // execution, no thread and no descriptor.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    let pid = terminal.pid();
    terminal.send("get process | take 1\r");
    wait(
        &mut terminal,
        |text| text.contains("1 result"),
        "a retained result to open",
    );
    terminal.send("watch process --every 500ms &\r");
    wait(
        &mut terminal,
        |text| text.contains("LIVE"),
        "the watch is shown",
    );
    // Side views cycle context → history → help → jobs → provenance → none.
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the history view",
    );
    terminal.send(NEXT_FOCUS);
    terminal.send(NEXT_FOCUS);
    terminal.send("\x1b[B");
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("Historical result"),
        "the retained result is opened over the live view",
    );
    terminal.settle(Duration::from_millis(500));
    let (threads, files) = (job_threads(pid), descriptors(pid));
    let entries = deck_support::history_entries(home.path());
    for round in 0..1_000 {
        // The jobs view reopens the job's live view: bound again.
        terminal.send(BACK_TO_COMMAND);
        terminal.send(F2);
        terminal.send(F2);
        terminal.send(NEXT_FOCUS);
        terminal.send(NEXT_FOCUS);
        terminal.send(ENTER);
        wait(
            &mut terminal,
            |text| text.contains("Live view"),
            &format!("round {round}: the job's live view is shown again"),
        );
        // The history view opens the retained result in its place: the live view is closed.
        terminal.send(BACK_TO_COMMAND);
        terminal.send(F2);
        terminal.send(F2);
        terminal.send(F2);
        terminal.send(F2);
        terminal.send(NEXT_FOCUS);
        terminal.send(NEXT_FOCUS);
        terminal.send(ENTER);
        wait(
            &mut terminal,
            |text| text.contains("Historical result"),
            &format!("round {round}: the retained result is shown again"),
        );
    }
    terminal.settle(Duration::from_millis(800));
    assert_eq!(job_threads(pid), threads, "no execution was added");
    assert!(
        descriptors(pid) <= files + 2,
        "no descriptor stayed behind: {} against {files}",
        descriptors(pid)
    );
    assert_eq!(
        deck_support::history_entries(home.path()),
        entries,
        "reopening ran no command"
    );
    terminal.send(BACK_TO_COMMAND);
    terminal.send("kill %2\r");
    terminal.send("exit\r");
}
