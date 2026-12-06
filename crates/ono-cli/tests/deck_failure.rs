//! Failure containment, diagnostics and resource lifetime of the Deck, at a real pseudo-terminal
//! (v0.8 §2 invariant 19, §15.3, §32.6, §33, §36, §39.13, §40.6, §41.6).
//!
//! Faults are injected through `ONO_TEST_DECK_FAULT` and `ONO_TEST_LEASE_FAULT`, which only a run
//! without configuration reads (ADR-1332, ADR-1451).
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

use deck_support::{script, wait};
use terminal::Terminal;

/// `ono --no-config deck` under a shell that records the terminal's attributes before and after.
fn under_sh(home: &Path, environment: &[(&str, &str)]) -> Terminal {
    let ono = ono_testkit::ono_binary();
    let command = format!(
        "stty -g > before; '{}' --no-config deck; stty -g > after; echo PARENT-DONE",
        ono.display()
    );
    // A backtrace is no part of what these tests assert, and a long one scrolls the panic's
    // message off the screen — so the run's own RUST_BACKTRACE does not reach the child.
    let mut environment = environment.to_vec();
    environment.push(("RUST_BACKTRACE", "0"));
    Terminal::start_program(
        home,
        40,
        120,
        Path::new("/bin/sh"),
        &["-c", &command],
        &environment,
    )
}

#[test]
fn should_restore_and_continue_after_a_host_failure() {
    // §33.2, §39.13, §41.6: a failure at the Deck's entry — the lease refusing a step, the host
    // failing before its first frame, the host panicking while it draws — restores the terminal,
    // says so in ordinary terminal flow, and the same session goes on in the normal shell.
    for (variable, fault) in [
        ("ONO_TEST_LEASE_FAULT", "acquire:alternate-screen"),
        ("ONO_TEST_LEASE_FAULT", "acquire:paste"),
        ("ONO_TEST_DECK_FAULT", "first-draw"),
        ("ONO_TEST_DECK_FAULT", "draw-panic"),
    ] {
        let home = ono_testkit::scratch();
        let mut terminal = under_sh(home.path(), &[(variable, fault)]);
        assert!(
            terminal.wait_for(Duration::from_secs(20), |screen| screen
                .text()
                .contains("the Deck stopped")
                && !screen.alternate()),
            "{fault}: the failure is reported on the main screen:\n{}",
            terminal.screen().text()
        );
        terminal.send("echo STILL-A-SHELL\r");
        wait(
            &mut terminal,
            |text| text.contains("STILL-A-SHELL"),
            &format!("{fault}: the normal shell runs"),
        );
        terminal.send("exit\r");
        wait(
            &mut terminal,
            |text| text.contains("PARENT-DONE"),
            &format!("{fault}: the shell ends"),
        );
        let before = std::fs::read_to_string(home.path().join("before")).unwrap();
        let after = std::fs::read_to_string(home.path().join("after")).unwrap();
        assert_eq!(
            before, after,
            "{fault}: the terminal's attributes are restored"
        );
        let raw = terminal.raw();
        if let Some(on) = raw.rfind("\x1b[?1049h") {
            assert!(
                raw.rfind("\x1b[?1049l").is_some_and(|off| off > on),
                "{fault}: the alternate screen is left"
            );
        }
    }
}

#[test]
fn should_replace_a_failing_view_with_a_notice() {
    // §33.1: one view that fails to draw is replaced by a placeholder; the command line goes on.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(home.path(), &[("ONO_TEST_DECK_FAULT", "primary-render")]);
    wait(
        &mut terminal,
        |text| text.contains("could not be drawn"),
        "the placeholder stands in",
    );
    terminal.send("let r = [{n: 1}, {n: 2}]; $r | count\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.alternate()
            && screen.text().contains("Command")),
        "the Deck keeps the terminal and the command line:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
    wait(
        &mut terminal,
        |text| text.contains("PARENT-DONE"),
        "the session ends normally",
    );
}

fn trace_lines(path: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

#[test]
fn should_dump_host_state_without_values() {
    // §36.2, §36.3: the host-state record names kinds, sizes and numbers — never a value.
    let home = ono_testkit::scratch();
    let trace = home.path().join("trace.jsonl");
    let trace_text = trace.display().to_string();
    let mut terminal = under_sh(home.path(), &[("ONO_PRESENTATION_TRACE", &trace_text)]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("let r = [{secret: \"PAYLOAD-NOT-FOR-TRACES\"}, {secret: \"two\"}]; $r\r");
    wait(
        &mut terminal,
        |text| text.contains("2 results"),
        "the result is shown",
    );
    terminal.send("exit\r");
    wait(
        &mut terminal,
        |text| text.contains("PARENT-DONE"),
        "the session ends",
    );
    let events = trace_lines(&trace);
    let states: Vec<&serde_json::Value> = events
        .iter()
        .filter(|event| event["event"] == "deck.state")
        .collect();
    let last = states.last().expect("the host recorded its state");
    for field in [
        "columns",
        "rows",
        "owner",
        "focus",
        "primary",
        "result",
        "auxiliary",
    ] {
        assert!(
            last.get(field).is_some(),
            "the state names `{field}`: {last}"
        );
    }
    assert_eq!(last["primary"], "result");
    let all = std::fs::read_to_string(&trace).unwrap();
    assert!(
        !all.contains("PAYLOAD-NOT-FOR-TRACES"),
        "no value reaches the trace"
    );
}

#[test]
fn should_trace_host_events_without_values() {
    // §36.1: the host's events are traced as metadata.
    let home = ono_testkit::scratch();
    script(home.path(), "tui", "printf '\\033[?1049hTUI\\033[?1049l'");
    let trace = home.path().join("trace.jsonl");
    let trace_text = trace.display().to_string();
    let mut terminal = under_sh(home.path(), &[("ONO_PRESENTATION_TRACE", &trace_text)]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("./tui\r");
    wait(
        &mut terminal,
        |text| text.contains("tui ran in the terminal"),
        "a program ran",
    );
    terminal.resize(30, 100);
    terminal.settle(Duration::from_millis(500));
    terminal.send("exit\r");
    wait(
        &mut terminal,
        |text| text.contains("PARENT-DONE"),
        "the session ends",
    );
    let names: Vec<String> = trace_lines(&trace)
        .iter()
        .filter_map(|event| event["event"].as_str().map(str::to_owned))
        .collect();
    for expected in [
        "deck.enter",
        "terminal.acquire",
        "screen.redraw",
        "child.handoff.begin",
        "child.handoff.end",
        "layout.reflow",
        "terminal.release",
        "deck.leave",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "`{expected}` is traced: {names:?}"
        );
    }
}

fn open_descriptors(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/fd")).map_or(0, Iterator::count)
}

fn threads(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task")).map_or(0, Iterator::count)
}

#[test]
fn should_leak_nothing_over_repeated_entries() {
    // §32.6, §40.6: repeated handoffs, view switches and mounted views leave no descriptor, thread
    // or child behind.
    let home = ono_testkit::scratch();
    script(home.path(), "tui", "printf '\\033[?1049hTUI\\033[?1049l'");
    let mut terminal = Terminal::start(home.path(), 40, 130, &["--no-config", "deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    let pid = terminal.pid();
    let cycle = |terminal: &mut Terminal, round: usize| {
        terminal.send("./tui\r");
        wait(
            terminal,
            |text| text.contains("tui ran in the terminal"),
            &format!("round {round}"),
        );
        terminal.send("let r = [{n: 1}, {n: 2}]; $r\r");
        wait(
            terminal,
            |text| text.contains("2 results"),
            &format!("round {round} result"),
        );
        for _ in 0..6 {
            terminal.send("\x1bv");
        }
    };
    for round in 0..3 {
        cycle(&mut terminal, round);
    }
    terminal.settle(Duration::from_millis(500));
    let (descriptors, tasks) = (open_descriptors(pid), threads(pid));
    for round in 3..40 {
        cycle(&mut terminal, round);
    }
    terminal.settle(Duration::from_millis(800));
    assert!(
        open_descriptors(pid) <= descriptors,
        "descriptors after 37 more rounds: {} (were {descriptors})",
        open_descriptors(pid)
    );
    assert!(
        threads(pid) <= tasks,
        "threads after 37 more rounds: {} (were {tasks})",
        threads(pid)
    );
    let children =
        std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap_or_default();
    assert!(
        children.trim().is_empty(),
        "no child is left running: {children:?}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_restore_the_terminal_when_the_deck_is_terminated() {
    // §14.3, §15.3, ADR-1451 decision 7: SIGTERM or SIGHUP ends the Deck with the terminal's
    // modes switched off on the terminal itself — the alternate screen left, the cursor shown,
    // bracketed paste off — although its standard output is a capture pipe while it runs.
    for signal in [
        nix::sys::signal::Signal::SIGTERM,
        nix::sys::signal::Signal::SIGHUP,
    ] {
        let home = ono_testkit::scratch();
        let mut terminal = Terminal::start(home.path(), 40, 120, &["--no-config", "deck"], &[]);
        wait(
            &mut terminal,
            |text| text.contains("No result yet"),
            "the Deck opens",
        );
        let mark = terminal.mark();
        let pid = nix::unistd::Pid::from_raw(i32::try_from(terminal.pid()).unwrap());
        nix::sys::signal::kill(pid, signal).unwrap();
        terminal.settle(Duration::from_millis(1500));
        let after = terminal.since(mark).to_owned();
        for (mode, off) in [
            ("the alternate screen", "\x1b[?1049l"),
            ("the hidden cursor", "\x1b[?25h"),
            ("bracketed paste", "\x1b[?2004l"),
        ] {
            assert!(
                after.contains(off),
                "{signal}: {mode} is switched off on the terminal; it received {after:?}"
            );
        }
        assert!(
            !terminal.screen().alternate(),
            "{signal}: the main screen is back"
        );
    }
}

#[test]
fn should_end_the_deck_when_the_terminal_cannot_be_taken_back() {
    // §14.4, ADR-1451: after F4 the Deck takes the terminal back; where a step is refused it
    // ends — the terminal restored, the session in the normal shell — rather than draw on a
    // screen it does not hold.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(
        home.path(),
        &[("ONO_TEST_LEASE_FAULT", "reacquire:alternate-screen")],
    );
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("No result yet")),
        "the Deck opens"
    );
    // The fault names the re-acquisition alone: the Deck opened, and F4 hands the terminal off.
    terminal.send("\x1bOS");
    terminal.settle(Duration::from_millis(500));
    terminal.send("\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("the Deck stopped")
            && !screen.alternate()),
        "the Deck ends on the main screen and says so:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}

#[test]
fn should_stay_bounded_under_a_flood_of_output() {
    // §31.1, §32.1, §17.4: a background job that writes as fast as it can — lines, and one line
    // without an end — grows the Deck's memory by a bounded amount, and the Deck keeps answering.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "flood",
        "head -c 150000000 /dev/zero | tr '\\0' x; yes flood-line | head -n 3000000",
    );
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    let pid = terminal.pid();
    let resident_kib = || -> u64 {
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
    let before = resident_kib();
    terminal.send("./flood &\r");
    let mut peak = before;
    for _ in 0..40 {
        terminal.settle(Duration::from_millis(250));
        peak = peak.max(resident_kib());
    }
    assert!(
        peak.saturating_sub(before) < 96 * 1024,
        "the Deck's resident set grew from {before} KiB to {peak} KiB under the flood"
    );
    terminal.send("echo still-answering\r");
    wait(
        &mut terminal,
        |text| text.contains("still-answering"),
        "the Deck still runs commands",
    );
    terminal.send("exit\r");
}

#[test]
fn should_restore_and_report_a_panic_on_the_shells_thread() {
    // §33.2: a panic on the shell's own thread inside the Deck leaves the terminal restored, its
    // message on the terminal rather than in the capture, and no frame drawn after the restore.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(home.path(), &[("ONO_TEST_DECK_FAULT", "main-panic")]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("No result yet")),
        "the Deck opens"
    );
    terminal.send("echo hi\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("PARENT-DONE")),
        "the process ended and its parent went on:\n{}",
        terminal.screen().text()
    );
    let text = terminal.screen().text();
    assert!(!terminal.screen().alternate(), "the main screen is back");
    assert!(
        text.contains("panic injected on the Deck's main thread"),
        "the panic's message reached the terminal:\n{text}"
    );
    assert!(
        !text.contains("F1 Help"),
        "no frame of the Deck was drawn after the restore:\n{text}"
    );
}

#[test]
fn should_keep_the_terminal_when_a_caught_panic_happens_elsewhere() {
    // §33.1: a panic on a worker thread that its owner catches — a tokio task, a plugin's loader
    // — is no failure of the Deck: the terminal stays the Deck's and the session goes on.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(home.path(), &[("ONO_TEST_DECK_FAULT", "worker-panic")]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("No result yet")),
        "the Deck opens"
    );
    terminal.send("let first = [{a: 1}]; $first\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.alternate()
            && screen.text().contains("1 result")),
        "the Deck still holds the terminal and shows the result:\n{}",
        terminal.screen().text()
    );
    terminal.send("let second = [{b: 2}, {b: 3}]; $second\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen.alternate()
            && screen.text().contains("2 results")),
        "the session goes on in the Deck:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}

#[test]
fn should_end_cleanly_when_rendering_a_result_panics() {
    // §33.2: a panic on the shell's thread while a result is rendered for the Deck ends the
    // process with the terminal restored and the message shown — it cannot wait on a lock its
    // own thread holds.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(home.path(), &[("ONO_TEST_DECK_FAULT", "values-panic")]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("No result yet")),
        "the Deck opens"
    );
    terminal.send("let v = [{a: 1}]; $v\r");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("PARENT-DONE")
            && !screen.alternate()),
        "the process ended on the main screen:\n{}",
        terminal.screen().text()
    );
    assert!(
        terminal
            .screen()
            .text()
            .contains("a panic injected while a result is rendered"),
        "the message reached the terminal:\n{}",
        terminal.screen().text()
    );
}

#[test]
fn should_name_the_hosts_own_reason_when_it_fails() {
    // §33.2: when the Deck's screen fails, the one line the normal shell prints names what
    // failed, not only that the screen stopped.
    let home = ono_testkit::scratch();
    let mut terminal = under_sh(home.path(), &[("ONO_TEST_DECK_FAULT", "first-draw")]);
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .text()
            .contains("a fault injected before the first frame")),
        "the host's reason is shown:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}
