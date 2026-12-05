//! Fixtures shared by the editor's behaviour tests.
//!
//! The editor is deliberately parser-free: highlighting and completion arrive through traits.
//! These fixtures are the test's own implementations of those traits, so every behaviour below
//! is observable without a parser, a terminal or a filesystem.
#![allow(
    dead_code,
    reason = "each integration test file uses a different part of the shared fixture"
)]
#![allow(
    clippy::panic,
    reason = "a shared test helper states its preconditions the way a test does"
)]

use ono_core::Span;
use ono_editor::{Completer, Completion, Editor, Highlighter, KeyPress};
use ono_render::Token;

/// A highlighter with just enough of the Ono grammar to drive the editor's tests.
///
/// The head word is painted as the accent, double-quoted runs as strings; a line with an open
/// quote, an open brace or a trailing `|` is incomplete, which is what `parse.incomplete` means
/// for the real parser.
pub struct DemoHighlighter;

impl Highlighter for DemoHighlighter {
    fn highlight(&self, line: &str) -> Vec<(Span, Token)> {
        let mut spans = Vec::new();
        let head = line.len() - line.trim_start().len();
        let head_end = head
            + line[head..]
                .find(char::is_whitespace)
                .unwrap_or(line.len() - head);
        if head_end > head {
            spans.push((Span::new(head as u32, head_end as u32), Token::Accent));
        }
        let mut start: Option<usize> = None;
        for (offset, character) in line.char_indices() {
            if character == '"' {
                match start {
                    None => start = Some(offset),
                    Some(open) => {
                        spans.push((
                            Span::new(open as u32, (offset + 1) as u32),
                            Token::ValueString,
                        ));
                        start = None;
                    }
                }
            }
        }
        if let Some(open) = start {
            spans.push((
                Span::new(open as u32, line.len() as u32),
                Token::ValueString,
            ));
        }
        spans
    }

    fn is_complete(&self, line: &str) -> bool {
        let quotes = line.chars().filter(|c| *c == '"').count();
        let opens = line.chars().filter(|c| *c == '{').count();
        let closes = line.chars().filter(|c| *c == '}').count();
        quotes % 2 == 0 && opens <= closes && !line.trim_end().ends_with('|')
    }
}

/// A completer over a fixed candidate list, matching the word before the cursor.
pub struct WordCompleter {
    candidates: Vec<String>,
    incomplete: bool,
}

impl WordCompleter {
    /// A completer offering `candidates`.
    pub fn new<S: Into<String>>(candidates: Vec<S>) -> Self {
        Self {
            candidates: candidates.into_iter().map(Into::into).collect(),
            incomplete: false,
        }
    }

    /// The same completer, saying its sets were cut short by a budget (v0.4.1 §36.2).
    pub fn cut_short(mut self) -> Self {
        self.incomplete = true;
        self
    }
}

impl Completer for WordCompleter {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let start = line[..cursor].rfind(' ').map_or(0, |index| index + 1);
        let prefix = &line[start..cursor];
        let matches = self
            .candidates
            .iter()
            .filter(|candidate| candidate.starts_with(prefix))
            .cloned()
            .collect();
        Completion::new(Span::new(start as u32, cursor as u32), matches).incomplete(self.incomplete)
    }
}

/// A completer over a fixed list of candidates that carry a one-line doc, or none.
pub struct DocCompleter {
    candidates: Vec<(String, Option<String>)>,
}

impl DocCompleter {
    /// A completer offering `candidates`, each with its doc where it has one.
    pub fn new(candidates: &[(&str, Option<&str>)]) -> Self {
        Self {
            candidates: candidates
                .iter()
                .map(|(text, doc)| ((*text).to_owned(), doc.map(str::to_owned)))
                .collect(),
        }
    }
}

impl Completer for DocCompleter {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let start = line[..cursor].rfind(' ').map_or(0, |index| index + 1);
        let prefix = &line[start..cursor];
        let (texts, docs): (Vec<String>, Vec<Option<String>>) = self
            .candidates
            .iter()
            .filter(|(text, _)| text.starts_with(prefix))
            .cloned()
            .unzip();
        Completion::new(Span::new(start as u32, cursor as u32), texts).documented(docs)
    }
}

/// Feeds every character of `text` to the editor as an unmodified key press.
pub fn type_text(editor: &mut Editor, text: &str) {
    for character in text.chars() {
        editor.feed(KeyPress::char(character));
    }
}

/// Reads what a re-run under a pty prints until it has exited, or `budget` runs out — the PTY
/// suites' (`terminal_events.rs`, `lease.rs`) way to collect a re-run's whole output.
pub fn read_to_exit(session: &mut ono_process::PtySession, budget: std::time::Duration) -> String {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + budget;
    let mut seen = String::new();
    let mut buf = [0u8; 4096];
    loop {
        assert!(
            Instant::now() < deadline,
            "the re-run never finished; it printed {seen:?}"
        );
        match session.read_timeout(&mut buf, Duration::from_millis(100)) {
            Ok(Some(read)) if read > 0 => seen.push_str(&String::from_utf8_lossy(&buf[..read])),
            // Silence, end of file or an error on the master is the end only once the re-run has
            // actually finished; a loaded machine can report it before the re-run was scheduled.
            _ => {
                if session.try_wait().is_ok_and(|status| status.is_some()) {
                    return seen;
                }
            }
        }
    }
}
