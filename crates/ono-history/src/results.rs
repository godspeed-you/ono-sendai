//! The retained result history of spec v0.4.1 §24 and spec §20.2.
//!
//! The session keeps recent structured results so `@-1` and `@N` can reach them. v0.4.1 §24.1
//! keeps the existing count limits and adds the byte ceilings §2.4 requires beside every count;
//! §24.2 fixes what happens when one is reached, and it is the *other* branch of §21.3:
//!
//! > Result history is a cache, not a correctness requirement. It therefore uses eviction rather
//! > than failing the user's command.
//!
//! So nothing in this module returns an error, and nothing here can fail a command. §31.3 puts
//! the policy here rather than at the evaluator's call sites, so there is one place that decides
//! what is kept and one place that knows what was dropped.

use ono_core::trace::Field;
use ono_value::{Budget, Ceiling, Value, estimated_size};

/// What the retained history may hold (v0.4.1 §24.1, Appendix A).
///
/// Four bounds because §2.4 requires a byte bound beside every count where the elements can be
/// any size, and §65.6 names the alternative — `N` values of arbitrary size — as a defect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionLimits {
    /// How many results `@-1` … `@-N` can reach.
    pub results: usize,
    /// How many values of one result are retained.
    pub items_per_result: usize,
    /// How many bytes of one result are retained.
    pub bytes_per_result: u64,
    /// How many bytes the whole history may hold before oldest-first eviction.
    pub bytes_total: u64,
    /// How old a result may grow before it expires (v0.7 §31.1). Zero keeps nothing reusable.
    pub max_age: std::time::Duration,
}

impl Default for RetentionLimits {
    /// Appendix A's defaults.
    ///
    /// A `Default` here is not the hazard §21.1 names: every field is a finite figure the
    /// specification fixes, and the type cannot express an unlimited one.
    fn default() -> Self {
        Self {
            results: 16,
            items_per_result: 10_000,
            bytes_per_result: 16 * 1024 * 1024,
            bytes_total: 64 * 1024 * 1024,
            // Not Appendix A's: v0.7 §31.1 adds age, and a day keeps a working session's
            // results while expiring what the previous day left behind (ADR-1191).
            max_age: std::time::Duration::from_secs(24 * 60 * 60),
        }
    }
}

/// Which retention ceiling stopped a result being kept whole (v0.4.1 §24.2, §54.1).
///
/// §54.1's example names the budget that decided — *"because the 16 MiB history budget was
/// reached"* — and there are four of them, fixed by four different settings. A notice that said
/// only "its retention budget" would leave the reader four numbers and no way to tell which one
/// to raise, which is the shape §54.2 exists against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoppedBy {
    ceiling: Ceiling,
    configured: u64,
    setting: &'static str,
}

impl StoppedBy {
    /// The ceiling that was reached, in the words §54.1 writes one in.
    #[must_use]
    pub fn written(self) -> String {
        self.ceiling.written(self.configured)
    }

    /// The configuration key that moves it (§55.1).
    #[must_use]
    pub const fn setting(self) -> &'static str {
        self.setting
    }
}

/// What retaining one result did (v0.4.1 §24.2, §24.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retained {
    kept: usize,
    total: usize,
    stopped_by: Option<StoppedBy>,
    reference: Option<ResultRef>,
    withheld: bool,
}

impl Retained {
    /// The reference the result was given; `None` for a result with no values.
    #[must_use]
    pub const fn reference(self) -> Option<ResultRef> {
        self.reference
    }

    /// Whether the result was excluded from retention as sensitive (v0.7 §17.4).
    #[must_use]
    pub const fn withheld(self) -> bool {
        self.withheld
    }

    /// How many values were retained.
    #[must_use]
    pub const fn kept(self) -> usize {
        self.kept
    }

    /// How many values the result held.
    #[must_use]
    pub const fn total(self) -> usize {
        self.total
    }

    /// How many values were not retained.
    #[must_use]
    pub const fn dropped(self) -> usize {
        self.total.saturating_sub(self.kept)
    }

    /// §24.2 rule 3's marker: whether the stored result is part of the original.
    #[must_use]
    pub const fn truncated_for_history(self) -> bool {
        !self.withheld && self.kept < self.total
    }

    /// Which ceiling stopped the retention, where one did.
    #[must_use]
    pub const fn stopped_by(self) -> Option<StoppedBy> {
        self.stopped_by
    }

    /// The sentence §24.3 requires, or `None` when the whole result was kept.
    ///
    /// §54.1 writes the shape: *"result history kept 10,000 of 84,212 values because the 16 MiB
    /// history budget was reached"*. The command's own output is not what was shortened, and the
    /// wording says "history kept" for that reason. The budget is named because §54.1 names it
    /// and §54.2 asks that the explanation reach the user without a debug log: four settings can
    /// stop a retention, and a sentence that does not say which one leaves the reader guessing.
    #[must_use]
    pub fn notice(self) -> Option<String> {
        if self.withheld {
            // v0.7 §17.4: excluded on purpose, so the notice says why `@-1` will not answer.
            return Some(
                "result history withheld this result because it holds a secret the history \
                 policy names (`history.exclude_sensitive_results` is `true`); the command's own \
                 output was complete"
                    .to_owned(),
            );
        }
        self.truncated_for_history().then(|| {
            let because = match self.stopped_by {
                Some(stop) => format!(
                    "because the {} history budget (`{}`) was reached",
                    stop.written(),
                    stop.setting()
                ),
                // Unreachable through `retain_with`, which always records the ceiling it
                // stopped at. Stated rather than unwrapped, because a notice is not worth a panic.
                None => "because a retention budget was reached".to_owned(),
            };
            format!(
                "result history kept {} of {} values {because}; the command's own output was \
                 complete",
                self.kept, self.total
            )
        })
    }
}

/// The stable identity of one retained result: v0.2 §20.1's `ResultRef` (v0.7 §3.10, §17).
///
/// A result number, issued in order and never reissued within a session (ADR-1132). `@-N` is
/// relative sugar the evaluator resolves to one of these; the reference itself does not move when
/// the next command produces a result, so an evicted result is *expired* rather than silently
/// replaced by whatever now sits N back (v0.7 §31.2).
///
/// Its human spelling is `result 17` (ADR-1196): `@17` already means item 17 of the current
/// result (spec §6.4, ADR-0033), so the display form cannot borrow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResultRef(u64);

impl ResultRef {
    /// The reference with the given result number; `None` for zero, which no result has.
    #[must_use]
    pub const fn from_number(number: u64) -> Option<Self> {
        if number == 0 {
            None
        } else {
            Some(Self(number))
        }
    }

    /// The result number: 1 for the first result a session retained.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for ResultRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "result {}", self.0)
    }
}

/// What a result was, independent of whether it is still held (v0.7 §16.3, §17.2).
///
/// Presentation-oriented metadata: the type, the item count, and whether the retained copy is
/// only part of the result. It never holds a value, so it can outlive the values it describes and
/// be persisted on a history entry without persisting the result (§16.5, §42.2).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResultSummary {
    #[serde(rename = "type")]
    type_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<u64>,
    #[serde(
        default,
        rename = "truncated_for_history",
        skip_serializing_if = "std::ops::Not::not"
    )]
    truncated: bool,
}

impl ResultSummary {
    /// The summary with `redact` applied to its type and schema names (ADR-1207).
    pub(crate) fn redacted(self, redact: &dyn Fn(&str) -> String) -> Self {
        Self {
            type_name: redact(&self.type_name),
            schema: self.schema.as_deref().map(redact),
            ..self
        }
    }

    /// The summary of `values`, of which `kept` were retained.
    #[must_use]
    pub fn of(values: &[Value], kept: usize) -> Self {
        let (type_name, schema) = identity(values);
        Self {
            type_name,
            schema,
            count: u64::try_from(values.len()).ok(),
            truncated: kept < values.len(),
        }
    }

    /// The result's type: a schema's semantic name such as `Process`, a value type such as `int`,
    /// or `value` for a result of mixed types.
    #[must_use]
    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    /// The schema identity, such as `ono.process/1`, where every value carries the same one.
    #[must_use]
    pub fn schema(&self) -> Option<&str> {
        self.schema.as_deref()
    }

    /// How many values the result held, where that is known.
    #[must_use]
    pub const fn count(&self) -> Option<u64> {
        self.count
    }

    /// Whether the retained copy is only part of the result (v0.4.1 §24.3).
    #[must_use]
    pub const fn truncated(&self) -> bool {
        self.truncated
    }
}

/// The type a result's values share: the schema's name and id where every value is a record of
/// one schema, the value type where every value has one, and `value` otherwise.
fn identity(values: &[Value]) -> (String, Option<String>) {
    let mut records = values.iter().map(|value| match value {
        Value::Record(record) => Some(record.schema()),
        _ => None,
    });
    if let Some(Some(first)) = records.next()
        && records.all(|schema| schema.is_some_and(|schema| schema.id() == first.id()))
    {
        return (first.name().to_owned(), Some(first.id().to_string()));
    }
    let mut names = values.iter().map(Value::type_name);
    match names.next() {
        Some(first) if names.all(|name| name == first) => (first.to_owned(), None),
        _ => ("value".to_owned(), None),
    }
}

/// What a sensitive result does to retention (v0.7 §17.4, ADR-1134, ADR-1193).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SensitiveResults {
    /// Retained with every secret the history policy names replaced (ADR-0262). The default.
    #[default]
    Redact,
    /// Not retained at all when any retained value holds a secret the policy names; the
    /// reference says it was withheld.
    Exclude,
}

/// The secrecy restriction a reference carries (v0.7 §17.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secrecy {
    /// Nothing the history policy names was found.
    Clear,
    /// Retained with secrets replaced by the history policy (ADR-0262).
    Redacted,
    /// Excluded from reusable retention because it held a secret (§17.4).
    Withheld,
}

/// Why an expired reference no longer answers (v0.7 §31.1, §45.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    /// Evicted to keep the count of retained results within `limits.history_results`.
    Count,
    /// Evicted to keep the whole history within `limits.history_bytes_total`.
    Bytes,
    /// Older than `limits.history_result_age_ms`.
    Age,
    /// Evicted long enough ago that what evicted it is no longer remembered.
    Forgotten,
}

impl Expiry {
    /// The setting whose ceiling expired the result, where one is known.
    #[must_use]
    pub const fn setting(self) -> Option<&'static str> {
        match self {
            Expiry::Count => Some("limits.history_results"),
            Expiry::Bytes => Some("limits.history_bytes_total"),
            Expiry::Age => Some("limits.history_result_age_ms"),
            Expiry::Forgotten => None,
        }
    }
}

/// Why a reference does not resolve to values (v0.7 §17.3, §45.7).
///
/// Every variant is an explicit answer: a reference never resolves to `null`, never to another
/// result's values, and never by running anything again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unavailable {
    /// The result was retained and has since been evicted or aged out (§31.2).
    Expired {
        /// The reference asked for.
        reference: ResultRef,
        /// What expired it.
        expiry: Expiry,
        /// What the result was, where that is still remembered.
        summary: Option<ResultSummary>,
    },
    /// The result was produced and excluded from retention as sensitive (§17.4).
    Withheld {
        /// The reference asked for.
        reference: ResultRef,
        /// What the result was.
        summary: ResultSummary,
    },
    /// No result of this session ever had this number.
    NeverRetained {
        /// The reference asked for.
        reference: ResultRef,
    },
}

/// Everything v0.7 §17.2 requires a reference to be able to say about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultState {
    reference: ResultRef,
    summary: Option<ResultSummary>,
    availability: Availability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Availability {
    Materialised(Secrecy),
    Withheld,
    Expired(Expiry),
    NeverRetained,
}

impl ResultState {
    /// Which prior result this is.
    #[must_use]
    pub const fn reference(&self) -> ResultRef {
        self.reference
    }

    /// The result's type, schema identity, count and truncation, where they are known.
    #[must_use]
    pub const fn summary(&self) -> Option<&ResultSummary> {
        self.summary.as_ref()
    }

    /// Whether its values are still held and reusable.
    #[must_use]
    pub const fn is_materialised(&self) -> bool {
        matches!(self.availability, Availability::Materialised(_))
    }

    /// Whether it was retained once and has expired since.
    #[must_use]
    pub const fn is_expired(&self) -> bool {
        matches!(self.availability, Availability::Expired(_))
    }

    /// What expired it, when it has expired.
    #[must_use]
    pub const fn expiry(&self) -> Option<Expiry> {
        match self.availability {
            Availability::Expired(expiry) => Some(expiry),
            _ => None,
        }
    }

    /// Whether no result of the session ever had this number.
    #[must_use]
    pub const fn is_never_retained(&self) -> bool {
        matches!(self.availability, Availability::NeverRetained)
    }

    /// The secrecy restriction: clear, redacted, or withheld from retention.
    #[must_use]
    pub const fn secrecy(&self) -> Secrecy {
        match self.availability {
            Availability::Materialised(secrecy) => secrecy,
            Availability::Withheld => Secrecy::Withheld,
            Availability::Expired(_) | Availability::NeverRetained => Secrecy::Clear,
        }
    }

    /// Whether the retained copy is only part of the result (v0.4.1 §24.3).
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.summary.as_ref().is_some_and(ResultSummary::truncated)
    }
}

/// The session's recent structured results, bounded and honest (v0.4.1 §24, §31.3; v0.7 §17, §31).
///
/// ```
/// use ono_history::{ResultHistory, RetentionLimits};
/// use ono_value::Value;
///
/// let mut history = ResultHistory::new(RetentionLimits::default());
/// let outcome = history.retain(&[Value::Int(1), Value::Int(2)]);
/// assert!(!outcome.truncated_for_history());
/// let reference = history.relative(1).expect("`@-1` names the result just retained");
/// assert_eq!(Some(reference), outcome.reference());
/// assert_eq!(&history.resolve(reference)?[..], &[Value::Int(1), Value::Int(2)][..]);
/// # Ok::<(), ono_history::Unavailable>(())
/// ```
#[derive(Debug, Clone)]
pub struct ResultHistory {
    limits: RetentionLimits,
    entries: std::collections::VecDeque<Slot>,
    /// What eviction removed, newest last and bounded: enough to say what an expired reference
    /// was and why it went, never its values.
    forgotten: std::collections::VecDeque<Tombstone>,
    /// The number the next result is given. Never decreases, so no number is issued twice.
    next: u64,
}

#[derive(Debug, Clone)]
struct Slot {
    reference: ResultRef,
    /// Shared rather than copied: a pipeline or a job that resolved the reference keeps the values
    /// it was given after the history lets them go (v0.7 §31.1's active references, ADR-1191).
    values: std::sync::Arc<[Value]>,
    bytes: u64,
    outcome: Retained,
    summary: ResultSummary,
    secrecy: Secrecy,
    at: std::time::Instant,
}

#[derive(Debug, Clone)]
struct Tombstone {
    reference: ResultRef,
    expiry: Expiry,
    summary: ResultSummary,
}

/// How many evicted results are remembered by summary. Small: a summary is a few words, and an
/// older reference still answers *expired*, only without saying what it was.
const TOMBSTONES: usize = 256;

impl ResultHistory {
    /// An empty history bounded by `limits`.
    #[must_use]
    pub fn new(limits: RetentionLimits) -> Self {
        Self {
            limits,
            entries: std::collections::VecDeque::new(),
            forgotten: std::collections::VecDeque::new(),
            next: 1,
        }
    }

    /// The limits in force.
    #[must_use]
    pub const fn limits(&self) -> RetentionLimits {
        self.limits
    }

    /// Replaces the limits, evicting whatever no longer fits.
    ///
    /// Configuration is read after the session exists, so the shell starts at Appendix A's
    /// defaults and narrows to the user's; narrowing must take effect rather than apply only to
    /// results retained afterwards.
    pub fn set_limits(&mut self, limits: RetentionLimits) {
        self.limits = limits;
        self.evict_to_fit();
    }

    /// How many results are retained, withheld ones included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The estimated bytes the whole history retains (§21.2).
    #[must_use]
    pub fn retained_bytes(&self) -> u64 {
        self.entries
            .iter()
            .fold(0u64, |total, entry| total.saturating_add(entry.bytes))
    }

    /// The reference of the newest result.
    #[must_use]
    pub fn newest(&self) -> Option<ResultRef> {
        ResultRef::from_number(self.next - 1)
    }

    /// The reference `@-back` names: `1` for the newest result (spec §6.4, ADR-1132).
    ///
    /// `None` when no result of this session is that far back. A reference that is that far back
    /// and has expired is still returned: it is [`resolve`](Self::resolve) that says it expired.
    #[must_use]
    pub fn relative(&self, back: u32) -> Option<ResultRef> {
        let back = u64::from(back.checked_sub(1)?);
        ResultRef::from_number((self.next - 1).checked_sub(back)?)
    }

    /// The values `reference` names.
    ///
    /// # Errors
    ///
    /// [`Unavailable`] when the result expired, was withheld or never existed. Never another
    /// result's values (v0.7 §31.2), and never a re-run (§17.3).
    pub fn resolve(&self, reference: ResultRef) -> Result<&std::sync::Arc<[Value]>, Unavailable> {
        match self.slot(reference) {
            Some(slot) if self.aged(slot) => Err(Unavailable::Expired {
                reference,
                expiry: Expiry::Age,
                summary: Some(slot.summary.clone()),
            }),
            Some(slot) if slot.secrecy == Secrecy::Withheld => Err(Unavailable::Withheld {
                reference,
                summary: slot.summary.clone(),
            }),
            Some(slot) => Ok(&slot.values),
            None if reference.number() >= self.next => {
                Err(Unavailable::NeverRetained { reference })
            }
            None => {
                let tombstone = self
                    .forgotten
                    .iter()
                    .find(|tombstone| tombstone.reference == reference);
                Err(Unavailable::Expired {
                    reference,
                    expiry: tombstone.map_or(Expiry::Forgotten, |tombstone| tombstone.expiry),
                    summary: tombstone.map(|tombstone| tombstone.summary.clone()),
                })
            }
        }
    }

    /// Everything v0.7 §17.2 asks of a reference: which result, its type, whether it is still
    /// materialised or has expired, and its secrecy and retention restrictions.
    #[must_use]
    pub fn inspect(&self, reference: ResultRef) -> ResultState {
        let (summary, availability) = match self.resolve(reference) {
            Ok(_) => {
                let slot = self.slot(reference);
                (
                    slot.map(|slot| slot.summary.clone()),
                    Availability::Materialised(slot.map_or(Secrecy::Clear, |slot| slot.secrecy)),
                )
            }
            Err(Unavailable::Expired {
                expiry, summary, ..
            }) => (summary, Availability::Expired(expiry)),
            Err(Unavailable::Withheld { summary, .. }) => (Some(summary), Availability::Withheld),
            Err(Unavailable::NeverRetained { .. }) => (None, Availability::NeverRetained),
        };
        ResultState {
            reference,
            summary,
            availability,
        }
    }

    /// What retaining the result `reference` names did, for a caller that inspects it (§24.3).
    #[must_use]
    pub fn retention_of(&self, reference: ResultRef) -> Option<Retained> {
        self.slot(reference).map(|slot| slot.outcome)
    }

    /// Retains as much of `values` as the limits allow, evicting older results to make room.
    ///
    /// Never fails and never touches `values`: §24.2 rule 1 is that *"the live pipeline result is
    /// never truncated merely to fit history"*, and the borrow is how that is guaranteed rather
    /// than remembered.
    ///
    /// Retention stops at the first of the per-result item cap and the per-result byte cap
    /// (§24.2 rule 2), the entry is marked when it stopped early (rule 3), and older entries are
    /// evicted until the total fits (rule 4). A single value larger than the per-result byte cap
    /// is not retained at all (rule 5) — and the result still flowed through the pipeline, which
    /// is the whole point of the cache being a cache.
    ///
    /// A result with no values is given no reference: there is nothing to reuse.
    pub fn retain(&mut self, values: &[Value]) -> Retained {
        self.retain_inner(
            values,
            &|value| (value.clone(), false),
            SensitiveResults::Redact,
        )
    }

    /// [`retain`](Self::retain), applying the history `policy` to what it keeps (spec §20.2,
    /// §17.5; v0.7 §17.4, §32.5; ADR-0262, ADR-1134).
    ///
    /// Every secret the policy names is replaced in the retained copy, or — under
    /// [`SensitiveResults::Exclude`] — a result holding one is not retained at all and its
    /// reference says it was withheld. Only the values that would be kept pass through the policy,
    /// so a result of eighty thousand values costs it only what history retains.
    pub fn retain_with(
        &mut self,
        values: &[Value],
        policy: &crate::Policy,
        sensitive: SensitiveResults,
    ) -> Retained {
        let redact = |value: &Value| {
            let changed = std::cell::Cell::new(false);
            let stored = value.map_text_named(&|name, text| {
                // A value held under a secret-named field or key is a secret whatever its text:
                // the policy would redact it assigned on a command line (ADR-1235).
                if name.is_some_and(|name| policy.names_a_secret(name, text)) {
                    changed.set(true);
                    return Some(std::sync::Arc::from("<redacted>"));
                }
                let redacted = policy.redact(text);
                (redacted != text).then(|| {
                    changed.set(true);
                    std::sync::Arc::from(redacted.as_str())
                })
            });
            (stored, changed.get())
        };
        self.retain_inner(values, &redact, sensitive)
    }

    fn retain_inner(
        &mut self,
        values: &[Value],
        map: &dyn Fn(&Value) -> (Value, bool),
        sensitive: SensitiveResults,
    ) -> Retained {
        let total = values.len();
        // The shared abstraction of §21.1, spending the estimator of §21.2. What differs from
        // every other caller is the response: this one evicts and never raises (§21.3).
        let mut budget = Budget::of(
            "result history",
            u64::try_from(self.limits.items_per_result).unwrap_or(u64::MAX),
            self.limits.bytes_per_result,
        )
        .for_settings(
            "limits.history_items_per_result",
            "limits.history_bytes_per_result",
        );
        let mut kept = Vec::new();
        let mut stopped_by = None;
        let mut redacted = false;
        for value in values {
            let (stored, changed) = map(value);
            if let Err(exceeded) = budget.charge(&stored) {
                stopped_by = Some(StoppedBy {
                    ceiling: exceeded.ceiling(),
                    configured: exceeded.configured(),
                    setting: exceeded.setting(),
                });
                break;
            }
            redacted |= changed;
            kept.push(stored);
        }
        if total == 0 {
            // Nothing to store, nothing to number, and nothing to evict for.
            return Retained {
                kept: 0,
                total,
                stopped_by,
                reference: None,
                withheld: false,
            };
        }

        let withheld = redacted && sensitive == SensitiveResults::Exclude;
        let reference = ResultRef(self.next);
        self.next += 1;
        let outcome = Retained {
            kept: if withheld { 0 } else { kept.len() },
            total,
            stopped_by,
            reference: Some(reference),
            withheld,
        };
        // A withheld result was not cut short by a limit: its summary counts what it held, and its
        // reference says it was withheld (T-REV N9).
        let summary = ResultSummary::of(values, if withheld { kept.len() } else { outcome.kept });
        let (values, bytes, secrecy) = if withheld {
            (std::sync::Arc::from(Vec::new()), 0, Secrecy::Withheld)
        } else {
            let secrecy = if redacted {
                Secrecy::Redacted
            } else {
                Secrecy::Clear
            };
            (std::sync::Arc::from(kept), budget.consumed_bytes(), secrecy)
        };
        self.entries.push_back(Slot {
            reference,
            values,
            bytes,
            outcome,
            summary,
            secrecy,
            at: std::time::Instant::now(),
        });
        self.evict_to_fit();
        outcome
    }

    fn slot(&self, reference: ResultRef) -> Option<&Slot> {
        self.entries
            .binary_search_by_key(&reference, |slot| slot.reference)
            .ok()
            .and_then(|index| self.entries.get(index))
    }

    fn aged(&self, slot: &Slot) -> bool {
        slot.at.elapsed() >= self.limits.max_age
    }

    fn forget(&mut self, slot: Slot, expiry: Expiry) {
        // v0.7 §34.2's `history.result_ref_evicted`: the number, why and how big — never the
        // values or their summary (§34.3, ADR-1268).
        ono_core::trace::event(
            "history.result_ref_evicted",
            &[
                ("result", Field::Count(slot.reference.number())),
                (
                    "expiry",
                    Field::Word(match expiry {
                        Expiry::Count => "count",
                        Expiry::Bytes => "bytes",
                        Expiry::Age => "age",
                        Expiry::Forgotten => "forgotten",
                    }),
                ),
                ("bytes", Field::Count(slot.bytes)),
            ],
        );
        self.forgotten.push_back(Tombstone {
            reference: slot.reference,
            expiry,
            summary: slot.summary,
        });
        while self.forgotten.len() > TOMBSTONES {
            self.forgotten.pop_front();
        }
    }

    /// §24.2 rule 4 and v0.7 §31.1: evict oldest-first until the age limit, the slot count and the
    /// total byte budget are met. What is evicted leaves a tombstone, never a gap a later result
    /// could fill (§31.2).
    fn evict_to_fit(&mut self) {
        while let Some(oldest) = self.entries.front()
            && self.aged(oldest)
        {
            if let Some(slot) = self.entries.pop_front() {
                self.forget(slot, Expiry::Age);
            }
        }
        while self.entries.len() > self.limits.results {
            if let Some(slot) = self.entries.pop_front() {
                self.forget(slot, Expiry::Count);
            }
        }
        // The newest entry is never evicted to satisfy the total: a history that answered nothing
        // after every command would be a cache that is never a cache. Its own bytes were already
        // bounded by the per-result ceiling, so keeping it cannot be unbounded.
        while self.retained_bytes() > self.limits.bytes_total && self.entries.len() > 1 {
            if let Some(slot) = self.entries.pop_front() {
                self.forget(slot, Expiry::Bytes);
            }
        }
    }
}

/// The estimated size of one value, re-exported so a caller measuring a result and a caller
/// spending a budget cannot disagree about what a byte is (§21.2).
#[must_use]
pub fn value_size(value: &Value) -> u64 {
    estimated_size(value)
}
