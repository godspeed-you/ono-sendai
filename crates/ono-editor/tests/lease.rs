//! The terminal lease against a real terminal (v0.8 §14, §15, §41.6, §44.1; ADR-1451).
//!
//! A `cargo test` process usually has no controlling terminal, and it must never touch the
//! developer's. So each test re-runs this very test binary under a pty of its own, playing a role
//! (the precedent is `tests/terminal_events.rs`): the re-run takes and gives back the lease and
//! prints the terminal's attributes before and after; the outer test asserts on what the re-run
//! printed and on every byte it wrote to the terminal.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::env;
use std::os::fd::AsFd;
use std::time::Duration;

use ono_editor::lease::{self, Lease, LeaseError, Mode, State};
use ono_process::{Command, Executor, WindowSize};
use ono_testkit::SkipReason;

mod support;

/// Environment variable naming the role the re-run plays.
const ROLE: &str = "ONO_LEASE_TEST_ROLE";

/// How long a re-run may take before the test says it never finished.
const BUDGET: Duration = Duration::from_secs(30);

/// Runs this test binary again under a pty, playing `role` with `env`, and returns everything it
/// wrote to the terminal.
fn under_pty(role: &str, env: &[(&str, &str)]) -> String {
    let exe = env::current_exe().expect("the test binary must be locatable");
    let mut command = Command::new(exe)
        .arg("--exact")
        .arg("plays_a_lease_role_when_one_is_requested")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(ROLE, role);
    for (name, value) in env {
        command = command.env(name, value);
    }
    let mut executor = Executor::detached();
    let mut session = executor
        .run_pty(&command, WindowSize::new(40, 120))
        .expect("a pty must be allocatable");
    support::read_to_exit(&mut session, BUDGET)
}

/// What the re-run printed after `marker=`, up to the end of that line.
fn reported<'a>(seen: &'a str, marker: &str) -> Vec<&'a str> {
    let needle = format!("{marker}=");
    seen.match_indices(&needle)
        .map(|(at, _)| {
            let rest = &seen[at + needle.len()..];
            rest.split(['\r', '\n']).next().unwrap_or_default()
        })
        .collect()
}

/// Asserts that the re-run really took the terminal: raw input reported and the alternate screen
/// entered, so a lease that applies nothing cannot pass a restoration test vacuously.
fn assert_taken(seen: &str, what: &str) {
    assert!(
        seen.contains("\x1b[?1049h"),
        "{what}: the lease must actually enter the alternate screen; the terminal saw {seen:?}"
    );
}

/// Asserts that every mode the re-run switched on it also switched off again, in the bytes it
/// wrote: the alternate screen, the hidden cursor and bracketed paste.
fn assert_balanced(seen: &str, what: &str) {
    for (on, off, name) in [
        ("\x1b[?1049h", "\x1b[?1049l", "the alternate screen"),
        ("\x1b[?25l", "\x1b[?25h", "the hidden cursor"),
        ("\x1b[?2004h", "\x1b[?2004l", "bracketed paste"),
    ] {
        let last_on = seen.rfind(on);
        let last_off = seen.rfind(off);
        if let Some(last_on) = last_on {
            assert!(
                last_off.is_some_and(|last_off| last_off > last_on),
                "{what}: {name} was switched on and never off again; the terminal saw {seen:?}"
            );
        }
    }
}

#[test]
fn should_restore_the_snapshot_when_any_acquisition_step_fails() {
    // §15.1: "If any step fails, cleanup MUST unwind only the steps successfully applied." §41.6:
    // failures at every terminal-acquire step validate cleanup.
    for step in ["raw", "paste", "alternate-screen", "cursor"] {
        let fault = format!("acquire:{step}");
        let seen = under_pty("fault", &[("ONO_TEST_LEASE_FAULT", &fault)]);
        assert_eq!(
            reported(&seen, "ACQUIRED"),
            ["refused"],
            "a fault at {fault} must make the acquisition fail; the re-run printed {seen:?}"
        );
        let before = reported(&seen, "BEFORE");
        let after = reported(&seen, "AFTER");
        assert!(
            !before.is_empty() && before == after,
            "after a fault at {fault} the terminal's attributes must be the snapshot again: \
             before {before:?}, after {after:?}"
        );
        assert_balanced(&seen, &fault);
        assert_eq!(
            reported(&seen, "STATE"),
            ["unowned"],
            "after a refused acquisition nobody holds the terminal ({fault})"
        );
    }
}

#[test]
fn should_restore_the_snapshot_when_any_release_step_fails() {
    // §14.4: "Error transitions MUST converge toward terminal restoration"; §41.6: every
    // release step too.
    for step in ["raw", "paste", "alternate-screen", "cursor"] {
        let fault = format!("release:{step}");
        let seen = under_pty("fault", &[("ONO_TEST_LEASE_FAULT", &fault)]);
        assert_eq!(reported(&seen, "ACQUIRED"), ["held"], "{fault}: {seen:?}");
        assert_taken(&seen, &fault);
        let before = reported(&seen, "BEFORE");
        let after = reported(&seen, "AFTER");
        assert!(
            !before.is_empty() && before == after,
            "a failing release step ({fault}) must not leave its mode behind: before {before:?}, \
             after {after:?}"
        );
        assert_balanced(&seen, &fault);
    }
}

#[test]
fn should_write_nothing_when_released_twice() {
    // §15.2 "Cleanup MUST tolerate repeated calls"; §41.2 `release(release(state))`.
    let seen = under_pty("twice", &[]);
    let between = seen
        .split("FIRST-RELEASED")
        .nth(1)
        .and_then(|rest| rest.split("SECOND-RELEASED").next())
        .expect("the re-run must report both releases");
    assert!(
        !between.contains('\x1b'),
        "the second release must write nothing; it wrote {between:?}"
    );
    assert_taken(&seen, "twice");
    assert_balanced(&seen, "twice");
}

#[test]
fn should_leave_the_terminal_as_found_after_repeated_leases() {
    // §44.1 gate: "Existing full-screen fixtures can acquire/release the terminal repeatedly
    // without corruption."
    let seen = under_pty("repeated", &[]);
    let after = reported(&seen, "AFTER");
    assert_eq!(after.len(), 50, "fifty leases must be reported: {seen:?}");
    assert_eq!(
        reported(&seen, "HELD"),
        vec!["raw"; 50],
        "every lease must hold raw input"
    );
    assert_taken(&seen, "repeated");
    let before = reported(&seen, "BEFORE");
    assert!(
        after.iter().all(|state| before == [*state]),
        "every release must leave the snapshot: before {before:?}, after each {after:?}"
    );
    assert_balanced(&seen, "repeated");
}

#[test]
fn should_restore_the_terminal_when_a_holder_panics() {
    // §15.3: "A renderer or host panic MUST trigger a terminal-restoration path before process
    // termination where the runtime permits it."
    let seen = under_pty("panic", &[]);
    assert!(
        seen.contains("PANICKING"),
        "the re-run must reach its panic: {seen:?}"
    );
    assert_eq!(
        reported(&seen, "HELD"),
        ["raw"],
        "the holder held raw input before it panicked"
    );
    assert_taken(&seen, "panic");
    let before = reported(&seen, "BEFORE");
    let after = reported(&seen, "AFTER-PANIC");
    assert!(
        !before.is_empty() && before == after,
        "by the time the panic is reported the terminal must be restored: before {before:?}, \
         after {after:?}"
    );
    assert_balanced(&seen, "panic");
}

#[test]
fn should_keep_the_terminal_when_a_contained_panic_is_caught() {
    // §33.1: a host that catches one view's panic keeps the terminal; the restoration is for a
    // panic that ends the holder, not for one it contains.
    let seen = under_pty("contained", &[]);
    assert_eq!(reported(&seen, "STATE"), ["owned"], "{seen:?}");
}

#[test]
fn should_refuse_a_second_owner() {
    // §5.6 "Ono MUST NOT recursively acquire the same terminal lease"; §14.1 one owner.
    let seen = under_pty("second", &[]);
    assert_eq!(
        reported(&seen, "SECOND"),
        ["refused"],
        "a second acquisition must be refused: {seen:?}"
    );
    assert_eq!(
        reported(&seen, "FIRST-STILL"),
        ["raw"],
        "the refusal must leave the first holder's raw mode alone: {seen:?}"
    );
}

#[test]
fn should_hand_the_terminal_off_and_take_it_back() {
    // §16.3: the holder leaves the alternate screen and restores the cooked modes for a child,
    // then re-enters; §14.4's HANDING_OFF → CHILD_OWNED → REACQUIRING → owned.
    let seen = under_pty("handoff", &[]);
    let before = reported(&seen, "BEFORE");
    assert_eq!(
        reported(&seen, "DURING"),
        before,
        "while handed off the terminal must be in the state a shell leaves it: {seen:?}"
    );
    assert_eq!(
        reported(&seen, "STATES"),
        ["child,owned,unowned"],
        "{seen:?}"
    );
    let during = seen
        .split("HANDED-OFF")
        .nth(1)
        .and_then(|rest| rest.split("TAKING-BACK").next())
        .expect("the re-run must report the handoff");
    assert!(
        !during.contains('\x1b'),
        "nothing may be written while a child owns the terminal (§34.5): {during:?}"
    );
    assert_balanced(&seen, "handoff");
}

/// The re-run entry point. Without [`ROLE`] in the environment this test does nothing.
#[test]
fn plays_a_lease_role_when_one_is_requested() {
    let Ok(role) = env::var(ROLE) else {
        ono_testkit::skipped(
            SkipReason::FixtureNotApplicable,
            "this is the re-exec entry point the lease tests drive; without a role in the \
             environment there is nothing for it to act as",
        );
        return;
    };
    lease::allow_fault_injection();
    say("BEFORE", &attributes());
    match role.as_str() {
        "fault" => fault(),
        "twice" => twice(),
        "repeated" => repeated(),
        "panic" => panic_while_held(),
        "contained" => contained(),
        "second" => second(),
        "handoff" => handoff(),
        other => say("UNKNOWN-ROLE", other),
    }
    std::process::exit(0);
}

fn full() -> Mode {
    Mode::full_screen().with_bracketed_paste(true)
}

fn fault() {
    match Lease::acquire(full()) {
        Ok(mut held) => {
            say("ACQUIRED", "held");
            held.release();
        }
        Err(LeaseError::Step { .. }) => say("ACQUIRED", "refused"),
        Err(LeaseError::Held) => say("ACQUIRED", "held-elsewhere"),
    }
    say("AFTER", &attributes());
    say("STATE", lease::state().name());
}

fn twice() {
    let mut held = Lease::acquire(full()).expect("the pty accepts the lease");
    held.release();
    say_bare("FIRST-RELEASED");
    held.release();
    drop(held);
    say_bare("SECOND-RELEASED");
}

fn repeated() {
    for round in 0..50 {
        let mode = if round % 2 == 0 {
            full()
        } else {
            Mode::inline()
        };
        let held = Lease::acquire(mode).expect("the pty accepts the lease");
        say("HELD", if raw_now() { "raw" } else { "cooked" });
        drop(held);
        say("AFTER", &attributes());
    }
}

fn panic_while_held() {
    // Installed before the lease's own hook, so it runs after the restoration and reports the
    // terminal as the panicking process leaves it.
    std::panic::set_hook(Box::new(|_| say("AFTER-PANIC", &attributes())));
    let _held = Lease::acquire(full()).expect("the pty accepts the lease");
    say("HELD", if raw_now() { "raw" } else { "cooked" });
    say_bare("PANICKING");
    panic!("a holder panics while it holds the terminal");
}

fn contained() {
    let _held = Lease::acquire(full()).expect("the pty accepts the lease");
    let caught = std::panic::catch_unwind(|| {
        lease::contain_panics(|| panic!("one view's panic, contained by its host"))
    });
    assert!(caught.is_err());
    say("STATE", lease::state().name());
}

fn second() {
    let _held = Lease::acquire(Mode::inline()).expect("the pty accepts the lease");
    match Lease::acquire(full()) {
        Err(LeaseError::Held) => say("SECOND", "refused"),
        Ok(_) => say("SECOND", "granted"),
        Err(other) => say("SECOND", &other.to_string()),
    }
    say("FIRST-STILL", if raw_now() { "raw" } else { "cooked" });
}

fn handoff() {
    let mut held = Lease::acquire(full()).expect("the pty accepts the lease");
    held.hand_off();
    let child = lease::state().name();
    say_bare("HANDED-OFF");
    let during = attributes();
    say_bare("TAKING-BACK");
    say("DURING", &during);
    held.reacquire().expect("the pty accepts the lease again");
    let owned = lease::state().name();
    held.release();
    say(
        "STATES",
        &format!("{child},{owned},{}", lease::state().name()),
    );
}

/// The terminal's attributes, as one comparable line.
fn attributes() -> String {
    let stdin = std::io::stdin();
    match nix::sys::termios::tcgetattr(stdin.as_fd()) {
        Ok(termios) => format!(
            "i{:x}o{:x}c{:x}l{:x}",
            termios.input_flags.bits(),
            termios.output_flags.bits(),
            termios.control_flags.bits(),
            termios.local_flags.bits()
        ),
        Err(error) => format!("error {error}"),
    }
}

fn raw_now() -> bool {
    let stdin = std::io::stdin();
    nix::sys::termios::tcgetattr(stdin.as_fd()).is_ok_and(|termios| {
        !termios
            .local_flags
            .contains(nix::sys::termios::LocalFlags::ICANON)
    })
}

/// Prints `marker=value` on a line of its own. In raw mode a bare `\n` does not return the
/// carriage, so the line starts with one.
fn say(marker: &str, value: &str) {
    print!("\r\n{marker}={value}\r\n");
    let _ = std::io::Write::flush(&mut std::io::stdout());
}

fn say_bare(marker: &str) {
    print!("\r\n{marker}\r\n");
    let _ = std::io::Write::flush(&mut std::io::stdout());
}

#[test]
fn should_report_no_owner_outside_a_lease() {
    assert_eq!(lease::state(), State::Unowned);
}
