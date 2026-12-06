//! Existing live views through the one in-place region (v0.7 §18.4, §18.5, §46.3, §47 "Live
//! regression"; ADR-1166, ADR-1188): a `watch` whose output is redirected carries no cursor
//! sequence, and `fg` of a live job at a terminal whose output may not be repainted shows the
//! job's frames as they come, appended, rather than nothing until the job ends.
//!
//! The assertions read the bytes a pipe or a terminal received (AGENTS.md §11).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;

use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::scratch;
use support::read_until;

#[test]
fn should_write_no_cursor_sequence_from_a_redirected_watch() {
    // §18.5: "Cursor-rewriting progress/live presentation MUST NOT leak into redirected files."
    // A capable TERM does not make a pipe a terminal: a bounded watch writes its values, and an
    // unbounded one is refused — neither with an escape sequence.
    for script in [
        "watch process --every 100ms | take 3",
        "watch process --every 100ms | take 3 | select kind at",
        "watch process --every 100ms",
    ] {
        let run = ono_testkit::Shell::new()
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color")
            .args(["-c", script])
            .timeout(Duration::from_secs(60))
            .run();
        let both = format!("{}{}", run.stdout(), run.stderr());
        assert!(
            !both.contains('\u{1b}') && !both.contains('\r'),
            "`{script}` wrote an escape sequence or a carriage return into a pipe: {both:?}"
        );
        if script.contains("take 3") {
            // A bounded watch writes its values, each once, as lines: a header and three rows.
            run.assert_success();
            let rows: Vec<&str> = run
                .stdout()
                .lines()
                .filter(|line| !line.is_empty())
                .collect();
            assert_eq!(
                rows.len(),
                4,
                "`{script}` wrote a header and its three values: {:?}",
                run.stdout()
            );
            assert!(
                rows[0]
                    .split_whitespace()
                    .all(|word| word == word.to_uppercase()),
                "`{script}`: a header, then the values, not repainted frames: {:?}",
                run.stdout()
            );
        } else {
            // An unbounded one is refused as it was before v0.7 (ADR-0954), and says why.
            assert!(
                !run.status().is_success() && run.stderr().contains("unbounded"),
                "`{script}` is refused into a pipe: {both:?}"
            );
        }
    }
}

/// An interactive `ono` at a pseudo-terminal with exactly the presentation given.
fn interactive(
    home: &ono_testkit::Scratch,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> ono_testkit::Guarded<PtySession> {
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", home.path().display().to_string())
        .env("NO_COLOR", "1")
        .env("LANG", "C.UTF-8")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env_remove("COLORTERM")
        .env_remove("TERM")
        .current_dir(home.path());
    for (name, value) in environment {
        command = command.env(name, value);
    }
    Executor::detached()
        .run_pty(&command, WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal")
}

/// A cursor-movement or erase sequence — anything but colour.
fn cursor_control(text: &str) -> Option<String> {
    text.match_indices('\u{1b}').find_map(|(at, _)| {
        let tail = &text[at + 1..];
        let csi = tail.strip_prefix('[');
        let end = csi.and_then(|csi| csi.find(|c: char| !c.is_ascii_digit() && c != ';'));
        let colour = csi
            .zip(end)
            .is_some_and(|(csi, end)| csi[end..].starts_with('m'));
        (!colour).then(|| tail.chars().take(8).collect())
    })
}

#[test]
fn should_show_a_live_jobs_frames_on_fg_where_the_terminal_cannot_be_repainted() {
    // ADR-1166 for `fg` (docs/STATE.md, F1 remediation): at a terminal whose output may not be
    // repainted the job's table is appended frame by frame while it runs — not withheld until it
    // ends — with no cursor movement, and Ctrl-C ends it with the status it always had.
    for (arguments, environment) in [
        (&[][..], &[("TERM", "dumb")][..]),
        (&["--plain"][..], &[("TERM", "xterm-256color")][..]),
    ] {
        let home = scratch();
        let mut shell = interactive(&home, arguments, environment);
        read_until(&mut shell, "> ", Duration::from_secs(20));
        shell
            .write_all(b"watch process --every 200ms &\r")
            .expect("input");
        read_until(&mut shell, "[%1]", Duration::from_secs(20));
        // The prompt after the job's notice, so `fg` is typed at it rather than ahead of it.
        read_until(&mut shell, "> ", Duration::from_secs(20));
        shell.write_all(b"fg %1\r").expect("input");
        let mut seen = read_until(&mut shell, "fg %1", Duration::from_secs(20));
        let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(20));
        while Instant::now() < deadline
            && !seen
                .split_once("fg %1")
                .is_some_and(|(_, after)| after.contains("PID"))
        {
            seen.push_str(&read_until(&mut shell, "PID", Duration::from_millis(300)));
        }
        // What the terminal received after the line was committed and before Ctrl-C: past the
        // last drawing of the typed line, and the line end that commits it.
        let while_running = seen
            .rsplit_once("fg %1")
            .and_then(|(_, after)| after.split_once("\r\n"))
            .map(|(_, after)| after.to_owned())
            .unwrap_or_default();
        shell.write_all(&[0x03]).expect("Ctrl-C");
        shell.write_all(b"echo \"after-fg-$?\"\r").expect("input");
        // The status itself, not the marker: the terminal echoes the typed line while the job
        // may still print, so "after-fg-" alone can match the echo of the command.
        seen.push_str(&read_until(
            &mut shell,
            "after-fg-130",
            Duration::from_secs(20),
        ));
        seen.push_str(&read_until(&mut shell, "\n", Duration::from_secs(2)));
        assert!(
            while_running.contains("PID"),
            "{arguments:?} {environment:?}: the job's rows are shown while it runs: {seen:?}"
        );
        assert!(
            seen.contains("after-fg-130"),
            "{arguments:?} {environment:?}: Ctrl-C ends the job as before: {seen:?}"
        );
        assert_eq!(
            cursor_control(&while_running),
            None,
            "{arguments:?} {environment:?}: appended, never redrawn: {while_running:?}"
        );
        shell.write_all(b"exit 0\r").expect("input");
        let _ = shell.wait_timeout(Duration::from_secs(20));
    }
}
