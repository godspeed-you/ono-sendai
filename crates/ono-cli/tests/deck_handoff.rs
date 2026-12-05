//! Foreground programs and job control under the Deck, at a real pseudo-terminal (v0.8 §16, §17,
//! §28.3, §34.5, §39.11, §39.12, §40.5, §44.7; ADR-1455, ADR-1459).
//!
//! The fixtures are shell scripts that do what terminal programs do — switch the alternate screen,
//! change the line discipline, print, stop themselves — and record the terminal attributes they were
//! handed (`stty -g`), so "the terminal state matches the expected state" is read from the program's
//! side of every handoff.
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

use deck_support::script;
use terminal::Terminal;

/// A program like `vim` or `top`: alternate screen, raw-ish input, a frame, everything restored.
fn tui(home: &Path) {
    script(
        home,
        "tui",
        "stty -g >> \"$HOME/handed\"\nprintf '\\033[?1049h'\nstty -icanon -echo\nprintf 'TUI-FRAME'\nstty icanon echo\nprintf '\\033[?1049l'",
    );
}

/// The Deck started by a shell that first records the terminal's attributes.
fn deck_under_sh(home: &Path) -> Terminal {
    let ono = ono_testkit::ono_binary();
    let command = format!(
        "stty -g > original; exec '{}' --no-config deck",
        ono.display()
    );
    let mut terminal =
        Terminal::start_program(home, 40, 120, Path::new("/bin/sh"), &["-c", &command], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal
}

fn wait(terminal: &mut Terminal, ready: impl Fn(&str) -> bool, what: &str) {
    assert!(
        terminal.wait_for(Duration::from_secs(30), |screen| ready(&screen.text())),
        "{what}; the screen:\n{}",
        terminal.screen().text()
    );
}

#[test]
fn should_survive_a_hundred_handoffs() {
    // §40.5: "Repeat external terminal handoff 100 times with a fixture that changes termios/
    // alternate screen. Assert terminal state matches expected state after each return."
    let home = ono_testkit::scratch();
    tui(home.path());
    let mut terminal = deck_under_sh(home.path());
    for round in 1..=100 {
        let mark = terminal.mark();
        terminal.send("./tui\r");
        assert!(
            terminal.wait_for(Duration::from_secs(30), |screen| screen.alternate()
                && screen.text().contains("tui ran in the terminal")),
            "round {round}: the Deck is back on its screen:\n{}",
            terminal.screen().text()
        );
        assert!(
            terminal.since(mark).contains("TUI-FRAME"),
            "round {round}: the program ran"
        );
        // The next round must see a fresh "ran" line, so the primary view is replaced first.
        terminal.send("let r = [{round: 1}]; $r\r");
        wait(
            &mut terminal,
            |text| text.contains("1 result"),
            "a result in between",
        );
    }
    let original = std::fs::read_to_string(home.path().join("original")).unwrap();
    let handed = std::fs::read_to_string(home.path().join("handed")).unwrap();
    let handed: Vec<&str> = handed.lines().collect();
    assert_eq!(handed.len(), 100, "the program ran a hundred times");
    for (round, attributes) in handed.iter().enumerate() {
        assert_eq!(
            *attributes,
            original.trim(),
            "round {}: the program was handed the terminal as the shell left it",
            round + 1
        );
    }
    terminal.send("exit\r");
}

#[test]
fn should_write_nothing_while_a_child_owns_the_terminal() {
    // §34.5: "Once terminal handoff starts, no Deck writer may emit terminal-control output until
    // ownership is reacquired."
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "slow",
        "printf 'CHILD-START'\nsleep 1\nprintf 'CHILD-END'",
    );
    let mut terminal = deck_under_sh(home.path());
    terminal.send("./slow\r");
    wait(
        &mut terminal,
        |text| text.contains("CHILD-END") || text.contains("slow ran"),
        "the program ran",
    );
    let raw = terminal.raw();
    let start = raw
        .find("CHILD-START")
        .expect("the program printed its start");
    let end = raw.find("CHILD-END").expect("the program printed its end");
    let between = &raw[start + "CHILD-START".len()..end];
    assert!(
        !between.contains('\x1b'),
        "the Deck wrote while the program had the terminal: {between:?}"
    );
    // It printed on the main screen, so the Deck waits for a key before it covers it (ADR-1459).
    wait(
        &mut terminal,
        |text| text.contains("press any key"),
        "the Deck waits for a key",
    );
    terminal.send(" ");
    wait(
        &mut terminal,
        |text| text.contains("slow ran in the terminal"),
        "back in the Deck",
    );
    terminal.send("exit\r");
}

#[test]
fn should_claim_no_result_for_terminal_output() {
    // §16.4, §28.4: the primary view says the program ran in the terminal; history records its
    // command, status and duration and no result.
    let home = ono_testkit::scratch();
    tui(home.path());
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("./tui\r");
    wait(
        &mut terminal,
        |text| text.contains("tui ran in the terminal · exit 0"),
        "the primary view says so",
    );
    assert!(
        !terminal.screen().text().contains("F4, Alt-S shows it"),
        "a program that restored the screen it found left nothing for F4 to show:\n{}",
        terminal.screen().text()
    );
    let history = std::fs::read_to_string(home.path().join("state/ono/history.jsonl")).unwrap();
    let last = history.lines().last().unwrap();
    assert!(last.contains("./tui"), "history has the command: {last}");
    assert!(
        !last.contains("result_ref"),
        "history claims no result for it: {last}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_take_the_terminal_back_from_a_stopped_child() {
    // §17.5: a stopped child returns the terminal before the Deck redraws; `fg` hands it over
    // again.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "stopper",
        "printf '\\033[?1049h'\nprintf 'STOPPER-ONE'\nkill -STOP $$\nprintf 'STOPPER-TWO'\nprintf '\\033[?1049l'",
    );
    let mut terminal = deck_under_sh(home.path());
    terminal.send("./stopper\r");
    assert!(
        terminal.wait_for(Duration::from_secs(30), |screen| screen.alternate()
            && screen.text().contains("Command")
            && screen.text().contains("1 job ")),
        "the stopped program is a job and the Deck has the terminal again:\n{}",
        terminal.screen().text()
    );
    // It says the program is stopped and how to bring it back — not an exit status.
    wait(
        &mut terminal,
        |text| {
            text.contains("stopper is stopped · `fg` brings it back") && !text.contains("exit 148")
        },
        "the note says the program is stopped",
    );
    let mark = terminal.mark();
    terminal.send("fg\r");
    // The fixture stopped without leaving its alternate screen, so after `fg` it prints on the
    // terminal's main screen — and the Deck waits for a key before it covers that (ADR-1459).
    wait(
        &mut terminal,
        |text| text.contains("press any key"),
        "the Deck waits after the job ends",
    );
    terminal.send(" ");
    assert!(
        terminal.wait_for(Duration::from_secs(30), |screen| screen
            .text()
            .contains("0 jobs")
            && screen.alternate()),
        "fg hands the terminal over and the Deck takes it back when the job ends:\n{}",
        terminal.screen().text()
    );
    assert!(
        terminal.since(mark).contains("STOPPER-TWO"),
        "the job continued in the terminal"
    );
    terminal.send("exit\r");
}

#[test]
fn should_suspend_and_resume_keeping_the_draft() {
    // §17.3, §39.12: stopped and continued from outside, the Deck puts its modes back, redraws in
    // full and keeps the draft.
    let home = ono_testkit::scratch();
    let mut terminal = deck_under_sh(home.path());
    terminal.send("echo DRAFT-SURVIVES");
    wait(
        &mut terminal,
        |text| text.contains("DRAFT-SURVIVES"),
        "the draft is shown",
    );
    let pid = nix::unistd::Pid::from_raw(i32::try_from(terminal.pid()).unwrap());
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGSTOP).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mark = terminal.mark();
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGCONT).unwrap();
    assert!(
        terminal.wait_for(Duration::from_secs(20), |_| true) && {
            terminal.settle(Duration::from_millis(800));
            terminal.since(mark).contains("\x1b[2J")
        },
        "a continued Deck draws the whole screen again: {:?}",
        terminal.since(mark)
    );
    assert!(
        terminal.screen().text().contains("DRAFT-SURVIVES"),
        "the draft is kept"
    );
    assert!(terminal.screen().alternate(), "the Deck is on its screen");
    terminal.send("\x15exit\r");
}

#[test]
fn should_leak_no_descriptor_of_the_deck_into_a_program() {
    // §17.4, §32.6: a program the Deck starts inherits nothing of the Deck's own — not the
    // capture pipes, not the saved terminal — whether it has the terminal or runs in the
    // background. The yardstick is the same program started by the normal shell: the Deck adds
    // no descriptor to what it inherits (two older inherited descriptors are on the state board).
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "fds",
        // `ls` reads the shell's table from a child, so no redirection of the shell's own
        // streams adds a descriptor to what is listed.
        "ls -l /proc/$$/fd | awk '$9 ~ /^[0-9]+$/ && $9 > 2 { print $11 }' > \"$HOME/$1\"",
    );
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    // What a program inherits, by kind: a pipe, a terminal (each test has its own), a file.
    let kinds = |place: &str| -> Vec<String> {
        let listed = std::fs::read_to_string(home.path().join(place)).unwrap_or_default();
        let mut kinds: Vec<String> = listed
            .lines()
            .filter(|line| !line.ends_with("/fds"))
            .map(|line| {
                if line.starts_with("pipe:") {
                    "pipe".to_owned()
                } else if line.starts_with("/dev/pts/") {
                    "a terminal".to_owned()
                } else {
                    line.to_owned()
                }
            })
            .collect();
        kinds.sort();
        kinds
    };
    let mut shell = Terminal::start(home.path(), 40, 120, &[], &[]);
    shell.send("./fds normal\r");
    assert!(
        shell.wait_for(Duration::from_secs(20), |_| home
            .path()
            .join("normal")
            .exists()),
        "the normal shell ran the probe"
    );
    shell.send("exit\r");
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("./fds foreground\r");
    wait(
        &mut terminal,
        |text| text.contains("fds ran in the terminal"),
        "the program ran",
    );
    terminal.send("./fds background &\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |_| home
            .path()
            .join("background")
            .exists()),
        "the background probe ran"
    );
    terminal.settle(Duration::from_millis(300));
    let normal = kinds("normal");
    for place in ["foreground", "background"] {
        let inherited = kinds(place);
        let mut extra = inherited.clone();
        for kind in &normal {
            if let Some(at) = extra.iter().position(|seen| seen == kind) {
                extra.remove(at);
            }
        }
        assert!(
            extra.is_empty(),
            "a {place} program in the Deck inherited {extra:?} beyond what the normal shell \
             passes on ({normal:?})"
        );
    }
    terminal.send("exit\r");
}

#[test]
fn should_wait_for_a_key_after_output_on_a_full_main_screen() {
    // §16.4, ADR-1459: what a program printed is shown until a key, also when the terminal's
    // main screen is already full and the output scrolls it rather than moving the cursor down.
    let home = ono_testkit::scratch();
    script(home.path(), "many", "seq 1 120");
    script(home.path(), "say", "echo SECOND-OUTPUT");
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home.path(), 30, 100, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("./many\r");
    wait(
        &mut terminal,
        |text| text.contains("120") && text.contains("press any key"),
        "the first program's output fills the main screen",
    );
    terminal.send("\r");
    wait(
        &mut terminal,
        |text| text.contains("many ran in the terminal"),
        "back in the Deck",
    );
    terminal.send("./say\r");
    wait(
        &mut terminal,
        |text| text.contains("SECOND-OUTPUT") && text.contains("press any key"),
        "the second program's output is shown until a key",
    );
    terminal.send("\r");
    wait(
        &mut terminal,
        |text| text.contains("say ran in the terminal"),
        "back in the Deck",
    );
    terminal.send("exit\r");
}

#[test]
fn should_reset_the_modes_a_program_left_on() {
    // ADR-1189, §16.3: modes a program switched on and left — mouse reporting, application cursor
    // keys — are switched off when the Deck takes the terminal back, as the prompt does.
    let home = ono_testkit::scratch();
    script(home.path(), "modes", "printf '\\033[?1000h\\033[?1h'");
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    let mark = terminal.mark();
    terminal.send("./modes\r");
    wait(
        &mut terminal,
        |text| text.contains("modes ran in the terminal"),
        "the program ran",
    );
    let written = terminal.since(mark).to_owned();
    for (mode, on, off) in [
        ("mouse reporting", "\x1b[?1000h", "\x1b[?1000l"),
        ("application cursor keys", "\x1b[?1h", "\x1b[?1l"),
    ] {
        let switched_on = written.rfind(on).expect("the program switched the mode on");
        assert!(
            written.rfind(off).is_some_and(|at| at > switched_on),
            "{mode} is switched off after the program: {written:?}"
        );
    }
    terminal.send("exit\r");
}

#[test]
fn should_refuse_to_suspend_where_nothing_would_continue_it() {
    // §17.2, ADR-1459: Ctrl-Z stops the Deck only where a shell above it does job control — one
    // that put it in a process group of its own. Started by a shell that does not (`sh -c`), the
    // Deck says so and goes on, rather than stop with nobody to continue it.
    let home = ono_testkit::scratch();
    let ono = ono_testkit::ono_binary();
    let command = format!("'{}' --no-config deck; echo PARENT-DONE", ono.display());
    let mut terminal = Terminal::start_program(
        home.path(),
        40,
        120,
        Path::new("/bin/sh"),
        &["-c", &command],
        &[],
    );
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("\x1a");
    wait(
        &mut terminal,
        |text| text.contains("runs no job control"),
        "the Deck says why it does not stop",
    );
    terminal.send("echo still-here\r");
    wait(
        &mut terminal,
        |text| text.contains("still-here"),
        "the Deck goes on",
    );
    terminal.send("exit\r");
}
