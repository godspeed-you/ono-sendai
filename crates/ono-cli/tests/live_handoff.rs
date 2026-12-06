//! Live jobs beside normal Unix terminal software, at a real pseudo-terminal (v0.9 §2 invariant 20,
//! §18, §19, §30.7, §30.8, §36.10, §36.11, §37.4, §44.3; ADR-1471, ADR-1475).
//!
//! The Deck is started by `/bin/sh -c`, so it has a job-control parent the way it has in a
//! terminal, and the tests drive the terminal software a person would: a full-screen program, a
//! stop and a continue, a storm of resizes.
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

use deck_support::{job_threads, script, wait};
use terminal::Terminal;

/// The Deck started by a shell, at 40×120.
fn deck_under_sh(home: &Path) -> Terminal {
    let command = format!(
        "exec '{}' --no-config deck",
        ono_testkit::ono_binary().display()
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

fn append(home: &Path, from: usize, count: usize) {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(home.join("log.txt"))
        .unwrap();
    for number in from..from + count {
        writeln!(file, "line {number:05} of the follower").unwrap();
    }
}

#[test]
fn should_write_nothing_while_a_child_owns_the_terminal_under_live_load() {
    // §18.1, §18.2, §30.8, §36.10, §44.3: ten times a full-screen program takes the terminal while
    // a fast background watch runs; while the program has it the Deck writes not one byte, the
    // watch goes on, and the first frame after it is the Deck's whole composition.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "child",
        "printf '\\033[?1049h'\nprintf 'CHILD-START'\nsleep 0.3\nprintf 'CHILD-END'\nprintf '\\033[?1049l'",
    );
    let mut terminal = deck_under_sh(home.path());
    let pid = terminal.pid();
    terminal.send("watch process --every 50ms &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("LIVE"),
        "the fast watch is shown",
    );
    for round in 0..10 {
        let mark = terminal.mark();
        terminal.send("./child\r");
        // This round's program, not the last one's note, is what is waited for.
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !terminal.since(mark).contains("CHILD-END") {
            assert!(
                std::time::Instant::now() < deadline,
                "round {round}: the program ran"
            );
            terminal.settle(Duration::from_millis(20));
        }
        wait(
            &mut terminal,
            |text| text.contains("child ran in the terminal") && text.contains("1 job"),
            &format!("round {round}: back in the Deck with its job"),
        );
        terminal.settle(Duration::from_millis(100));
        let seen = terminal.since(mark).to_owned();
        let start = seen.find("CHILD-START").expect("the program drew");
        let end = seen.find("CHILD-END").expect("the program finished");
        assert!(
            !seen[start + "CHILD-START".len()..end].contains('\x1b'),
            "round {round}: the Deck wrote while the program had the terminal"
        );
        assert!(
            seen[end..].contains("\x1b[2J") || seen[end..].contains("\x1b[H"),
            "round {round}: the Deck drew its screen again after taking the terminal back"
        );
    }
    assert_eq!(
        job_threads(pid),
        1,
        "the watch ran on through every handoff"
    );
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_redraw_fully_after_resume_keeping_follow_state() {
    // §19.1–§19.4, §36.11: stopped and continued from outside while browsing a live view, the Deck
    // puts its modes back, redraws the whole screen, and is still browsing at the same record.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("log.txt"), "").unwrap();
    let mut terminal = deck_under_sh(home.path());
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("LIVE"),
        "the follower is shown",
    );
    append(home.path(), 1, 120);
    wait(
        &mut terminal,
        |text| text.contains("line 00120"),
        "the records arrive",
    );
    terminal.send("\x1bo");
    terminal.send("\x1b[5~");
    wait(&mut terminal, |text| text.contains("BROWSING"), "browsing");
    terminal.settle(Duration::from_millis(300));
    let anchored: String = {
        let text = terminal.screen().text();
        let at = text.find("line ").unwrap();
        text[at..at + 10].to_owned()
    };
    let pid = nix::unistd::Pid::from_raw(i32::try_from(terminal.pid()).unwrap());
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGSTOP).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let mark = terminal.mark();
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGCONT).unwrap();
    terminal.settle(Duration::from_millis(800));
    assert!(
        terminal.since(mark).contains("\x1b[2J"),
        "a continued Deck draws the whole screen again"
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("BROWSING"),
        "still browsing after the resume:\n{text}"
    );
    let at = text.find("line ").unwrap();
    assert_eq!(&text[at..at + 10], anchored, "at the same record:\n{text}");
    assert!(terminal.screen().alternate(), "the Deck is on its screen");
    terminal.send("\x07kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_converge_after_a_resize_storm_under_load() {
    // §30.7, §37.4: forty resizes while records stream in leave no panic and no stale cell; the
    // Deck ends composed at the last geometry, 35 rows by 110 columns, and a forced full redraw
    // draws exactly what was on the screen.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("log.txt"), "").unwrap();
    let mut terminal = deck_under_sh(home.path());
    terminal.send("tail file log.txt &\r");
    wait(
        &mut terminal,
        |text| text.contains("LIVE"),
        "the follower is shown",
    );
    for round in 0..40 {
        append(home.path(), round * 50 + 1, 50);
        let (rows, columns) = if round % 2 == 0 { (24, 90) } else { (44, 140) };
        terminal.resize(rows, columns);
        terminal.settle(Duration::from_millis(15));
    }
    terminal.resize(35, 110);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.lines().len() == 35
            && screen.text().contains("line 02000")
            && screen.text().contains("F1")),
        "the Deck is composed at 35 rows with the newest record:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));
    assert!(terminal.alive(), "no panic");
    let before = terminal.screen().text();
    terminal.send("\x0c");
    terminal.settle(Duration::from_millis(500));
    assert_eq!(
        terminal.screen().text(),
        before,
        "a full redraw at 35 rows changes no cell: nothing stale was left"
    );
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}
