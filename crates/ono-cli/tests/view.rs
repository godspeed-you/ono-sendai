//! `view` (spec §13.5, ADR-0050): the interactive browser, and the selection it leaves behind.

#![allow(
    clippy::expect_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};

fn interactive_shell() -> ono_testkit::Guarded<ono_process::PtySession> {
    let mut executor = Executor::detached();
    let command = Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", std::env::temp_dir().display().to_string());
    executor
        .run_pty(&command, WindowSize::new(30, 100))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal")
}

#[test]
fn should_pick_a_row_and_leave_it_addressable_as_the_current_value() {
    let mut shell = interactive_shell();
    let mut seen = String::new();
    let mut buffer = [0u8; 8192];
    let mut wait_for = |shell: &mut PtySession, needle: &str, budget: Duration| {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            if let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(150)) {
                seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
            }
            if seen.contains(needle) {
                return true;
            }
        }
        false
    };

    assert!(
        wait_for(&mut shell, ">", Duration::from_secs(10)),
        "a prompt"
    );
    shell
        .write_all(b"let xs = [\"alpha\", \"beta\", \"gamma\"]; $xs | view table\n")
        .expect("the terminal accepts the view");
    assert!(
        wait_for(
            &mut shell,
            "keep selection and leave",
            Duration::from_secs(8)
        ),
        "the view opens with its key line (ADR-0050); saw:\n{seen}"
    );

    // Down once — the cursor sits on `beta` — then Enter opens the pane, then q leaves.
    shell.write_all(b"\x1b[B").expect("arrow down");
    shell.write_all(b"\r").expect("enter");
    assert!(
        wait_for(&mut shell, "--- inspect", Duration::from_secs(8)),
        "the inspect pane opens beside the collection; saw:\n{seen}"
    );
    shell.write_all(b"q").expect("leave");

    shell
        .write_all(b"@ | to json\n")
        .expect("act on the selection");
    assert!(
        wait_for(&mut shell, "[\"beta\"]", Duration::from_secs(8)),
        "bare `@` names the row the view left selected (spec §6.4, ADR-0050); saw:\n{seen}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_fall_back_to_plain_rendering_when_nobody_is_watching() {
    // §31.55 and §17.4: a view in a pipeline is the same values, rendered deterministically.
    let run = ono_testkit::Shell::new()
        .args([
            "-c",
            "get process | where pid == 1 | select pid | view table",
        ])
        .run();
    run.assert_success();
    run.assert_stdout_contains("PID");
    run.assert_stdout_contains("1");
}

#[test]
#[cfg(feature = "graph")]
fn should_open_the_tree_view_over_a_graph_and_leave_the_pick_behind() {
    // Spec §13.6: a graph never renders as a table, so `view tree` is the shape it takes in the
    // browser. The rendering is proven in `ono-render`; what nothing exercised is the navigation
    // over it — `view tree` appeared in no test and in no case. This drives the real thing: the
    // view opens on a real trace, answers a key inside it, and leaves the selection addressable
    // (spec §6.4, ADR-0033).
    //
    // The trace is of a process the test owns, one hop deep. It was `trace process 1`, the
    // host's whole process tree cut at its node limit: 256 objects and several hundred edges,
    // drawn as a tree and then drawn again in the inspect pane, which on a loaded machine took
    // longer than the key's ten seconds (found at the v0.6.2 baseline). What this test is about is
    // the navigation, and a graph of six objects is a graph (AGENTS.md §11).
    let traced = ono_testkit::OwnedChild::new(
        std::process::Command::new("sleep")
            .arg("300")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("`sleep` is available to trace"),
    );
    let mut shell = interactive_shell();
    let mut seen = String::new();
    let mut buffer = [0u8; 8192];
    let mut wait_for = |shell: &mut PtySession, needle: &str, budget: Duration| {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            if let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(150)) {
                seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
            }
            if seen.contains(needle) {
                return true;
            }
        }
        false
    };

    assert!(
        wait_for(&mut shell, ">", Duration::from_secs(10)),
        "a prompt"
    );
    shell
        .write_all(format!("trace process {} --depth 1 | view tree\n", traced.id()).as_bytes())
        .expect("the terminal accepts the view");
    assert!(
        wait_for(
            &mut shell,
            "keep selection and leave",
            Duration::from_secs(15)
        ),
        "the tree view opens with its key line (ADR-0050); saw:\n{seen}"
    );
    assert!(
        wait_for(&mut shell, "ono.graph/1", Duration::from_secs(5)),
        "spec §13.6: what is drawn is the graph as a tree, not a table; saw:\n{seen}"
    );

    shell.write_all(b"\r").expect("enter");
    assert!(
        wait_for(&mut shell, "--- inspect", Duration::from_secs(10)),
        "a key pressed inside the tree view is answered; saw:\n{seen}"
    );
    shell.write_all(b"q").expect("leave");

    shell
        .write_all(b"@ | count | to json\n")
        .expect("act on the selection");
    assert!(
        wait_for(&mut shell, "[1]", Duration::from_secs(10)),
        "leaving the tree view keeps the graph it was showing as `@`; saw:\n{seen}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_draw_every_line_of_the_view_from_the_first_column() {
    // ADR-1127 part g: `view` wrote `\n` while the terminal was raw, where a line feed does not
    // return the carriage, so each line started where the one above it ended. Read through a
    // screen model, every line of the browser starts in the first columns (§18.4, ADR-1188).
    let mut shell = interactive_shell();
    let mut screen = ono_testkit::Screen::new(30, 100);
    let mut buffer = [0u8; 8192];
    let mut pump = |shell: &mut PtySession, screen: &mut ono_testkit::Screen, until: &str| {
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(10));
        while Instant::now() < deadline && !screen.text().contains(until) {
            if let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(100)) {
                let answers = screen.feed(&String::from_utf8_lossy(&buffer[..count]));
                if !answers.is_empty() {
                    let _ = shell.write_all(answers.as_bytes());
                }
            }
        }
    };
    pump(&mut shell, &mut screen, ">");
    shell
        .write_all(b"let xs = [\"alpha\", \"beta\", \"gamma\"]; $xs | view table\r")
        .expect("the terminal accepts the view");
    pump(&mut shell, &mut screen, "keep selection and leave");
    let lines = screen.lines();
    for word in ["alpha", "beta", "gamma", "[up/down]"] {
        let line = lines
            .iter()
            .rev()
            .find(|line| line.contains(word) && !line.contains('"'))
            .unwrap_or_else(|| panic!("`{word}` is on the screen:\n{}", screen.text()));
        let column = line.find(word).unwrap_or_default();
        assert!(
            column < 8,
            "`{word}` starts in column {column}, not where the line above ended:\n{}",
            screen.text()
        );
    }
    shell.write_all(b"q").expect("leave");
    shell.write_all(b"exit\r").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_leave_the_view_on_ctrl_c_with_the_interrupt_status_and_no_pick() {
    // ADR-1127 part g: Ctrl-C could not leave `view` — the arm that would have was `if false`,
    // because the key's modifiers were dropped and a plain `c` would have matched it. Ctrl-C now
    // leaves as an interrupt does everywhere (§43.3): status 130 and nothing picked; a plain `c`
    // is not Ctrl-C.
    let mut shell = interactive_shell();
    let mut seen = String::new();
    let mut buffer = [0u8; 8192];
    let mut wait_for = |shell: &mut PtySession, needle: &str| {
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(10));
        while Instant::now() < deadline {
            if let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(100)) {
                seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
            }
            if seen.contains(needle) {
                return true;
            }
        }
        false
    };
    assert!(wait_for(&mut shell, ">"), "a prompt");
    shell
        .write_all(b"let ys = [\"alpha\", \"beta\"]; $ys | view table\r")
        .expect("the view");
    assert!(
        wait_for(&mut shell, "keep selection and leave"),
        "the view opens"
    );
    shell.write_all(b"c").expect("a plain c");
    shell.write_all(b"\x03").expect("Ctrl-C");
    shell.write_all(b"echo \"left-$?\"\r").expect("the status");
    assert!(
        wait_for(&mut shell, "\nleft-"),
        "Ctrl-C left the view; saw:\n{seen}"
    );
    assert!(wait_for(&mut shell, "left-130"), "with 130; saw:\n{seen}");
    shell.write_all(b"exit\r").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_keep_every_frame_of_the_browser_within_the_screen() {
    // FINAL-ARC S1: the browser's frame was the page of rows, and with the inspect pane open the
    // whole list view of the value and the help line, with nothing bounding it by the screen's
    // height. A frame taller than the screen scrolled, and every key left one in the
    // scrollback: from 10 to 146 history lines for five keys at 100x24 (v0.7 §2 invariant 8,
    // §9.5).
    let mut executor = Executor::detached();
    let command = Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", std::env::temp_dir().display().to_string());
    let mut shell = executor
        .run_pty(&command, WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal");
    let mut screen = ono_testkit::Screen::new(24, 100);
    let mut buffer = [0u8; 8192];
    let mut pump = |shell: &mut PtySession, screen: &mut ono_testkit::Screen, quiet: Duration| {
        let mut last = Instant::now();
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(10));
        while Instant::now() < deadline && last.elapsed() < quiet {
            if let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(50)) {
                let answers = screen.feed(&String::from_utf8_lossy(&buffer[..count]));
                if !answers.is_empty() {
                    let _ = shell.write_all(answers.as_bytes());
                }
                last = Instant::now();
            }
        }
    };
    pump(&mut shell, &mut screen, Duration::from_millis(1500));
    shell
        .write_all(b"get process | view\r")
        .expect("the terminal accepts the view");
    pump(&mut shell, &mut screen, Duration::from_millis(1500));
    shell.write_all(b"\r").expect("open the pane");
    pump(&mut shell, &mut screen, Duration::from_millis(800));
    let opened = screen.scrollback().len();
    for _ in 0..5 {
        shell.write_all(b"\x1b[B").expect("down");
        pump(&mut shell, &mut screen, Duration::from_millis(400));
    }
    assert!(
        screen.text().contains("keep selection and leave"),
        "the help line is on the screen: {}",
        screen.text()
    );
    assert_eq!(
        screen.scrollback().len(),
        opened,
        "moving through the browser added frames to the scrollback: {:#?}",
        screen.history()
    );
    shell.write_all(b"q").expect("leave");
    shell.write_all(b"exit\r").expect("input");
    let _ = shell.wait();
}
