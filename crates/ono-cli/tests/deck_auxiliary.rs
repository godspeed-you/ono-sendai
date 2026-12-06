//! The Deck's auxiliary views and history reuse at a real pseudo-terminal (v0.8 §7.2, §7.5, §8,
//! §12, §22.4, §39.3, §39.5; ADR-1456, ADR-1457).
//!
//! A command that would be re-executed leaves a trace a test can count: `./mark` appends a line to
//! `marks` every time it runs and prints two JSON records. Whatever the Deck does with the result
//! afterwards — browse, reopen, switch views — the number of marks and of history entries says
//! whether anything ran.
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

use deck_support::{history_entries, marks, recorded, wait};
use terminal::Terminal;

const F2: &str = "\x1bOQ";
const ENTER: &str = "\r";
const DOWN: &str = "\x1b[B";
const ESC: &str = "\x1b";

fn fixture(home: &Path) {
    let script = home.join("mark");
    std::fs::write(
        &script,
        "#!/bin/sh\necho ran >> \"$HOME/marks\"\necho '[{\"n\": 1, \"word\": \"one\"}, {\"n\": 2, \"word\": \"two\"}]'\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

fn deck(home: &Path, rows: u16, columns: u16) -> Terminal {
    deck_support::deck_with_history(home, rows, columns)
}

fn run(terminal: &mut Terminal, line: &str, shown: &str) {
    terminal.send(line);
    terminal.send(ENTER);
    wait(
        terminal,
        |text| text.contains(shown),
        &format!("`{line}` shows {shown:?}"),
    );
}

#[test]
fn should_reopen_a_retained_result_without_running_anything() {
    // §39.3, §44.5 gate: "Execute a command producing a retained result, browse history, reopen
    // the result. Assert that no command re-execution occurs."
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 40, 140);
    run(&mut terminal, "./mark | from json", "2 results");
    run(&mut terminal, "let other = [{x: 7}]; $other", "1 result");
    assert_eq!(marks(home.path()), 1);
    let entries = recorded(home.path(), 2);
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "F2 shows the history",
    );
    terminal.send("\x1bo");
    terminal.send("\x1bo");
    terminal.send(DOWN);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("Historical result") && text.contains("two"),
        "Enter on the older entry reopens its retained result",
    );
    // §12.4: the header says when, where and on which host the command ran, from history.
    let text = terminal.screen().text();
    assert!(
        text.lines().any(|line| {
            line.contains("executed 20") && line.contains("local") && line.contains("cwd ")
        }),
        "the reopened result names its execution context:\n{text}"
    );
    assert_eq!(marks(home.path()), 1, "reopening ran nothing");
    assert_eq!(
        history_entries(home.path()),
        entries,
        "browsing wrote no history entry"
    );
    terminal.send(ESC);
    terminal.send("exit\r");
}

#[test]
fn should_switch_auxiliary_views_without_effect() {
    // §8.7, §39.5: switching context → history → help → jobs repeatedly changes no context and
    // keeps memory bounded.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 40, 140);
    run(&mut terminal, "./mark | from json", "2 results");
    let entries = recorded(home.path(), 1);
    let pid = terminal.pid();
    let resident = || -> u64 {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find(|line| line.starts_with("VmRSS:"))
                    .and_then(|line| line.split_whitespace().nth(1)?.parse().ok())
            })
            .unwrap_or(0)
    };
    for _ in 0..12 {
        terminal.send(F2);
    }
    terminal.settle(Duration::from_millis(500));
    let before = resident();
    for _ in 0..300 {
        terminal.send(F2);
    }
    terminal.settle(Duration::from_millis(800));
    let after = resident();
    assert!(
        after < before + 8 * 1024,
        "three hundred switches grow resident memory by less than 8 MiB: {before} kB → {after} kB"
    );
    assert_eq!(marks(home.path()), 1, "switching views ran nothing");
    assert_eq!(
        history_entries(home.path()),
        entries,
        "switching views wrote no history"
    );
    terminal.send("exit\r");
}

#[test]
fn should_leave_the_temporal_context_alone_while_browsing() {
    // §11.2, §22.4: highlighting an old history entry is not entering a historical time.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 40, 140);
    run(&mut terminal, "./mark | from json", "2 results");
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the history view",
    );
    terminal.send("\x1bo\x1bo");
    terminal.send(DOWN);
    terminal.send(ENTER);
    terminal.send("\x07");
    terminal.send(F2);
    terminal.send(F2);
    terminal.send(F2);
    terminal.send(F2);
    terminal.send(F2);
    // The view is read once its Time row has a value: a frame read half drawn has the label and
    // not yet the value, and the value — `now` or an instant — is what the test judges.
    wait(
        &mut terminal,
        |text| {
            text.contains("Current location")
                && text.lines().any(|line| {
                    line.split("│Time")
                        .nth(1)
                        .is_some_and(|value| !value.trim().is_empty())
                })
        },
        "back to the context view, its Time row drawn",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("Time       now"),
        "the session's time is still now:\n{text}"
    );
    assert!(
        !text.contains("[PAST]"),
        "the prompt shows no past:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_show_an_expired_result_without_a_provider_call() {
    // §7.5, §46.13: an expired reference shows as unavailable and is never rerun.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 40, 140);
    run(&mut terminal, "./mark | from json", "2 results");
    terminal.send("set config limits.history_result_age_ms = 1\r");
    terminal.settle(Duration::from_millis(800));
    std::thread::sleep(Duration::from_millis(50));
    run(&mut terminal, "let other = [{x: 7}]; $other", "1 result");
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the history view",
    );
    terminal.send("\x1bo\x1bo");
    terminal.send(DOWN);
    terminal.send(DOWN);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("expired"),
        "the old result says it expired",
    );
    assert_eq!(marks(home.path()), 1, "an expired result is not rerun");
    terminal.send("\x07exit\r");
}

#[test]
fn should_show_history_under_its_own_retention_rules() {
    // §8.3, §12.5: the history view shows what history recorded — a secret-named variable's value
    // redacted there is redacted here too.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 40, 140);
    // `echo` is a program: it prints on the terminal's own screen, and the Deck waits for a key
    // before it covers that screen again (ADR-1459).
    run(
        &mut terminal,
        "let API_TOKEN = \"hunter2x\"; echo $API_TOKEN",
        "press any key",
    );
    terminal.send(" ");
    wait(
        &mut terminal,
        |text| text.contains("ran in the terminal"),
        "back in the Deck",
    );
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the history view",
    );
    let text = terminal.screen().text();
    let history = std::fs::read_to_string(home.path().join("state/ono/history.jsonl")).unwrap();
    assert_eq!(
        history.contains("hunter2x"),
        text.contains("hunter2x"),
        "the history view shows a secret exactly when history kept it:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_show_help_for_the_command_being_typed() {
    // §8.4, the order's mockup A: help names the command under the cursor — the pipeline stage
    // being typed, with its target noun — not the first word of the line.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 40, 140);
    terminal.send("get process | where name == ");
    terminal.send("\x1bOP");
    wait(
        &mut terminal,
        |text| text.contains("where  —  Filter a stream"),
        "F1 in the second stage shows `where`",
    );
    terminal.send("\x15get process");
    terminal.send("\x1bOP");
    wait(
        &mut terminal,
        |text| text.contains("get process  —  Enumerate"),
        "F1 on `get process` shows the command with its noun",
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_show_the_side_view_on_a_narrow_terminal_without_taking_the_keys() {
    // §6.3, §8.7, §10.2: below the side-by-side width the status line says the side view is there
    // and F2 shows it; F2 shows the view it names first, then the next one, and the command line
    // keeps the keys, so what is typed next is a command.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 24, 80);
    run(&mut terminal, "./mark | from json", "2 results");
    assert!(
        terminal
            .screen()
            .text()
            .contains("side: context (F2 shows it)")
    );
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| {
            text.contains("Current location")
                && text
                    .lines()
                    .any(|line| line.starts_with("── Command [focus]"))
        },
        "F2 shows the context it named, and the command line keeps the focus",
    );
    terminal.send("echo typed-after-f2");
    wait(
        &mut terminal,
        |text| text.contains("> echo typed-after-f2"),
        "what is typed goes to the command line",
    );
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the next F2 shows the next side view",
    );
    terminal.send(ESC);
    wait(
        &mut terminal,
        |text| text.contains("2 results") && !text.contains("Command history"),
        "Esc puts the result back in front",
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_keep_the_keys_in_view_however_long_the_help() {
    // The order's §3.2: help, navigation and the way out stay visible — a help page longer than
    // the side view is cut above the key list, and says where the whole page is.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = deck(home.path(), 30, 140);
    terminal.send("get");
    terminal.send("\x1bOP");
    wait(
        &mut terminal,
        |text| {
            text.contains("get  —  Obtain")
                && text.contains("the whole page")
                && text.contains("leave the Deck")
        },
        "the long `get` page is cut and the keys are still shown",
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_keep_a_reopened_result_when_a_job_prints_later() {
    // §34.3: output a background job writes after an older result was reopened from history does
    // not replace it.
    let home = ono_testkit::scratch();
    fixture(home.path());
    std::fs::write(
        home.path().join("late"),
        "#!/bin/sh\nsleep 4\necho LATE-JOB-TEXT\n",
    )
    .unwrap();
    std::fs::set_permissions(
        home.path().join("late"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    let mut terminal = deck(home.path(), 40, 140);
    run(&mut terminal, "./mark | from json", "2 results");
    terminal.send("./late &\r");
    terminal.send(F2);
    wait(
        &mut terminal,
        |text| text.contains("Command history"),
        "the history view",
    );
    for _ in 0..3 {
        if terminal.screen().text().contains("Command history [focus]") {
            break;
        }
        terminal.send("\x1bo");
        terminal.settle(Duration::from_millis(300));
    }
    wait(
        &mut terminal,
        |text| text.contains("Command history [focus]"),
        "the history view has the focus",
    );
    terminal.send(DOWN);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("Historical result"),
        "the older result is reopened",
    );
    terminal.settle(Duration::from_millis(3000));
    let text = terminal.screen().text();
    assert!(
        text.contains("Historical result") && !text.contains("LATE-JOB-TEXT"),
        "the reopened result stays the primary view:\n{text}"
    );
    terminal.send("\x07exit\r");
}
