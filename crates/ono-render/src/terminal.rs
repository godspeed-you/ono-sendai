//! The terminal capability record and the TTY presentation profile (v0.7 §3.5, §4.1, §4.7,
//! §4.8, §20; ADR-1128; ADR-1141, ADR-1142).
//!
//! Two values, each a pure function of inspectable inputs, so the same inputs always choose the
//! same presentation (v0.7 §4.7):
//!
//! - [`TerminalCapabilities`] is what the terminal *is*: built once per session from the facts
//!   about the standard streams and the session's environment (`TERM`, `COLORTERM`, `COLUMNS`,
//!   `LINES`, the locale). Unknown means the safer answer (v0.7 §20.2).
//! - [`TerminalProfile`] is what Ono *does* with it: derived from the capabilities and the user's
//!   [`Preferences`] (`render.tty`, `render.color`, … — the settings `--plain`, `--no-color`,
//!   `--color` and `NO_COLOR` spell). Commands and providers never see it (v0.7 §2 invariant 4).
//!
//! Neither is an execution mode (v0.7 §4.1). A pipe, a script and a terminal run the same
//! command the same way; only how much decoration its human output carries differs.

use crate::Presentation;

/// The narrowest width a view is laid out for. A pseudo-terminal opened without a size reports
/// zero columns, and anything this narrow is treated as not known.
pub const NARROWEST_USABLE_WIDTH: usize = 20;

/// The width assumed when nobody can say: a redirected stream, a terminal that does not answer.
pub const ASSUMED_WIDTH: usize = 80;

/// The height assumed when nobody can say.
pub const ASSUMED_HEIGHT: usize = 24;

/// How many colours the terminal can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ColorDepth {
    /// No colour at all.
    None,
    /// The sixteen ANSI colours every colour terminal has.
    Ansi16,
    /// The xterm 256-colour palette.
    Ansi256,
    /// Direct 24-bit colour.
    TrueColor,
}

/// Which characters the terminal can be promised to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UnicodeLevel {
    /// ASCII only: box drawing, arrows and symbols fall back to ASCII spellings.
    Ascii,
    /// UTF-8 text, including box drawing and symbols.
    Unicode,
}

/// The facts about the process an observer can check without asking the terminal anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalFacts {
    /// Whether standard input is a terminal.
    pub stdin_is_tty: bool,
    /// Whether standard output is a terminal.
    pub stdout_is_tty: bool,
    /// Whether standard error is a terminal.
    pub stderr_is_tty: bool,
    /// Whether this is an interactive session — a person at a prompt.
    pub interactive: bool,
    /// The size the terminal reports, columns by rows, where it reports one.
    pub size: Option<(usize, usize)>,
}

/// What the session's terminal can do (v0.7 §20.1): one record, built once, instead of
/// environment checks scattered through the shell.
///
/// `#[non_exhaustive]` so v0.8's terminal lease can extend it (v0.8 §13.2) without v0.7 using
/// those fields.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TerminalCapabilities {
    facts: TerminalFacts,
    dumb: bool,
    term_depth: ColorDepth,
    unicode: UnicodeLevel,
    columns: Option<usize>,
    lines: Option<usize>,
    cursor_position_report: bool,
}

impl TerminalCapabilities {
    /// Normalises the facts and the session's environment into a capability record.
    ///
    /// Only the variables named here are read: `TERM`, `COLORTERM`, `COLUMNS`, `LINES`,
    /// `LC_ALL`, `LC_CTYPE`, `LANG`. Preferences — `NO_COLOR` among them — are settings, not
    /// capabilities, and arrive through [`Preferences`].
    ///
    /// ```
    /// use ono_render::{ColorDepth, TerminalCapabilities, TerminalFacts};
    /// let facts = TerminalFacts { stdout_is_tty: true, ..TerminalFacts::default() };
    /// let dumb = TerminalCapabilities::detect(facts, &[("TERM", "dumb")]);
    /// assert_eq!(dumb.color_depth(), ColorDepth::None);
    /// assert!(!dumb.cursor_addressing());
    /// ```
    #[must_use]
    pub fn detect(facts: TerminalFacts, environment: &[(&str, &str)]) -> Self {
        let lookup = |name: &str| {
            environment
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        let term = lookup("TERM");
        // `dumb` says so, and an empty `TERM`, `unknown` or no `TERM` at all says nothing a
        // terminal can be held to: unknown is the safer answer (v0.7 §20.2, ADR-1165). Every
        // terminal emulator, `ssh -t`, `docker run -t`, tmux and screen name the terminal.
        let dumb = matches!(term, None | Some("" | "dumb" | "unknown"));
        let colorterm = lookup("COLORTERM").unwrap_or("");
        let term_depth = if dumb {
            ColorDepth::None
        } else if matches!(colorterm, "truecolor" | "24bit")
            || term.is_some_and(|term| term.ends_with("-direct"))
        {
            ColorDepth::TrueColor
        } else if term.is_some_and(|term| term.contains("256color")) {
            ColorDepth::Ansi256
        } else {
            ColorDepth::Ansi16
        };
        // ADR-0166: UTF-8 is promised by the locale and refused by a dumb terminal.
        let utf8 = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|name| lookup(name).filter(|value| !value.is_empty()))
            .is_some_and(|locale| {
                let locale = locale.to_ascii_uppercase();
                locale.contains("UTF-8") || locale.contains("UTF8")
            });
        let unicode = if utf8 && !dumb {
            UnicodeLevel::Unicode
        } else {
            UnicodeLevel::Ascii
        };
        let stated = |name: &str| {
            lookup(name)
                .and_then(|value| value.trim().parse::<usize>().ok())
                .filter(|value| *value > 0)
        };
        let columns = stated("COLUMNS").filter(|columns| *columns >= NARROWEST_USABLE_WIDTH);
        let lines = stated("LINES");
        Self {
            facts,
            dumb,
            term_depth,
            unicode,
            columns,
            lines,
            cursor_position_report: facts.stdin_is_tty && facts.stdout_is_tty && !dumb,
        }
    }

    /// The same capabilities at a terminal now `size` big — a resize changes the geometry and
    /// nothing else the record says.
    #[must_use]
    pub fn resized(&self, size: Option<(usize, usize)>) -> Self {
        let mut resized = self.clone();
        resized.facts.size = size;
        resized
    }

    /// The facts the record was built from.
    #[must_use]
    pub const fn facts(&self) -> TerminalFacts {
        self.facts
    }

    /// Whether the terminal declared itself unable to do anything but print lines (`TERM=dumb`,
    /// empty, `unknown`, or not named at all; v0.7 §4.8, §20.2, ADR-1165).
    #[must_use]
    pub const fn is_dumb(&self) -> bool {
        self.dumb
    }

    /// How many colours standard output's terminal shows; `None` off a terminal and at a dumb one.
    #[must_use]
    pub const fn color_depth(&self) -> ColorDepth {
        if self.facts.stdout_is_tty && !self.dumb {
            self.term_depth
        } else {
            ColorDepth::None
        }
    }

    /// Which characters can be drawn (ADR-0166's locale rule).
    #[must_use]
    pub const fn unicode(&self) -> UnicodeLevel {
        self.unicode
    }

    /// Whether the cursor may be moved: standard output is a terminal that is not dumb.
    #[must_use]
    pub const fn cursor_addressing(&self) -> bool {
        self.facts.stdout_is_tty && !self.dumb
    }

    /// Whether a region of the screen may be cleared; the same terminals as cursor addressing.
    #[must_use]
    pub const fn clear_region(&self) -> bool {
        self.cursor_addressing()
    }

    /// Whether bracketed paste may be switched on: a person types at a capable terminal.
    #[must_use]
    pub const fn bracketed_paste(&self) -> bool {
        self.facts.stdin_is_tty && self.cursor_addressing()
    }

    /// Focus events are never requested in v0.7: nothing reads them (ADR-1141).
    #[must_use]
    pub const fn focus_events(&self) -> bool {
        false
    }

    /// OSC 8 hyperlinks are never detected in v0.7, so never emitted (v0.7 §20.4, ADR-1141).
    #[must_use]
    pub const fn hyperlinks(&self) -> bool {
        false
    }

    /// Whether the terminal may be asked where its cursor stands (`ESC [ 6 n`): it is a terminal
    /// on both ends that is not dumb, and it has not already let the question go unanswered.
    #[must_use]
    pub const fn cursor_position_report(&self) -> bool {
        self.cursor_position_report
    }

    /// Records that the terminal let a cursor-position question go unanswered: it is never asked
    /// again, so its bounded wait is paid at most once a session (v0.7 §30.5, issue #132).
    pub fn cursor_position_unanswered(&mut self) {
        self.cursor_position_report = false;
    }

    /// The width a view is laid out for (ADR-0979): a stated `COLUMNS`, else the terminal's own
    /// size, else [`ASSUMED_WIDTH`]. Off a terminal the measured size is not used, so redirected
    /// bytes do not depend on the terminal that happened to be attached.
    #[must_use]
    pub fn width(&self) -> usize {
        self.columns
            .or_else(|| self.measured_width().filter(|_| self.facts.stdout_is_tty))
            .unwrap_or(ASSUMED_WIDTH)
    }

    /// The width redirected output is laid out for: a stated `COLUMNS`, else [`ASSUMED_WIDTH`] —
    /// never the size of a terminal that happens to be attached (ADR-0979, v0.2 §4.6).
    #[must_use]
    pub fn redirected_width(&self) -> usize {
        self.columns.unwrap_or(ASSUMED_WIDTH)
    }

    /// The height a view may use: a stated `LINES`, else the terminal's own, else none known.
    #[must_use]
    pub fn height(&self) -> Option<usize> {
        self.lines.or_else(|| {
            self.facts
                .size
                .map(|(_, rows)| rows)
                .filter(|rows| *rows > 0)
        })
    }

    /// The width the line editor wraps at: the terminal's live size first — a stated `COLUMNS`
    /// goes stale the moment the window is resized, and a caret drawn at the wrong width corrupts
    /// the line being typed — then `COLUMNS`, then [`ASSUMED_WIDTH`].
    #[must_use]
    pub fn editor_width(&self) -> usize {
        self.measured_width()
            .or(self.columns)
            .unwrap_or(ASSUMED_WIDTH)
    }

    fn measured_width(&self) -> Option<usize> {
        self.facts
            .size
            .map(|(columns, _)| columns)
            .filter(|columns| *columns >= NARROWEST_USABLE_WIDTH)
    }
}

/// `render.tty`: how rich the terminal presentation may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TtyPreference {
    /// Rich where the terminal can, plain where it cannot.
    #[default]
    Auto,
    /// Rich wherever the terminal can be driven (`--rich`); a dumb terminal still wins
    /// (v0.7 §4.8, ADR-1165).
    Rich,
    /// Conservative formatting: no colour, no rich decoration, no output repainted in place
    /// (`--plain`). The line editor stays where the terminal can drive it (v0.7 §4.4, ADR-1165).
    Plain,
}

/// `render.color`: whether human output is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorPreference {
    /// Where a person reads a capable terminal.
    #[default]
    Auto,
    /// Everywhere, a pipe included (`--color=always`) — except a dumb terminal, which is never
    /// coloured (v0.7 §4.8, ADR-1165).
    Always,
    /// Nowhere (`--no-color`, `--color=never`, `NO_COLOR`).
    Never,
}

/// `render.unicode`: whether box drawing and symbols may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnicodePreference {
    /// As the locale and the terminal promise (ADR-0166).
    #[default]
    Auto,
    /// Always.
    On,
    /// Never: ASCII spellings only.
    Off,
}

/// `render.density`: how much a view puts on one screen — the profile's preference and the
/// descriptor's hint (v0.7 §6.2 `DensityHint`, ADR-1129).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Density {
    /// Fewer fields and tighter guidance.
    Compact,
    /// The default field set where it fits.
    #[default]
    Normal,
}

/// `render.progress`: whether progress of a running operation may be shown, always at a
/// standard error that is a terminal and nowhere else (ADR-1186).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProgressPreference {
    /// Where the terminal can show it in place, or statically under reduced motion.
    #[default]
    Auto,
    /// At every terminal — statically where it cannot update in place.
    On,
    /// Never.
    Off,
}

/// Reads one of the preference words from its setting's text.
macro_rules! words {
    ($type:ident { $($word:literal => $variant:ident),+ $(,)? }) => {
        impl $type {
            /// The words the setting accepts, in the order help lists them.
            pub const WORDS: &'static [&'static str] = &[$($word),+];

            /// The preference a setting's word names; `None` for any other word.
            #[must_use]
            pub fn from_word(word: &str) -> Option<Self> {
                match word {
                    $($word => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

words!(TtyPreference { "auto" => Auto, "rich" => Rich, "plain" => Plain });
words!(ColorPreference { "auto" => Auto, "always" => Always, "never" => Never });
words!(UnicodePreference { "auto" => Auto, "on" => On, "off" => Off });
words!(Density { "compact" => Compact, "normal" => Normal });
words!(ProgressPreference { "auto" => Auto, "on" => On, "off" => Off });

/// What the user asked of presentation: the `render.*` and `completion.guidance` settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Preferences {
    /// `render.tty`.
    pub tty: TtyPreference,
    /// `render.color`.
    pub color: ColorPreference,
    /// `render.unicode`.
    pub unicode: UnicodePreference,
    /// `render.density`.
    pub density: Density,
    /// `render.progress`.
    pub progress: ProgressPreference,
    /// `render.reduced_motion`.
    pub reduced_motion: bool,
    /// `completion.guidance`.
    pub guidance: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            tty: TtyPreference::Auto,
            color: ColorPreference::Auto,
            unicode: UnicodePreference::Auto,
            density: Density::Normal,
            progress: ProgressPreference::Auto,
            reduced_motion: false,
            guidance: true,
        }
    }
}

/// Whether human output is styled richly or kept plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Styling {
    /// Semantic styling, cursor-aware editing and transient guidance where the terminal allows.
    Rich,
    /// Conservative, line-oriented formatting (v0.7 §4.4).
    Plain,
}

/// How progress of a running operation may be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Progress {
    /// Not at all.
    Off,
    /// As lines that are written once and never rewritten (reduced motion, v0.7 §29.3).
    Static,
    /// Updated in place.
    Live,
}

/// The TTY presentation profile of v0.7 §3.5: what the session's human output looks like, derived
/// deterministically from the terminal capabilities and the user's preferences (ADR-1128).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TerminalProfile {
    styling: Styling,
    stdout: Presentation,
    stderr: Presentation,
    color_depth: ColorDepth,
    unicode: bool,
    cursor: bool,
    line_editing: bool,
    interactive_views: bool,
    bracketed_paste: bool,
    density: Density,
    guidance: bool,
    progress: Progress,
    reduced_motion: bool,
    width: usize,
    editor_width: usize,
    height: Option<usize>,
}

impl TerminalProfile {
    /// Derives the profile. The same capabilities and preferences give the same profile.
    ///
    /// ```
    /// use ono_render::{Preferences, Presentation, TerminalCapabilities, TerminalFacts,
    ///     TerminalProfile, TtyPreference};
    /// let facts = TerminalFacts { stdout_is_tty: true, stderr_is_tty: true,
    ///     ..TerminalFacts::default() };
    /// let capabilities = TerminalCapabilities::detect(facts, &[("TERM", "xterm-256color")]);
    /// let mut preferences = Preferences::default();
    /// assert_eq!(TerminalProfile::derive(&capabilities, &preferences).stdout(),
    ///     Presentation::Terminal);
    /// preferences.tty = TtyPreference::Plain;
    /// assert_eq!(TerminalProfile::derive(&capabilities, &preferences).stdout(),
    ///     Presentation::Plain);
    /// ```
    #[must_use]
    pub fn derive(capabilities: &TerminalCapabilities, preferences: &Preferences) -> Self {
        let facts = capabilities.facts();
        // A dumb terminal wins over every override (v0.7 §4.8, ADR-1165): `--rich` and
        // `--color=always` colour and drive only a terminal that can be.
        let rich_at = |is_tty: bool| match preferences.tty {
            TtyPreference::Plain => false,
            TtyPreference::Rich | TtyPreference::Auto => is_tty && !capabilities.is_dumb(),
        };
        let coloured = |is_tty: bool| match preferences.color {
            ColorPreference::Never => false,
            ColorPreference::Always => !(is_tty && capabilities.is_dumb()),
            ColorPreference::Auto => rich_at(is_tty) && capabilities.term_depth != ColorDepth::None,
        };
        let presentation = |is_tty: bool| {
            if coloured(is_tty) {
                Presentation::Terminal
            } else if is_tty {
                Presentation::Plain
            } else {
                Presentation::Pipe
            }
        };
        let rich = rich_at(facts.stdout_is_tty);
        let color_depth = if coloured(facts.stdout_is_tty) || coloured(facts.stderr_is_tty) {
            capabilities.term_depth.max(ColorDepth::Ansi16)
        } else {
            ColorDepth::None
        };
        let unicode = match preferences.unicode {
            UnicodePreference::On => true,
            UnicodePreference::Off => false,
            UnicodePreference::Auto => capabilities.unicode() == UnicodeLevel::Unicode,
        };
        let cursor = rich && facts.stdout_is_tty;
        // The line editor drives the input line wherever the terminal can be driven, whatever
        // `render.tty` says: plain is conservative formatting, not a lesser editor (v0.7 §4.4,
        // §16.4, §46.3; ADR-1165).
        let line_editing = facts.stdin_is_tty && facts.stdout_is_tty && !capabilities.is_dumb();
        // Progress is written to standard error, beside the diagnostics, so that terminal decides
        // it: a stderr that is not a terminal never gets progress, `on` included — a transient
        // line is a terminal surface, and a log is not one (v0.7 §18.3, §18.5; ADR-1186). It is
        // redrawn in place only where that terminal may be driven richly and motion is wanted.
        // A script — `ono -c`, `ono script.ono` — is not a person at a prompt: it gets no cursor
        // motion (§4.3), so no line redrawn in place, and no progress unless it asks for the
        // static lines (ADR-1247).
        let live = rich_at(facts.stderr_is_tty) && !preferences.reduced_motion && facts.interactive;
        let progress = match preferences.progress {
            _ if !facts.stderr_is_tty => Progress::Off,
            ProgressPreference::Off => Progress::Off,
            ProgressPreference::On if live => Progress::Live,
            ProgressPreference::On => Progress::Static,
            ProgressPreference::Auto if !facts.interactive => Progress::Off,
            ProgressPreference::Auto if !rich_at(facts.stderr_is_tty) => Progress::Off,
            ProgressPreference::Auto if live => Progress::Live,
            ProgressPreference::Auto => Progress::Static,
        };
        Self {
            styling: if rich { Styling::Rich } else { Styling::Plain },
            stdout: presentation(facts.stdout_is_tty),
            stderr: presentation(facts.stderr_is_tty),
            color_depth,
            unicode,
            cursor,
            line_editing,
            interactive_views: cursor && facts.stdin_is_tty,
            bracketed_paste: line_editing,
            density: preferences.density,
            guidance: preferences.guidance && cursor && facts.stdin_is_tty,
            progress,
            reduced_motion: preferences.reduced_motion,
            width: capabilities.width(),
            editor_width: capabilities.editor_width(),
            height: capabilities.height(),
        }
    }

    /// Rich or plain.
    #[must_use]
    pub const fn styling(&self) -> Styling {
        self.styling
    }

    /// How much decoration standard output receives.
    #[must_use]
    pub const fn stdout(&self) -> Presentation {
        self.stdout
    }

    /// How much decoration standard error receives — diagnostics, notes, notices.
    #[must_use]
    pub const fn stderr(&self) -> Presentation {
        self.stderr
    }

    /// The colours a theme may use; [`ColorDepth::None`] when nothing is coloured.
    #[must_use]
    pub const fn color_depth(&self) -> ColorDepth {
        self.color_depth
    }

    /// Whether box drawing and symbols may be drawn rather than their ASCII spellings.
    #[must_use]
    pub const fn unicode(&self) -> bool {
        self.unicode
    }

    /// Whether output may be repainted in place: a live view repaints, a picker redraws, a
    /// full-screen view opens. Without it each takes its line-oriented projection (v0.7 §4.3,
    /// §4.8; ADR-1166). Rich styling at a standard-output terminal that is not dumb.
    #[must_use]
    pub const fn cursor_movement(&self) -> bool {
        self.cursor
    }

    /// Whether the line editor may drive the input line — history recall and search,
    /// completion, Ctrl-C abandoning the statement: standard input and output are a terminal that
    /// is not dumb, whatever `render.tty` says (v0.7 §4.4, §16.4; ADR-1165). Without it the
    /// session reads lines through the terminal's own line discipline (ADR-1144).
    #[must_use]
    pub const fn line_editing(&self) -> bool {
        self.line_editing
    }

    /// Whether a view that repaints in place and reads keys — `view`, a picker, the full-screen
    /// map, the timeline, a plugin's view — may open: the cursor may be moved and a person types
    /// at standard input. Anywhere else such a view falls back to plain rendering.
    #[must_use]
    pub const fn interactive_views(&self) -> bool {
        self.interactive_views
    }

    /// Whether the line editor switches bracketed paste on (v0.7 §20.5): wherever it edits.
    #[must_use]
    pub const fn bracketed_paste(&self) -> bool {
        self.bracketed_paste
    }

    /// OSC 8 hyperlinks: never in v0.7 (v0.7 §20.4, ADR-1141).
    #[must_use]
    pub const fn hyperlinks(&self) -> bool {
        false
    }

    /// `render.density`.
    #[must_use]
    pub const fn density(&self) -> Density {
        self.density
    }

    /// Whether prompt-adjacent guidance may be shown.
    #[must_use]
    pub const fn guidance(&self) -> bool {
        self.guidance
    }

    /// How progress may be shown.
    #[must_use]
    pub const fn progress(&self) -> Progress {
        self.progress
    }

    /// Whether non-essential motion is to be avoided (v0.7 §29.3).
    #[must_use]
    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// The width a view is laid out for (ADR-0979).
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// The width the line editor wraps at.
    #[must_use]
    pub const fn editor_width(&self) -> usize {
        self.editor_width
    }

    /// The height a view may use, where it is known.
    #[must_use]
    pub const fn height(&self) -> Option<usize> {
        self.height
    }
}

/// The width tier of v0.7 §9.4: the one place a rich feature asks how much room it has.
///
/// The tiers are density defaults layered over ADR-0073's per-column readable width and ADR-0979's
/// `COLUMNS` rule, never a mode (ADR-1129): a feature that needs a tier asks for it here rather
/// than comparing a width against a number of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WidthTier {
    /// Under 60 columns: aggressively compact or stacked.
    Narrow,
    /// 60 to 79 columns: compact field set, tighter guidance.
    Compact,
    /// 80 columns and more: the full default field set where appropriate.
    Full,
}

impl WidthTier {
    /// The narrowest width of the compact tier.
    pub const COMPACT_FROM: usize = 60;
    /// The narrowest width of the full tier.
    pub const FULL_FROM: usize = 80;

    /// How many columns a rich table shows in this tier, identity and safety state never counted
    /// out (v0.7 §9.4 "full default field set", "compact field set", "aggressively compact";
    /// ADR-1171): every shown field, four, three. `None` is no limit.
    #[must_use]
    pub const fn fields(self) -> Option<usize> {
        match self {
            WidthTier::Full => None,
            WidthTier::Compact => Some(4),
            WidthTier::Narrow => Some(3),
        }
    }

    /// The tier `width` columns fall in, with `density` applied: compact density never offers
    /// the full tier.
    #[must_use]
    pub const fn of(width: usize, density: Density) -> Self {
        let tier = if width >= Self::FULL_FROM {
            WidthTier::Full
        } else if width >= Self::COMPACT_FROM {
            WidthTier::Compact
        } else {
            WidthTier::Narrow
        };
        match (tier, density) {
            (WidthTier::Full, Density::Compact) => WidthTier::Compact,
            (tier, _) => tier,
        }
    }
}
