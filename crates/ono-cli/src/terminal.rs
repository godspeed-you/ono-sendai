//! The session's terminal: its capability record, built once, and the presentation profile the
//! settings derive from it (v0.7 §3.5, §4.1, §20; ADR-1128; ADR-1141).
//!
//! Every decision about how much decoration human output gets is answered here — colour, markers,
//! cursor movement, the width a view is laid out for, whether the terminal is asked where its
//! cursor is — so no other module reads `TERM`, `NO_COLOR` or `COLUMNS`, or probes a stream for
//! being a terminal to decide presentation.
//!
//! The record is published process-wide, the way the prompt's spatial and temporal snapshots
//! are (ADR-1032): a note reported from deep inside the evaluator, a live table and a job's
//! failure have no session in hand, and before this they each chose a presentation of their own
//! from an empty environment.

use std::io::IsTerminal;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use ono_render::{
    ColorPreference, Density, Preferences, ProgressPreference, TerminalCapabilities, TerminalFacts,
    TerminalProfile, Theme, TtyPreference, UnicodePreference,
};

use crate::report::Reporter;
use crate::session::Session;
use crate::settings::Settings;

/// What the session published: the record, the preferences in force and the theme.
#[derive(Debug, Clone)]
struct Published {
    capabilities: TerminalCapabilities,
    preferences: Preferences,
    /// Shared, not copied: every profile read — one per keystroke at the prompt — clones the
    /// published state, and a theme is two dozen styles.
    theme: Arc<Theme>,
    /// `render.table.max_rows`, the display preview of a terminal (ADR-1159); `None` shows every
    /// row.
    table_rows: Option<usize>,
}

fn published() -> &'static RwLock<Option<Published>> {
    static PUBLISHED: OnceLock<RwLock<Option<Published>>> = OnceLock::new();
    PUBLISHED.get_or_init(|| RwLock::new(None))
}

/// The facts about this process's standard streams, and the terminal's size where standard output
/// is one.
#[must_use]
pub fn facts(interactive: bool) -> TerminalFacts {
    let stdout_is_tty = std::io::stdout().is_terminal();
    TerminalFacts {
        stdin_is_tty: std::io::stdin().is_terminal(),
        stdout_is_tty,
        stderr_is_tty: std::io::stderr().is_terminal(),
        interactive,
        size: measured(),
    }
}

/// The terminal's size as it reports it now, where any standard stream is a terminal.
fn measured() -> Option<(usize, usize)> {
    ono_editor::window_size()
}

/// Builds the session's capability record from its streams and its environment.
#[must_use]
pub fn detect(session: &Session) -> TerminalCapabilities {
    let environment: Vec<(String, String)> = [
        "TERM",
        "COLORTERM",
        "COLUMNS",
        "LINES",
        "LC_ALL",
        "LC_CTYPE",
        "LANG",
    ]
    .iter()
    .filter_map(|name| {
        session
            .env_var(name)
            .map(|value| ((*name).to_owned(), value.to_string_lossy().into_owned()))
    })
    .collect();
    let borrowed: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    TerminalCapabilities::detect(facts(session.is_interactive()), &borrowed)
}

/// The presentation preferences the settings hold (`render.*`, `completion.guidance`).
#[must_use]
pub fn preferences(settings: &Settings) -> Preferences {
    let word = |key: &str| settings.text(key).unwrap_or("");
    let mut preferences = Preferences::default();
    if let Some(tty) = TtyPreference::from_word(word("render.tty")) {
        preferences.tty = tty;
    }
    if let Some(color) = ColorPreference::from_word(word("render.color")) {
        preferences.color = color;
    }
    if let Some(unicode) = UnicodePreference::from_word(word("render.unicode")) {
        preferences.unicode = unicode;
    }
    if let Some(density) = Density::from_word(word("render.density")) {
        preferences.density = density;
    }
    if let Some(progress) = ProgressPreference::from_word(word("render.progress")) {
        preferences.progress = progress;
    }
    preferences.reduced_motion = settings.flag("render.reduced_motion").unwrap_or(false);
    preferences.guidance = settings.flag("completion.guidance").unwrap_or(true);
    preferences
}

/// Builds the session's capability record from its streams and environment and publishes it with
/// the settings' preferences, which are the defaults until the configuration is read.
///
/// Called once, when the session starts; [`publish`] follows whenever a setting the profile reads
/// changes.
pub fn install(session: &Session) {
    let capabilities = detect(session);
    let preferences = preferences(session.settings());
    crate::presentation::trace_capabilities(&capabilities);
    crate::presentation::trace_profile(&TerminalProfile::derive(&capabilities, &preferences));
    let theme = Arc::clone(session.theme());
    *published().write().unwrap_or_else(PoisonError::into_inner) = Some(Published {
        capabilities,
        preferences,
        theme,
        table_rows: table_rows(session.settings()),
    });
}

/// `render.table.max_rows` as a display preview: `None` for 0, which shows every row.
fn table_rows(settings: &Settings) -> Option<usize> {
    settings
        .int("render.table.max_rows")
        .and_then(|rows| usize::try_from(rows).ok())
        .filter(|rows| *rows > 0)
}

/// Re-reads the preferences and the theme from `session` and publishes them over the record
/// [`install`] built. The session's theme is given the colour depth the profile allows, so every
/// renderer that paints with it paints for this terminal (v0.7 §20.1).
pub fn publish(session: &mut Session) {
    let preferences = preferences(session.settings());
    let capabilities = {
        let held = published().read().unwrap_or_else(PoisonError::into_inner);
        held.as_ref().map(|held| held.capabilities.clone())
    }
    .unwrap_or_else(|| detect(session));
    let profile = TerminalProfile::derive(&capabilities, &preferences);
    crate::presentation::trace_profile(&profile);
    let depth = profile.color_depth();
    session.set_theme(Theme::clone(session.theme()).with_depth(depth));
    let theme = Arc::clone(session.theme());
    *published().write().unwrap_or_else(PoisonError::into_inner) = Some(Published {
        capabilities,
        preferences,
        theme,
        table_rows: table_rows(session.settings()),
    });
}

/// What was published, or — for a caller in a process no session published in, such as a test
/// that builds a session of its own — the record the process's own streams and environment give,
/// with every preference at its default.
fn current() -> Published {
    if let Some(held) = published()
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        return held.clone();
    }
    let environment: Vec<(String, String)> = std::env::vars().collect();
    let borrowed: Vec<(&str, &str)> = environment
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Published {
        capabilities: TerminalCapabilities::detect(facts(false), &borrowed),
        preferences: Preferences::default(),
        theme: Arc::new(Theme::default()),
        table_rows: None,
    }
}

/// The session's terminal capability record, at the terminal's current size.
#[must_use]
pub fn capabilities() -> TerminalCapabilities {
    current().capabilities.resized(measured())
}

/// The session's TTY presentation profile, at the terminal's current size.
#[must_use]
pub fn profile() -> TerminalProfile {
    let held = current();
    TerminalProfile::derive(&held.capabilities.resized(measured()), &held.preferences)
}

/// The size a full-screen view is drawn at, columns by rows: the terminal's own, recorded as the
/// size the view was drawn at so a later resize is noticed (issue #6); where the terminal answers
/// nothing a view can use — no size, or one too small for a frame — the assumed size of the
/// capability layer (ADR-1141 decision 6).
#[must_use]
pub fn view_size() -> (usize, usize) {
    match ono_editor::terminal_size() {
        Ok((columns, rows)) => usable(columns, rows),
        Err(_) => (ono_render::ASSUMED_WIDTH, ono_render::ASSUMED_HEIGHT),
    }
}

/// The size a full-screen view is drawn at on a surface of `columns` by `rows` cells: the
/// surface's own, or — where it is too small for a frame — the assumed size, as [`view_size`]
/// answers for the terminal (ADR-1141 decision 6).
#[must_use]
pub fn usable_view_size((columns, rows): (u16, u16)) -> (usize, usize) {
    usable(usize::from(columns), usize::from(rows))
}

fn usable(columns: usize, rows: usize) -> (usize, usize) {
    if columns >= 4 && rows >= 2 {
        (columns, rows)
    } else {
        (ono_render::ASSUMED_WIDTH, ono_render::ASSUMED_HEIGHT)
    }
}

/// The presentation preferences in force — the `render.*` and `completion.guidance` settings the
/// profile was derived from — for `inspect presentation` to name beside what they gave
/// (ADR-1266).
#[must_use]
pub fn preferences_in_force() -> Preferences {
    current().preferences
}

/// The display preview a terminal's table is bounded by (`render.table.max_rows`, ADR-1159), as
/// published with the profile.
#[must_use]
pub fn table_row_limit() -> Option<usize> {
    current().table_rows
}

/// The theme every renderer paints with, at the depth the profile allows.
#[must_use]
pub fn theme() -> Arc<Theme> {
    current().theme
}

/// The one reporter of the session: standard error's presentation and the session's theme.
///
/// Every note, notice and failure the shell reports goes through one of these, so `NO_COLOR`,
/// `--plain`, `TERM=dumb` and the configured theme hold for a stream failure deep in a pipeline
/// as they do for the top-level error (ADR-1128).
#[must_use]
pub fn reporter() -> Reporter {
    let held = current();
    let profile = TerminalProfile::derive(&held.capabilities, &held.preferences);
    Reporter::new(profile.stderr()).with_theme(&held.theme)
}

/// Records that the terminal left a cursor-position question unanswered, so it is not asked
/// again this session (v0.7 §30.5).
pub fn cursor_position_unanswered() {
    if let Some(held) = published()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        held.capabilities.cursor_position_unanswered();
    }
}

/// The terminal's size now, columns by rows, as the terminal reports it — for a host that lays
/// out the whole screen and must follow every resize (the Deck, v0.8 §19); `None` where it does
/// not answer.
#[must_use]
pub fn current_size() -> Option<(usize, usize)> {
    ono_editor::terminal_size().ok()
}

/// Puts back, before the next prompt, the terminal modes a program that had the terminal may have
/// left behind and that are safe to reset whatever it did (v0.7 §41.3, §45.8; ADR-1189) — only at
/// a terminal the line editor drives: a dumb one gets no control sequence (§4.8), and a redirected
/// standard output none at all.
pub fn restore_after_child() {
    let profile = profile();
    if !profile.line_editing() {
        return;
    }
    write_modes(ono_editor::modes_after_child());
    if profile.color_depth() != ono_render::ColorDepth::None {
        write_modes(ono_editor::attributes_after_child());
    }
}

/// `set terminal sane` (v0.7 §45.8; ADR-1190): the attributes the shell started with, where it is
/// the terminal's foreground group, and — at a terminal the line editor drives — every mode switch
/// of [`restore_after_child`] plus the main screen, bracketed paste off (the editor switches it on
/// again for the next line), autowrap on and attributes reset. A dumb terminal, or a session with
/// no terminal, gets no byte.
pub fn sane() {
    crate::shutdown::restore_startup_attributes();
    if !profile().line_editing() {
        return;
    }
    write_modes(ono_editor::modes_after_child());
    write_modes(ono_editor::modes_to_recover());
}

/// Moves standard error's cursor to the first column of a fresh line if a program left it after
/// unterminated output, and leaves it where it is otherwise — issue #132's rule for the prompt,
/// for what the shell writes to standard error after a program had the terminal (`apply`'s
/// summary).
///
/// No question is asked of the terminal: a full row of blanks then a carriage return ends on the
/// same line when the cursor stood in the first column — the row fills and the pending wrap is
/// dropped by the return — and on the next line when it did not. Only at a terminal the line
/// editor drives, where auto-wrap holds; nothing is written anywhere else.
pub fn start_stderr_on_a_fresh_line() {
    use std::io::{IsTerminal as _, Write as _};
    let profile = profile();
    if !profile.line_editing() || !std::io::stderr().is_terminal() {
        return;
    }
    let width = profile.editor_width();
    let mut out = std::io::stderr().lock();
    let _ = out.write_all(" ".repeat(width).as_bytes());
    let _ = out.write_all(b"\r");
    let _ = out.flush();
}

/// Writes fixed mode switches to standard output, where the line editor writes its own.
fn write_modes(switches: &str) {
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(switches.as_bytes());
    let _ = out.flush();
}
