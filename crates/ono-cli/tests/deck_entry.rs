//! `ono deck` at a real pseudo-terminal: entry, exit, the normal default, the primary view, the
//! command surface and leaving (v0.8 §5, §6, §7, §9, §26, §39.1, §39.2, §39.6; ADR-1454 …
//! ADR-1457).
//!
//! Every test reads the screen through the screen model, which keeps the alternate screen apart
//! from the main one as a terminal does, so "the parent terminal is restored" is what a person
//! would see after the Deck ends.
#![cfg(feature = "deck")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;
#[path = "support/terminal.rs"]
mod terminal;

use std::path::Path;
use std::time::Duration;

use terminal::Terminal;

/// Three records a table shows as three rows.
const RECORDS: &str = "let records = [{name: \"alpha\", size: 1}, {name: \"beta\", size: 2}, \
                       {name: \"gamma\", size: 3}]; $records";

fn deck(home: &Path, rows: u16, columns: u16) -> Terminal {
    let mut terminal = Terminal::start(home, rows, columns, &["--no-config", "deck"], &[]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.alternate()
            && screen.text().contains("No result yet")),
        "`ono deck` must open the Deck on the alternate screen; the screen:\n{}",
        terminal.screen().text()
    );
    terminal
}

fn wait_text(terminal: &mut Terminal, needle: &str) {
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains(needle)),
        "the screen should show {needle:?}; it shows:\n{}",
        terminal.screen().text()
    );
}

#[test]
fn should_enter_and_leave_the_deck_restoring_the_terminal() {
    // §39.1: "alternate screen/input modes are entered and restored; the parent terminal remains
    // usable." The parent here is a POSIX shell that records the terminal's attributes before and
    // after, and prints a line once `ono deck` has ended.
    let home = ono_testkit::scratch();
    let ono = ono_testkit::ono_binary();
    let script = format!(
        "stty -g > before; '{}' --no-config deck; stty -g > after; echo PARENT-USABLE",
        ono.display()
    );
    let mut terminal = Terminal::start_program(
        home.path(),
        40,
        120,
        Path::new("/bin/sh"),
        &["-c", &script],
        &[],
    );
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.alternate()
            && screen.text().contains("No result yet")),
        "the Deck opens on the alternate screen:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
    wait_text(&mut terminal, "PARENT-USABLE");
    assert!(
        !terminal.screen().alternate(),
        "the main screen is back after the Deck"
    );
    let before = std::fs::read_to_string(home.path().join("before")).unwrap();
    let after = std::fs::read_to_string(home.path().join("after")).unwrap();
    assert_eq!(
        before, after,
        "the terminal's attributes are what they were before the Deck"
    );
    let raw = terminal.raw();
    for (on, off) in [
        ("\x1b[?1049h", "\x1b[?1049l"),
        ("\x1b[?2004h", "\x1b[?2004l"),
    ] {
        let last_on = raw.rfind(on).expect("the Deck switched the mode on");
        assert!(
            raw.rfind(off).is_some_and(|last_off| last_off > last_on),
            "{on:?} is switched off again before the parent continues"
        );
    }
}

#[test]
fn should_start_the_normal_shell_without_deck() {
    // §1.4, §5.3: the Deck is never the default; plain `ono` is the v0.7 Rich TTY shell.
    let home = ono_testkit::scratch();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["--no-config"], &[]);
    terminal.send("echo NORMAL-SHELL\r");
    wait_text(&mut terminal, "NORMAL-SHELL");
    assert!(
        !terminal.raw().contains("\x1b[?1049h"),
        "the normal shell never enters the alternate screen"
    );
    terminal.send("exit\r");
}

#[test]
fn should_show_a_new_result_as_the_primary_view() {
    // §7.1, §7.3, §38.2: the typed result is the primary view, with its result number, capture
    // time and context; a new command's result replaces it.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 120);
    terminal.send(&format!("{RECORDS}\r"));
    wait_text(&mut terminal, "3 results");
    let text = terminal.screen().text();
    assert!(
        text.contains("3 results"),
        "the header counts the values:\n{text}"
    );
    assert!(
        text.contains("captured"),
        "the header says when the data was captured:\n{text}"
    );
    assert!(
        text.contains("local"),
        "the header says where it ran:\n{text}"
    );
    terminal.send("let one = [{name: \"delta\", size: 4}]; $one\r");
    wait_text(&mut terminal, "1 result");
    assert!(
        !terminal.screen().text().contains("gamma"),
        "the new result replaces the old one in the primary view"
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_the_result_when_a_command_fails_to_parse() {
    // §9.5: "A diagnostic MUST not erase a useful previous result merely because the new command
    // failed to parse."
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 120);
    terminal.send(&format!("{RECORDS}\r"));
    wait_text(&mut terminal, "3 results");
    terminal.send("get process | where )\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| {
            let text = screen.text();
            text.contains("gamma") && (text.contains("error") || text.contains("expected"))
        }),
        "the parse error stands beside the kept result:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}

#[test]
fn should_continue_the_session_in_the_normal_shell_after_leaving() {
    // §5.4: leaving the Deck is not exiting the shell; the same session — its bindings — goes on.
    // History needs a configuration layer, so the Deck reads an empty file, not `--no-config`.
    let home = ono_testkit::scratch();
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("No result yet")),
        "the Deck opens"
    );
    terminal.send("let kept = \"SESSION-KEPT\"\r");
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        !screen.text().contains("Running")
    }));
    terminal.send("\x1bq");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| !screen.alternate()),
        "Alt-Q leaves the Deck for the main screen:\n{}",
        terminal.screen().text()
    );
    wait_text(&mut terminal, "left the Deck; this session goes on here");
    terminal.send("echo $kept\r");
    wait_text(&mut terminal, "SESSION-KEPT");
    // §5.4, ADR-1454 decision 6: the same history session — the commands of the Deck and of the
    // prompt after it carry one session id.
    let history_file = home.path().join("state/ono/history.jsonl");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |_| std::fs::read_to_string(
            &history_file
        )
        .is_ok_and(|text| text.contains("echo $kept"))),
        "the prompt's command is recorded"
    );
    let history = std::fs::read_to_string(&history_file).unwrap();
    let sessions: Vec<String> = history
        .lines()
        .filter_map(|line| {
            let at = line.find("\"session\":\"")? + "\"session\":\"".len();
            Some(line[at..].split('"').next()?.to_owned())
        })
        .collect();
    assert!(
        sessions.len() >= 2 && sessions.windows(2).all(|pair| pair[0] == pair[1]),
        "one history session across the Deck and the prompt after it: {sessions:?}\n{history}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_the_status_line_one_line_and_still() {
    // §26.2, §26.4: the status line is one line, says where commands run and does not change
    // while nothing changes.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 120);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .lines()
            .last()
            .is_some_and(|line| line.contains("F1 Help"))),
        "the last row is the status line:\n{}",
        terminal.screen().text()
    );
    let status = terminal
        .screen()
        .lines()
        .last()
        .cloned()
        .unwrap_or_default();
    assert!(
        status.contains("local"),
        "the status line names where commands run: {status:?}"
    );
    assert!(
        status.contains("F1 Help"),
        "the status line offers help: {status:?}"
    );
    // The first frames follow the prompt and the projected state as they arrive; once the Deck
    // is quiet, it stays quiet.
    terminal.settle(Duration::from_millis(1000));
    let mark = terminal.mark();
    terminal.settle(Duration::from_millis(1500));
    assert!(
        terminal.since(mark).is_empty(),
        "nothing is written while nothing changes: {:?}",
        terminal.since(mark)
    );
    terminal.send("exit\r");
}

#[test]
fn should_reflow_on_resize_keeping_state() {
    // §19.2, §39.6: wide → medium → narrow → wide keeps the draft, collapses and restores the
    // auxiliary, and leaves no stale cell.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    assert!(
        terminal.screen().text().contains("Current location"),
        "the context view stands beside the result on a wide terminal"
    );
    terminal.send(&format!("{RECORDS}\r"));
    wait_text(&mut terminal, "3 results");
    terminal.send("echo DRAFT-KEPT");
    wait_text(&mut terminal, "DRAFT-KEPT");
    terminal.resize(30, 90);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| !screen
            .text()
            .contains("Current location")
            && screen.text().contains("DRAFT-KEPT")
            && screen.text().contains("gamma")),
        "a medium terminal collapses the side view and keeps result and draft:\n{}",
        terminal.screen().text()
    );
    terminal.resize(40, 140);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("Current location")
            && screen.text().contains("DRAFT-KEPT")),
        "the side view comes back:\n{}",
        terminal.screen().text()
    );
    terminal.resize(12, 50);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("larger terminal")),
        "below the floor the Deck says so:\n{}",
        terminal.screen().text()
    );
    terminal.resize(40, 140);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("DRAFT-KEPT")
            && !screen.text().contains("larger terminal")),
        "and composes again when the terminal grows, draft intact:\n{}",
        terminal.screen().text()
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_keep_a_jobs_output_after_leaving_the_deck() {
    // §5.4, §17: a background job started in the Deck goes on after the Deck is left, and what it
    // writes then reaches the terminal, as a job's output does at the prompt.
    let home = ono_testkit::scratch();
    let script = home.path().join("late");
    std::fs::write(&script, "#!/bin/sh\nsleep 2\necho LATE-AFTER-LEAVING\n").unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut terminal = deck(home.path(), 40, 120);
    terminal.send("./late &\r");
    terminal.settle(Duration::from_millis(500));
    terminal.send("\x1bq");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| !screen.alternate()),
        "Alt-Q leaves the Deck"
    );
    wait_text(&mut terminal, "LATE-AFTER-LEAVING");
    terminal.send("exit\r");
}

#[test]
fn should_show_a_job_that_ended_while_nothing_ran() {
    // §8, §17: the jobs side view follows jobs that end while the person only reads, without a
    // command to refresh it.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("sleep 1 &\r");
    terminal.send("\x1bv\x1bv\x1bv");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("Jobs")
            && screen.text().contains("1 job")),
        "the jobs view shows the running job:\n{}",
        terminal.screen().text()
    );
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("done (")),
        "the job's end shows without a command:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_help_and_the_way_out_in_a_narrow_status_line() {
    // The order's §3.1, §3.3: at 80 columns the status line keeps the hints for help and for
    // leaving, where all four do not fit.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 24, 80);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .lines()
            .last()
            .is_some_and(
                |line| line.contains("F1 Help") && line.contains("F10 Leave Deck")
            )),
        "the last row keeps help and leave:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}
