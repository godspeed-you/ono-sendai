//! Showing a person what went wrong.
//!
//! Spec §16.2: errors are terse by default and rich on demand. A parse error additionally points
//! at the text it is about (spec §16.3), because a span nobody can see is a span nobody can use.

use std::io::Write;

use ono_parser::Diagnostic;
use ono_render::{Presentation, Theme, Token};
use ono_value::ErrorValue;

/// Where diagnostics go, and how much decoration they may carry.
pub struct Reporter {
    theme: Theme,
    presentation: Presentation,
}

impl Reporter {
    /// A reporter writing to standard error with the given presentation.
    #[must_use]
    pub fn new(presentation: Presentation) -> Self {
        Self {
            theme: Theme::default(),
            presentation,
        }
    }

    /// Paints with `theme` rather than the default one (spec §44, ADR-0332).
    #[must_use]
    pub fn with_theme(mut self, theme: &Theme) -> Self {
        self.theme = theme.clone();
        self
    }

    /// Reports a note: something the run counted that a user would otherwise have to guess at.
    ///
    /// Not an error and not part of the answer, so it goes to stderr and never to stdout. The
    /// text is sanitised for the same reason an error's is (ADR-0015 T1).
    pub fn note(&self, text: &str) {
        let mut out = std::io::stderr().lock();
        let label = self
            .theme
            .paint("note", Token::ErrorHint, self.presentation);
        let _ = writeln!(out, "{label}: {}", ono_render::sanitise(text));
        let _ = out.flush();
    }

    /// Reports a warning: something went wrong that the shell carries on through (v0.7 §45.6,
    /// ADR-1135's textual severity). On stderr and sanitised, as a note is.
    pub fn warning(&self, text: &str) {
        let mut out = std::io::stderr().lock();
        let label = self
            .theme
            .paint("warning", Token::ErrorHint, self.presentation);
        let _ = writeln!(
            out,
            "{}: {label}: {}",
            ono_core::SHORT_NAME,
            ono_render::sanitise(text)
        );
        let _ = out.flush();
    }

    /// Reports a structured error in its terse form (spec §16.2), as [`error_lines`] draws it.
    ///
    /// [`error_lines`]: Self::error_lines
    pub fn error(&self, error: &ErrorValue) {
        let mut out = std::io::stderr().lock();
        for line in self.error_lines(error) {
            let _ = writeln!(out, "{line}");
        }
    }

    /// The lines a structured error reads as (v0.7 §26.2, §7.8; ADR-1236): its severity as a word,
    /// its stable code and name, its message, the candidates and boundary metadata a refusal
    /// lists, the object it is about, every error it was raised from, and its help — each only
    /// where the error carries it. Colour supplements the words and never replaces one.
    ///
    /// Every part that came from a value passes the one sanitisation boundary. An error message is
    /// where attacker-controlled text most reliably reaches a terminal — a path, a process name, a
    /// command that was not found — and `cd` into a directory whose name carries an OSC sequence
    /// would otherwise retitle the window (ADR-0015 T1).
    #[must_use]
    pub fn error_lines(&self, error: &ErrorValue) -> Vec<String> {
        // Both halves of the identity spec §43 gives an error are shown: the stable code a
        // report quotes, and the dotted name a script catches by (`catch e { $e.name }`). v0.4
        // §40 names its fourteen conditions in that vocabulary — `spatial.no_relation` — and a
        // condition a user can act on must be readable where the refusal appears (ADR-0148).
        // An instant in the message reads as the wall clock in the session's zone (ADR-1307).
        let mut lines = vec![wall_clocks(&format!(
            "{}: {}: {} {}",
            ono_core::SHORT_NAME,
            self.severity(),
            self.identity(error.code()),
            ono_render::sanitise(error.message())
        ))];
        // §29.3's refusals list what they could not choose between, and a list is lines. The
        // *shell* decided there are several of them, so the structure is carried as data —
        // `details` — instead of as newlines inside the message, where the render boundary
        // could not tell them from the ones a filename brought with it (ADR-0211, ADR-0015 T1).
        // Each entry is still sanitised on its own, so a name cannot forge a line of its own.
        let listed = details(error);
        for line in listed.iter().take(SHOWN_DETAILS) {
            lines.push(format!("  {}", ono_render::sanitise(line)));
        }
        if let Some(rest) = listed
            .len()
            .checked_sub(SHOWN_DETAILS)
            .filter(|rest| *rest > 0)
        {
            lines.push(format!("  ... {rest} more"));
        }
        // v0.4.1 §54.1: a refusal tells the user which boundary decided. The census in
        // `docs/contracts/hardening/refusals.yaml` declares, per error, the metadata that says so,
        // and that declaration — not a list kept here — decides what is shown (ADR-0938).
        for (key, value) in explained(error) {
            lines.push(format!("  {key}: {value}"));
        }
        // v0.7 §26.2's related reference and causes: the object the error is about, then the
        // errors it was raised from, outermost first, each indented under the one it caused.
        if let Some(target) = error.target() {
            let target = wall_clocks(&target.to_string());
            lines.push(format!("  target: {}", ono_render::sanitise(&target)));
        }
        for (depth, cause) in error.chain().skip(1).take(SHOWN_CAUSES).enumerate() {
            let pad = "  ".repeat(depth + 1);
            lines.push(wall_clocks(&format!(
                "{pad}caused by: {} {}",
                self.identity(cause.code()),
                ono_render::sanitise(cause.message())
            )));
            if let Some(target) = cause.target() {
                let target = wall_clocks(&target.to_string());
                lines.push(format!("{pad}  target: {}", ono_render::sanitise(&target)));
            }
        }
        if let Some(help) = error.help() {
            lines.push(self.help(&wall_clocks(help)));
        }
        lines
    }

    /// The severity of an error or a parse diagnostic, which ADR-1135 makes `error` by type: the
    /// word is the signal, so colour is added and no marker beside it (v0.7 §7.8).
    fn severity(&self) -> String {
        self.theme.colour("error", Token::Danger, self.presentation)
    }

    /// The stable code and the dotted name of an error, painted as the code token.
    fn identity(&self, code: ono_core::ErrorCode) -> String {
        self.theme.paint(
            &format!("{} {}", code.code(), code.name()),
            Token::ErrorCode,
            self.presentation,
        )
    }

    /// The help line: what to do about it, named after the field it comes from.
    fn help(&self, help: &str) -> String {
        let hint = self.theme.paint(
            &ono_render::sanitise(help),
            Token::ErrorHint,
            self.presentation,
        );
        format!("  help: {hint}")
    }

    /// Reports something the shell did, rather than something that went wrong.
    ///
    /// Dim, prefixed like every other line the shell writes about itself, and sanitised for the
    /// same reason an error message is (ADR-0015 T1).
    pub fn notice(&self, text: &str) {
        let mut out = std::io::stderr().lock();
        let body = self
            .theme
            .paint(&ono_render::sanitise(text), Token::Dim, self.presentation);
        let _ = writeln!(out, "{}: {body}", ono_core::SHORT_NAME);
    }

    /// Reports a parse diagnostic, showing the line and marking the span (spec §16.3), as
    /// [`diagnostic_lines`] draws it.
    ///
    /// [`diagnostic_lines`]: Self::diagnostic_lines
    pub fn diagnostic(&self, source: &str, diagnostic: &Diagnostic) {
        let mut out = std::io::stderr().lock();
        for line in self.diagnostic_lines(source, diagnostic) {
            let _ = writeln!(out, "{line}");
        }
    }

    /// The lines a parse diagnostic reads as: its severity, code, name and message with the place
    /// it points at, the source line with a caret run under the span — measured with the
    /// renderers' one display width (v0.7 §10.6, §26.3; ADR-1143) — and its help, where it has one.
    #[must_use]
    pub fn diagnostic_lines(&self, source: &str, diagnostic: &Diagnostic) -> Vec<String> {
        let (line_number, column) = diagnostic.span().line_column(source);
        // The message quotes the offending token, so it carries whatever was typed — sanitised
        // for the same reason the echoed line below it is (ADR-0015 T1).
        let mut lines = vec![format!(
            "{}: {}: {} {} (line {line_number}, column {column})",
            ono_core::SHORT_NAME,
            self.severity(),
            self.identity(diagnostic.code()),
            ono_render::sanitise(diagnostic.message())
        )];

        if let Some(line) = source.lines().nth(line_number as usize - 1) {
            // A span counts bytes and the window counts characters: the run is the characters
            // the span covers on this line, however many bytes each of them takes.
            let covered = diagnostic
                .span()
                .of(source)
                .split('\n')
                .next()
                .unwrap_or("")
                .chars()
                .count();
            let (shown, shift) = window(line, column);
            lines.push(format!("  {}", ono_render::sanitise(&shown)));
            lines.push(format!(
                "  {}",
                marker(&shown, column.saturating_sub(shift), covered)
            ));
        }
        if let Some(help) = diagnostic.help() {
            lines.push(self.help(help));
        }
        lines
    }
}

/// Writes one line the shell composed from data it was given — a package's name, version or
/// description, a catalog's words, a reference the user typed — to standard error, through the
/// one sanitisation boundary (v0.7 §32.1, ADR-1150).
///
/// Exactly one line: the composed text is sanitised whole, so a newline a value carries is shown
/// as an escape and never starts a line of its own (ADR-1149 decision 3, ADR-1164). A dialogue of
/// several lines is several `say!`s. At a terminal the line is also cut, with the visible marker,
/// to the terminal's width: a value padded with spaces would otherwise soft-wrap, and its next
/// words would stand at the start of a row of their own and read as a line of the dialogue
/// (FINAL-SEC B1, ADR-1326). An untrusted value inside it goes through [`one_line`].
///
/// For dialogue that carries no styling of its own; a styled line goes through a [`Reporter`].
/// Only the package dialogues speak this way, so the core build, which has none, leaves it out.
#[cfg(feature = "kuang")]
macro_rules! say {
    ($($argument:tt)*) => {{
        let text = format!($($argument)*);
        ono_core::diagnostic!("{}", ono_render::sanitise(&$crate::report::dialogue_line(&text)));
    }};
}
#[cfg(feature = "kuang")]
pub(crate) use say;

/// A composed dialogue line as it reaches standard error: sanitised, and at a terminal cut to the
/// terminal's width (ADR-1326).
#[cfg(feature = "kuang")]
pub(crate) fn dialogue_line(text: &str) -> String {
    let line = ono_render::sanitise(text);
    if !crate::terminal::capabilities().facts().stderr_is_tty {
        return line;
    }
    ono_render::truncate(&line, crate::terminal::profile().editor_width())
}

/// A line of the host's own prose in a dialogue — `'static`, so no value can be in it — written
/// whole: the terminal may wrap it, and nothing a package wrote can stand at the start of its
/// next row (ADR-1326).
#[cfg(feature = "kuang")]
pub(crate) fn say_static(indent: &'static str, text: &'static str) {
    ono_core::diagnostic!("{}", ono_render::sanitise(&format!("{indent}{text}")));
}

/// An untrusted value of a dialogue as one visible line: sanitised, and every run of whitespace
/// one space, so padding can neither push words onto a row of their own nor hide them past the
/// cut (FINAL-SEC B1, ADR-1326).
#[cfg(feature = "kuang")]
pub(crate) fn one_line(value: &str) -> String {
    ono_render::sanitise(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// How many of a refusal's listed candidates reach the terminal.
///
/// The message already says how many there are, and a diagnostic that fills the screen with
/// ninety of them is not a diagnostic. The whole list stays on the error value, so a script that
/// catches it reads every candidate; this bounds only what is painted.
const SHOWN_DETAILS: usize = 10;

/// The lines a refusal listed under its message, where it listed any (ADR-0211).
///
/// The convention is one metadata entry, `details`, holding a list of strings. Anything else in
/// the metadata is machine detail — an errno, a provider id — and is not shown here.
/// `text` with every instant written in its machine form — `2026-12-02T04:13:47.87Z` — read as the
/// one wall clock every rendered instant goes through, in the session's zone: the same instant
/// the prompt shows as `@05:13:47` (v0.7 §14.7; ADR-1245, ADR-1307). The error a script catches
/// keeps its message and its target; this is how they read.
fn wall_clocks(text: &str) -> String {
    if !text.contains('T') {
        return text.to_owned();
    }
    let zone = jiff::tz::TimeZone::system();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        // A word may carry punctuation around the instant: `(2026-…Z)`, `2026-…Z;`.
        let lead = word.len() - word.trim_start_matches(['(', '[', '{', '`', '"']).len();
        let core = word[lead..].trim_end_matches([')', ']', '}', '`', '"', ',', ';', ':', '.']);
        let trail = &word[lead + core.len()..];
        match core
            .parse::<jiff::Timestamp>()
            .ok()
            .filter(|_| core.contains('T') && core.ends_with('Z'))
        {
            Some(instant) => {
                out.push_str(&word[..lead]);
                out.push_str(&ono_render::wall_clock(
                    instant,
                    &zone,
                    ono_render::Clock::Full,
                ));
                out.push_str(trail);
            }
            None => out.push_str(word),
        }
        rest = &rest[end..];
    }
    out
}

fn details(error: &ErrorValue) -> Vec<String> {
    match error.metadata().get("details") {
        Some(ono_value::Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                ono_value::Value::String(text) => Some(text.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `docs/contracts/hardening/refusals.yaml` without its comment lines, which the build script
/// checks reads as the same document.
///
/// Read only when an error is reported, never at startup, so it is parsed on first use rather than
/// transcoded at build time — the same trade `ono-command` makes for `language.yaml` (ADR-0571).
const REFUSALS_FILE: &str = include_str!(concat!(env!("OUT_DIR"), "/refusals.yaml"));

/// How many errors of a cause chain reach the terminal under the one reported.
///
/// The chain stays whole on the error value (`$e.source.source`); this bounds what is painted, as
/// [`SHOWN_DETAILS`] does for a refusal's candidates.
const SHOWN_CAUSES: usize = 8;

/// The longest metadata value a refusal shows, in characters.
///
/// The keys `explains` lists are figures, names and fingerprints. A value longer than this is not
/// one of those, and the whole of it stays on the error value for a script to read.
const SHOWN_VALUE_WIDTH: usize = 160;

/// Error name → the metadata keys that explain it, in the order the census lists them.
fn explaining_keys() -> &'static std::collections::BTreeMap<String, Vec<String>> {
    static KEYS: std::sync::OnceLock<std::collections::BTreeMap<String, Vec<String>>> =
        std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Census {
            #[serde(default)]
            refusals: Vec<Row>,
        }
        #[derive(serde::Deserialize)]
        struct Row {
            error: Option<String>,
            #[serde(default)]
            explains: Vec<String>,
        }
        // The file is the gate's to keep valid (spec-check reads it on every run); a binary built
        // from a tree where it was not would show no explanation rather than fail to report.
        serde_yaml_ng::from_str::<Census>(REFUSALS_FILE)
            .map(|census| {
                census
                    .refusals
                    .into_iter()
                    .filter_map(|row| Some((row.error?, row.explains)))
                    .filter(|(_, keys)| !keys.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The metadata that says which boundary decided `error`, as `key: value` pairs in the census's
/// order, sanitised and bounded. Empty for an error the census does not explain.
fn explained(error: &ErrorValue) -> Vec<(String, String)> {
    let Some(keys) = explaining_keys().get(error.code().name()) else {
        return Vec::new();
    };
    keys.iter()
        .filter_map(|key| {
            let value = error.metadata().get(key.as_str())?;
            let text = match value {
                ono_value::Value::Null => "null".to_owned(),
                other => ono_value::canonical_text(other)
                    .unwrap_or_else(|_| format!("<{}>", other.type_name())),
            };
            let shown = ono_render::truncate(&ono_render::sanitise(&text), SHOWN_VALUE_WIDTH);
            Some((key.clone(), shown))
        })
        .collect()
}

/// How much of a line a diagnostic may show, in characters.
///
/// A shell takes whatever is typed at it, and what is typed at it is sometimes a hundred thousand
/// characters on one line. Echoing all of it turns a diagnostic into a wall, and the part that
/// matters is around the span.
const SHOWN_WIDTH: usize = 120;

/// The part of `line` worth showing, and how many characters were cut from its start.
///
/// A line that fits is shown whole. A longer one is windowed around the offending column, with
/// `...` standing in for what was cut, so the reader can see that the line continues.
fn window(line: &str, column: u32) -> (String, u32) {
    const MARKER: &str = "...";

    let characters: Vec<char> = line.chars().collect();
    if characters.len() <= SHOWN_WIDTH {
        return (line.to_owned(), 0);
    }

    let focus = (column.saturating_sub(1) as usize).min(characters.len());
    let half = SHOWN_WIDTH / 2;
    let start = focus.saturating_sub(half);
    let end = (start + SHOWN_WIDTH).min(characters.len());

    let mut shown = String::new();
    if start > 0 {
        shown.push_str(MARKER);
    }
    shown.extend(&characters[start..end]);
    if end < characters.len() {
        shown.push_str(MARKER);
    }

    // The caret has to move with the text. Cutting `start` characters and adding the marker back
    // shifts everything by `start - MARKER.len()`.
    let shift = if start > 0 {
        (start - MARKER.len().min(start)) as u32
    } else {
        0
    };
    (shown, shift)
}

/// A caret run under the offending text, measured in display cells so it lines up.
///
/// `column` and `covered` count characters; what the caret needs is cells, by the renderers'
/// one display width — a CJK character before the error is two of them, a combining accent none
/// (v0.7 §10.6, ADR-1143).
fn marker(shown: &str, column: u32, covered: usize) -> String {
    let start = column.saturating_sub(1) as usize;
    let before: String = shown.chars().take(start).collect();
    let under: String = shown.chars().skip(start).take(covered.max(1)).collect();
    let indent = ono_render::display_width(&ono_render::sanitise(&before));
    let run = ono_render::display_width(&ono_render::sanitise(&under)).max(1);
    format!("{}{}", " ".repeat(indent), "^".repeat(run))
}

/// A note about what the shell did with an answer, on standard error and out of the data.
///
/// Spec §33.2 keeps stdout for the answer, so anything the shell says *about* the answer goes to
/// stderr, where a redirected run does not see it and a person does.
pub fn notice(text: &str) {
    let reporter = crate::terminal::reporter();
    reporter.notice(text);
}

/// Says that a result was retained truncated, and to what (spec §20.2, v0.4.1 §24.3, ADR-0249).
///
/// Silence here is the failure mode: `@-1` would come up short of what the screen held, and
/// nothing would connect the two. v0.4.1 §24.3 makes it a requirement rather than a courtesy —
/// *"It MUST NOT present the retained subset as though it were the complete original output"* —
/// and the sentence says which side was shortened, because the command's own output was not.
pub fn retention_notice(retained: ono_history::Retained) {
    let Some(text) = retained.notice() else {
        return;
    };
    // A withheld result has nothing for `@-1` to see; the notice already says why (ADR-1193).
    if retained.withheld() {
        notice(&text);
        return;
    }
    notice(&format!("{text}; `@-1` sees {}", retained.kept()));
}
