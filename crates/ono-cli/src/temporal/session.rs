//! The temporal state of one shell session: where in time it is standing, how it got there, and
//! the ledger that answers for the past (spec v0.5 §3.9, §4, §10.7, §12.4).
//!
//! §55.7 forbids `ono-cli` becoming the temporal engine, and this module is written to that: it
//! holds a coordinate, a trail, a ledger handle and the event references one session has issued.
//! Resolving a selector is `ono-temporal-core`'s, composing coverage is `ono-temporal-core`'s,
//! answering a query is `ono-temporal-query`'s, and reconstructing a world is
//! `ono-temporal-reconstruct`'s. What lives here is the fact that a session has one coordinate.
//!
//! # Why it is a process-wide static rather than a `Session` field
//!
//! Exactly the reason the spatial place is one (v0.4 §29.2, `crate::spatial::session`): a command
//! is handed an [`Invocation`], not the shell, so state a command must read has to be reachable
//! without one. A called script is another process and therefore another coordinate, which is the
//! strongest form of "a script MUST NOT silently change the caller's context".
//!
//! # Why the coordinate is published a second time
//!
//! [`crate::spatial::TemporalEvidence`] is synchronous — a spatial command asks what time it is
//! while it is already inside the async runtime — and a `tokio::sync::Mutex` cannot be read from
//! there without risking a deadlock. So every committed transition writes the context into
//! `published` as well, under the same lock, and the synchronous readers read that. It is a
//! projection with one writer, never a second coordinate: nothing writes it except
//! [`TemporalState::commit`].
//!
//! [`Invocation`]: ono_command::Invocation

use std::sync::{Arc, OnceLock, RwLock};

use jiff::{Timestamp, tz::TimeZone};
use ono_temporal_core::{EventQuery, LedgerRead, LedgerWrite, TemporalContext, TimeSelector};
use ono_temporal_ledger::Ledger;
use ono_temporal_query::search::EventReferences;
use tokio::sync::{Mutex, MutexGuard};

/// One move along the temporal trail of §12.4.
///
/// The trail is separate from the spatial one on purpose: §12.4 states that `back` remains spatial
/// navigation and must not become overloaded, so nothing here is reachable from `back`, `up` or
/// `trail`.
#[derive(Debug, Clone)]
pub struct TemporalStep {
    /// What the user typed — `-10m`, `event @e42`, `now`.
    pub requested: Arc<str>,
    /// The coordinate the session moved to. `None` for a return to the present.
    pub resolved_at: Option<Timestamp>,
    /// When the move was made, by the real clock, so the trail is legible in the present.
    pub moved_at: Timestamp,
}

/// What a session remembers about when it is (§3.9, §4, §12.4).
#[derive(Debug)]
pub struct TemporalState {
    context: Arc<TemporalContext>,
    started_at: Timestamp,
    trail: Vec<TemporalStep>,
    ledger: Arc<Ledger>,
    references: EventReferences,
    zone: TimeZone,
    show_source_tags: bool,
}

/// How many temporal moves the trail keeps.
///
/// The trail is a navigation aid rather than a record — §29.2 keeps the ledger and the command
/// history as the two things that are records — so it is bounded like the spatial trail is, and
/// the oldest step is dropped rather than the newest refused.
const TRAIL_DEPTH: usize = 64;

impl TemporalState {
    /// A session in the present, with §10.7's bounded in-memory ledger and nothing on disk.
    ///
    /// §32.1 budgets startup with recording disabled at no filesystem cost, and
    /// [`Ledger::default`] is that: it opens nothing, creates nothing and reads nothing.
    #[must_use]
    pub fn new(zone: TimeZone) -> Self {
        // The session *adopts* the published ledger rather than creating a second one. v0.6
        // §22.1 writes plan lifecycle events through `writable_ledger`, and `plan` is claimed by
        // the evaluator before the registry path (ADR-0814), so it can write before a session
        // exists. A session that made its own would discard those writes — the plan's history
        // would have happened and `timeline` would show none of it. §29.2 has the two histories
        // share one ledger, and there is one per process from whichever of them touches it
        // first.
        let ledger = writable_ledger();
        Self {
            context: Arc::new(TemporalContext::Present),
            started_at: observation_origin(),
            trail: Vec::new(),
            ledger,
            references: EventReferences::new(),
            zone,
            show_source_tags: true,
        }
    }

    /// The identity §17.4 records an action against, and §29.2 lets the two histories share.
    ///
    /// Derived from the process and the instant it started observing, so it is stable for the
    /// life of the session and different from every other session's without a registry.
    #[must_use]
    pub fn session_id(&self) -> String {
        format!(
            "s{:x}{:x}",
            std::process::id(),
            self.started_at.as_nanosecond().unsigned_abs()
        )
    }

    /// When this session started observing (§10.7).
    ///
    /// The bounded in-memory ledger exists from here on, so this is the earliest instant the
    /// session itself is evidence for — and the boundary §12.3 refuses beyond when nothing else
    /// can reach further back.
    #[must_use]
    pub fn started_at(&self) -> Timestamp {
        self.started_at
    }

    /// Where in time the session is standing (§3.9).
    #[must_use]
    pub fn context(&self) -> &TemporalContext {
        &self.context
    }

    /// The same coordinate, shared, for handing to an [`ono_command::Invocation`].
    #[must_use]
    pub fn shared_context(&self) -> Arc<TemporalContext> {
        Arc::clone(&self.context)
    }

    /// Moves the session to `context` and records the move on the temporal trail (§12.4).
    ///
    /// This is the only writer of `published`, which is what keeps the synchronous readers and
    /// the asynchronous ones from ever disagreeing about what time it is.
    pub fn commit(&mut self, context: TemporalContext, requested: &str, moved_at: Timestamp) {
        self.trail.push(TemporalStep {
            requested: Arc::from(requested),
            resolved_at: context.instant(),
            moved_at,
        });
        if self.trail.len() > TRAIL_DEPTH {
            self.trail.remove(0);
        }
        let shared = Arc::new(context);
        self.context = Arc::clone(&shared);
        // Published whatever became of the lock: a reader that recovers a poisoned one must find
        // the coordinate the session now stands at, not the one before (ADR-1136 decision 5).
        *published()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = shared;
    }

    /// The temporal trail, oldest first (§12.4).
    #[must_use]
    pub fn trail(&self) -> &[TemporalStep] {
        &self.trail
    }

    /// The ledger this session reads history from (§3.1, §10.7).
    #[must_use]
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// The same ledger, shared, for a spatial reconstruction that outlives the borrow.
    #[must_use]
    pub fn ledger_handle(&self) -> Arc<dyn LedgerRead> {
        Arc::clone(&self.ledger) as Arc<dyn LedgerRead>
    }

    /// Replaces the ledger, which is what `start recorder` and `stop recorder` do (§10.8).
    ///
    /// # Errors
    ///
    /// As [`TemporalState::set_shared_ledger`].
    pub fn set_ledger(&mut self, ledger: Ledger) -> Result<(), ono_value::ErrorValue> {
        self.set_shared_ledger(Arc::new(ledger))
    }

    /// Takes the recorder's own ledger as the session's (§10.8, §39.3).
    ///
    /// The recorder owns the store and the bounded in-memory ledger behind it; the session reads
    /// and writes the same handle rather than a second one, so `get recorder` and `timeline`
    /// cannot disagree about how much history there is.
    ///
    /// The ledger is replaced whatever happens; the error is the carry-over's, so a caller can say
    /// that the session's own history did not come across rather than let it go missing.
    ///
    /// # Errors
    ///
    /// The store refusal raised while the session's own history was read out of the ledger being
    /// replaced or written into the new one.
    pub fn set_shared_ledger(&mut self, ledger: Arc<Ledger>) -> Result<(), ono_value::ErrorValue> {
        // What this session wrote into the ledger being replaced moves across. Configuration is
        // lazy — the first temporal command applies `temporal.session.max_events` by swapping the
        // ledger — and v0.6 §22.1's plan events are written before any temporal command runs,
        // so a straight replacement dropped the history of a plan that had already been sealed.
        // §6.8 makes an event's identity its content digest, so re-appending what is already
        // there is a duplicate rather than a second event.
        let carried = carry_over(self.ledger.as_ref(), ledger.as_ref(), self.started_at);
        self.ledger = Arc::clone(&ledger);
        if let Ok(mut held) = published_ledger().write() {
            *held = ledger;
        }
        carried
    }

    /// The event references this session has issued (§11.6).
    ///
    /// A reference is one session's word for an event, which is why it lives here rather than in
    /// the ledger: `@e42` means the forty-second event *this reader saw*.
    #[must_use]
    pub fn references(&mut self) -> &mut EventReferences {
        &mut self.references
    }

    /// The same references, for a reader that only resolves them.
    #[must_use]
    pub fn issued_references(&self) -> &EventReferences {
        &self.references
    }

    /// The zone wall clocks are displayed in (§25.3).
    #[must_use]
    pub fn zone(&self) -> &TimeZone {
        &self.zone
    }

    /// `temporal.ui.show_source_tags` (§33), as the renderers need it.
    #[must_use]
    pub fn show_source_tags(&self) -> bool {
        self.show_source_tags
    }

    /// Applies the session's resolved configuration (§33).
    pub fn configure(&mut self, zone: TimeZone, show_source_tags: bool) {
        self.zone = zone;
        self.show_source_tags = show_source_tags;
    }

    /// The session's offset from UTC at `instant`, as a renderer wants it (§25.3).
    #[must_use]
    pub fn utc_offset(&self, instant: Timestamp) -> ono_value::Duration {
        let seconds = i128::from(self.zone.to_offset(instant).seconds());
        ono_value::Duration::from_nanoseconds(seconds.saturating_mul(1_000_000_000))
    }

    /// The selector the session is standing at, for a message that quotes it back (§4.2).
    #[must_use]
    pub fn requested(&self) -> Option<&TimeSelector> {
        match self.context.as_ref() {
            TemporalContext::Present => None,
            TemporalContext::Historical { requested, .. } => Some(requested),
        }
    }
}

/// The one temporal state of this process (§4, v0.4 §29.2).
///
/// Asynchronous because the commands that hold it reach the ledger and the reconstruction engine
/// while they do, and because a blocking guard taken inside the runtime is a deadlock waiting for
/// a reason.
pub fn session_state() -> &'static Mutex<TemporalState> {
    static STATE: OnceLock<Arc<Mutex<TemporalState>>> = OnceLock::new();
    STATE.get_or_init(|| Arc::new(Mutex::new(TemporalState::new(TimeZone::system()))))
}

/// Borrows this process's temporal state, configured.
pub async fn temporal_session() -> MutexGuard<'static, TemporalState> {
    let mut state = session_state().lock().await;
    apply_pending(&mut state);
    state
}

/// Borrows this process's temporal state where it is free now, configured.
///
/// For the synchronous readers that cannot wait for it (`--at` on a provider query).
pub fn try_temporal_session() -> Option<MutexGuard<'static, TemporalState>> {
    let mut state = session_state().try_lock().ok()?;
    apply_pending(&mut state);
    Some(state)
}

/// The session's resolved `temporal.*` configuration, as `configure_from` reads it (§33).
#[derive(Debug, Clone)]
pub struct Configuration {
    /// The zone wall clocks are read and displayed in (§25.3).
    pub zone: TimeZone,
    /// `temporal.ui.show_source_tags`.
    pub show_source_tags: bool,
    /// `temporal.recording.enabled` (§10.2).
    pub recording: bool,
}

/// A configuration not yet applied, because the state was held when it arrived.
fn pending() -> &'static std::sync::Mutex<Option<Configuration>> {
    static PENDING: OnceLock<std::sync::Mutex<Option<Configuration>>> = OnceLock::new();
    PENDING.get_or_init(|| std::sync::Mutex::new(None))
}

/// Hands the session its configuration: applied at once where the state is free, and otherwise
/// by the next holder of the state, before that holder reads anything (issue #142).
///
/// Never by waiting for the lock. The caller is synchronous and may be running under a guard of
/// the same state further up its own stack, where waiting would never end.
pub fn configure(configuration: Configuration) {
    if let Ok(mut held) = pending().lock() {
        *held = Some(configuration);
    }
    if let Ok(mut state) = session_state().try_lock() {
        apply_pending(&mut state);
    }
}

/// Applies the configuration waiting for this state, if one is.
fn apply_pending(state: &mut TemporalState) {
    let Some(configuration) = pending().lock().ok().and_then(|mut held| held.take()) else {
        return;
    };
    state.configure(configuration.zone, configuration.show_source_tags);
    // §10.7: the in-memory ledger is bounded by `temporal.session.max_events`, and the bound is
    // the configured one rather than the built-in default — `get recorder` states it as a fact,
    // so it has to be one. A running recorder's store is not swapped out for one: it is already
    // the ledger the configuration asks for, and swapping carried the session's history out of
    // the store and back on every configuration (issue #147).
    if !state.ledger().is_persistent()
        && let Err(refusal) = state.set_ledger(super::recorder::session_ledger())
    {
        super::recorder::note_start_refusal(refusal);
    }
    // §10.2 makes persistent recording opt-in and off by default, and §33 makes
    // `temporal.recording.enabled` the switch. A session that finds it on starts the recorder,
    // which is what makes §56.6 true: events recorded by one `ono` are queryable from the next.
    //
    // The recorder is built only when the setting says so, so §32.1's disabled path still touches
    // no filesystem: below this line, a shell with recording off has done nothing.
    if configuration.recording {
        // §31.7 and §44.3: a store that cannot be opened leaves the shell working with
        // persistence off, and `get recorder` reports the health and the reason. A refusal the
        // recorder raises instead is kept for `get recorder` too, rather than dropped (#142).
        if let Err(refusal) = super::recorder::start_recorder(state, Timestamp::now()) {
            super::recorder::note_start_refusal(refusal);
        }
    }
}

/// The committed coordinate, readable without the lock.
///
/// Written only by [`TemporalState::commit`], while the lock is held.
fn published() -> &'static RwLock<Arc<TemporalContext>> {
    static PUBLISHED: OnceLock<RwLock<Arc<TemporalContext>>> = OnceLock::new();
    PUBLISHED.get_or_init(|| RwLock::new(Arc::new(TemporalContext::Present)))
}

/// The ledger behind the committed coordinate, readable without the lock.
fn published_ledger() -> &'static RwLock<Arc<Ledger>> {
    static LEDGER: OnceLock<RwLock<Arc<Ledger>>> = OnceLock::new();
    LEDGER.get_or_init(|| RwLock::new(Arc::new(Ledger::default())))
}

/// Moves what this session wrote into `from` across to `into`, with the evidence behind it (§6.8,
/// §22.1).
///
/// Only the session's own stretch — events since `since`, the instant it started observing — and
/// at most as many as the destination can hold, newest first. Reading the whole ledger being
/// replaced made `stop recorder`, and a second configuration of a recording session, read the
/// entire store into memory and write it back (issue #147); what a session's in-memory ledger
/// stands for is the session (§10.7), so that is what is carried.
fn carry_over(from: &Ledger, into: &Ledger, since: Timestamp) -> Result<(), ono_value::ErrorValue> {
    if std::ptr::eq(from, into) {
        return Ok(());
    }
    let room = match into {
        Ledger::Session(session) => Some(session.capacity()),
        Ledger::Persistent(_) => match from {
            Ledger::Session(session) => Some(session.capacity()),
            Ledger::Persistent(_) => None,
        },
    };
    let mut events = from.events(&EventQuery {
        scope: None,
        subjects: Vec::new(),
        kinds: Vec::new(),
        range: ono_temporal_core::TimeRange::since(since),
        limit: room,
        order: ono_temporal_core::QueryOrder::Descending,
    })?;
    if events.is_empty() {
        return Ok(());
    }
    events.reverse();
    let ids: Vec<_> = events
        .iter()
        .flat_map(|event| event.evidence.iter().cloned())
        .collect();
    let evidence = from.evidence(&ids)?;
    into.append(&events, &evidence).map(|_| ())
}

/// Where in time this process is standing, without taking the lock (§4.1).
///
/// A poisoned lock still holds the coordinate last committed — it is replaced whole, so no panic
/// can leave half of one — and that is what is answered: never a present nobody committed, which
/// for the prompt is the dangerous answer (v0.7 §11.3, ADR-1136 decision 5).
#[must_use]
pub fn coordinate() -> Arc<TemporalContext> {
    published_coordinate().context
}

/// The committed coordinate as a reader that must not wait sees it, and whether the lock it is
/// published under was poisoned — which the prompt shows as uncertainty (ADR-1136 decision 5).
#[must_use]
pub fn published_coordinate() -> Published {
    match published().read() {
        Ok(held) => Published {
            context: Arc::clone(&held),
            poisoned: false,
        },
        Err(poisoned) => Published {
            context: Arc::clone(&poisoned.into_inner()),
            poisoned: true,
        },
    }
}

/// What a reader of the published coordinate found.
#[derive(Debug, Clone)]
pub struct Published {
    /// The coordinate last committed.
    pub context: Arc<TemporalContext>,
    /// Whether a holder of the lock panicked, so nothing vouches for the coordinate any more.
    pub poisoned: bool,
}

/// The ledger behind the current coordinate, without taking the lock.
#[must_use]
pub fn ledger_handle() -> Arc<dyn LedgerRead> {
    writable_ledger() as Arc<dyn LedgerRead>
}

/// The same ledger, as the thing an observation is appended to (§3.4, §6.7).
///
/// A sweep of the providers happens inside a spatial command that holds the spatial lock, so the
/// temporal lock is not available to it; this is the projection [`TemporalState::set_shared_ledger`]
/// keeps for exactly that reader, the same one [`ledger_handle`] answers with.
#[must_use]
pub fn writable_ledger() -> Arc<Ledger> {
    published_ledger()
        .read()
        .map_or_else(|_| Arc::new(Ledger::default()), |held| Arc::clone(&held))
}

/// `temporal.ui.show_source_tags` (§33), readable by a renderer that has no session in hand.
static SHOW_SOURCE_TAGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Records the resolved `temporal.ui.show_source_tags`, so `crate::sink` can hand it to a
/// renderer rather than let the renderer read the configuration itself (§39.2).
pub fn set_show_source_tags(show: bool) {
    SHOW_SOURCE_TAGS.store(show, std::sync::atomic::Ordering::Relaxed);
}

/// `temporal.why.max_candidates` (§33), readable where the command runs.
static WHY_MAX_CANDIDATES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(ono_temporal_query::causal::DEFAULT_MAX_CANDIDATES);

/// Records the resolved `temporal.why.max_candidates` (§33).
pub fn set_why_max_candidates(max: usize) {
    WHY_MAX_CANDIDATES.store(max, std::sync::atomic::Ordering::Relaxed);
}

/// How many candidate events one `why` may consider (§33, §32.3).
#[must_use]
pub fn why_max_candidates() -> usize {
    WHY_MAX_CANDIDATES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether a rendered event carries its abbreviated source tag (§11.5, §33).
#[must_use]
pub fn show_source_tags() -> bool {
    SHOW_SOURCE_TAGS.load(std::sync::atomic::Ordering::Relaxed)
}

/// When this process started observing, readable without the lock (§10.7).
///
/// The first call fixes it, so every later reader — the coordinate, the coverage the change
/// section composes, `get recorder` — agrees about when the session's own evidence begins. A
/// second [`TemporalState`] in one process would otherwise carry a second origin.
fn observation_origin() -> Timestamp {
    static ORIGIN: OnceLock<Timestamp> = OnceLock::new();
    *ORIGIN.get_or_init(Timestamp::now)
}

/// The session's own coverage of its own lifetime (§8.3, §10.7).
///
/// `Partial` is the honest word and not a placeholder: §8.3 defines it as a source that saw some
/// of what happened, and the session saw every action taken through the shell and only what a
/// provider happened to report besides. That is why a session-only ledger can never prove an
/// absence (§8.2) and why `look --changes` says `unknown` rather than "nothing changed" (§24.3).
pub fn session_coverage(
    scope: &ono_spatial_core::SpatialScope,
    from: Timestamp,
    until: Timestamp,
) -> ono_temporal_core::TemporalCoverage {
    ono_temporal_core::TemporalCoverage {
        scope: scope.clone(),
        capability: Arc::from("session.events"),
        from,
        until,
        completeness: ono_temporal_core::TemporalCompleteness::Partial,
        sampling_interval: None,
        source: ono_temporal_core::EvidenceSource::session(),
        permission: ono_spatial_core::PermissionState::Available,
    }
}

/// The unit tests of this binary that move or read the process's one temporal state take turns
/// at it (review finding TST-16): it is one static, and two tests changing it at once would each
/// see the other's state.
#[cfg(test)]
pub(crate) static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The bridge §14.1 reads the coordinate through, so the spatial layer keeps no second one.
#[derive(Debug, Clone, Copy)]
pub struct SessionEvidence;

impl crate::spatial::TemporalEvidence for SessionEvidence {
    fn coordinate(&self) -> Option<Timestamp> {
        coordinate().instant()
    }

    fn ledger(&self) -> Arc<dyn LedgerRead> {
        ledger_handle()
    }

    fn coverage(
        &self,
        scope: &ono_spatial_core::SpatialScope,
        range: ono_temporal_core::TimeRange,
    ) -> Result<ono_temporal_core::CoverageSummary, ono_value::ErrorValue> {
        let ledger = ledger_handle();
        let mut intervals = ledger.coverage(&ono_temporal_core::CoverageQuery {
            scope: Some(scope.clone()),
            capabilities: Vec::new(),
            range,
        })?;
        // §10.7: the session is a source about its own lifetime, and it is the only source a
        // shell with recording disabled has. Composing without it would report a window nothing
        // covers where the session was in fact watching part of it.
        //
        // It joins the capabilities the record already speaks about rather than bringing one of
        // its own. §8.3 fixes the session at `partial` for ever, and `CoverageSummary::headline`
        // is `complete` only when *every* composed capability is — so a capability nobody but the
        // session claims would hold the composition below `complete` whatever any recorder wrote,
        // and ADR-0775's `empty` would be unreachable from any real shell (ADR-0777). A partial
        // interval under a capability a complete source already covers weakens nothing: it adds a
        // source, which is what the session is.
        if let Some(until) = range.until {
            let started = observation_origin();
            if started <= until {
                let mut capabilities: Vec<Arc<str>> = intervals
                    .iter()
                    .map(|interval| Arc::clone(&interval.capability))
                    .collect();
                capabilities.sort_unstable();
                capabilities.dedup();
                if capabilities.is_empty() {
                    intervals.push(session_coverage(scope, started, until));
                } else {
                    for capability in capabilities {
                        let mut interval = session_coverage(scope, started, until);
                        interval.capability = capability;
                        intervals.push(interval);
                    }
                }
            }
        }
        Ok(ono_temporal_core::CoverageSummary::compose(
            &intervals, range,
        ))
    }
}

/// Installs the session's coordinate as what the spatial layer evaluates against (§14.1, §55.9).
///
/// Without this, `at -10m` would move the prompt and leave `look` and `map` showing the present,
/// which §55.9 names as the failure that makes the whole feature invalid. It is idempotent.
pub fn install_evidence() {
    crate::spatial::historical::install(Arc::new(SessionEvidence));
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    #[tokio::test]
    async fn should_apply_the_configuration_when_the_state_was_busy_as_it_arrived() {
        let _turn = TURN.lock().await;
        // Issue #142: a configuration that met a held temporal state was skipped whole, and the
        // shell ran without the recorder its settings asked for. It is applied by the next holder
        // instead, before that holder reads anything.
        let busy = session_state().lock().await;
        let zone = TimeZone::get("Asia/Kolkata").expect("the zone database has Asia/Kolkata");
        configure(Configuration {
            zone: zone.clone(),
            show_source_tags: true,
            recording: false,
        });
        drop(busy);

        let applied = temporal_session()
            .await
            .zone()
            .iana_name()
            .map(str::to_owned);
        configure(Configuration {
            zone: TimeZone::system(),
            show_source_tags: true,
            recording: false,
        });
        assert_eq!(
            applied.as_deref(),
            Some("Asia/Kolkata"),
            "the configuration that arrived while the state was held is the one in force"
        );
    }

    /// A historical coordinate three seconds back whose one capability composes to `completeness`.
    fn historical(completeness: ono_temporal_core::TemporalCompleteness) -> TemporalContext {
        let now = Timestamp::now();
        let past = now - jiff::SignedDuration::from_secs(3);
        let interval = ono_temporal_core::TemporalCoverage {
            scope: ono_spatial_core::SpatialScope::host(
                "fixture",
                ono_spatial_core::BootIdentity::unknown_boot("fixture"),
            ),
            capability: Arc::from("process.existence"),
            from: past - jiff::SignedDuration::from_secs(60),
            until: now,
            completeness,
            sampling_interval: None,
            source: ono_temporal_core::EvidenceSource::recorder(),
            permission: ono_spatial_core::PermissionState::Available,
        };
        TemporalContext::Historical {
            requested: ono_temporal_core::TimeSelector::parse("-3s").expect("a selector"),
            requested_text: Arc::from("-3s"),
            resolved_at: past,
            coverage: ono_temporal_core::CoverageSummary::compose(
                &[interval],
                ono_temporal_core::TimeRange::between(past, now),
            ),
            anchor_event: None,
        }
    }

    #[tokio::test]
    async fn should_keep_past_uncertain_apart_from_past_on_the_prompt() {
        // v0.7 §11.3: "v0.7 MUST NOT collapse `[PAST?]` into `[PAST]`". The word is v0.5's own,
        // read from the composed coverage: complete is `[PAST]`, anything less is `[PAST?]`.
        let _turn = TURN.lock().await;
        let mut shown = Vec::new();
        for completeness in [
            ono_temporal_core::TemporalCompleteness::Complete,
            ono_temporal_core::TemporalCompleteness::Partial,
        ] {
            temporal_session()
                .await
                .commit(historical(completeness), "-3s", Timestamp::now());
            shown.push(crate::temporal::marker_segments().map(|(_, marker)| marker));
        }
        temporal_session()
            .await
            .commit(TemporalContext::Present, "now", Timestamp::now());
        assert_eq!(
            shown,
            [Some("[PAST]".to_owned()), Some("[PAST?]".to_owned())]
        );
    }

    #[tokio::test]
    async fn should_read_a_poisoned_coordinate_as_uncertain_never_as_the_present() {
        // ADR-1136 decision 5: a lock whose holder panicked vouches for nothing, and the prompt
        // fails toward visible uncertainty — `[PAST?]` — never toward "present", and never toward
        // a `[PAST]` whose coverage nobody can stand behind any more. Commands still read the
        // coordinate last committed rather than a present nobody committed.
        let _turn = TURN.lock().await;
        temporal_session().await.commit(
            historical(ono_temporal_core::TemporalCompleteness::Complete),
            "-3s",
            Timestamp::now(),
        );
        let holder = std::thread::spawn(|| {
            let _held = published().write();
            panic!("a holder of the published coordinate fails");
        })
        .join();
        assert!(
            holder.is_err() && published().is_poisoned(),
            "the lock is poisoned"
        );

        let shown = crate::temporal::marker_segments();
        let standing = coordinate();
        // A commit after the failure still moves what the prompt reads.
        temporal_session()
            .await
            .commit(TemporalContext::Present, "now", Timestamp::now());
        let after = coordinate();
        published().clear_poison();

        assert_eq!(
            shown.map(|(_, marker)| marker).as_deref(),
            Some("[PAST?]"),
            "a poisoned historical coordinate reads as uncertain"
        );
        assert!(
            standing.is_historical(),
            "the coordinate last committed is what a command reads, never an invented present"
        );
        assert!(
            !after.is_historical(),
            "a commit through a poisoned lock is still published"
        );
    }
}
