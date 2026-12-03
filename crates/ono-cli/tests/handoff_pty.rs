//! External programs at the shell's terminal (v0.7 §19, §33.4, §41.3, §43.3, §45.8, §46.3; #236):
//! an editor-like and a pager-like program get a cooked terminal with the shell's transient
//! surfaces gone, the shell's modes come back afterwards, a program that dies with the terminal
//! corrupted is recovered from, a full-screen program's screen never becomes history, foreign
//! bytes pass through as they were written, and Ctrl-C, Ctrl-D and Ctrl-Z do what they did under
//! every presentation profile.
//!
//! Every assertion reads the terminal — the bytes it received, `stty` as a program sees it — or
//! the history file a person keeps, never how the shell arranged it (AGENTS.md §11).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::scratch;

/// How long one step may take before the test gives up on it, stretched for the machine's load.
const STEP: Duration = Duration::from_secs(20);

/// An interactive `ono` at a 24 × 100 pseudo-terminal, its state under `home`, with `arguments`
/// and exactly the presentation environment given.
struct Shell {
    session: ono_testkit::Guarded<PtySession>,
    seen: String,
}

impl Shell {
    fn start(home: &Path, arguments: &[&str], environment: &[(&str, &str)]) -> Self {
        let root = home.display().to_string();
        let mut command = Command::new(ono_testkit::ono_binary())
            .args(arguments)
            .env("HOME", root.clone())
            .env("XDG_STATE_HOME", format!("{root}/state"))
            .env("XDG_CONFIG_HOME", format!("{root}/xdg"))
            .env("XDG_DATA_HOME", format!("{root}/data"))
            .env("ONO_CONFIG_DIR", format!("{root}/ono"))
            .env("LANG", "C.UTF-8")
            .env("NO_COLOR", "1")
            .env("LESS", "")
            .env("PAGER", "less")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .env_remove("COLORTERM")
            .env_remove("TERM")
            .current_dir(home);
        for (name, value) in environment {
            command = command.env(name, value);
        }
        let session = Executor::detached()
            .run_pty(&command, WindowSize::new(24, 100))
            .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
            .expect("a pseudo-terminal");
        let mut shell = Self {
            session,
            seen: String::new(),
        };
        assert!(
            shell.until(|seen| seen.contains("> ")),
            "the first prompt: {:?}",
            shell.seen
        );
        shell
    }

    /// Reads until `done` holds for everything received, or the step's time is up.
    fn until(&mut self, done: impl Fn(&str) -> bool) -> bool {
        let deadline = Instant::now() + ono_testkit::under_load(STEP);
        let mut buffer = [0u8; 8192];
        while Instant::now() < deadline {
            if done(&self.seen) {
                return true;
            }
            match self
                .session
                .read_timeout(&mut buffer, Duration::from_millis(50))
            {
                Ok(Some(0)) | Err(_) => break,
                Ok(Some(count)) => {
                    let text = String::from_utf8_lossy(&buffer[..count]).into_owned();
                    // The editor asks where the cursor stands before a prompt; a real terminal
                    // answers, and so does this one.
                    if text.contains("\u{1b}[6n") {
                        let _ = self.session.write_all(b"\x1b[1;1R");
                    }
                    self.seen.push_str(&text);
                }
                Ok(None) => {}
            }
        }
        done(&self.seen)
    }

    /// Reads what has arrived, waiting a moment at most.
    fn pump(&mut self) {
        let mut buffer = [0u8; 8192];
        if let Ok(Some(count)) = self
            .session
            .read_timeout(&mut buffer, Duration::from_millis(20))
        {
            self.seen
                .push_str(&String::from_utf8_lossy(&buffer[..count]));
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.session.write_all(bytes).expect("input");
    }

    /// Runs `line` and waits for `answer` to appear after it, answering what arrived since.
    /// Runs `line` and waits for `answer`, then for the next prompt, so what is typed next is
    /// typed at the prompt rather than ahead of it.
    fn run(&mut self, line: &str, answer: &str) -> String {
        let mark = self.seen.len();
        self.send(line.as_bytes());
        self.send(b"\r");
        let found = self.until(|seen| seen[mark..].contains(answer));
        assert!(
            found,
            "`{line}` should answer `{answer}`; saw {:?}",
            &self.seen[mark..]
        );
        let answered = mark + self.seen[mark..].find(answer).unwrap_or_default();
        assert!(
            self.until(|seen| seen[answered..].contains("> ")),
            "the prompt after `{line}`: {:?}",
            &self.seen[mark..]
        );
        self.shell_owns_the_terminal();
        self.seen[mark..].to_owned()
    }

    /// Waits until the shell, not a program, is the terminal's foreground group again.
    fn shell_owns_the_terminal(&mut self) {
        let deadline = Instant::now() + ono_testkit::under_load(STEP);
        while Instant::now() < deadline {
            if let Some((pgrp, tpgid)) = terminal_groups(self.session.pid())
                && pgrp == tpgid
            {
                return;
            }
            self.pump();
        }
    }

    /// The terminal's settings as a program the shell starts sees them (`stty -g`).
    fn stty(&mut self) -> String {
        let out = self.run("stty -g; echo stty-done", "\nstty-done");
        // A line typed ahead of a plain prompt is answered after the prompt's text, on its row.
        out.lines()
            .filter_map(|line| line.trim_end_matches('\r').rsplit("> ").next())
            .find(|line| line.split(':').count() > 10)
            .unwrap_or_else(|| panic!("`stty -g` printed the settings: {out:?}"))
            .to_owned()
    }

    fn leave(mut self) {
        self.send(b"\x15exit\r");
        let _ = self.until(|_| false);
    }
}

/// A program that behaves like a full-screen editor: the alternate screen, a hidden cursor,
/// application keys and raw mode — and, where `tidy`, puts every one of them back on its way out.
/// It writes what it found the terminal to be to `found`.
fn editor_like(home: &Path, tidy: bool) -> String {
    let script = home.join(if tidy { "editor.sh" } else { "crashing.sh" });
    let ending = if tidy {
        "stty \"$saved\"\nprintf '\\033[?1l\\033>\\033[?25h\\033[?1049l'\n"
    } else {
        "kill -9 $$\n"
    };
    std::fs::write(
        &script,
        format!(
            "stty -a > {found}\n\
             saved=$(stty -g)\n\
             printf '\\033[?1049h\\033[?25l\\033[?1h\\033=\\033[?1000h'\n\
             printf 'EDITOR-SCREEN'\n\
             stty raw -echo\n\
             dd bs=1 count=1 > /dev/null 2>&1\n\
             {ending}",
            found = home.join("found.txt").display()
        ),
    )
    .expect("the fixture is written");
    format!("sh {}", script.display())
}

#[test]
fn should_restore_the_modes_a_child_left_behind_before_the_next_prompt() {
    // §41.3: "On return, Ono MUST restore its editor/presentation terminal state safely." §45.8:
    // "Ono SHOULD restore known terminal modes on return". A program killed in raw mode, on the
    // alternate screen, with the cursor hidden, application keys and mouse reporting on
    // (ADR-1189).
    let home = scratch();
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "xterm-256color")]);
    let before = shell.stty();
    let crashing = editor_like(home.path(), false);
    let mark = shell.seen.len();
    shell.send(crashing.as_bytes());
    shell.send(b"\r");
    assert!(shell.until(|seen| seen[mark..].contains("EDITOR-SCREEN")));
    shell.send(b"q");
    let child = shell.seen.len();
    assert!(
        shell.until(|seen| seen[child..].contains("> ")),
        "the shell comes back after the program died: {:?}",
        &shell.seen[mark..]
    );
    let restored = shell.seen[child..].to_owned();
    for (mode, what) in [
        ("\u{1b}[?25h", "the cursor is shown"),
        ("\u{1b}[?1000l", "mouse reporting is off"),
        ("\u{1b}[?1l", "cursor keys are normal"),
        ("\u{1b}>", "the keypad is numeric"),
    ] {
        assert!(
            restored.contains(mode),
            "{what} again before the next prompt: {restored:?}"
        );
    }
    assert!(
        !restored.contains("\u{1b}[?1049l"),
        "leaving the alternate screen is not guessed at (ADR-1189): {restored:?}"
    );
    assert_eq!(shell.stty(), before, "raw mode did not outlive the program");
    shell.leave();
}

#[test]
fn should_write_no_mode_switch_after_a_child_at_a_dumb_terminal() {
    // §4.8: a dumb terminal gets no control sequence, not even to put modes back; its settings
    // are still restored.
    let home = scratch();
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "dumb")]);
    let before = shell.stty();
    let mark = shell.seen.len();
    shell.send(b"sh -c 'stty raw -echo; kill -9 $$'\r");
    assert!(shell.until(|seen| seen[mark..].contains("> ")));
    shell.run("echo after-child", "after-child\r\n");
    let _ = shell.until(|seen| seen.ends_with("> "));
    assert!(
        !shell.seen[mark..].contains('\u{1b}'),
        "no control sequence at a dumb terminal: {:?}",
        &shell.seen[mark..]
    );
    assert_eq!(shell.stty(), before, "the settings are back");
    shell.leave();
}

#[test]
fn should_recover_the_terminal_after_a_child_left_it_raw() {
    // §45.8: "provide a documented recovery command if restoration cannot be automatic". A
    // program killed on the alternate screen leaves it, which the shell cannot know; `set
    // terminal sane` leaves it, and puts the attributes back (ADR-1190).
    let home = scratch();
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "xterm-256color")]);
    let before = shell.stty();
    let crashing = editor_like(home.path(), false);
    let mark = shell.seen.len();
    shell.send(crashing.as_bytes());
    shell.send(b"\r");
    assert!(shell.until(|seen| seen[mark..].contains("EDITOR-SCREEN")));
    shell.send(b"q");
    let child = shell.seen.len();
    assert!(shell.until(|seen| seen[child..].contains("> ")));
    let sane = shell.run("set terminal sane; echo \"sane-$?\"", "sane-0");
    for (mode, what) in [
        ("\u{1b}[?1049l", "the main screen is back"),
        ("\u{1b}[?25h", "the cursor is shown"),
        ("\u{1b}[?1000l", "mouse reporting is off"),
        // R-REV item 5: what `cat` of a binary leaves behind, and what the contract now names.
        ("\u{1b}(B", "the G0 character set is ASCII again"),
        ("\u{f}", "G0 is shifted in"),
        ("\u{1b}[4l", "insert mode is off"),
        ("\u{1b}[?5l", "the screen is not reversed"),
        (
            "\u{1b}7\u{1b}[r\u{1b}8",
            "the scroll region is the whole screen, the cursor kept",
        ),
        // The rest of the list the contract names (FINAL-TST S15): each switch, written by
        // `set terminal sane` itself.
        (
            "\u{1b}[?2004l",
            "bracketed paste is off until the next line is read",
        ),
        ("\u{1b}[?7h", "autowrap is on"),
        ("\u{1b}[0m", "the attributes are reset"),
        ("\u{1b}[?1004l", "focus reporting is off"),
        ("\u{1b}[?1002l", "button-event mouse reporting is off"),
        ("\u{1b}[?1003l", "any-event mouse reporting is off"),
        ("\u{1b}[?1006l", "SGR mouse reporting is off"),
        ("\u{1b}[?1l", "the cursor keys are normal"),
        ("\u{1b}>", "the keypad is numeric"),
    ] {
        assert!(sane.contains(mode), "{what}: {sane:?}");
    }
    assert_eq!(shell.stty(), before, "the attributes are the shell's again");
    // What it leaves to `reset(1)` is said where the command is documented.
    let documented = shell.run("help set terminal", "reset(1)");
    // Read as words: the terminal may have wrapped the note anywhere.
    let documented = documented.split_whitespace().collect::<Vec<_>>().join(" ");
    for named in ["tab stops", "G1–G3", "palette", "reset(1)"] {
        assert!(
            documented.contains(named),
            "`help set terminal` names {named:?} as left to reset(1): {documented:?}"
        );
    }
    shell.leave();
}

#[test]
fn should_fail_set_terminal_sane_when_the_terminal_belongs_to_another_group() {
    // R-REV item 5: a shell that is not the terminal's foreground process group cannot put the
    // attributes back, and said it had (`$?` was 0). It writes nothing and fails with
    // `io.busy`, naming who holds the terminal (ADR-1251).
    let home = scratch();
    let script = format!(
        "set -m; {} --no-config -c 'set terminal sane' & wait $!; echo \"status-$?\"",
        ono_testkit::ono_binary().display()
    );
    let command = Command::new("/bin/sh")
        .args(["-c", &script])
        .env("HOME", home.path().display().to_string())
        .env("TERM", "xterm-256color")
        .env("LANG", "C.UTF-8")
        .env("NO_COLOR", "1");
    let mut session = Executor::detached()
        .run_pty(&command, WindowSize::new(24, 100))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal");
    let deadline = Instant::now() + ono_testkit::under_load(STEP);
    let mut seen = String::new();
    let mut buffer = [0u8; 4096];
    while Instant::now() < deadline && !seen.contains("status-") {
        match session.read_timeout(&mut buffer, Duration::from_millis(50)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => seen.push_str(&String::from_utf8_lossy(&buffer[..count])),
            Ok(None) => {}
        }
    }
    let _ = session.read_timeout(&mut buffer, Duration::from_millis(200));
    assert!(
        seen.contains("io.busy") && !seen.contains("status-0"),
        "a background shell's `set terminal sane` fails and says why: {seen:?}"
    );
    assert!(
        !seen.contains("\u{1b}[?1049l"),
        "and writes no mode switch onto a terminal it does not hold: {seen:?}"
    );
}

#[test]
fn should_write_no_recovery_sequence_at_a_dumb_terminal() {
    // §4.8: `set terminal sane` at a dumb terminal puts the attributes back and writes no byte.
    let home = scratch();
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "dumb")]);
    let before = shell.stty();
    let mark = shell.seen.len();
    shell.run("set terminal sane; echo \"sane-$?\"", "sane-0");
    let _ = shell.until(|seen| seen.ends_with("> "));
    assert!(
        !shell.seen[mark..].contains('\u{1b}'),
        "no control sequence at a dumb terminal: {:?}",
        &shell.seen[mark..]
    );
    assert_eq!(shell.stty(), before, "the attributes are unchanged");
    shell.leave();
}

#[test]
fn should_restore_the_terminal_after_an_editor_and_a_pager() {
    // §33.4: "external interactive child handoff; restoration after child exit". §19.4, §41.3:
    // the child gets the terminal it expects, with the shell's transient surfaces gone, and the
    // shell's state comes back on return.
    let home = scratch();
    let pages: String = (1..=80).map(|n| format!("page line {n}\n")).collect();
    std::fs::write(home.path().join("pages"), &pages).expect("a file to page");
    std::fs::write(home.path().join("pages.txt"), &pages).expect("a second candidate");
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "xterm-256color")]);
    let before = shell.stty();

    // The editor-like program, started from a line committed with nothing transient up.
    let editor = editor_like(home.path(), true);
    let mark = shell.seen.len();
    shell.send(editor.as_bytes());
    shell.send(b"\r");
    assert!(shell.until(|seen| seen[mark..].contains("EDITOR-SCREEN")));
    let handed = shell.seen[mark..].to_owned();
    let paste_off = handed
        .find("\u{1b}[?2004l")
        .expect("paste mode is released");
    let started = handed
        .find("\u{1b}[?1049h")
        .expect("the program took the screen");
    assert!(
        paste_off < started,
        "the shell's own mode is off before the program draws: {handed:?}"
    );
    shell.send(b"q");
    assert!(shell.until(|seen| {
        seen[mark..].contains("\u{1b}[?1049l")
            && seen[mark..]
                .rfind("> ")
                .is_some_and(|prompt| prompt > started)
    }));
    let found = std::fs::read_to_string(home.path().join("found.txt")).expect("the program wrote");
    assert!(
        found.contains(" icanon") && found.contains(" echo "),
        "the program found a cooked terminal, as any shell leaves it: {found}"
    );
    assert_eq!(
        shell.stty(),
        before,
        "the editor's raw mode did not outlive it"
    );

    // The pager, started from a line committed while the guidance surface was on the screen.
    let mark = shell.seen.len();
    shell.send(b"less pages");
    shell.send(b"\t");
    std::thread::sleep(Duration::from_millis(300));
    shell.send(b"\t");
    assert!(
        shell.until(|seen| seen[mark..].matches("pages.txt").count() > 0),
        "the guidance surface lists the candidates: {:?}",
        &shell.seen[mark..]
    );
    let committed = shell.seen.len();
    shell.send(b"\r");
    assert!(shell.until(|seen| seen[committed..].contains("page line 1")));
    let handed = shell.seen[committed..].to_owned();
    let screen = handed.find("\u{1b}[?1049h").unwrap_or(handed.len());
    assert!(
        handed[..screen].contains("\u{1b}[J") && !handed[..screen].contains("pages.txt"),
        "the region is erased before the pager has the terminal (§19.4): {handed:?}"
    );
    shell.send(b"q");
    assert!(
        shell.until(|seen| seen[committed..].rfind("> ").is_some_and(|prompt| {
            seen[committed..]
                .find("page line 1")
                .is_some_and(|page| prompt > page)
        }))
    );
    assert_eq!(
        shell.stty(),
        before,
        "the pager left the terminal as it was"
    );
    shell.leave();
}

#[test]
fn should_keep_a_full_screen_childs_screen_out_of_history() {
    // §19.5: "If a child application uses the alternate screen, Ono MUST not assume its contents
    // are available for structured history." The statement's entry says what ran, never what the
    // program drew.
    let home = scratch();
    let script = home.path().join("fullscreen.sh");
    std::fs::write(
        &script,
        "printf '\\033[?1049hSCREEN-ONLY-TEXT'\nsleep 0.3\nprintf '\\033[?1049l'\n",
    )
    .expect("the fixture is written");
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "xterm-256color")]);
    shell.run(&format!("sh {}", script.display()), "SCREEN-ONLY-TEXT");
    shell.run("get process 1", "\npid");
    shell.leave();
    let history = std::fs::read_to_string(home.path().join("state/ono/history.jsonl"))
        .expect("the history file");
    let entry = |what: &str| -> serde_json::Value {
        let line = history
            .lines()
            .find(|line| line.contains(what))
            .unwrap_or_else(|| panic!("`{what}` is in history: {history}"));
        serde_json::from_str(line).expect("a history entry is JSON")
    };
    assert!(
        !history.contains("SCREEN-ONLY-TEXT"),
        "no screen the program drew is in history: {history}"
    );
    // R-REV note (the box "Foreign bytes stay foreign"): the entry of the full-screen program
    // records what ran and how it ended, and no structured result — no result reference, no
    // result summary — while a native command's entry beside it carries both (ADR-1194), so the
    // check would see one taken from the program's screen.
    let program = entry("fullscreen.sh");
    assert_eq!(program["status"], 0, "{program}");
    assert!(
        program.get("result_ref").is_none() && program.get("result_summary").is_none(),
        "a full-screen program's screen became a structured result: {program}"
    );
    let native = entry("get process 1");
    assert!(
        native.get("result_ref").is_some() && native.get("result_summary").is_some(),
        "a native result is retained, so the absence above means something: {native}"
    );
}

#[test]
fn should_pass_external_output_through_unwrapped() {
    // §19.1: "Their stdout/stderr bytes pass through according to existing Ono external-command
    // semantics." §19.2: no rich container. §50: no fake structure. A program's colour, tab and
    // standard error reach the terminal as it wrote them.
    let home = scratch();
    let mut shell = Shell::start(home.path(), &[], &[("TERM", "xterm-256color")]);
    // The answers are looked for as the programs write them, which the typed line — escaped and
    // wrapped by the editor — never shows.
    let mark = shell.seen.len();
    shell.run(
        "printf 'left\\tright \\033[31mRED\\033[0m end\\n'; sh -c 'echo on-stderr >&2'",
        "\u{1b}[0m end\r\n",
    );
    assert!(shell.until(|seen| seen[mark..].contains("\non-stderr\r\n")));
    let out = shell.seen[mark..].to_owned();
    assert!(
        out.contains("\nleft\tright \u{1b}[31mRED\u{1b}[0m end\r\n"),
        "the program's bytes, unchanged and unframed: {out:?}"
    );
    assert!(
        out.contains("\non-stderr\r\n"),
        "standard error as the program wrote it: {out:?}"
    );
    for frame in ["┌", "│", "+--", "TARGET", "VALUE"] {
        assert!(
            !out.contains(frame),
            "nothing wraps the program's output ({frame}): {out:?}"
        );
    }
    shell.leave();
}

/// Waits, after a key ended or stopped the program, until the shell has the terminal and its
/// prompt again.
fn back_at_the_prompt(shell: &mut Shell) {
    let mark = shell.seen.len();
    assert!(
        shell.until(|seen| seen[mark..].contains("> ")),
        "the prompt comes back: {:?}",
        &shell.seen[mark..]
    );
    shell.shell_owns_the_terminal();
}

/// The `prefix<number>` a line of `out` starts with.
fn value(out: &str, prefix: &str) -> String {
    out.lines()
        .filter_map(|line| line.trim().strip_prefix(prefix))
        .find(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .map(|rest| format!("{prefix}{rest}"))
        .unwrap_or_default()
}

/// Starts a program that says when it runs, and waits until it has said so.
fn started(shell: &mut Shell) {
    let mark = shell.seen.len();
    // The shell computes what it prints, so the typed line never shows it.
    shell.send(b"sh -c 'echo child-$((40+2))-running; exec sleep 30'\r");
    assert!(
        shell.until(|seen| seen[mark..].contains("child-42-running")),
        "the program started: {:?}",
        &shell.seen[mark..]
    );
    child_owns_the_terminal(shell);
}

/// Waits until a program, not the shell, is the terminal's foreground group — read where the
/// kernel says it, the shell's `/proc` entry — so a key typed now is the program's.
fn child_owns_the_terminal(shell: &mut Shell) {
    let pid = shell.session.pid();
    let deadline = Instant::now() + ono_testkit::under_load(STEP);
    while Instant::now() < deadline {
        if let Some((pgrp, tpgid)) = terminal_groups(pid)
            && tpgid != pgrp
            && tpgid > 0
        {
            return;
        }
        shell.pump();
    }
    panic!("no program took the terminal: {:?}", shell.seen);
}

/// The shell's process group and its terminal's foreground group, as `/proc` gives them.
fn terminal_groups(pid: u32) -> Option<(i64, i64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    // After the command name: state, ppid, pgrp, session, tty_nr, tpgid.
    Some((fields.get(2)?.parse().ok()?, fields.get(5)?.parse().ok()?))
}

/// What a person observes of Ctrl-C, Ctrl-Z and Ctrl-D in one profile.
fn signal_keys(arguments: &[&str], environment: &[(&str, &str)]) -> Vec<String> {
    let home = scratch();
    let mut shell = Shell::start(home.path(), arguments, environment);
    let mut seen = Vec::new();

    // Ctrl-C at the prompt abandons the typed line.
    let mark = shell.seen.len();
    shell.send(b"echo typed-and-abandoned");
    std::thread::sleep(Duration::from_millis(200));
    shell.send(b"\x03");
    let out = shell.run("echo after-abandon", "\nafter-abandon");
    seen.push(format!(
        "abandoned-ran={}",
        shell.seen[mark..].contains("\ntyped-and-abandoned")
    ));
    drop(out);

    // Ctrl-C ends the foreground program, with its status. The key is sent once the program
    // runs: typed earlier, the line editor would read it as its own.
    started(&mut shell);
    shell.send(b"\x03");
    back_at_the_prompt(&mut shell);
    let out = shell.run("echo \"int-$?\"", "\nint-");
    seen.push(value(&out, "int-"));

    // Ctrl-Z stops it and makes it a job; `fg` continues it, and Ctrl-C ends it.
    started(&mut shell);
    shell.send(b"\x1a");
    back_at_the_prompt(&mut shell);
    let out = shell.run("echo \"stop-$?\"; jobs; echo jobs-listed", "\njobs-listed");
    seen.push(value(&out, "stop-"));
    seen.push(format!(
        "listed-stopped={}",
        out.lines().any(|line| line.contains("] stopped "))
    ));
    shell.send(b"fg\r");
    child_owns_the_terminal(&mut shell);
    shell.send(b"\x03");
    back_at_the_prompt(&mut shell);
    let out = shell.run("echo \"fg-$?\"", "\nfg-");
    seen.push(value(&out, "fg-"));

    // Ctrl-D at an empty prompt leaves the shell.
    std::thread::sleep(Duration::from_millis(300));
    shell.send(b"\x04");
    let deadline = Instant::now() + ono_testkit::under_load(STEP);
    let mut status = None;
    while Instant::now() < deadline {
        if let Ok(Some(exit)) = shell.session.try_wait() {
            status = Some(exit.code());
            break;
        }
        shell.pump();
    }
    seen.push(format!("ctrl-d-exit={status:?}"));
    seen
}

#[test]
fn should_keep_the_signal_keys_identical_in_every_profile() {
    // §46.3: "Ctrl-C/Ctrl-D behavior is not changed by presentation"; §43.3: signal semantics
    // remain those of the shell and job control. Rich, plain and dumb give the same answers.
    let rich = signal_keys(&[], &[("TERM", "xterm-256color")]);
    assert_eq!(
        rich,
        vec![
            "abandoned-ran=false".to_owned(),
            "int-130".to_owned(),
            "stop-148".to_owned(),
            "listed-stopped=true".to_owned(),
            "fg-130".to_owned(),
            "ctrl-d-exit=Some(0)".to_owned(),
        ],
        "the rich profile behaves as the shell always has"
    );
    for (arguments, environment) in [
        (&["--plain"][..], &[("TERM", "xterm-256color")][..]),
        (&[][..], &[("TERM", "dumb")][..]),
    ] {
        assert_eq!(
            signal_keys(arguments, environment),
            rich,
            "{arguments:?} {environment:?} behaves as the rich profile does"
        );
    }
}

#[test]
fn should_reset_attributes_and_autowrap_a_child_left_behind_before_the_next_prompt() {
    // Dogfood DF-23 (v0.7 §45.8, §41.3): a program that ended with reverse video and autowrap
    // off (`printf '\033[?7l\033[7m'`) left the prompt's first word in reverse video and long
    // lines unwrapped until `set terminal sane`. Both are safe to reset whatever the program did,
    // and are reset before the next prompt (ADR-1189, ADR-1308) — the attributes where output may
    // be coloured: an empty `NO_COLOR` leaves colour on (no-color.org).
    let home = scratch();
    let mut shell = Shell::start(
        home.path(),
        &[],
        &[("TERM", "xterm-256color"), ("NO_COLOR", "")],
    );
    let script = home.path().join("leaves-attributes.sh");
    std::fs::write(&script, "printf 'LEFT-BEHIND\\033[?7l\\033[7m'\n").expect("the fixture");
    let mark = shell.seen.len();
    shell.send(format!("sh {}\r", script.display()).as_bytes());
    assert!(shell.until(|seen| seen[mark..].contains("LEFT-BEHIND")));
    let child = mark + shell.seen[mark..].find("LEFT-BEHIND").unwrap_or(0) + "LEFT-BEHIND".len();
    assert!(
        shell.until(|seen| seen.len() > child && seen[child..].contains("> ")),
        "the shell comes back: {:?}",
        &shell.seen[mark..]
    );
    let restored = shell.seen[child..].to_owned();
    let prompt = restored.rfind("> ").unwrap_or(restored.len());
    let before_prompt = &restored[..prompt];
    for (mode, what) in [
        ("\u{1b}[?7h", "autowrap is on"),
        ("\u{1b}[0m", "attributes are reset"),
    ] {
        assert!(
            before_prompt.contains(mode),
            "{what} again before the next prompt: {restored:?}"
        );
    }
    shell.leave();
}
