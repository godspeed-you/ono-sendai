//! `ono` at a pseudo-terminal, read the way a person reads it: through a screen model.
//!
//! Included by path by the suites that assert on what the screen shows rather than on the bytes
//! written to it (v0.7 §10.4, §10.5, §33.4). The terminal answers the cursor-position question
//! the editor asks before a prompt, as a real one would, so no test waits on an unanswered query.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    dead_code,
    reason = "a test helper states its preconditions directly, and not every suite uses every \
              helper (AGENTS.md section 16)"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::Screen;

/// A running `ono` and the screen its output has been replayed onto.
pub struct Terminal {
    session: ono_testkit::Guarded<PtySession>,
    screen: Screen,
    raw: String,
}

impl Terminal {
    /// `ono` with `arguments`, at a `rows` × `columns` terminal, with only `environment` deciding
    /// its presentation: no colour unless the caller asks for it, `TERM=xterm-256color`.
    pub fn start(
        home: &Path,
        rows: u16,
        columns: u16,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> Self {
        Self::start_program(
            home,
            rows,
            columns,
            &ono_testkit::ono_binary(),
            arguments,
            environment,
        )
    }

    /// `program` with `arguments` at the same terminal and in the same environment as
    /// [`Terminal::start`] gives `ono` — a multiplexer or a remote session that runs `ono` in turn.
    pub fn start_program(
        home: &Path,
        rows: u16,
        columns: u16,
        program: &Path,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> Self {
        let mut command = Command::new(program)
            .args(arguments)
            .env("HOME", home.display().to_string())
            .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
            .env("XDG_STATE_HOME", home.join("state").display().to_string())
            .env("XDG_CONFIG_HOME", home.join("xdg").display().to_string())
            .env("XDG_DATA_HOME", home.join("data").display().to_string())
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .env_remove("COLORTERM")
            .env_remove("ONO_CONFIG")
            .current_dir(home);
        for (name, value) in environment {
            command = command.env(name, value);
        }
        let session = Executor::detached()
            .run_pty(&command, WindowSize::new(rows, columns))
            .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
            .expect("a pseudo-terminal");
        Self {
            session,
            screen: Screen::new(usize::from(rows), usize::from(columns)),
            raw: String::new(),
        }
    }

    /// Reads what the program wrote for at most `budget`, stopping early once it is quiet.
    fn pump(&mut self, budget: Duration) -> bool {
        let mut buffer = [0u8; 8192];
        match self.session.read_timeout(&mut buffer, budget) {
            Ok(Some(0)) | Err(_) => false,
            Ok(Some(count)) => {
                let text = String::from_utf8_lossy(&buffer[..count]).into_owned();
                self.raw.push_str(&text);
                let answers = self.screen.feed(&text);
                if !answers.is_empty() {
                    let _ = self.session.write_all(answers.as_bytes());
                }
                true
            }
            Ok(None) => true,
        }
    }

    /// Waits until `ready` holds for the screen, or `budget` runs out; whether it held.
    pub fn wait_for(&mut self, budget: Duration, ready: impl Fn(&Screen) -> bool) -> bool {
        let deadline = Instant::now() + ono_testkit::under_load(budget);
        while Instant::now() < deadline {
            if ready(&self.screen) {
                return true;
            }
            if !self.pump(Duration::from_millis(50)) {
                return ready(&self.screen);
            }
        }
        ready(&self.screen)
    }

    /// Waits until the shell has drawn a new prompt after `mark` — the cursor-position question
    /// it asks before every prompt but the first has been asked and answered — and the row the
    /// cursor stands on satisfies `ready`.
    pub fn wait_for_prompt_after(
        &mut self,
        mark: usize,
        budget: Duration,
        ready: impl Fn(&str) -> bool,
    ) -> bool {
        let deadline = Instant::now() + ono_testkit::under_load(budget);
        while Instant::now() < deadline {
            if self.since(mark).contains("\u{1b}[6n") && ready(&self.screen.cursor_line()) {
                return true;
            }
            if !self.pump(Duration::from_millis(50)) {
                break;
            }
        }
        self.since(mark).contains("\u{1b}[6n") && ready(&self.screen.cursor_line())
    }

    /// Waits until the visible screen shows `needle`.
    pub fn wait_text(&mut self, needle: &str, budget: Duration) -> bool {
        self.wait_for(budget, |screen| screen.text().contains(needle))
    }

    /// Reads until nothing has arrived for `quiet`.
    pub fn settle(&mut self, quiet: Duration) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last = self.raw.len();
        let mut since = Instant::now();
        while Instant::now() < deadline {
            if !self.pump(Duration::from_millis(25)) {
                return;
            }
            if self.raw.len() != last {
                last = self.raw.len();
                since = Instant::now();
            } else if since.elapsed() >= quiet {
                return;
            }
        }
    }

    /// Resizes the terminal: the window the program is told about and the screen it draws on.
    pub fn resize(&mut self, rows: u16, columns: u16) {
        self.session
            .resize(WindowSize::new(rows, columns))
            .expect("the pseudo-terminal resizes");
        self.screen.resize(usize::from(rows), usize::from(columns));
    }

    /// Sends `bytes` as typed.
    pub fn send(&mut self, bytes: &str) {
        self.session.write_all(bytes.as_bytes()).expect("input");
    }

    /// Whether the program is still writing to the terminal: it has not closed it.
    pub fn alive(&mut self) -> bool {
        self.pump(Duration::from_millis(50))
    }

    /// The process id of the shell.
    pub fn pid(&self) -> u32 {
        self.session.pid()
    }

    /// The screen as it stands.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// Every byte received so far.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// How many bytes have been received so far, to read only what came after a point.
    pub fn mark(&self) -> usize {
        self.raw.len()
    }

    /// What arrived after `mark`.
    pub fn since(&self, mark: usize) -> &str {
        &self.raw[mark.min(self.raw.len())..]
    }

    /// Leaves the shell: whatever is on the line is cleared first, so `exit` is what runs. A shell
    /// that does not go within the settling time is ended when the guard is dropped.
    pub fn leave(mut self) {
        self.send("\u{15}exit\r");
        self.settle(Duration::from_millis(300));
    }
}
