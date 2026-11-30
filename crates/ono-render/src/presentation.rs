//! How much presentation a destination can receive.
//!
//! Spec §4.6 describes progressive enhancement rather than a mode switch:
//!
//! ```text
//! TTY:      rich table + selection + drill-down
//! pipe:     stream of structured values
//! redirect: deterministic serialization or explicit text rendering
//! script:   no hidden terminal interaction
//! ```
//!
//! An operation MUST NOT behave differently *semantically* because a table happens to be
//! interactive. This type decides only how much decoration a destination gets.

/// How much decoration one destination of human output receives — the v0.2 §4.6 destination
/// projection (PHASE-A D1, ADR-1141).
///
/// It is not an execution mode (v0.7 §4.1): nothing about a command changes with it. The session
/// derives it per stream from its [`TerminalProfile`](crate::TerminalProfile) — colour where
/// colour is allowed, markers where a person reads without colour, neither where a program
/// reads — and a renderer reads it to decide whether to paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Presentation {
    /// A person reads it, and it may be coloured.
    Terminal,
    /// A person reads it without colour: `NO_COLOR`, `--no-color`, `--plain`, `TERM=dumb`. Every
    /// meaning a theme would have put in a hue arrives as a marker instead (ADR-0558).
    Plain,
    /// Another process reads it. Structure, no colour, no marker.
    Pipe,
    /// A file. Deterministic bytes.
    Redirect,
}

impl Presentation {
    /// Whether this destination should receive colour.
    #[must_use]
    pub const fn allows_color(self) -> bool {
        matches!(self, Presentation::Terminal)
    }

    /// Whether a person is reading this and cannot be shown colour (spec §44, ADR-0558).
    ///
    /// A `Plain` destination is a terminal the user asked to keep plain or one that cannot do
    /// better: someone is reading it, and every meaning a theme would have carried in a hue has
    /// to arrive some other way. That is what a token's marker is for.
    ///
    /// A pipe and a redirect are not people. There the structure is the answer, the bytes must
    /// not depend on which theme happens to be configured, and a mark in the middle of them would
    /// be noise a reader downstream has to strip.
    ///
    /// ```
    /// use ono_render::Presentation;
    /// assert!(Presentation::Plain.marks());
    /// assert!(!Presentation::Pipe.marks());
    /// assert!(!Presentation::Terminal.marks());
    /// ```
    #[must_use]
    pub const fn marks(self) -> bool {
        matches!(self, Presentation::Plain)
    }
}
