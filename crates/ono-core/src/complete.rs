//! The completion candidate: one shape from the completion pipeline to the editor's guidance
//! (v0.6.1 §17, v0.7 §12.3; ADR-1137, ADR-1201).
//!
//! `ono-command` produces candidates from the registries and the shell adds what only it can see;
//! the line editor lays them out. The two may not depend on each other — the editor never depends
//! on the parser (ADR-0005) — so the one type both speak lives here, and `ono_command::Candidate`
//! is this type under the name v0.6.1 gave it. Nothing reshapes it on the way, so what the editor
//! shows is exactly what the pipeline knew.

/// What kind of thing a candidate is, in `ono.completion/1`'s words (ADR-0945).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    /// A verb in command position.
    Verb,
    /// A target word after a verb.
    Target,
    /// A `--named` option.
    Option,
    /// A value for a selector or an option.
    Value,
    /// A field of the schema flowing into the stage (spec §15.1).
    Field,
    /// An operator or a connector inside an expression (v0.6.1 §13, §15).
    Operator,
    /// A user function the session defines — resolution step 2 (ADR-0011, issue #223).
    Function,
    /// An alias the session defines — resolution step 3 (ADR-0011, issue #223).
    Alias,
    /// A builtin of the shell (ADR-0011).
    Builtin,
    /// An executable found on `PATH`: an external program, opaque unless an adapter describes it.
    Program,
    /// A filesystem path.
    Path,
    /// A spatial place reachable from where the session stands (v0.4 §9.4).
    Place,
    /// A relation the current place has (v0.4 §9.4).
    Relation,
}

impl CandidateKind {
    /// The word `ono.completion/1` names the kind with (ADR-0945).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            CandidateKind::Verb => "verb",
            CandidateKind::Target => "target",
            CandidateKind::Option => "option",
            CandidateKind::Value => "value",
            CandidateKind::Field => "field",
            CandidateKind::Operator => "operator",
            CandidateKind::Function => "function",
            CandidateKind::Alias => "alias",
            CandidateKind::Builtin => "builtin",
            CandidateKind::Program => "program",
            CandidateKind::Path => "path",
            CandidateKind::Place => "place",
            CandidateKind::Relation => "relation",
        }
    }
}

/// One completion candidate.
///
/// The text that replaces the token is the only required part. Everything else is what a
/// registry knows about it, and absent where nothing does: an external program has no declared
/// type, and none is invented for it (v0.7 §13.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    text: String,
    kind: CandidateKind,
    doc: Option<String>,
    display: Option<String>,
    source: Option<String>,
    expected_type: Option<String>,
    result_type: Option<String>,
}

impl Candidate {
    /// A candidate of an explicit kind.
    #[must_use]
    pub fn new(text: impl Into<String>, kind: CandidateKind) -> Self {
        Self {
            text: text.into(),
            kind,
            doc: None,
            display: None,
            source: None,
            expected_type: None,
            result_type: None,
        }
    }

    /// A verb candidate.
    #[must_use]
    pub fn verb(text: impl Into<String>) -> Self {
        Self::new(text, CandidateKind::Verb)
    }

    /// A target candidate.
    #[must_use]
    pub fn target(text: impl Into<String>) -> Self {
        Self::new(text, CandidateKind::Target)
    }

    /// An option candidate, written as it would be typed.
    #[must_use]
    pub fn option(text: impl Into<String>) -> Self {
        Self::new(text, CandidateKind::Option)
    }

    /// A value candidate.
    #[must_use]
    pub fn value(text: impl Into<String>) -> Self {
        Self::new(text, CandidateKind::Value)
    }

    /// A field candidate.
    #[must_use]
    pub fn field(text: impl Into<String>) -> Self {
        Self::new(text, CandidateKind::Field)
    }

    /// Attaches the one line the editor shows beside the candidate.
    #[must_use]
    pub fn with_doc(mut self, doc: impl Into<String>) -> Self {
        self.doc = Some(doc.into());
        self
    }

    /// Attaches `doc` where there is one.
    #[must_use]
    pub fn documented(self, doc: Option<&str>) -> Self {
        match doc {
            Some(doc) => self.with_doc(doc),
            None => self,
        }
    }

    /// Shows the candidate as `display` rather than as its text — a place with the state beside
    /// its name (v0.4 §9.4). What is inserted is still the text.
    #[must_use]
    pub fn with_display(mut self, display: impl Into<String>) -> Self {
        self.display = Some(display.into());
        self
    }

    /// Names the registry entry the candidate came from: `command:ono.process.get`,
    /// `schema:ono.process/1`, `provider:user` (v0.7 §12.3's `source`).
    #[must_use]
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// The type the position the candidate fills expects — a command's input, an option's
    /// declared type (v0.7 §12.3).
    #[must_use]
    pub fn with_expected_type(mut self, expected: impl Into<String>) -> Self {
        self.expected_type = Some(expected.into());
        self
    }

    /// The type choosing the candidate yields — a command's output, a field's type (v0.7 §12.3).
    #[must_use]
    pub fn with_result_type(mut self, result: impl Into<String>) -> Self {
        self.result_type = Some(result.into());
        self
    }

    /// The same candidate replacing the token with `text`, everything known about it kept.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// The same candidate as another kind.
    #[must_use]
    pub fn with_kind(mut self, kind: CandidateKind) -> Self {
        self.kind = kind;
        self
    }

    /// The text that replaces the token being typed.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What kind of thing it is.
    #[must_use]
    pub fn kind(&self) -> CandidateKind {
        self.kind
    }

    /// The line shown beside it, where the registry documents one.
    #[must_use]
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }

    /// How it is shown: its display text where it has one, its text otherwise.
    #[must_use]
    pub fn display(&self) -> &str {
        self.display.as_deref().unwrap_or(&self.text)
    }

    /// Whether it is shown as something other than its text.
    #[must_use]
    pub fn has_display(&self) -> bool {
        self.display.is_some()
    }

    /// The registry entry it came from, where one is known.
    #[must_use]
    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }

    /// The type the position it fills expects, where a registry declares one.
    #[must_use]
    pub fn expected_type(&self) -> Option<&str> {
        self.expected_type.as_deref()
    }

    /// The type choosing it yields, where a registry declares one.
    #[must_use]
    pub fn result_type(&self) -> Option<&str> {
        self.result_type.as_deref()
    }
}

/// Sorts `candidates` by the text each inserts, read without the quote a quoted name opens with —
/// so a listing is in the order of the names, `"b c"` between `alpha` and `delta` (DELTA-REV N4,
/// ADR-1349) — and by the whole text among equals, which keeps equal texts together for a
/// `dedup_by` on the text. One function, so the shell's completer and the registry's share one
/// sort rather than two of the same.
pub fn sort_by_text(candidates: &mut [Candidate]) {
    crate::order::sort_stable_by(candidates, &|left, right| {
        name(left.text())
            .cmp(name(right.text()))
            .then_with(|| left.text().cmp(right.text()))
    });
}

/// `text` without the quote a quoted name opens with.
fn name(text: &str) -> &str {
    text.strip_prefix(['"', '\'']).unwrap_or(text)
}

/// A bare word, offered as a value: what a completer that knows nothing more about its words
/// offers.
impl From<String> for Candidate {
    fn from(text: String) -> Self {
        Self::value(text)
    }
}

/// A bare word, offered as a value.
impl From<&str> for Candidate {
    fn from(text: &str) -> Self {
        Self::value(text)
    }
}
