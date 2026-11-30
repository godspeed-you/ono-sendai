//! Where completion candidates come from.
//!
//! Like highlighting, completion is a trait the editor defines and the shell implements from the
//! command, verb and schema registries (spec §15.1). The editor knows how to ask, how to insert
//! and how to lay the answer out; it knows nothing about what a `process` is.
//!
//! The candidate is the completion pipeline's own [`Candidate`] (v0.6.1 §17, ADR-1137): the editor
//! receives it whole — its kind, its documentation and the types a registry declares for it — and
//! shows what it was given, never what it could guess.

use ono_core::Span;

pub use ono_core::complete::{Candidate, CandidateKind};

/// One fact about the command being written, shown above the candidates in the guidance region:
/// its synopsis, its input and output types, whether it mutates (v0.7 §13.1, §23.2).
///
/// The label is a word, so the fact is read without colour (v0.7 §2 invariant 12); `emphasis`
/// asks for the theme's warning role, which only a fact a registry or v0.6 establishes — a
/// mutation, a required confirmation — ever carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// The word before the fact: `input`, `mutation`, `help`.
    pub label: String,
    /// The fact itself.
    pub text: String,
    /// Whether it is a safety fact the theme shows with its warning role.
    pub emphasis: bool,
}

impl Fact {
    /// A fact shown plainly.
    #[must_use]
    pub fn new(label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            text: text.into(),
            emphasis: false,
        }
    }

    /// A safety fact: one command metadata or v0.6 establishes, shown with emphasis.
    #[must_use]
    pub fn emphasised(label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            emphasis: true,
            ..Self::new(label, text)
        }
    }
}

/// What a completer found for the word under the cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completion {
    /// The bytes of the line the candidates would replace.
    pub span: Span,
    /// The candidates, in the order they should be offered.
    pub candidates: Vec<Candidate>,
    /// Whether the candidates are shown as soon as they are offered: a discovery listing rather
    /// than word completion.
    ///
    /// Ordinary completion earns its listing with a second Tab, so a single Tab that extends the
    /// word does not also fill the screen. Spatial completion is the other case the v0.4
    /// specification names: §9.4 makes `enter <TAB>` "a lightweight local map", whose whole point
    /// is that the neighbourhood is *shown*, with the compact count or state each entry carries
    /// as its display text.
    pub discovery: bool,
    /// Whether the candidates are a partial set — cut short by a budget or a bound — rather than
    /// every candidate there is (v0.4.1 §36.2, issue #178). A listing of a partial set ends with
    /// a marker line, and a lone candidate of one is listed rather than inserted.
    pub incomplete: bool,
    /// What the registries say about the command being written, for the guidance region
    /// (v0.7 §13); empty where they say nothing, as for an opaque program (§13.4).
    pub facts: Vec<Fact>,
}

impl Completion {
    /// Bare words replacing `span`, each offered as a value.
    #[must_use]
    pub fn new(span: Span, words: Vec<String>) -> Self {
        Self::of(span, words.into_iter().map(Candidate::from).collect())
    }

    /// Candidates replacing `span`, each as the completion pipeline gave it.
    #[must_use]
    pub fn of(span: Span, candidates: Vec<Candidate>) -> Self {
        Self {
            span,
            candidates,
            discovery: false,
            incomplete: false,
            facts: Vec::new(),
        }
    }

    /// The same candidates, marked as a partial set when `incomplete` is true (v0.4.1 §36.2).
    #[must_use]
    pub fn incomplete(mut self, incomplete: bool) -> Self {
        self.incomplete = incomplete;
        self
    }

    /// The same candidates, shown as soon as they are offered, each as `lines` says, index for
    /// index.
    #[must_use]
    pub fn shown(mut self, lines: Vec<String>) -> Self {
        for (candidate, line) in self.candidates.iter_mut().zip(lines) {
            *candidate = candidate.clone().with_display(line);
        }
        self.discovery = true;
        self
    }

    /// The same candidates, shown as soon as they are offered, each as its own display text.
    #[must_use]
    pub fn discovered(mut self) -> Self {
        self.discovery = true;
        self
    }

    /// The same candidates, each with its doc where it has one, index for index.
    #[must_use]
    pub fn documented(mut self, docs: Vec<Option<String>>) -> Self {
        for (candidate, doc) in self.candidates.iter_mut().zip(docs) {
            *candidate = candidate.clone().documented(doc.as_deref());
        }
        self
    }

    /// The same candidates, with what the registries say about the command being written.
    #[must_use]
    pub fn with_facts(mut self, facts: Vec<Fact>) -> Self {
        self.facts = facts;
        self
    }

    /// No candidates at all.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// Whether there is nothing to offer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// The texts the candidates insert, in order.
    #[must_use]
    pub fn texts(&self) -> Vec<&str> {
        self.candidates.iter().map(Candidate::text).collect()
    }

    /// The longest prefix every candidate shares, in whole characters.
    #[must_use]
    pub fn common_prefix(&self) -> &str {
        let Some(first) = self.candidates.first().map(Candidate::text) else {
            return "";
        };
        let mut end = first.len();
        for candidate in &self.candidates[1..] {
            let shared = first
                .char_indices()
                .zip(candidate.text().char_indices())
                .take_while(|((_, left), (_, right))| left == right)
                .map(|((offset, character), _)| offset + character.len_utf8())
                .last()
                .unwrap_or(0);
            end = end.min(shared);
        }
        first.get(..end).unwrap_or("")
    }
}

/// Answers "what could the word under the cursor become?".
pub trait Completer {
    /// The candidates for the word ending at `cursor`, a byte offset into `line`.
    fn complete(&self, line: &str, cursor: usize) -> Completion;
}

/// A completer that never has anything to offer.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCompleter;

impl Completer for NoCompleter {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let _ = (line, cursor);
        Completion::none()
    }
}
