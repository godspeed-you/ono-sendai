//! Whether the Deck can start here, and what happens when it cannot (v0.8 §5, §6.5, §13.2–§13.4;
//! ADR-1454).

use crate::session::Session;

/// The smallest terminal the Deck starts in.
pub use super::layout::{MIN_COLUMNS, MIN_ROWS};

/// Why the Deck does not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Standard input is not a terminal: there is no interactive session at all.
    NoTerminalInput,
    /// Standard output is not a terminal.
    OutputRedirected,
    /// The terminal cannot address the cursor (`TERM` dumb, unknown or empty).
    CannotDrive,
    /// `render.tty` is `plain`.
    Plain,
    /// The terminal is smaller than the floor.
    TooSmall {
        /// The terminal's columns.
        columns: usize,
        /// The terminal's rows.
        rows: usize,
    },
    /// This process runs inside a Deck already.
    Nested,
}

impl Refusal {
    /// What is missing, as the one line of the diagnostic says it (§5.2).
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            Refusal::NoTerminalInput => "the Deck needs a terminal to read from".to_owned(),
            Refusal::OutputRedirected => {
                "the Deck needs a terminal to draw on, and standard output is not one".to_owned()
            }
            Refusal::CannotDrive => {
                "the Deck needs a terminal with cursor addressing (TERM is dumb or unknown)"
                    .to_owned()
            }
            Refusal::Plain => "the Deck is not drawn with render.tty set to plain".to_owned(),
            Refusal::TooSmall { columns, rows } => format!(
                "the Deck needs a terminal of at least {MIN_COLUMNS}×{MIN_ROWS} (this one is {columns}×{rows})"
            ),
            Refusal::Nested => "already inside a Deck".to_owned(),
        }
    }
}

/// The name of the variable the Deck sets for every program it starts (ADR-1454 decision 4).
pub const NESTED: &str = "ONO_DECK";

/// Why the Deck cannot start for `session`, or `None` when it can.
#[must_use]
pub fn refusal(session: &Session) -> Option<Refusal> {
    let capabilities = crate::terminal::capabilities();
    let facts = capabilities.facts();
    if !facts.stdin_is_tty {
        return Some(Refusal::NoTerminalInput);
    }
    if !facts.stdout_is_tty {
        return Some(Refusal::OutputRedirected);
    }
    if !capabilities.cursor_addressing() {
        return Some(Refusal::CannotDrive);
    }
    if session.settings().text("render.tty") == Some("plain") {
        return Some(Refusal::Plain);
    }
    if std::env::var_os(NESTED).is_some() {
        return Some(Refusal::Nested);
    }
    let (columns, rows) = crate::terminal::current_size().unwrap_or((0, 0));
    if columns < usize::from(MIN_COLUMNS) || rows < usize::from(MIN_ROWS) {
        return Some(Refusal::TooSmall { columns, rows });
    }
    None
}

/// What `deck.fallback` says to do when the Deck cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// Continue as the normal interactive shell.
    Shell,
    /// End with status 2.
    Exit,
}

/// The fallback the session's configuration chose.
#[must_use]
pub fn fallback(session: &Session) -> Fallback {
    match session.settings().text("deck.fallback") {
        Some("exit") => Fallback::Exit,
        _ => Fallback::Shell,
    }
}
