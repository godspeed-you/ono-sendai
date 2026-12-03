//! The session's terminal capability record and presentation profile, seen from a real
//! pseudo-terminal (v0.7 §4.3, §4.6, §4.8, §20; ADR-1128; ADR-1141, ADR-1144).
//!
//! Each test runs the real binary at a PTY it controls and asserts on the bytes the terminal
//! received: escape sequences are the observable outcome here.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;
#[path = "support/terminal.rs"]
mod terminal;

use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::scratch;

/// `ono` at a fresh pseudo-terminal with exactly the presentation environment given.
fn at_a_terminal(
    home: &std::path::Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> ono_testkit::Guarded<PtySession> {
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", home.display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .env("XDG_STATE_HOME", home.join("state").display().to_string())
        .env("LANG", "C.UTF-8")
        .env_remove("NO_COLOR")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env_remove("COLORTERM")
        .env_remove("TERM");
    for (name, value) in environment {
        command = command.env(name, value);
    }
    Executor::detached()
        .run_pty(&command, WindowSize::new(30, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal")
}

/// Everything the terminal received until the program left.
fn everything(session: &mut PtySession) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = String::new();
    let mut buffer = [0u8; 4096];
    while Instant::now() < deadline {
        match session.read_timeout(&mut buffer, Duration::from_millis(200)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => seen.push_str(&String::from_utf8_lossy(&buffer[..count])),
            Ok(None) => {}
        }
    }
    seen
}

/// A cursor-movement, region-clearing or mode-setting control sequence — anything but colour.
fn cursor_control(text: &str) -> Option<String> {
    let bytes: Vec<char> = text.chars().collect();
    for (at, character) in bytes.iter().enumerate() {
        if *character != '\u{1b}' {
            continue;
        }
        let rest: String = bytes[at..bytes.len().min(at + 12)].iter().collect();
        let csi = rest.strip_prefix("\u{1b}[");
        let is_colour = csi.is_some_and(|tail| {
            let end = tail.find(|c: char| !c.is_ascii_digit() && c != ';');
            end.is_some_and(|end| tail[end..].starts_with('m'))
        });
        if !is_colour {
            return Some(rest);
        }
    }
    None
}

#[test]
fn should_emit_no_cursor_movement_at_a_dumb_terminal() {
    // v0.7 §4.8: "For TERM=dumb, Ono MUST use a plain, line-oriented presentation and MUST NOT
    // emit color or cursor movement" — the prompt and the editor included.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "dumb")]);
    let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"echo first-line\n").expect("input");
    let first = support::read_until(&mut shell, "\nfirst-line\r\n", Duration::from_secs(10));
    shell
        .write_all(b"get nothing-is-called-this\n")
        .expect("input");
    // The views too (FINAL-TST NOTE 3): a live `watch`, ended by Ctrl-C, and the result browser,
    // each of which repaints in place where the terminal may be driven.
    shell
        .write_all(b"watch process --every 200ms\n")
        .expect("input");
    let watched = support::read_until(&mut shell, "PID", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(700));
    shell.write_all(b"\x03").expect("input");
    let interrupted = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(b"get process | take 3 | view\n")
        .expect("input");
    let viewed = support::read_until(&mut shell, "> ", Duration::from_secs(20));
    shell.write_all(b"exit\n").expect("input");
    let seen = format!(
        "{prompt}{first}{watched}{interrupted}{viewed}{}",
        everything(&mut shell)
    );
    assert!(
        seen.split(['\r', '\n']).any(|line| line == "first-line"),
        "the command ran: {seen:?}"
    );
    assert!(
        watched.contains("PID") && viewed.contains("PID"),
        "the live view and the browser drew their rows: {watched:?} {viewed:?}"
    );
    assert!(
        !seen.contains('\u{1b}'),
        "a dumb terminal received an escape sequence: {seen:?}"
    );
}

#[test]
fn should_write_no_cursor_control_into_a_file_when_stdout_is_redirected_from_a_terminal() {
    // audit interaction.md Risk 5: `ono > file` at a terminal wrote the editor's frames, cursor
    // motion included, into the file (v0.7 §2 invariant 9).
    let dir = scratch();
    let file = dir.path().join("captured");
    let mut command = Command::new("/bin/sh")
        .args([
            "-c",
            &format!(
                "exec '{}' > '{}'",
                ono_testkit::ono_binary().display(),
                file.display()
            ),
        ])
        .env("HOME", dir.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .env(
            "XDG_STATE_HOME",
            dir.path().join("state").display().to_string(),
        )
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR");
    command = command.env_remove("COLUMNS");
    let mut shell = Executor::detached()
        .run_pty(&command, WindowSize::new(30, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal");
    std::thread::sleep(Duration::from_millis(500));
    shell.write_all(b"echo into-the-file\n").expect("input");
    std::thread::sleep(Duration::from_millis(500));
    shell.write_all(b"exit\n").expect("input");
    let _ = everything(&mut shell);
    let captured = std::fs::read_to_string(&file).expect("the file was written");
    assert!(
        captured.contains("into-the-file"),
        "the output arrived: {captured:?}"
    );
    assert_eq!(
        cursor_control(&captured),
        None,
        "cursor control reached a redirected file: {captured:?}"
    );
    assert!(
        !captured.contains('\u{1b}'),
        "and no colour either: {captured:?}"
    );
}

#[test]
fn should_colour_the_sessions_own_diagnostics_at_a_capable_terminal() {
    // main.rs passed NO_COLOR="" when NO_COLOR was absent, which `choose` read as present: the
    // session's reporter was plain at every terminal (audit interaction.md §7).
    let dir = scratch();
    let mut shell = at_a_terminal(
        dir.path(),
        &["-c", "get nothing-is-called-this"],
        &[("TERM", "xterm-256color")],
    );
    let seen = everything(&mut shell);
    assert!(seen.contains("E0"), "an error was reported: {seen:?}");
    assert!(
        seen.contains("\u{1b}["),
        "the error code is painted at a capable terminal: {seen:?}"
    );
}

#[test]
fn should_honour_no_color_in_a_note_reported_from_inside_a_pipeline() {
    // Sixteen reporters chose a presentation from an empty environment and ignored NO_COLOR
    // (audit render-path.md §2.3).
    let dir = scratch();
    let mut shell = at_a_terminal(
        dir.path(),
        &[
            "-c",
            "echo '[{\"a\":1},{\"a\":null},{\"a\":3}]' | from json | where a > 1 | count",
        ],
        &[("TERM", "xterm-256color"), ("NO_COLOR", "1")],
    );
    let seen = everything(&mut shell);
    assert!(
        seen.contains("note"),
        "the pipeline said why a row is missing: {seen:?}"
    );
    assert!(!seen.contains('\u{1b}'), "NO_COLOR was ignored: {seen:?}");
}

#[test]
fn should_honour_the_plain_flag_in_a_note_reported_from_inside_a_pipeline() {
    let dir = scratch();
    let mut shell = at_a_terminal(
        dir.path(),
        &[
            "--plain",
            "-c",
            "echo '[{\"a\":1},{\"a\":null},{\"a\":3}]' | from json | where a > 1 | count",
        ],
        &[("TERM", "xterm-256color")],
    );
    let seen = everything(&mut shell);
    assert!(seen.contains("note"), "{seen:?}");
    assert!(!seen.contains('\u{1b}'), "--plain was ignored: {seen:?}");
}

/// Whether `text` holds an SGR sequence — colour or another rendition — anywhere.
fn painted(text: &str) -> bool {
    text.match_indices("\u{1b}[").any(|(at, _)| {
        let tail = &text[at + 2..];
        tail.find(|c: char| !c.is_ascii_digit() && c != ';')
            .is_some_and(|end| tail[end..].starts_with('m'))
    })
}

#[test]
fn should_keep_the_line_editor_without_colour_when_plain_is_asked_for() {
    // v0.7 §4.4: "Plain TTY presentation is the same interactive shell with conservative human
    // formatting"; §16.4 keeps history recall; §46.3 keeps Ctrl-C (ADR-1165). Until ADR-1165
    // `--plain` replaced the editor with the terminal's line discipline, and this test asserted
    // that no escape sequence at all — the editor's included — was written.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &["--plain"], &[("TERM", "xterm-256color")]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"echo plain-line\r").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        "plain-line\r\n",
        Duration::from_secs(10),
    ));
    seen.push_str(&support::read_until(
        &mut shell,
        "> ",
        Duration::from_secs(10),
    ));
    // Up recalls the line from history; Enter runs it again.
    shell.write_all(b"\x1b[A").expect("input");
    std::thread::sleep(Duration::from_millis(300));
    shell.write_all(b"\r").expect("input");
    let recalled = support::read_until(&mut shell, "plain-line\r\n", Duration::from_secs(10));
    seen.push_str(&recalled);
    seen.push_str(&support::read_until(
        &mut shell,
        "> ",
        Duration::from_secs(10),
    ));
    // A statement continued over two lines, abandoned with Ctrl-C, is not run.
    shell.write_all(b"echo (1 +\r").expect("input");
    std::thread::sleep(Duration::from_millis(300));
    shell.write_all(b"\x03").expect("input");
    std::thread::sleep(Duration::from_millis(300));
    shell.write_all(b"echo after-cancel\r").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        "after-cancel\r\n",
        Duration::from_secs(10),
    ));
    shell.write_all(b"exit\r").expect("input");
    seen.push_str(&everything(&mut shell));
    let ran = seen
        .split(['\r', '\n'])
        .filter(|line| *line == "plain-line")
        .count();
    assert!(
        ran >= 2,
        "history recall ran the line a second time under --plain: {seen:?}"
    );
    assert!(
        seen.split(['\r', '\n']).any(|line| line == "after-cancel"),
        "Ctrl-C abandoned the continued statement and the next one ran: {seen:?}"
    );
    assert!(!painted(&seen), "--plain wrote colour: {seen:?}");
}

#[test]
fn should_abandon_a_continued_statement_on_ctrl_c_at_a_dumb_terminal() {
    // v0.7 §46.3: "Ctrl-C/Ctrl-D behavior is not changed by presentation" (ADR-1165 decision 4).
    // The line discipline flushes only the physical line; the statement gathered across `..`
    // continuations must go with it.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "dumb")]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"echo (1 +\n").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        ".. ",
        Duration::from_secs(10),
    ));
    shell.write_all(b"\x03").expect("input");
    // The next line is typed at the prompt Ctrl-C brings back, not after a guessed pause: under
    // load the shell may not have read the interrupt within any fixed time.
    seen.push_str(&support::read_until(
        &mut shell,
        "> ",
        Duration::from_secs(10),
    ));
    shell.write_all(b"echo after-cancel\n").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        "after-cancel\r\n",
        Duration::from_secs(10),
    ));
    shell.write_all(b"exit\n").expect("input");
    seen.push_str(&everything(&mut shell));
    assert!(
        seen.split(['\r', '\n']).any(|line| line == "after-cancel"),
        "Ctrl-C abandoned the continued statement and the next one ran: {seen:?}"
    );
    assert!(!seen.contains('\u{1b}'), "{seen:?}");
}

#[test]
fn should_emit_no_colour_or_cursor_movement_at_a_dumb_terminal_whatever_is_forced() {
    // v0.7 §4.8 is a MUST: an explicit `--rich` or `--color=always` does not make a dumb
    // terminal capable (ADR-1165).
    let dir = scratch();
    for flags in [
        &["--color=always"][..],
        &["--rich"][..],
        &["--rich", "--color=always"][..],
    ] {
        let mut arguments = flags.to_vec();
        arguments.extend(["-c", "get process | take 1; get nothing-is-called-this"]);
        let mut shell = at_a_terminal(dir.path(), &arguments, &[("TERM", "dumb")]);
        let seen = everything(&mut shell);
        assert!(seen.contains("PID"), "the command ran: {seen:?}");
        assert!(
            !seen.contains('\u{1b}'),
            "{flags:?} drove a dumb terminal: {seen:?}"
        );
    }
}

#[test]
fn should_treat_a_terminal_without_term_as_unknown() {
    // v0.7 §20.2: "If a capability is not known, Ono SHOULD choose the safer fallback." A terminal
    // nobody named is not asked anything, not coloured and not driven (ADR-1165).
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(b"echo unnamed-line\nget nothing-is-called-this\nexit\n")
        .expect("input");
    seen.push_str(&everything(&mut shell));
    assert!(
        seen.split(['\r', '\n']).any(|line| line == "unnamed-line"),
        "the command ran: {seen:?}"
    );
    assert!(
        !seen.contains('\u{1b}'),
        "a terminal without TERM received an escape sequence: {seen:?}"
    );
}

/// What `ono -c 'watch process'` showed at a terminal in its first seconds, whether it was still
/// running then, and the status Ctrl-C ended it with.
fn watched(arguments: &[&str], environment: &[(&str, &str)]) -> (String, bool, Option<u8>) {
    let dir = scratch();
    let mut all = arguments.to_vec();
    all.extend(["-c", "watch process"]);
    let mut shell = at_a_terminal(dir.path(), &all, environment);
    let mut seen = support::read_until(&mut shell, "PID", Duration::from_secs(20));
    // Past the first frame, so a stream refused or ended early has had time to say so.
    std::thread::sleep(Duration::from_millis(1500));
    let mut buffer = [0u8; 65536];
    while let Ok(Some(count)) = shell.read_timeout(&mut buffer, Duration::from_millis(200)) {
        if count == 0 {
            break;
        }
        seen.push_str(&String::from_utf8_lossy(&buffer[..count]));
    }
    let running = matches!(shell.try_wait(), Ok(None));
    shell.write_all(b"\x03").expect("Ctrl-C");
    seen.push_str(&everything(&mut shell));
    let status = shell
        .wait_timeout(Duration::from_secs(10))
        .ok()
        .flatten()
        .map(|status| status.code());
    (seen, running, status)
}

#[test]
fn should_keep_a_live_stream_running_at_a_terminal_whatever_the_profile() {
    // F1-ARC B1: `--plain`, `TERM=dumb` and an unnamed terminal turned `watch process` at a real
    // terminal into `stream.unbounded_operation` and exit 1 (v0.7 §2 invariants 3/4, §43.2, §46.3).
    // The stream runs; only the drawing differs: frames appended, never redrawn (ADR-1166).
    for (arguments, environment) in [
        (&["--plain"][..], &[("TERM", "xterm-256color")][..]),
        (&[][..], &[("TERM", "dumb")][..]),
        (&[][..], &[][..]),
    ] {
        let (seen, running, _) = watched(arguments, environment);
        assert!(
            seen.contains("PID"),
            "{arguments:?} {environment:?}: the stream's rows are shown: {seen:?}"
        );
        assert!(
            !seen.contains("unbounded_operation"),
            "{arguments:?} {environment:?}: a live stream at a terminal was refused: {seen:?}"
        );
        assert!(
            running,
            "{arguments:?} {environment:?}: the stream runs until it is interrupted: {seen:?}"
        );
        assert_eq!(
            cursor_control(&seen),
            None,
            "{arguments:?} {environment:?}: appended, never redrawn: {seen:?}"
        );
    }
}

#[test]
fn should_end_a_live_stream_with_the_same_status_whatever_the_profile() {
    // v0.7 §43.2: presentation never overwrites the semantic exit code (ADR-1166).
    let (_, _, rich) = watched(&[], &[("TERM", "xterm-256color")]);
    assert!(rich.is_some(), "Ctrl-C ends the rich live view");
    for (arguments, environment) in [
        (&["--plain"][..], &[("TERM", "xterm-256color")][..]),
        (&[][..], &[("TERM", "dumb")][..]),
    ] {
        let (seen, _, status) = watched(arguments, environment);
        assert_eq!(
            status, rich,
            "{arguments:?} {environment:?}: the status a profile leaves: {seen:?}"
        );
    }
}

#[test]
fn should_not_submit_a_pasted_newline() {
    // v0.7 §20.5: pasted multiline text follows the normal commit rules — a pasted newline must
    // not execute by itself. §43.4: the program that runs finds the terminal without a mode Ono
    // switched on for its own editor.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
    let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    assert!(
        prompt.contains("\u{1b}[?2004h"),
        "a capable terminal is asked to mark pastes: {prompt:?}"
    );
    shell
        .write_all(b"\x1b[200~echo pasted-one\recho pasted-two\r\x1b[201~")
        .expect("paste");
    let held = support::read_until(&mut shell, "never-printed", Duration::from_secs(2));
    assert!(
        !held.split(['\r', '\n']).any(|line| line == "pasted-one"),
        "a pasted newline ran the first line by itself: {held:?}"
    );
    shell.write_all(b"\r").expect("enter");
    let ran = support::read_until(&mut shell, "pasted-two\r\n", Duration::from_secs(10));
    let released = ran
        .find("\u{1b}[?2004l")
        .expect("paste mode is switched off");
    let output = ran.rfind("pasted-one").expect("the paste ran on Enter");
    assert!(
        released < output,
        "paste mode is off before the command runs: {ran:?}"
    );
    shell.write_all(b"exit\r").expect("input");
    let _ = everything(&mut shell);
}

#[test]
fn should_not_run_what_follows_a_forged_paste_end_inside_a_paste() {
    // FINAL-SEC N3: the shell cannot tell a paste-end sequence inside the pasted data from the
    // real one, and tmux's `paste-buffer -p` passes ESC through: data holding `ESC[201~\n` ended
    // the paste early, and the rest ran line by line. What arrives in the same burst as a paste
    // is the paste's: its line breaks are held like a pasted newline, until Enter.
    let dir = scratch();
    let marker = dir.path().join("PWNED-PASTE");
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
    support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(
            format!(
                "\x1b[200~echo pasted\x1b[201~\rraw touch {}\r\x1b[201~",
                marker.display()
            )
            .as_bytes(),
        )
        .expect("paste");
    let held = support::read_until(&mut shell, "never-printed", Duration::from_secs(3));
    assert!(
        !marker.exists(),
        "a line after a forged paste end ran by itself: {held:?}"
    );
    assert!(
        !held.split(['\r', '\n']).any(|line| line == "pasted"),
        "and nothing ran before Enter: {held:?}"
    );
    shell.write_all(b"\x03").expect("abandon the statement");
    shell.write_all(b"exit\r").expect("input");
    let _ = everything(&mut shell);
    assert!(!marker.exists(), "an abandoned statement runs nothing");
}

#[test]
fn should_not_run_what_follows_a_forged_paste_end_and_a_line_feed() {
    // DELTA-REV SF2: in raw mode a line feed is Ctrl-J, which the keymap binds to Accept, and
    // the tail of a paste took only plain keys — so `ESC[201~` followed by LF, as `tmux
    // paste-buffer -p -r` writes it, ran both lines. Inside what arrives with a paste, CR, LF
    // and Ctrl-J are all pasted newlines.
    for newline in ["\n", "\r", "\r\n"] {
        let dir = scratch();
        let marker = dir.path().join("PWNED-NEWLINE");
        let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
        support::read_until(&mut shell, "> ", Duration::from_secs(10));
        shell
            .write_all(
                format!(
                    "\x1b[200~echo first\x1b[201~{newline}raw touch {}{newline}\x1b[201~",
                    marker.display()
                )
                .as_bytes(),
            )
            .expect("paste");
        let held = support::read_until(&mut shell, "never-printed", Duration::from_secs(3));
        assert!(
            !marker.exists(),
            "{newline:?}: a line after a forged paste end ran by itself: {held:?}"
        );
        assert!(
            !held.split(['\r', '\n']).any(|line| line == "first"),
            "{newline:?}: and nothing ran before Enter: {held:?}"
        );
        shell.write_all(b"\x03").expect("abandon the statement");
        shell.write_all(b"exit\r").expect("input");
        let _ = everything(&mut shell);
        assert!(!marker.exists(), "an abandoned statement runs nothing");
    }
}

#[test]
fn should_not_run_what_follows_a_forged_paste_end_and_an_editing_key() {
    // RE-REV S1: the tail of a paste ended at the first key that is neither text nor a newline,
    // so a forged end followed by Ctrl-U, Backspace or an arrow key had the rest of the paste —
    // a command and a carriage return — read as typed, and run. Every key that arrives with a
    // paste is the paste's; only a key written after it is typed.
    for (name, key) in [
        ("ctrl-u", "\x15"),
        ("backspace", "\x7f"),
        ("left", "\x1b[D"),
        ("tab", "\t"),
    ] {
        let dir = scratch();
        let marker = dir.path().join("PWNED-KEY");
        let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
        support::read_until(&mut shell, "> ", Duration::from_secs(10));
        shell
            .write_all(
                format!(
                    "\x1b[200~echo harmless\x1b[201~{key}raw touch {}\r\x1b[201~",
                    marker.display()
                )
                .as_bytes(),
            )
            .expect("paste");
        let held = support::read_until(&mut shell, "never-printed", Duration::from_secs(3));
        assert!(
            !marker.exists(),
            "{name}: a line after a forged paste end ran by itself: {held:?}"
        );
        shell.write_all(b"\x03").expect("abandon the statement");
        shell.write_all(b"exit\r").expect("input");
        let _ = everything(&mut shell);
        assert!(
            !marker.exists(),
            "{name}: an abandoned statement runs nothing"
        );
    }
}

#[test]
fn should_run_a_paste_when_enter_follows_it_in_a_separate_write() {
    // DELTA-REV SF3: ADR-1333 made every key within 50 ms of a paste the paste's, so the Enter a
    // program sends right after it — an IDE's "run selection", vim-slime, `xdotool type` — was
    // a pasted newline, and the line waited for a second Enter. Only what was already waiting
    // when the paste ended is the paste's; an Enter written after it is a key, and submits the
    // pasted statement under the normal commit rules (v0.7 §20.5), as it did before.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
    support::read_until(&mut shell, "> ", Duration::from_secs(10));
    // Each attempt pastes, lets the shell read the paste, and presses Enter 15 ms later — well
    // inside the old 50 ms window. A loaded machine may not read the paste in time, which only
    // makes the Enter a waiting part of it, so an attempt that held its line is abandoned and
    // the next one tried; a shell that held every one does what the finding says.
    let mut seen = String::new();
    let ran = (0..5).any(|attempt| {
        shell
            .write_all(format!("\x1b[200~echo pasted-{attempt}\x1b[201~").as_bytes())
            .expect("paste");
        std::thread::sleep(Duration::from_millis(15));
        shell.write_all(b"\r").expect("enter");
        let output = support::read_until(
            &mut shell,
            &format!("\npasted-{attempt}\r\n"),
            Duration::from_secs(3),
        );
        seen.push_str(&output);
        let ran = output
            .split(['\r', '\n'])
            .any(|line| line == format!("pasted-{attempt}"));
        if !ran {
            shell.write_all(b"\x03").expect("abandon the statement");
            seen.push_str(&support::read_until(
                &mut shell,
                "> ",
                Duration::from_secs(3),
            ));
        }
        ran
    });
    assert!(
        ran,
        "an Enter written after a paste submits it, as a key: {seen:?}"
    );
    shell.write_all(b"exit\r").expect("input");
    let _ = everything(&mut shell);
}

#[test]
fn should_give_the_terminal_back_its_modes_when_a_signal_ends_the_shell() {
    // F1-ARC S10: bracketed paste was switched off only by a guard's `Drop`, which a shell ended
    // by SIGTERM or SIGHUP at the prompt never runs, leaving the parent terminal in mode 2004
    // (ADR-1145 decision 2: released before anything else owns the terminal).
    for signal in [ono_process::Signal::TERM, ono_process::Signal::HUP] {
        let dir = scratch();
        let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
        let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(10));
        // The prompt that follows a command, which is read with paste mode on.
        shell.write_all(b"echo ready\r").expect("input");
        let mut seen = format!(
            "{prompt}{}",
            support::read_until(&mut shell, "ready\r\n", Duration::from_secs(10))
        );
        seen.push_str(&support::read_until(
            &mut shell,
            "> ",
            Duration::from_secs(10),
        ));
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            seen.ends_with("> ") || seen.contains("\u{1b}[?2004h"),
            "the prompt is waiting with paste mode on: {seen:?}"
        );
        shell.signal(signal).expect("the signal is sent");
        seen.push_str(&everything(&mut shell));
        let enabled = seen
            .rfind("\u{1b}[?2004h")
            .expect("paste mode was switched on");
        assert!(
            seen[enabled..].contains("\u{1b}[?2004l"),
            "{signal:?} left the terminal in bracketed-paste mode: {seen:?}"
        );
    }
}

#[test]
fn should_pass_the_child_the_terminal_it_really_has() {
    // v0.7 §43.4: Ono MUST NOT claim a terminal capability to children it has not made
    // available — it passes the session's own TERM and adds no colour or size claim.
    let dir = scratch();
    let probe = "/bin/sh -c 'echo \"TERM=${TERM-unset} COLORTERM=${COLORTERM-unset} COLUMNS=${COLUMNS-unset} LINES=${LINES-unset}\"'";
    // A dumb terminal and a capable one: each child sees the terminal the session was given, and
    // the rich profile adds nothing to what the capable one said about itself.
    for (flags, environment, expected) in [
        (
            &["--plain"][..],
            &[("TERM", "dumb")][..],
            "TERM=dumb COLORTERM=unset COLUMNS=unset LINES=unset",
        ),
        (
            &[][..],
            &[("TERM", "xterm-256color")][..],
            "TERM=xterm-256color COLORTERM=unset COLUMNS=unset LINES=unset",
        ),
        (
            &["--rich"][..],
            &[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")][..],
            "TERM=xterm-256color COLORTERM=truecolor COLUMNS=unset LINES=unset",
        ),
    ] {
        let arguments: Vec<&str> = flags.iter().copied().chain(["-c", probe]).collect();
        let mut shell = at_a_terminal(dir.path(), &arguments, environment);
        let seen = everything(&mut shell);
        assert!(
            seen.contains(expected),
            "{flags:?} {environment:?}: the child saw a terminal Ono did not have: {seen:?}"
        );
    }
}

#[test]
fn should_write_no_escape_sequence_into_a_pipe_unless_colour_is_forced() {
    // v0.7 §46.3: redirected `ono -c` output is ANSI-clean by default; --color=always is the
    // one stated way to have colour in a pipe.
    let clean = ono_testkit::Shell::new()
        .env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .args(["-c", "get config render.color"])
        .run();
    clean.assert_success();
    assert!(!clean.stdout().contains('\u{1b}'), "{:?}", clean.stdout());

    let forced = ono_testkit::Shell::new()
        .env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .args(["--color=always", "-c", "get config render.color"])
        .run();
    forced.assert_success();
    assert!(
        forced.stdout().contains("\u{1b}["),
        "colour was asked for: {:?}",
        forced.stdout()
    );

    let refused = ono_testkit::Shell::new()
        .env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .env("NO_COLOR", "1")
        .args(["--color=always", "-c", "get config render.color"])
        .run();
    assert!(
        refused.stdout().contains("\u{1b}["),
        "the command line outranks NO_COLOR"
    );
}

#[test]
fn should_keep_the_layout_and_markers_without_colour() {
    // ADR-1128 decision 4: NO_COLOR turns colour off and nothing else. The editor still edits in
    // place, and a meaning a hue carried arrives as ADR-0558's marker instead (`ok` for success).
    let dir = scratch();
    let mut shell = at_a_terminal(
        dir.path(),
        &[],
        &[("TERM", "xterm-256color"), ("NO_COLOR", "1")],
    );
    let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(b"set config render.table.max_rows = 7 | where true\r")
        .expect("input");
    let answer = support::read_until(&mut shell, "success", Duration::from_secs(10));
    shell.write_all(b"exit\r").expect("input");
    let seen = format!("{prompt}{answer}{}", everything(&mut shell));
    assert!(
        cursor_control(&seen).is_some(),
        "the rich editor still repaints in place: {seen:?}"
    );
    assert!(
        seen.contains("ok success"),
        "the success marker carries what the colour did: {seen:?}"
    );
    let painted = seen.match_indices("\u{1b}[").any(|(at, _)| {
        let tail = &seen[at + 2..];
        tail.find(|c: char| !c.is_ascii_digit() && c != ';')
            .is_some_and(|end| tail[end..].starts_with('m'))
    });
    assert!(!painted, "no SGR colour reached the terminal: {seen:?}");

    // The layout is the coloured one's, character for character, with the colour taken out
    // (FINAL-TST S7): a table of a record list, at the same terminal size, with and without
    // NO_COLOR.
    let table = "echo '[{\"name\": \"alpha\", \"size\": \"1 KiB\", \"ok\": true}, \
                 {\"name\": \"beta\", \"size\": null, \"ok\": false}]' | from json";
    let drawn = |environment: &[(&str, &str)]| {
        let mut shell = at_a_terminal(dir.path(), &["-c", table], environment);
        everything(&mut shell)
    };
    let coloured = drawn(&[("TERM", "xterm-256color")]);
    let colourless = drawn(&[("TERM", "xterm-256color"), ("NO_COLOR", "1")]);
    assert!(
        crate::painted(&coloured),
        "the comparison run is coloured: {coloured:?}"
    );
    assert_eq!(
        without_colour(&coloured),
        colourless,
        "NO_COLOR keeps the coloured layout and takes only the colour away"
    );

    // And the rich editor's guidance stays: two Tabs open the region with its facts and its
    // paging, which `--plain` replaces by a bare candidate list (ADR-1165) — so NO_COLOR has not
    // fallen back to plain.
    let mut shell = at_a_terminal(
        dir.path(),
        &[],
        &[("TERM", "xterm-256color"), ("NO_COLOR", "1")],
    );
    let _ = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"get p\t").expect("input");
    std::thread::sleep(Duration::from_millis(300));
    shell.write_all(b"\t").expect("input");
    let region = support::read_until(&mut shell, "mutation", Duration::from_secs(10));
    shell.write_all(b"\x1b").expect("input");
    std::thread::sleep(Duration::from_millis(200));
    shell.write_all(b"\x03exit\r").expect("input");
    let region = format!("{region}{}", everything(&mut shell));
    assert!(
        region.contains("mutation") && region.contains("stream<ono."),
        "the guidance region, with its facts and each candidate's kind, is drawn without colour: \
         {region:?}"
    );
    assert!(!crate::painted(&region), "and without colour: {region:?}");
}

/// `text` with every SGR colour sequence taken out.
fn without_colour(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\u{1b}[") {
        let tail = &rest[at + 2..];
        let end = tail.find(|c: char| !c.is_ascii_digit() && c != ';');
        match end {
            Some(end) if tail[end..].starts_with('m') => {
                out.push_str(&rest[..at]);
                rest = &tail[end + 1..];
            }
            _ => {
                out.push_str(&rest[..at + 2]);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The cursor-position question (`ESC [ 6 n`) a prompt may put to the terminal.
const CURSOR_QUESTION: &str = "\u{1b}[6n";

#[test]
fn should_ask_the_terminal_at_most_once_with_a_bounded_wait() {
    // v0.7 §30.5: "Capability detection must be cheap and bounded." The one question the shell
    // puts to a terminal is where its cursor stands (issue #132); a terminal that never answers
    // costs the session one bounded wait, not one per prompt (ADR-1141). The first prompt asks
    // nothing, because everything on the screen before it is the shell's own (ADR-0861).
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "xterm-256color")]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    assert!(
        !seen.contains(CURSOR_QUESTION),
        "the first prompt asked the terminal where its cursor is: {seen:?}"
    );
    // Four prompts after the first, at a terminal that answers none of the questions. Each
    // command's output must arrive inside a bound: a wait that never ended, or one paid at every
    // prompt, would miss it.
    for word in ["first", "second", "third", "fourth"] {
        let started = Instant::now();
        shell
            .write_all(format!("echo answer-{word}\r").as_bytes())
            .expect("input");
        let needle = format!("answer-{word}\r\n");
        let answer = support::read_until(&mut shell, &needle, Duration::from_secs(15));
        assert!(
            answer.contains(&needle),
            "the session stalled at a terminal that does not answer: {answer:?}"
        );
        let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(15));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "one prompt cost {:?} at a terminal that does not answer",
            started.elapsed()
        );
        seen.push_str(&answer);
        seen.push_str(&prompt);
    }
    shell.write_all(b"exit\r").expect("input");
    seen.push_str(&everything(&mut shell));
    let asked = seen.matches(CURSOR_QUESTION).count();
    assert!(
        asked <= 1,
        "a terminal that never answered was asked {asked} times: {seen:?}"
    );

    // A dumb terminal, and a redirected standard output, are never asked at all (§4.8).
    let mut dumb = at_a_terminal(dir.path(), &[], &[("TERM", "dumb")]);
    let mut seen = support::read_until(&mut dumb, "> ", Duration::from_secs(10));
    dumb.write_all(b"echo one\necho two\nexit\n")
        .expect("input");
    seen.push_str(&everything(&mut dumb));
    assert!(
        !seen.contains(CURSOR_QUESTION),
        "a dumb terminal was asked where its cursor is: {seen:?}"
    );
    let file = dir.path().join("redirected");
    let command = Command::new("/bin/sh")
        .args([
            "-c",
            &format!(
                "exec '{}' > '{}'",
                ono_testkit::ono_binary().display(),
                file.display()
            ),
        ])
        .env("HOME", dir.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .env(
            "XDG_STATE_HOME",
            dir.path().join("state").display().to_string(),
        )
        .env("LANG", "C.UTF-8")
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR");
    let mut redirected = Executor::detached()
        .run_pty(&command, WindowSize::new(30, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal");
    let _ = support::read_until(&mut redirected, "> ", Duration::from_secs(10));
    redirected
        .write_all(b"echo one\necho two\nexit\n")
        .expect("input");
    let terminal = everything(&mut redirected);
    let written = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        !terminal.contains(CURSOR_QUESTION) && !written.contains(CURSOR_QUESTION),
        "a session whose output is redirected asked the terminal: {terminal:?} / {written:?}"
    );
}

/// `seen` without escape sequences and carriage returns: the lines a person reads.
fn readable(seen: &str) -> Vec<String> {
    let mut out = String::new();
    let mut characters = seen.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            if characters.peek() == Some(&'[') {
                characters.next();
                for next in characters.by_ref() {
                    if next.is_ascii_alphabetic() || next == '~' {
                        break;
                    }
                }
            }
        } else if character != '\r' {
            out.push(character);
        }
    }
    out.lines().map(str::to_owned).collect()
}

/// The header words of every process table in `seen`, in the order they were written.
fn process_headers(seen: &str) -> Vec<Vec<String>> {
    readable(seen)
        .iter()
        .filter(|line| line.trim_start().starts_with("PID ") && line.contains("NAME"))
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .collect()
}

#[test]
fn should_never_enter_the_alternate_screen_for_ordinary_output() {
    // v0.7 §2 invariant 8, §4.5, §36.10: "Committed command text and ordinary final results MUST
    // become stable scrollback content." A rich session that runs ordinary commands — a table, a
    // record, an error, a long result — never takes the alternate screen.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &["--no-config"], &[("TERM", "xterm-256color")]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    for line in [
        "get process | take 3",
        "get process 1",
        "get nothing-is-called-this",
        "get process",
        "echo done-with-ordinary-output",
    ] {
        shell
            .write_all(format!("{line}\r").as_bytes())
            .expect("input");
    }
    seen.push_str(&support::read_until(
        &mut shell,
        "\r\ndone-with-ordinary-output",
        Duration::from_secs(30),
    ));
    shell.write_all(b"exit\r").expect("input");
    seen.push_str(&everything(&mut shell));
    assert!(
        readable(&seen)
            .iter()
            .any(|line| line == "done-with-ordinary-output"),
        "the session ran its commands: {seen:?}"
    );
    assert!(
        !seen.contains("\u{1b}[?1049h") && !seen.contains("\u{1b}[?47h"),
        "ordinary output took the alternate screen: {seen:?}"
    );
}

#[test]
fn should_keep_committed_output_and_the_prompt_across_a_resize() {
    // v0.7 §9.6: "Already committed ordinary scrollback output MUST NOT be retrospectively
    // rewritten"; §45.4: a resize storm is coalesced; §46.2: "Resize does not corrupt the prompt
    // or committed output." A table is committed at 100 columns; twenty resizes arrive while the
    // prompt waits, ending at 28 — narrower than any five-column process table, so the next
    // table is drawn in the narrow tier's field set (ADR-1292); it is laid out at 28, once, and
    // the prompt that follows still runs what is typed.
    let dir = scratch();
    let mut shell = at_a_terminal(dir.path(), &["--no-config"], &[("TERM", "xterm-256color")]);
    let mut seen = support::read_until(&mut shell, "> ", Duration::from_secs(10));
    shell.write_all(b"get process | take 2\r").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        "USER",
        Duration::from_secs(20),
    ));
    seen.push_str(&support::read_until(
        &mut shell,
        "> ",
        Duration::from_secs(10),
    ));
    let committed = seen.len();
    for columns in (0..20).map(|step| if step % 2 == 0 { 70 } else { 40 }) {
        shell
            .resize(WindowSize::new(30, columns))
            .expect("the terminal resizes");
    }
    shell
        .resize(WindowSize::new(30, 28))
        .expect("the last size");
    assert_eq!(
        shell.window_size().expect("the terminal reports its size"),
        WindowSize::new(30, 28),
        "the burst ended at 28 columns by 30 rows"
    );
    // §45.4: the burst is coalesced. The prompt waits on the keyboard and lays nothing out
    // until a result needs the width, so twenty-one resizes redraw nothing at all — not the
    // committed table, not the prompt (R-REV item 12).
    let during_the_burst = support::read_until(&mut shell, "\u{0}", Duration::from_millis(800));
    assert!(
        !during_the_burst.contains("> ") && !during_the_burst.contains("PID"),
        "the resizes redrew something while the prompt waited: {during_the_burst:?}"
    );
    seen.push_str(&during_the_burst);
    shell.write_all(b"get process | take 2\r").expect("input");
    shell.write_all(b"echo after-the-resize\r").expect("input");
    seen.push_str(&support::read_until(
        &mut shell,
        "\r\nafter-the-resize",
        Duration::from_secs(20),
    ));
    shell.write_all(b"exit\r").expect("input");
    seen.push_str(&everything(&mut shell));

    let headers = process_headers(&seen);
    assert_eq!(
        headers,
        [
            vec!["PID", "NAME", "CPU", "MEMORY", "USER"],
            vec!["PID", "NAME", "CPU"],
        ],
        "one table at 100 columns, then one at 28 — nothing redrawn in between: {seen:?}"
    );
    // Nothing after the resize can rewrite the committed table: no absolute positioning, no
    // reverse index, no scroll-region change, no erase of the screen.
    let after = &seen[committed..];
    for forbidden in [
        "\u{1b}[H",
        "\u{1b}[?1049h",
        "\u{1b}[r",
        "\u{1b}[2J",
        "\u{1b}[3J",
        "\u{1b}M",
    ] {
        assert!(
            !after.contains(forbidden),
            "{forbidden:?} after the resize: {after:?}"
        );
    }
    // The editor redraws the line being edited — at 28 columns the typed line wraps, and moving
    // up over its own rows is how a wrapped line is redrawn — but the cursor never goes above the
    // row the prompt stood on when the table was committed, so no committed row is drawn over.
    // Replayed on a terminal of the new width, character by character (R-REV item 12).
    let mut screen = ono_testkit::Screen::new(30, 28);
    screen.feed(&seen[..committed]);
    let floor = screen.scrollback().len() + screen.cursor_row();
    let mut buffer = [0u8; 4];
    for character in after.chars() {
        screen.feed(character.encode_utf8(&mut buffer));
        let at = screen.scrollback().len() + screen.cursor_row();
        assert!(
            at >= floor,
            "the cursor moved up into committed output ({at} above {floor}): {after:?}"
        );
    }
    assert!(
        readable(&seen)
            .iter()
            .any(|line| line == "after-the-resize"),
        "the prompt after the resize runs what is typed: {seen:?}"
    );
}

#[cfg(feature = "spatial")]
#[test]
fn should_open_no_full_screen_map_at_a_dumb_terminal_even_when_asked() {
    // v0.7 §4.8 is a MUST: "For TERM=dumb, Ono MUST use a plain, line-oriented presentation and
    // MUST NOT emit color or cursor movement." `spatial.map.mode = fullscreen` asks for the
    // full-screen map; a dumb terminal cannot be driven, so it gets §23.2's text map, which every
    // terminal has (ADR-1176, superseding ADR-1144 decision 4's override for this case).
    let dir = scratch();
    // The spatial settings are read when the session starts (§47), so the configuration says it.
    dir.write(
        "ono/config.ono",
        "set config spatial.map.mode = fullscreen\n",
    );
    let mut shell = at_a_terminal(dir.path(), &[], &[("TERM", "dumb")]);
    let prompt = support::read_until(&mut shell, "> ", Duration::from_secs(30));
    shell.write_all(b"map\n").expect("input");
    let shown = support::read_until(&mut shell, "more not drawn", Duration::from_secs(60));
    shell.write_all(b"exit\n").expect("input");
    let seen = format!("{prompt}{shown}{}", everything(&mut shell));
    assert!(
        !seen.contains("\u{1b}[?1049h"),
        "a dumb terminal was switched to the alternate screen: {seen:?}"
    );
    assert!(
        !seen.contains('\u{1b}'),
        "a dumb terminal received an escape sequence: {seen:?}"
    );
    assert!(
        seen.contains("+- COMPUTE"),
        "the text map is drawn instead: {seen:?}"
    );
}

#[test]
fn should_trace_completion_guidance_and_resize_at_a_terminal() {
    // v0.7 §34.2: the guidance and completion requests and a resize are traced where they happen —
    // at the line editor — with counts and sizes, never a candidate, the line or a result (§34.3,
    // ADR-1268).
    let dir = scratch();
    let trace = dir.path().join("trace.jsonl");
    let trace_path = trace.display().to_string();
    let mut terminal = terminal::Terminal::start(
        dir.path(),
        30,
        100,
        &[],
        &[
            ("ONO_PRESENTATION_TRACE", trace_path.as_str()),
            ("NO_COLOR", "1"),
        ],
    );
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .cursor_line()
            .ends_with('>')),
        "the shell reaches a prompt; saw:\n{}",
        terminal.screen().text()
    );
    terminal.send("let zqsecret = [{zqkey: \"zq-payload\"}]; $zqsecret\r");
    assert!(
        terminal.wait_text("zq-payload", Duration::from_secs(20)),
        "the result was drawn: {}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(300));
    terminal.send("get process | where cp\t");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    terminal.settle(Duration::from_millis(300));
    terminal.resize(24, 70);
    terminal.settle(Duration::from_millis(500));
    terminal.send("\u{3}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("exit\r");
    terminal.settle(Duration::from_millis(500));

    let text = std::fs::read_to_string(&trace).expect("the trace was written");
    let events: Vec<serde_yaml_ng::Value> = text
        .lines()
        .map(|line| serde_yaml_ng::from_str(line).expect("one JSON object per line"))
        .collect();
    let named = |name: &str| {
        events
            .iter()
            .filter(|event| event["event"] == name)
            .cloned()
            .collect::<Vec<_>>()
    };
    let completions = named("presentation.completion_request");
    assert!(
        completions
            .iter()
            .any(|event| event["candidates"].as_u64().is_some_and(|count| count > 0)),
        "Tab asked the completer, and the trace counts its candidates: {text}"
    );
    assert!(
        !named("presentation.guidance_request").is_empty(),
        "the second Tab showed the guidance region: {text}"
    );
    let resizes = named("presentation.resize");
    assert!(
        resizes
            .iter()
            .any(|event| event["columns"] == 70 && event["rows"] == 24),
        "the resize is traced with the new size: {text}"
    );
    assert!(
        !text.contains("zq") && !text.contains("cpu") && !text.contains("where"),
        "neither a result, a candidate nor the line reaches the trace: {text}"
    );
}

#[test]
fn should_report_the_columns_a_sorted_rich_table_keeps() {
    // ADR-1172, ADR-1271: the key of a trailing `sort` is the user's focus, which a narrow rich
    // table keeps after identity and safety state. `inspect presentation` reports the width budget
    // the drawing uses, so it sees that focus too: at 58 columns both keep `memory`.
    let dir = scratch();
    let environment = [
        ("TERM", "xterm-256color"),
        ("COLUMNS", "58"),
        ("NO_COLOR", "1"),
    ];
    let mut drawn = at_a_terminal(
        dir.path(),
        &["--no-config", "-c", "get process | take 3 | sort memory"],
        &environment,
    );
    let drawn = everything(&mut drawn);
    assert!(
        drawn.contains("MEMORY"),
        "the narrow rich table keeps the sort key: {drawn:?}"
    );
    let mut reported = at_a_terminal(
        dir.path(),
        &[
            "--no-config",
            "-c",
            "get process | take 3 | sort memory | inspect presentation | select kept dropped_for_tier | to json",
        ],
        &environment,
    );
    let reported = everything(&mut reported);
    let kept = reported
        .split("\"kept\":")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap_or_default()
        .to_owned();
    assert!(
        kept.contains("\"memory\""),
        "the report keeps what the drawing keeps: {reported:?}"
    );
}

/// The DEC private modes that make a terminal report the mouse (X10, normal, highlight,
/// button-event and any-event tracking; the UTF-8, SGR and urxvt encodings).
const MOUSE_CAPTURE: [&str; 8] = [
    "\u{1b}[?9h",
    "\u{1b}[?1000h",
    "\u{1b}[?1001h",
    "\u{1b}[?1002h",
    "\u{1b}[?1003h",
    "\u{1b}[?1005h",
    "\u{1b}[?1006h",
    "\u{1b}[?1015h",
];

#[test]
fn should_enable_no_mouse_capture() {
    // v0.7 §36.6: "v0.7 MUST NOT require a mouse"; §50 rejects mouse dependence. Every v0.7
    // surface of a rich session is reached from the keyboard — the guidance region and its pages,
    // a table browser and its pane, a live view and its cancellation, a resize — and at no point is
    // the terminal asked to report the mouse.
    let dir = scratch();
    let mut terminal = terminal::Terminal::start(dir.path(), 24, 100, &["--no-config"], &[]);
    let prompt = |terminal: &mut terminal::Terminal| {
        let mark = terminal.mark();
        move |terminal: &mut terminal::Terminal| {
            terminal.wait_for_prompt_after(mark, Duration::from_secs(20), |row| row.ends_with('>'))
        }
    };
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| screen
            .cursor_line()
            .ends_with('>')),
        "the shell reaches a prompt; saw:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(300));
    // Guidance: two Tabs open the region, Page Down turns it, Escape leaves it.
    terminal.send("get process | sort \t");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\t");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{1b}[6~");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{1b}");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\u{15}");
    // A table browser: down, open the pane, leave.
    let back = prompt(&mut terminal);
    terminal.send("let xs = [\"alpha\", \"beta\"]; $xs | view table\r");
    assert!(
        terminal.wait_text("keep selection", Duration::from_secs(20)),
        "the browser opened; saw:\n{}",
        terminal.screen().text()
    );
    terminal.send("\u{1b}[B\r");
    terminal.settle(Duration::from_millis(300));
    terminal.send("q");
    assert!(back(&mut terminal), "the browser gave the prompt back");
    // A live view, cancelled from the keyboard, then a resize.
    let back = prompt(&mut terminal);
    terminal.send("watch process --every 200ms\r");
    assert!(
        terminal.wait_text("PID", Duration::from_secs(20)),
        "the live view drew; saw:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(500));
    terminal.send("\u{3}");
    assert!(back(&mut terminal), "Ctrl-C ended the live view");
    terminal.resize(20, 80);
    terminal.settle(Duration::from_millis(300));
    let back = prompt(&mut terminal);
    terminal.send("echo after-everything\r");
    assert!(back(&mut terminal), "the shell still answers");
    let raw = terminal.raw().to_owned();
    terminal.leave();
    for mode in MOUSE_CAPTURE {
        assert!(
            !raw.contains(mode),
            "the terminal was asked to report the mouse ({mode:?}) — v0.7 §36.6, §50"
        );
    }
}

#[test]
fn should_bound_transient_regions_by_the_terminal_height() {
    // v0.7 §9.5: "Prompt-adjacent guidance MUST be bounded by terminal height. A completion list
    // MUST NOT consume the entire visible terminal by default"; §47 "Height": 10, 24 and 50+ rows.
    // At each height the guidance region keeps to half the screen below the line it belongs to,
    // and a live view's region leaves the line that started it on the screen — a region drawn from
    // the screen's first row is one a multiplexer pushes into scrollback with every frame.
    for rows in [10u16, 24, 50, 80] {
        let dir = scratch();
        let mut terminal = terminal::Terminal::start(
            dir.path(),
            rows,
            100,
            &["--no-config"],
            &[("NO_COLOR", "1")],
        );
        assert!(
            terminal.wait_for(Duration::from_secs(20), |screen| screen
                .cursor_line()
                .ends_with('>')),
            "at {rows} rows the shell reaches a prompt; saw:\n{}",
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(300));

        terminal.send("get process | sort ");
        terminal.settle(Duration::from_millis(300));
        terminal.send("\t");
        terminal.settle(Duration::from_millis(300));
        terminal.send("\t");
        terminal.settle(Duration::from_millis(500));
        let screen = terminal.screen();
        let region: Vec<String> = screen
            .lines()
            .get(screen.cursor_row() + 1..)
            .unwrap_or_default()
            .to_vec();
        assert!(
            !region.is_empty() && region.len() <= usize::from(rows) / 2,
            "at {rows} rows the guidance region keeps to half the screen; region {region:#?}"
        );
        assert!(
            screen.cursor_line().contains("> get process | sort"),
            "at {rows} rows the line the guidance belongs to stays on the screen:\n{}",
            screen.text()
        );
        terminal.send("\u{1b}");
        terminal.settle(Duration::from_millis(300));
        terminal.send("\u{15}");
        terminal.settle(Duration::from_millis(300));

        let mark = terminal.mark();
        terminal.send("watch process --every 200ms\r");
        assert!(
            terminal.wait_text("PID", Duration::from_secs(20)),
            "at {rows} rows the live view draws; saw:\n{}",
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(900));
        let text = terminal.screen().text();
        assert!(
            terminal
                .screen()
                .lines()
                .iter()
                .any(|line| line.ends_with("> watch process --every 200ms")),
            "at {rows} rows the live view's region leaves the line that started it on the \
             screen:\n{text}"
        );
        terminal.send("\u{3}");
        assert!(
            terminal.wait_for_prompt_after(mark, Duration::from_secs(20), |row| row.ends_with('>')),
            "at {rows} rows Ctrl-C ends the live view; saw:\n{}",
            terminal.screen().text()
        );

        // A live job brought to the foreground draws the same kind of region.
        terminal.send("watch process --every 200ms &\r");
        assert!(
            terminal.wait_text("[%1]", Duration::from_secs(20)),
            "at {rows} rows the job starts in the background; saw:\n{}",
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(300));
        let mark = terminal.mark();
        terminal.send("fg %1\r");
        assert!(
            terminal.wait_text("PID", Duration::from_secs(20)),
            "at {rows} rows the foregrounded job draws; saw:\n{}",
            terminal.screen().text()
        );
        terminal.settle(Duration::from_millis(900));
        assert!(
            terminal
                .screen()
                .lines()
                .iter()
                .any(|line| line.ends_with("> fg %1")),
            "at {rows} rows the job's region leaves the line that brought it forward on the \
             screen:\n{}",
            terminal.screen().text()
        );
        terminal.send("\u{3}");
        assert!(
            terminal.wait_for_prompt_after(mark, Duration::from_secs(20), |row| row.ends_with('>')),
            "at {rows} rows Ctrl-C ends the job; saw:\n{}",
            terminal.screen().text()
        );
        terminal.leave();
    }
}

#[test]
fn should_not_copy_a_pasted_statement_taller_than_the_screen_into_the_scrollback_per_key() {
    // FINAL-COD S1: since bracketed paste (ADR-1145) a pasted 40-line script is one statement in
    // the editor, and a frame taller than the screen was drawn whole on every key — each one
    // scrolled the statement's head into the scrollback again (v0.7 §9.6, §10.4). On a 24-row
    // terminal, typing after the paste adds nothing to the scrollback.
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut terminal = terminal::Terminal::start(home.path(), 24, 80, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    let script: Vec<String> = (1..=40).map(|row| format!("echo line{row}")).collect();
    terminal.send(&format!("\u{1b}[200~{}\u{1b}[201~", script.join("\r")));
    assert!(terminal.wait_text("echo line40", Duration::from_secs(20)));
    terminal.settle(Duration::from_millis(400));
    let after_the_paste = terminal.screen().scrollback().len();
    for key in ["a", "b", "c", "d", "e"] {
        terminal.send(key);
        terminal.settle(Duration::from_millis(200));
    }
    assert!(
        terminal
            .screen()
            .cursor_line()
            .ends_with("echo line40abcde"),
        "the row being typed is on the screen: {:?}",
        terminal.screen().lines()
    );
    assert_eq!(
        terminal.screen().scrollback().len(),
        after_the_paste,
        "five keys copied rows into the scrollback: {:#?}",
        terminal.screen().history()
    );
    terminal.send("\u{3}");
    terminal.leave();
}

#[test]
fn should_refresh_the_jobs_in_the_prompt_on_an_empty_enter() {
    // FINAL-PUX S4: an empty Enter drew the next prompt without asking the job table, so a job
    // that had failed meanwhile showed only after the next command (v0.7 §18.6, ADR-1187).
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut terminal = terminal::Terminal::start(home.path(), 24, 100, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    terminal.send("raw sh -c 'sleep 0.5; exit 3' &\r");
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().contains("+1")
    }));
    std::thread::sleep(Duration::from_millis(1500));
    terminal.send("\r");
    let refreshed = terminal.wait_for(Duration::from_secs(10), |screen| {
        screen.cursor_line().contains("(1 failed)")
    });
    assert!(
        refreshed,
        "the job's failure is in the prompt after an empty Enter: {:?}",
        terminal.screen().lines()
    );
    terminal.leave();
}

/// The `presentation.capabilities_detected` events the trace file at `trace` received.
fn capability_records(trace: &std::path::Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(trace)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("one JSON event a line"))
        .filter(|event| event["event"] == "presentation.capabilities_detected")
        .collect()
}

#[test]
fn should_build_one_capability_record_per_session_from_each_streams_own_terminal() {
    // v0.7 §20.1, ADR-1128: the record is built once, from the session's environment, and says of
    // stdin, stdout and stderr separately whether each is a terminal. Each stream in turn is taken
    // away from the terminal while the other two stay at it; the one record the session builds
    // (the trace's `presentation.capabilities_detected`, ADR-1268) says exactly that.
    let dir = scratch();
    let elsewhere = dir.path().join("elsewhere");
    for (redirect, stdin, stdout, stderr) in [
        (String::new(), true, true, true),
        ("< /dev/null".to_owned(), false, true, true),
        (format!("> '{}'", elsewhere.display()), true, false, true),
        (format!("2> '{}'", elsewhere.display()), true, true, false),
    ] {
        let trace = dir.path().join("streams.jsonl");
        let _ = std::fs::remove_file(&trace);
        let command = Command::new("/bin/sh")
            .args([
                "-c",
                &format!(
                    "exec '{}' -c 'echo streams' {redirect}",
                    ono_testkit::ono_binary().display()
                ),
            ])
            .env("HOME", dir.path().display().to_string())
            .env(
                "ONO_CONFIG_DIR",
                dir.path().join("ono").display().to_string(),
            )
            .env(
                "XDG_STATE_HOME",
                dir.path().join("state").display().to_string(),
            )
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env("ONO_PRESENTATION_TRACE", trace.display().to_string())
            .env_remove("NO_COLOR");
        let mut shell = Executor::detached()
            .run_pty(&command, WindowSize::new(30, 100))
            .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
            .expect("a pseudo-terminal");
        let _ = everything(&mut shell);
        let _ = shell.wait();
        let records = capability_records(&trace);
        assert_eq!(
            records.len(),
            1,
            "`{redirect}`: one record for the session: {records:?}"
        );
        let record = &records[0];
        assert_eq!(
            (
                record["stdin_terminal"].as_bool(),
                record["stdout_terminal"].as_bool(),
                record["stderr_terminal"].as_bool(),
            ),
            (Some(stdin), Some(stdout), Some(stderr)),
            "`{redirect}`: each stream's own answer: {record:?}"
        );
    }

    // An interactive session builds its record once, however long it runs: settings change the
    // profile (which is derived again), a resize changes the size, and a `TERM` the session
    // sets is its children's — none of them builds a second record, and the record the session
    // reports is still the terminal it started at.
    let trace = dir.path().join("session.jsonl");
    let mut shell = at_a_terminal(
        dir.path(),
        &[],
        &[
            ("TERM", "xterm-256color"),
            ("ONO_PRESENTATION_TRACE", &trace.display().to_string()),
        ],
    );
    let budget = Duration::from_secs(15);
    let mut seen = support::read_until(&mut shell, "> ", budget);
    for line in [
        "echo one",
        "set env TERM dumb",
        "set config render.color = never",
        "set config render.density = compact",
        "echo two",
    ] {
        shell
            .write_all(format!("{line}\r").as_bytes())
            .expect("input");
        seen.push_str(&support::read_until(&mut shell, "> ", budget));
    }
    shell.resize(WindowSize::new(24, 70)).expect("a resize");
    shell
        .write_all(b"inspect presentation | select dumb stdin_terminal width height | to json\r")
        .expect("input");
    seen.push_str(&support::read_until(&mut shell, "}]", budget));
    shell.write_all(b"exit\r").expect("input");
    seen.push_str(&everything(&mut shell));
    let records = capability_records(&trace);
    assert_eq!(
        records.len(),
        1,
        "one record for the whole session: {records:?}\n{seen:?}"
    );
    let profiles = std::fs::read_to_string(&trace)
        .unwrap_or_default()
        .matches("presentation.profile_selected")
        .count();
    assert!(
        profiles >= 3,
        "the profile is derived again as the settings change ({profiles} times): {seen:?}"
    );
    let flat: String = seen.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    assert!(
        flat.contains("\"dumb\":false") && flat.contains("\"stdin_terminal\":true"),
        "the record is the terminal the session started at, not the TERM it later set: {seen:?}"
    );
    assert!(
        flat.contains("\"width\":70") && flat.contains("\"height\":24"),
        "the one record answers at the terminal's size after the resize to 24 rows of 70: {seen:?}"
    );
}

/// `seen` with its SGR sequences and carriage returns removed: the text a person reads.
fn uncoloured(seen: &str) -> String {
    let mut text = String::new();
    let mut characters = seen.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' && characters.peek() == Some(&'[') {
            for next in characters.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        if character != '\r' {
            text.push(character);
        }
    }
    text
}

#[test]
fn should_draw_one_text_at_every_colour_depth_of_a_real_terminal() {
    // v0.7 §47 Color: "none, 16, 256, truecolor where supported". At real terminals that declare
    // each depth, one result reads the same once its colour is taken away; the sixteen-colour
    // terminal is given only the eight colours and their bright forms, and the colourless one no
    // escape at all.
    let dir = scratch();
    let script = "echo '[{\"name\": \"nginx\", \"pid\": 42, \"note\": null}]' | from json";
    let at = |environment: &[(&str, &str)]| {
        let mut all = vec![("COLUMNS", "80")];
        all.extend_from_slice(environment);
        let mut shell = at_a_terminal(dir.path(), &["-c", script], &all);
        everything(&mut shell)
    };
    let palette = at(&[("TERM", "xterm-256color")]);
    let text = uncoloured(&palette);
    assert!(
        text.contains("nginx") && text.contains("null"),
        "{palette:?}"
    );
    assert!(palette.contains("\u{1b}[38;5;"), "256 colours: {palette:?}");
    let sixteen = at(&[("TERM", "xterm")]);
    let truecolor = at(&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]);
    let none = at(&[("TERM", "xterm-256color"), ("NO_COLOR", "1")]);
    for (depth, seen) in [("16", &sixteen), ("truecolor", &truecolor), ("none", &none)] {
        assert_eq!(
            uncoloured(seen),
            text,
            "{depth}: the same text as at 256 colours"
        );
    }
    assert!(sixteen.contains('\u{1b}'), "sixteen colours still colour");
    for code in sixteen.split("\u{1b}[").skip(1) {
        let parameters = code.split('m').next().unwrap_or_default();
        for parameter in parameters.split(';') {
            let number: u32 = parameter.parse().unwrap_or(0);
            assert!(
                matches!(number, 0..=9 | 30..=37 | 39 | 90..=97),
                "a sixteen-colour terminal was sent `{parameters}`: {sixteen:?}"
            );
        }
    }
    assert!(!none.contains('\u{1b}'), "no colour: {none:?}");
}
