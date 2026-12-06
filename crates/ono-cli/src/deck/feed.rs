//! What one execution shows the Deck while it runs (v0.9 §4.2, §5.5–§5.7; ADR-1471).
//!
//! A feed belongs to an execution — a background job, or a foreground command the Deck shows —
//! and holds nothing the execution does not already have: its rows by identity (for a job, the
//! job's own model, ADR-0958), how many updates it applied and when the last one came, the
//! identities that left since a view last looked, and how it ended. The one thing a view adds is
//! its bounded display buffer (#257), which exists only while a view is bound and goes with it
//! (§22.6). A feed holds no stream, calls no provider and changes nothing an execution does: the
//! execution's own drain applies every value as it always did and then tells the feed.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use ono_core::ExitStatus;
use ono_value::{ErrorValue, Value};

use super::retention::{Limits, Retained};

/// How many identities a feed remembers as removed between two looks of its view. A table that
/// loses more rows than this within one frame forgets which; the view then treats its selection
/// as possibly gone (§7.7) rather than keep one it cannot vouch for.
const REMOVED_REMEMBERED: usize = 4_096;

/// How an execution ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// It ended normally (§14.6).
    Ended,
    /// It was cancelled — Ctrl-C, `kill %N` — which is not a failure (§14.8).
    Cancelled,
    /// Its link was lost — a fact of its failure, `remote.unreachable` — and what its source did
    /// after that is unknown (§14.9, §44.4; ADR-1476). Not an ending of the source.
    LinkLost,
    /// It failed (§14.7): the status and the first failure's message.
    Failed {
        /// The status the line ended with.
        status: u8,
        /// What went wrong, in the error's own words.
        reason: Option<String>,
    },
}

/// The handles of a background job its feed reads the job's ending from — the job's own
/// (ADR-0958), shared, never copied.
#[derive(Debug, Clone)]
pub struct JobHandles {
    /// The status the line ended with, once it has.
    pub status: Arc<Mutex<Option<ExitStatus>>>,
    /// The failures its line reported.
    pub failures: Arc<Mutex<Vec<ErrorValue>>>,
    /// Whether it was told to stop.
    pub cancel: Arc<AtomicBool>,
}

/// What changed since a view last looked.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Identities that left the rows.
    pub removed: BTreeSet<String>,
    /// Whether more left than the feed could remember.
    pub overflowed: bool,
}

/// The execution side of a Deck view.
#[derive(Debug)]
pub struct Feed {
    /// The rows by identity — a job's model, or the foreground drain's own.
    rows: crate::session::LiveModel,
    /// The link the execution was started on, or `None` for this machine (§20.3).
    origin: Option<String>,
    /// Whether the execution reached a live drain (§6.1).
    live: AtomicBool,
    /// How the values arrive, from the events' own `source` field: `poll`, `subscription`.
    source: Mutex<Option<String>>,
    /// Semantic updates applied, saturating (§4.6, §22.2).
    updates: AtomicU64,
    /// When the last one was applied.
    last: Mutex<Option<SystemTime>>,
    /// Removals a view has not looked at yet.
    unread: Mutex<Changes>,
    /// How many applied events changed which identities the rows hold — one joined or one left —
    /// so a view knows to order its rows again, even when as many joined as left (§7.4).
    membership: AtomicU64,
    /// How many rows there were after the last applied event.
    members: AtomicUsize,
    /// The display buffer of the bound view, while one is bound (#257).
    retained: Mutex<Option<Retained>>,
    /// The limits of a view bound as the execution goes live (`Feed::shown_from_start`).
    shown_from_start: Mutex<Option<Limits>>,
    /// Records arrived while no view was bound: a view bound later cannot show them (§11.7).
    missed: AtomicBool,
    /// The execution delivers records without rows of their own: its view is an append view
    /// (§6.4), also while none is retained.
    appends: AtomicBool,
    /// Something changed since the view last painted: the coalescing flag (§13.2).
    dirty: AtomicBool,
    /// A job's handles, read for how it ended.
    job: Option<JobHandles>,
    /// How a foreground command ended, as the Deck was told.
    ended: Mutex<Option<Ending>>,
    /// A failure of the execution said its link was lost (`remote.unreachable`).
    link_lost: AtomicBool,
    /// When the execution ended — its stream finished, failed or was cancelled — as it happened,
    /// whether or not a view was looking (§14.6–§14.9).
    ended_at: Mutex<Option<SystemTime>>,
}

impl Feed {
    /// The feed of a background job over the job's own rows and handles.
    #[must_use]
    pub fn for_job(
        rows: crate::session::LiveModel,
        origin: Option<String>,
        job: JobHandles,
    ) -> Self {
        Self::new(rows, origin, Some(job))
    }

    /// The feed of a foreground command's live stream, with rows of its own.
    #[must_use]
    pub fn for_foreground(origin: Option<String>) -> Self {
        Self::new(Arc::default(), origin, None)
    }

    fn new(
        rows: crate::session::LiveModel,
        origin: Option<String>,
        job: Option<JobHandles>,
    ) -> Self {
        Self {
            rows,
            origin,
            live: AtomicBool::new(false),
            source: Mutex::new(None),
            updates: AtomicU64::new(0),
            last: Mutex::new(None),
            unread: Mutex::new(Changes::default()),
            membership: AtomicU64::new(0),
            members: AtomicUsize::new(0),
            retained: Mutex::new(None),
            shown_from_start: Mutex::new(None),
            missed: AtomicBool::new(false),
            appends: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            job,
            ended: Mutex::new(None),
            ended_at: Mutex::new(None),
            link_lost: AtomicBool::new(false),
        }
    }

    /// The execution reached a live drain: its view is a live view (§6.1).
    pub fn reached_live(&self) {
        self.live.store(true, Ordering::SeqCst);
        self.prepare_buffer();
        self.dirty.store(true, Ordering::SeqCst);
    }

    /// Whether the execution reached a live drain.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live.load(Ordering::SeqCst)
    }

    /// The rows by identity, shared with the execution.
    #[must_use]
    pub fn rows(&self) -> &crate::session::LiveModel {
        &self.rows
    }

    /// The link the execution was started on.
    #[must_use]
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    /// How the values arrive, as the events said.
    #[must_use]
    pub fn source(&self) -> Option<String> {
        self.source
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The execution applied `event` to its rows: counted, its removal remembered (§7.5, §24.3).
    pub fn applied_event(&self, event: &Value) {
        if let Some((kind, identity, source)) = event_facts(event) {
            if kind == "removed" {
                let mut unread = self.unread.lock().unwrap_or_else(PoisonError::into_inner);
                if unread.removed.len() < REMOVED_REMEMBERED {
                    unread.removed.insert(identity);
                } else {
                    unread.overflowed = true;
                }
            }
            if let Some(source) = source {
                let mut known = self.source.lock().unwrap_or_else(PoisonError::into_inner);
                if known.as_deref() != Some(source.as_str()) {
                    *known = Some(source);
                }
            }
        }
        // One event adds or removes at most one identity, so a change in the count after it is
        // a change in membership — a departure and an arrival between two frames count twice.
        let members = self
            .rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        if self.members.swap(members, Ordering::AcqRel) != members {
            self.membership.fetch_add(1, Ordering::AcqRel);
        }
        self.updated();
    }

    /// How often the rows' membership changed: a view orders its rows again when this moved.
    #[must_use]
    pub fn membership(&self) -> u64 {
        self.membership.load(Ordering::Acquire)
    }

    /// The execution delivered `value`, a record without a row of its own — a log line, a journal
    /// entry — which the bound view keeps, redacted, within its bounds (#257).
    pub fn appended(&self, value: &Value) {
        self.appends.store(true, Ordering::Relaxed);
        {
            let mut retained = self.retained.lock().unwrap_or_else(PoisonError::into_inner);
            match retained.as_mut() {
                Some(buffer) => buffer.push(super::retention::redacted(value), SystemTime::now()),
                None => self.missed.store(true, Ordering::Relaxed),
            }
        }
        self.updated();
    }

    fn updated(&self) {
        let _ = self
            .updates
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                Some(count.saturating_add(1))
            });
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(SystemTime::now());
        self.dirty.store(true, Ordering::Release);
    }

    /// Brings the update count to its ceiling, so a test can see it saturate.
    #[cfg(test)]
    pub fn saturate_updates_for_test(&self) {
        self.updates.store(u64::MAX - 1, Ordering::Relaxed);
    }

    /// Whether the execution delivers records without rows of their own (§6.4 append projection).
    #[must_use]
    pub fn appends(&self) -> bool {
        self.appends.load(Ordering::Relaxed)
    }

    /// How many semantic updates the execution applied.
    #[must_use]
    pub fn updates(&self) -> u64 {
        self.updates.load(Ordering::Relaxed)
    }

    /// When the last one was applied.
    #[must_use]
    pub fn last_update(&self) -> Option<SystemTime> {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether anything changed since the last call, and forgets it: the one pending-frame flag a
    /// feed has, however many updates arrived (§12.6, §13.2).
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::Acquire)
    }

    /// Marks the feed changed, for a view that must draw again.
    pub fn touch(&self) {
        self.dirty.store(true, Ordering::Release);
    }

    /// The removals since the last call, and forgets them.
    pub fn take_changes(&self) -> Changes {
        std::mem::take(&mut *self.unread.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// A view will be bound as the execution goes live — a foreground command, a job started in
    /// the Deck: its display buffer exists from the execution's first live record on, so nothing
    /// it delivers before the host binds the view is lost (§8.2; the shell drains at once, and the
    /// host binds when it next reads its messages). An execution that never goes live keeps no
    /// buffer: no view of it is bound (§6.1).
    pub fn shown_from_start(&self, limits: Limits) {
        *self
            .shown_from_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(limits);
        if self.is_live() {
            self.prepare_buffer();
        }
    }

    /// The buffer of a view bound as the execution goes live, made once.
    fn prepare_buffer(&self) {
        let Some(limits) = *self
            .shown_from_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        else {
            return;
        };
        let mut retained = self.retained.lock().unwrap_or_else(PoisonError::into_inner);
        if retained.is_none() {
            *retained = Some(Retained::new(limits));
        }
    }

    /// A view binds: its display buffer exists from now on, bounded by `limits` — or, prepared by
    /// [`Self::shown_from_start`], already holds what the execution delivered. Answers whether
    /// records arrived before that no view kept — earlier display history the view cannot show.
    pub fn bind(&self, limits: Limits) -> bool {
        let mut retained = self.retained.lock().unwrap_or_else(PoisonError::into_inner);
        if retained.is_none() {
            *retained = Some(Retained::new(limits));
        }
        self.dirty.store(true, Ordering::Release);
        self.missed.swap(false, Ordering::Relaxed)
    }

    /// The view goes: its display buffer goes with it, and the execution runs on (§22.6). What it
    /// held is display history a view shown again cannot show, and that view says so (§11.7).
    pub fn unbind(&self) {
        let released = self
            .retained
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if released.as_ref().is_some_and(|buffer| !buffer.is_empty()) {
            self.missed.store(true, Ordering::Relaxed);
        }
        drop(released);
    }

    /// Reads the bound view's display buffer, if one is bound.
    pub fn with_retained<T>(&self, read: impl FnOnce(&Retained) -> T) -> Option<T> {
        self.retained
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(read)
    }

    /// The foreground command this feed shows ended with `status` (`130` after Ctrl-C).
    pub fn finished(&self, status: u8, reason: Option<String>) {
        let ending = match status {
            0 => Ending::Ended,
            130 => Ending::Cancelled,
            _ if self.lost_its_link() => Ending::LinkLost,
            status => Ending::Failed { status, reason },
        };
        {
            let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
            // What the stream itself said — a lost link — stands; the line's status, which may
            // come much later and even be a success, does not overwrite it (§14.9).
            if !matches!(*ended, Some(Ending::LinkLost)) {
                *ended = Some(ending);
            }
        }
        self.drained();
        self.touch();
    }

    /// A foreground command's live stream is over: when, and — if its link was lost — that, as
    /// the stream said it, before the line that ran it ends (§14.6, §14.9; ADR-1476).
    fn stream_ended(&self) {
        self.drained();
        if self.lost_its_link() {
            let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
            if ended.is_none() {
                *ended = Some(Ending::LinkLost);
            }
        }
        self.touch();
    }

    /// The execution reported `error`: a lost link is remembered as the fact it is, from the
    /// error's code — never from a message's words (§28.3).
    pub fn failed_with(&self, error: &ErrorValue) {
        if error.code() == ono_core::ErrorCode::RemoteUnreachable {
            self.link_lost.store(true, Ordering::Release);
        }
    }

    /// Whether the execution, which runs over a link, lost it.
    fn lost_its_link(&self) -> bool {
        self.origin.is_some() && self.link_lost.load(Ordering::Acquire)
    }

    /// The execution's stream is over: when that happened is recorded once, at the time it did.
    pub fn drained(&self) {
        let mut ended_at = self.ended_at.lock().unwrap_or_else(PoisonError::into_inner);
        if ended_at.is_none() {
            *ended_at = Some(SystemTime::now());
        }
        drop(ended_at);
        self.touch();
    }

    /// When the execution ended, if its end was recorded.
    #[must_use]
    pub fn ended_at(&self) -> Option<SystemTime> {
        *self.ended_at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How the execution ended, or `None` while it runs: a job's from its own status (ADR-0958), a
    /// foreground command's from what the Deck was told.
    #[must_use]
    pub fn ending(&self) -> Option<Ending> {
        if let Some(ended) = self
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Some(ended);
        }
        let job = self.job.as_ref()?;
        // A job's live stream that ended over a lost link says so at once, also while the rest of
        // the job's line runs on (§14.9; ADR-1476).
        if self.origin.is_some()
            && self.ended_at().is_some()
            && job
                .failures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|failure| failure.code() == ono_core::ErrorCode::RemoteUnreachable)
        {
            return Some(Ending::LinkLost);
        }
        let status = (*job.status.lock().unwrap_or_else(PoisonError::into_inner))?;
        if job.cancel.load(Ordering::SeqCst) {
            return Some(Ending::Cancelled);
        }
        if status.code() == 0 {
            return Some(Ending::Ended);
        }
        let failures = job.failures.lock().unwrap_or_else(PoisonError::into_inner);
        // A lost link is the fact that matters, whichever failure came first (ADR-1476).
        if self.origin.is_some()
            && failures
                .iter()
                .any(|failure| failure.code() == ono_core::ErrorCode::RemoteUnreachable)
        {
            return Some(Ending::LinkLost);
        }
        let reason = failures
            .first()
            .map(|failure| format!("{} {}", failure.code().name(), failure.message()));
        drop(failures);
        Some(Ending::Failed {
            status: status.code(),
            reason,
        })
    }
}

impl crate::live::Watcher for Feed {
    fn reached_live(&self) {
        Feed::reached_live(self);
    }

    fn applied_event(&self, event: &Value) {
        Feed::applied_event(self, event);
    }

    fn appended(&self, value: &Value) {
        Feed::appended(self, value);
    }

    fn drained(&self) {
        Feed::drained(self);
    }
}

/// Drains a foreground command's live stream into `feed`, as the live region would have
/// (ADR-1471 decision 1): every value in the order it arrives, an event folded into the rows by
/// identity with `crate::live::apply` (ADR-0024), any other value kept by the bound view, and every
/// failure returned for the caller to report when the stream ends. The same consumer the region
/// is: the stream is read at the pace it was read before, never twice, never skipped.
pub async fn drain(feed: Arc<Feed>, stream: ono_pipeline::ValueStream) -> Vec<ErrorValue> {
    let mut stream = stream;
    let mut failures = Vec::new();
    while let Some(event) = stream.recv().await {
        match event {
            ono_pipeline::StreamEvent::Value(value) => {
                let folded = crate::live::is_event_record(&value)
                    && crate::live::apply(
                        &mut feed.rows().lock().unwrap_or_else(PoisonError::into_inner),
                        &value,
                    );
                if crate::live::is_event_record(&value) {
                    if folded {
                        feed.applied_event(&value);
                    }
                } else {
                    feed.appended(&value);
                }
            }
            ono_pipeline::StreamEvent::Failure(error) => {
                feed.failed_with(&error);
                failures.push(error);
            }
        }
    }
    feed.stream_ended();
    failures
}

/// An event's kind, the identity of the object it carries and its `source`, read as
/// `crate::live::apply` reads them: the object is the event's first record-valued field
/// (ADR-0024).
fn event_facts(event: &Value) -> Option<(String, String, Option<String>)> {
    let record = event.as_record().ok()?;
    let kind = record
        .get("kind")
        .and_then(|kind| kind.as_str().ok())
        .unwrap_or("snapshot")
        .to_owned();
    let object = record
        .schema()
        .fields()
        .iter()
        .filter_map(|field| record.get(field.name()))
        .find_map(|value| value.as_record().ok())?;
    let source = record
        .get("source")
        .and_then(|source| source.as_str().ok())
        .map(str::to_owned);
    Some((kind, object.identity().to_string(), source))
}

/// The feeds of the shell's background jobs, found by the job's own model (ADR-1471 decision 1):
/// a job registers its feed when it is spawned, and a feed whose job is gone — whose model only it
/// still holds — leaves on the next look. Views that hold a feed keep it as long as they show it.
static JOBS: Mutex<Vec<Arc<Feed>>> = Mutex::new(Vec::new());

/// A job is being spawned over `model` while the Deck runs: its feed is registered, and — a job
/// started in the Deck being its primary view at once (ADR-1471) — its display buffer exists from
/// its first live record on.
pub fn spawned(model: &crate::session::LiveModel, link: Option<String>, job: JobHandles) {
    if !super::output::active() {
        return;
    }
    let feed = Arc::new(Feed::for_job(Arc::clone(model), link, job));
    feed.shown_from_start(super::output::retention());
    register(&feed);
}

/// Registers the feed of a job being spawned.
pub fn register(feed: &Arc<Feed>) {
    let mut feeds = JOBS.lock().unwrap_or_else(PoisonError::into_inner);
    feeds.retain(|feed| Arc::strong_count(&feed.rows) > 1);
    feeds.push(Arc::clone(feed));
}

/// The feed of the job whose rows are `model`.
#[must_use]
pub fn of(model: &crate::session::LiveModel) -> Option<Arc<Feed>> {
    let mut feeds = JOBS.lock().unwrap_or_else(PoisonError::into_inner);
    // A feed whose job is gone leaves at every look, not only when the next job is spawned.
    feeds.retain(|feed| Arc::strong_count(&feed.rows) > 1);
    feeds
        .iter()
        .find(|feed| Arc::ptr_eq(&feed.rows, model))
        .cloned()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    #[test]
    fn should_let_a_finished_jobs_feed_go_at_the_next_look() {
        // §22.6, §29.6 (job registry artifacts): once its job is gone and no view shows it, a
        // job's feed — and the rows it holds — leaves the registry at the next lookup, not only
        // when the next job is spawned.
        let model: crate::session::LiveModel = Arc::default();
        let feed = Arc::new(Feed::for_job(
            Arc::clone(&model),
            None,
            JobHandles {
                status: Arc::default(),
                failures: Arc::default(),
                cancel: Arc::default(),
            },
        ));
        register(&feed);
        let kept = Arc::downgrade(&feed);
        drop(feed);
        drop(model);
        let other: crate::session::LiveModel = Arc::default();
        assert!(of(&other).is_none());
        assert!(
            kept.upgrade().is_none(),
            "the finished job's feed was let go at the lookup"
        );
    }

    #[tokio::test]
    async fn should_end_a_foreground_view_as_its_stream_ended() {
        // §14.6, §14.9, ADR-1476: a foreground watch over a link whose link is lost says LINK LOST
        // when its stream ends — not when the line that ran it ends, which may go on (`; sleep 5s`)
        // and may even succeed; and the line's status does not overwrite what the stream said.
        let feed = Arc::new(Feed::for_foreground(Some("testbox".to_owned())));
        feed.reached_live();
        let stream = ono_pipeline::ValueStream::spawn(
            ono_pipeline::PipelineConfig::new(),
            ono_pipeline::Boundedness::Unbounded,
            |sink| async move {
                let _ = sink
                    .fail(ErrorValue::new(
                        ono_core::ErrorCode::RemoteUnreachable,
                        "the link to testbox is gone",
                    ))
                    .await;
            },
        );
        let _ = drain(Arc::clone(&feed), stream).await;
        assert_eq!(
            feed.ending(),
            Some(Ending::LinkLost),
            "the view says the link was lost as soon as its stream ended"
        );
        assert!(feed.ended_at().is_some(), "and when");
        feed.finished(0, None);
        assert_eq!(
            feed.ending(),
            Some(Ending::LinkLost),
            "the line's later status does not overwrite it"
        );
    }

    #[test]
    fn should_keep_no_buffer_for_an_execution_that_never_goes_live() {
        // §6.1, §22.6: a job started in the Deck that is not live — a count, a search — has no
        // view bound, and its values fill no display buffer while it runs.
        let feed = Feed::for_foreground(None);
        feed.shown_from_start(Limits::DEFAULT);
        feed.appended(&Value::string("a value of a finite command"));
        assert_eq!(
            feed.with_retained(Retained::len),
            None,
            "no buffer before it is live"
        );
        feed.reached_live();
        feed.appended(&Value::string("a live record"));
        assert_eq!(
            feed.with_retained(Retained::len),
            Some(1),
            "once live, its records are kept for the view bound to it"
        );
    }

    #[test]
    fn should_say_a_view_shown_again_does_not_have_what_it_let_go() {
        // §11.7, §22.6, ADR-1473: a log view replaced by another result lets its buffer go; shown
        // again it starts empty and says that earlier records were not kept — even when nothing
        // arrived while it was not shown.
        let feed = Feed::for_foreground(None);
        assert!(!feed.bind(Limits::DEFAULT), "a first view misses nothing");
        feed.appended(&Value::string("a record the view showed"));
        feed.unbind();
        assert!(
            feed.bind(Limits::DEFAULT),
            "shown again, the view says what it showed before is gone"
        );
    }

    fn text(line: &str) -> Value {
        Value::string(line)
    }

    #[test]
    fn should_release_the_display_buffer_when_the_view_goes() {
        // §22.6, §22.7, §42.7: a view's buffer exists while it is bound and goes when it goes; the
        // execution's own state stays.
        let feed = Feed::for_foreground(None);
        feed.bind(Limits::DEFAULT);
        for index in 0..50 {
            feed.appended(&text(&format!("record {index}")));
        }
        assert_eq!(feed.with_retained(Retained::len), Some(50));
        feed.unbind();
        assert_eq!(
            feed.with_retained(Retained::len),
            None,
            "nothing is retained once the view is gone"
        );
        assert_eq!(feed.updates(), 50, "the execution's count stays");
        feed.appended(&text("while nobody looks"));
        assert!(
            feed.bind(Limits::DEFAULT),
            "a view bound later is told that records went by unseen"
        );
        assert_eq!(feed.with_retained(Retained::len), Some(0));
    }

    #[test]
    fn should_coalesce_any_number_of_updates_into_one_pending_frame() {
        // §12.6, §12.7, §13.2: pending render work is one flag, not a queue entry per update.
        let feed = Feed::for_foreground(None);
        feed.bind(Limits::DEFAULT);
        for index in 0..10_000 {
            feed.appended(&text(&format!("{index}")));
        }
        assert!(feed.take_dirty(), "the updates ask for a frame");
        assert!(!feed.take_dirty(), "one frame, however many updates");
        assert_eq!(feed.updates(), 10_000, "every update was processed");
    }

    #[test]
    fn should_tell_cancelled_from_failed() {
        // §14.6–§14.8.
        let feed = Feed::for_foreground(None);
        assert_eq!(feed.ending(), None, "running");
        feed.finished(130, None);
        assert_eq!(feed.ending(), Some(Ending::Cancelled));
        let feed = Feed::for_foreground(None);
        feed.finished(1, Some("provider unavailable".to_owned()));
        assert!(matches!(
            feed.ending(),
            Some(Ending::Failed { status: 1, .. })
        ));
        let feed = Feed::for_foreground(None);
        feed.finished(0, None);
        assert_eq!(feed.ending(), Some(Ending::Ended));
    }
}
