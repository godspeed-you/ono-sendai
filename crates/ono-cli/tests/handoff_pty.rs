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

    fn send(&mut self, bytes: &[u8]) {
        self.session.write_all(bytes).expect("input");
    }

    /// Runs `line` and waits for `answer` to appear after it, answering what arrived since.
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
        self.seen[mark..].to_owned()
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
    ] {
        assert!(sane.contains(mode), "{what}: {sane:?}");
    }
    assert_eq!(shell.stty(), before, "the attributes are the shell's again");
    shell.leave();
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
