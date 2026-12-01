//! What one history entry remembers.

use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use ono_core::ExitStatus;
use ono_value::Value;
use serde::{Deserialize, Deserializer, Serialize};

use crate::results::{ResultRef, ResultSummary};

/// The format new entries are written in (ADR-1194). A line without a `format` key is format 1:
/// every line written before the version existed.
pub(crate) const CURRENT_FORMAT: u32 = 2;

fn format_one() -> u32 {
    1
}

/// Reads an optional key, answering `None` for a value that does not parse rather than failing the
/// whole line: a corrupt optional field costs the field, not the command (v0.7 §42.3).
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let raw = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(raw).ok())
}

/// [`lenient`] for a list: a list that does not parse is an empty one.
fn lenient_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    Ok(lenient(deserializer)?.unwrap_or_default())
}

/// A projection of the context a command ran in (v0.2 §20.1 `context`, v0.7 §3.8, ADR-1194).
///
/// Derived from the context sources that already exist — the link, the spatial place, the
/// temporal coordinate — never a context record of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<Timestamp>,
}

impl ContextSnapshot {
    /// The linked host the command ran on; absent on the local one.
    #[must_use]
    pub fn with_link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    /// The spatial place the session stood in (v0.4 §21.1).
    #[must_use]
    pub fn with_place(mut self, place: impl Into<String>) -> Self {
        self.place = Some(place.into());
        self
    }

    /// The historical instant the session was reading (v0.5 §4.6); absent in the present.
    #[must_use]
    pub fn with_at(mut self, at: Timestamp) -> Self {
        self.at = Some(at);
        self
    }

    /// The linked host, if the command ran on one.
    #[must_use]
    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// The spatial place, if the session stood in one.
    #[must_use]
    pub fn place(&self) -> Option<&str> {
        self.place.as_deref()
    }

    /// The historical instant, if the session was reading one.
    #[must_use]
    pub fn at(&self) -> Option<Timestamp> {
        self.at
    }

    /// The projection with `redact` applied to every text it holds (ADR-1207).
    pub(crate) fn redacted(self, redact: &dyn Fn(&str) -> String) -> Self {
        Self {
            link: self.link.as_deref().map(redact),
            place: self.place.as_deref().map(redact),
            at: self.at,
        }
    }

    /// Whether the projection says nothing at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.link.is_none() && self.place.is_none() && self.at.is_none()
    }
}

/// What one operation of a command changed (v0.2 §20.1 `mutations`, ADR-1194).
///
/// Counted from the `ono.action-result/1` records the command's result carried, which every
/// native mutation emits one of per target (spec §11.5, §28.8). Counts, never targets: the
/// summary stays small however many objects the operation touched (v0.7 §31.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationSummary {
    operation: String,
    targets: u64,
    changed: u64,
    failed: u64,
}

impl MutationSummary {
    /// A summary of `operation` over `targets` targets, `changed` of which changed and `failed` of
    /// which failed.
    #[must_use]
    pub fn new(operation: impl Into<String>, targets: u64, changed: u64, failed: u64) -> Self {
        Self {
            operation: operation.into(),
            targets,
            changed,
            failed,
        }
    }

    /// One summary per operation among `values`' action results, in the order each operation
    /// first appears; empty when they hold none.
    #[must_use]
    pub fn of(values: &[Value]) -> Vec<Self> {
        let mut summaries: Vec<Self> = Vec::new();
        for value in values {
            let Value::Record(record) = value else {
                continue;
            };
            if record.schema_id().name() != "ono.action-result" {
                continue;
            }
            let Some(Value::String(operation)) = record.get("operation") else {
                continue;
            };
            let index = match summaries
                .iter()
                .position(|summary| summary.operation == **operation)
            {
                Some(index) => index,
                None => {
                    summaries.push(Self::new(operation.as_ref(), 0, 0, 0));
                    summaries.len() - 1
                }
            };
            let summary = &mut summaries[index];
            summary.targets += 1;
            if matches!(record.get("changed"), Some(Value::Bool(true))) {
                summary.changed += 1;
            }
            if matches!(record.get("status"), Some(Value::String(status)) if &**status == "failed")
            {
                summary.failed += 1;
            }
        }
        summaries
    }

    /// The summary with `redact` applied to the operation's name (ADR-1207).
    pub(crate) fn redacted(self, redact: &dyn Fn(&str) -> String) -> Self {
        Self {
            operation: redact(&self.operation),
            ..self
        }
    }

    /// The command id of the operation, e.g. `ono.service.restart`.
    #[must_use]
    pub fn operation(&self) -> &str {
        &self.operation
    }

    /// How many targets it acted on.
    #[must_use]
    pub const fn targets(&self) -> u64 {
        self.targets
    }

    /// How many of them changed.
    #[must_use]
    pub const fn changed(&self) -> u64 {
        self.changed
    }

    /// How many of them failed.
    #[must_use]
    pub const fn failed(&self) -> u64 {
        self.failed
    }
}

/// One command, and what happened when it ran.
///
/// Spec §20.1: "History records semantics, not only strings". An entry knows where it ran, how
/// it ended and how long it took, so a later session can answer questions about it without
/// re-running anything. v0.2 §20.1 names the record `HistoryEntry`, and v0.7 §2 invariant 14 keeps
/// it the one history record: format 2 adds the context projection, the result reference, a
/// result summary and the mutation summary, each optional and additive (ADR-1132, ADR-1194).
/// Nothing is fabricated (spec §35.3), and no result payload is ever part of it (v0.7 §16.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// The format the line was written in (ADR-1194): 1 when it carries none.
    #[serde(default = "format_one")]
    format: u32,
    id: String,
    at: Timestamp,
    command: String,
    /// Where the command ran. Absent for an entry a package wrote, which ran in no directory of
    /// the session's (ADR-1015); every entry the shell records itself has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    session: String,
    /// The adapters that shaped the command's programs (spec v0.3 §1.62), by full id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    adapters: Vec<String>,
    /// The argv each adapter actually ran, in the same order as `adapters`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plans: Vec<String>,
    /// The KUANG/11 package that wrote the entry, set by the host and never by the package
    /// (spec §31.7 `history.write: {scope: plugin}`, ADR-1015). Absent means the operator's own
    /// entry, which is what every line written before attribution existed is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    package: Option<String>,
    /// Format 2: where the command ran, as a projection of the existing context (ADR-1194).
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    context: Option<ContextSnapshot>,
    /// Format 2: the number of the `ResultRef` its last retained result received.
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    result_ref: Option<u64>,
    /// Format 2: what that result was — a type, a count, never a value (v0.7 §16.3, §16.5).
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    result_summary: Option<ResultSummary>,
    /// Format 2: what its operations changed (v0.2 §20.1).
    #[serde(
        default,
        deserialize_with = "lenient_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    mutations: Vec<MutationSummary>,
    /// Keys a later format added that this build does not know, kept so that rewriting the file
    /// never strips what a later build recorded (ADR-1194).
    #[serde(flatten)]
    later: serde_json::Map<String, serde_json::Value>,
}

impl HistoryEntry {
    pub(crate) fn new(
        id: String,
        session: String,
        command: String,
        cwd: PathBuf,
        outcome: Option<Outcome>,
    ) -> Self {
        let outcome_extras = outcome.as_ref().map(|outcome| {
            (
                outcome
                    .context
                    .clone()
                    .filter(|context| !context.is_empty()),
                outcome
                    .result
                    .as_ref()
                    .map(|(reference, _)| reference.number()),
                outcome.result.as_ref().map(|(_, summary)| summary.clone()),
                outcome.mutations.clone(),
            )
        });
        let (context, result_ref, result_summary, mutations) =
            outcome_extras.unwrap_or((None, None, None, Vec::new()));
        Self {
            format: CURRENT_FORMAT,
            id,
            at: Timestamp::now(),
            command,
            cwd: Some(cwd),
            status: outcome.as_ref().map(|outcome| outcome.status.code()),
            duration_ms: outcome
                .as_ref()
                .map(|outcome| u64::try_from(outcome.duration.as_millis()).unwrap_or(u64::MAX)),
            session,
            adapters: outcome
                .as_ref()
                .map(|outcome| outcome.adapters.clone())
                .unwrap_or_default(),
            plans: outcome.map(|outcome| outcome.plans).unwrap_or_default(),
            package: None,
            context,
            result_ref,
            result_summary,
            mutations,
            later: serde_json::Map::new(),
        }
    }

    /// An entry `package` wrote through the host, attributed by the host (ADR-1015).
    pub(crate) fn attributed(
        id: String,
        session: String,
        package: &str,
        command: String,
        status: Option<ExitStatus>,
        duration: Option<Duration>,
    ) -> Self {
        Self {
            format: CURRENT_FORMAT,
            id,
            at: Timestamp::now(),
            command,
            cwd: None,
            status: status.map(|status| status.code()),
            duration_ms: duration
                .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)),
            session,
            adapters: Vec::new(),
            plans: Vec::new(),
            package: Some(package.to_owned()),
            context: None,
            result_ref: None,
            result_summary: None,
            mutations: Vec::new(),
            later: serde_json::Map::new(),
        }
    }

    /// The format the entry was written in: 1 for a line written before formats existed
    /// (ADR-1194).
    #[must_use]
    pub const fn format(&self) -> u32 {
        self.format
    }

    /// The entry as it is written back: in the current format, unless a later build wrote it, whose
    /// format is kept with the keys this build does not know (ADR-1194).
    pub(crate) fn migrated(&self) -> Self {
        let mut entry = self.clone();
        entry.format = entry.format.max(CURRENT_FORMAT);
        entry
    }

    /// Where the command ran, as a projection of the context (format 2).
    #[must_use]
    pub const fn context(&self) -> Option<&ContextSnapshot> {
        self.context.as_ref()
    }

    /// The reference of the last result the command retained, for `session` (format 2): only
    /// the session that numbered it can resolve it, because reference numbers restart at 1 in
    /// every session and a later one's result N is other data. `None` for any other session —
    /// a persisted reference is never resolvable after its session ended (T-REV S14).
    #[must_use]
    pub fn result_ref_in(&self, session: &str) -> Option<ResultRef> {
        if session != self.session {
            return None;
        }
        self.result_ref.and_then(ResultRef::from_number)
    }

    /// The number the last retained result received in [`session`](Self::session), as recorded;
    /// a fact about that session, not a reference to resolve.
    #[must_use]
    pub const fn result_number(&self) -> Option<u64> {
        self.result_ref
    }

    /// What that result was: its type, count and truncation, never a value (format 2).
    #[must_use]
    pub const fn result_summary(&self) -> Option<&ResultSummary> {
        self.result_summary.as_ref()
    }

    /// What the command's operations changed (format 2).
    #[must_use]
    pub fn mutations(&self) -> &[MutationSummary] {
        &self.mutations
    }

    /// The entry's identity, stable across sessions, so a result or a note can refer to it.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// When the command ran.
    #[must_use]
    pub fn at(&self) -> Timestamp {
        self.at
    }

    /// The command exactly as it will be recalled — after redaction, never before (spec §17.5).
    #[must_use]
    pub fn command_text(&self) -> &str {
        &self.command
    }

    /// The working directory the command ran in; `None` for an entry a package wrote.
    #[must_use]
    pub fn cwd(&self) -> Option<&Path> {
        self.cwd.as_deref()
    }

    /// The package that wrote the entry, or `None` for the operator's own (ADR-1015).
    #[must_use]
    pub fn package(&self) -> Option<&str> {
        self.package.as_deref()
    }

    /// How the command ended, if the shell waited for it.
    #[must_use]
    pub fn exit_status(&self) -> Option<ExitStatus> {
        self.status.map(ExitStatus::from_code)
    }

    /// How long the command took, if it was measured.
    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.duration_ms.map(Duration::from_millis)
    }

    /// The shell session that ran it, so a timeline can group by session (spec §20.3).
    #[must_use]
    pub fn session(&self) -> &str {
        &self.session
    }

    /// The adapters that shaped the command's programs, by full id (spec v0.3 §1.62).
    #[must_use]
    pub fn adapters(&self) -> &[String] {
        &self.adapters
    }

    /// What the entry can say about how it ran: each adapter and the argv it planned, or that
    /// no adapter took part. History records semantics (spec §20.1), so `explain` of a past
    /// command answers from the record and re-runs nothing.
    #[must_use]
    pub fn explain(&self) -> String {
        if self.adapters.is_empty() {
            return "no adapter took part".to_owned();
        }
        self.adapters
            .iter()
            .zip(
                self.plans
                    .iter()
                    .map(String::as_str)
                    .chain(std::iter::repeat("")),
            )
            .map(|(adapter, plan)| {
                if plan.is_empty() {
                    format!("adapted by {adapter}")
                } else {
                    format!("adapted by {adapter}: {plan}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// How a command ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    status: ExitStatus,
    duration: Duration,
    adapters: Vec<String>,
    plans: Vec<String>,
    context: Option<ContextSnapshot>,
    result: Option<(ResultRef, ResultSummary)>,
    mutations: Vec<MutationSummary>,
    variables: Vec<(String, String)>,
}

impl Outcome {
    /// An outcome with the given status and duration.
    #[must_use]
    pub fn new(status: ExitStatus, duration: Duration) -> Self {
        Self {
            status,
            duration,
            adapters: Vec::new(),
            plans: Vec::new(),
            context: None,
            result: None,
            mutations: Vec::new(),
            variables: Vec::new(),
        }
    }

    /// The variables the command's expansion could read, by name and value. Nothing of them is
    /// kept: the value of one whose name the policy treats as a secret (`API_TOKEN`) is redacted
    /// wherever expansion put it in the entry (v0.7 §32.5, ADR-1207).
    #[must_use]
    pub fn with_variables(mut self, variables: impl IntoIterator<Item = (String, String)>) -> Self {
        self.variables = variables.into_iter().collect();
        self
    }

    /// The outcome with every free text it carries passed through the history policy: the
    /// configured patterns, and `secrets` wherever they stand (v0.7 §32.5, ADR-1207).
    pub(crate) fn redacted(self, policy: &crate::Policy, secrets: &[String]) -> Self {
        let mut secrets = secrets.to_vec();
        secrets.extend(
            self.variables
                .iter()
                .filter(|(name, value)| policy.names_a_secret(name, value))
                .map(|(_, value)| value.clone()),
        );
        let redact = |text: &str| policy.redact_with(text, &secrets);
        Self {
            status: self.status,
            duration: self.duration,
            adapters: self.adapters,
            plans: self.plans.iter().map(|plan| redact(plan)).collect(),
            context: self.context.map(|context| context.redacted(&redact)),
            result: self
                .result
                .map(|(reference, summary)| (reference, summary.redacted(&redact))),
            mutations: self
                .mutations
                .into_iter()
                .map(|mutation| mutation.redacted(&redact))
                .collect(),
            variables: Vec::new(),
        }
    }

    /// Records the context the command ran in (format 2, ADR-1194).
    #[must_use]
    pub fn with_context(mut self, context: ContextSnapshot) -> Self {
        self.context = Some(context);
        self
    }

    /// Records the reference and summary of the last result the command retained (format 2).
    #[must_use]
    pub fn with_result(mut self, reference: ResultRef, summary: ResultSummary) -> Self {
        self.result = Some((reference, summary));
        self
    }

    /// Records what the command's operations changed (format 2).
    #[must_use]
    pub fn with_mutations(mut self, mutations: Vec<MutationSummary>) -> Self {
        self.mutations = mutations;
        self
    }

    /// Records which adapters shaped the command and what each one ran (spec v0.3 §1.62).
    #[must_use]
    pub fn adapted_by(
        mut self,
        adapters: impl IntoIterator<Item = String>,
        plans: impl IntoIterator<Item = String>,
    ) -> Self {
        self.adapters = adapters.into_iter().collect();
        self.plans = plans.into_iter().collect();
        self
    }

    /// The command's exit status.
    #[must_use]
    pub fn status(&self) -> ExitStatus {
        self.status
    }

    /// How long it took.
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.duration
    }
}
