//! The live view of spec §18.3: rows updating in place, keyed by object identity.
//!
//! Only a terminal gets this. The values are exactly the events a pipe would receive — the live
//! table is a presentation over them (ADR-0024), and nothing about the pipeline changes because
//! somebody is watching. A terminal whose output may not be repainted gets the same frames
//! appended rather than redrawn (ADR-1166).

use std::collections::BTreeMap;
use std::io::Write;

use ono_pipeline::{StreamEvent, ValueStream};
use ono_render::{Layout, Renderer, Theme, View};
use ono_value::{ErrorValue, Value};

/// How often the screen repaints at most. Spec §4.4 forbids animation for its own sake: a tick
/// that changed nothing redraws nothing, and changes faster than this coalesce into one frame —
/// the screen can only show the newest state anyway (ADR-0024).
const FRAME: std::time::Duration = std::time::Duration::from_millis(250);

/// The block of lines at the bottom of standard output that a live view draws over its previous
/// self (v0.7 §18.4): the one place the shell moves the cursor up over output it wrote.
///
/// A region is only had where the session's profile says output may be repainted in place
/// (`TerminalProfile::cursor_movement`); anywhere else a view takes its line-oriented projection
/// (ADR-1166). The live table of a stream, the live table of a foregrounded job and the `view`
/// browser draw through it, each rendering its own lines through the host view tree.
#[derive(Debug, Default)]
pub(crate) struct Region {
    /// How many lines the last frame took.
    painted: usize,
    /// Whether the terminal is raw while the region is drawn, so a line feed alone does not
    /// return the carriage.
    raw: bool,
    /// How many rows the terminal has, where it says: a frame is drawn in one row fewer.
    height: Option<usize>,
}

impl Region {
    /// A region at the session's terminal, where its output may be repainted in place.
    pub(crate) const fn at(profile: &ono_render::TerminalProfile) -> Option<Self> {
        if profile.cursor_movement() {
            Some(Self {
                painted: 0,
                raw: false,
                height: profile.height(),
            })
        } else {
            None
        }
    }

    /// The same region drawn while the terminal is in raw mode — a view that reads keys — where
    /// each line must return the carriage itself (ADR-1127 part g).
    pub(crate) const fn raw(mut self) -> Self {
        self.raw = true;
        self
    }

    /// Draws `lines` over the previous frame — up over it, erase to the end of the screen, the new
    /// lines — so the frame below can only shrink through this, never leave stale rows behind.
    ///
    /// The erase is never an erase-below from the screen's home, which tmux takes for a clear of
    /// the whole screen and keeps in its history: the first row is erased as a line, the rest
    /// from its second column, as the editor's frame does (ADR-1281; DELTA-REV SF4, ADR-1345).
    ///
    /// A frame never takes more than the screen less one row, the row the cursor waits on: a
    /// taller one would scroll, and every redraw would leave a copy of its head in the scrollback
    /// (v0.7 §2 invariant 8, §9.5; FINAL-ARC S1, ADR-1337). Its first rows are kept, then a line
    /// that counts what is left out, then its last line — a view's own footer.
    pub(crate) fn draw(&mut self, out: &mut impl Write, lines: &[String]) -> std::io::Result<()> {
        if self.painted > 0 {
            write!(out, "\x1b[{}A\x1b[2K\x1b[2G\x1b[J\x1b[1G", self.painted)?;
        }
        let end = if self.raw { "\r\n" } else { "\n" };
        let room = self
            .height
            .map_or(usize::MAX, |rows| rows.saturating_sub(1).max(1));
        let cut = lines.len() > room;
        let head = if cut {
            room.saturating_sub(2)
        } else {
            lines.len()
        };
        for line in &lines[..head] {
            write!(out, "{line}{end}")?;
        }
        let mut shown = head;
        if cut {
            if room >= 2 {
                let more = lines.len() - head - 1;
                write!(
                    out,
                    "{} {more} more rows{end}",
                    ono_render::TRUNCATION_MARKER
                )?;
                shown += 1;
            }
            if let Some(last) = lines.last() {
                write!(out, "{last}{end}")?;
                shown += 1;
            }
        }
        out.flush()?;
        self.painted = shown;
        Ok(())
    }
}

/// How many rows a live table shows at a terminal `height` rows tall: what is left once the line
/// that started it, the table's header, its preview note and the line the cursor waits on have
/// theirs. The region never takes the whole screen, so the line that started it stays in sight
/// and no frame is drawn from the screen's first row — a multiplexer that scrolls a screen cleared
/// from its home position into its history would keep every frame (v0.7 §9.5, §47 "Height";
/// ADR-1278).
pub(crate) const fn rows_for(height: usize) -> usize {
    let rows = height.saturating_sub(4);
    if rows == 0 { 1 } else { rows }
}

/// Drains `stream` into an in-place table until the stream ends or is cancelled.
///
/// Each event either replaces one row (`snapshot`, `added`, `changed` — by the identity of the
/// object it carries) or removes one (`removed`). Failures are collected and returned when the
/// stream ends, for the caller to report below the last frame, so none is written into the
/// table while it is repainted.
pub async fn show(
    stream: ValueStream,
    width: usize,
    height: usize,
    theme: &Theme,
) -> Vec<ErrorValue> {
    // In the Deck the stream is drained into a feed the primary view binds, rather than painted
    // here (v0.9 §4.2, ADR-1471).
    #[cfg(feature = "deck")]
    if let Some(feed) = crate::deck::output::foreground_feed() {
        return crate::deck::feed::drain(feed, stream).await;
    }
    // A Deck that could not take the stream still holds the terminal: it is read to its end, as
    // the view would have read it, and nothing is painted over the Deck (v0.9 §30.1).
    #[cfg(feature = "deck")]
    if crate::deck::output::active() {
        return crate::deck::feed::drain(
            std::sync::Arc::new(crate::deck::feed::Feed::for_foreground(None)),
            stream,
        )
        .await;
    }
    let mut stream = stream;
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut region = Region {
        painted: 0,
        raw: false,
        height: Some(height),
    };
    let mut dirty = false;
    let renderer = Renderer::new();
    let row_limit = rows_for(height);
    let layout = Layout::new(width).max_rows(row_limit);

    // The frame deadline is fixed, not restarted per event: a stream busier than the frame rate
    // must still paint — otherwise the fastest watches would be the ones showing nothing.
    let mut next_frame = tokio::time::Instant::now() + FRAME;
    loop {
        let event = tokio::select! {
            event = stream.recv() => event,
            () = tokio::time::sleep_until(next_frame) => {
                if dirty {
                    repaint(&layout, &renderer, theme, &rows, &mut region);
                    dirty = false;
                }
                next_frame = tokio::time::Instant::now() + FRAME;
                continue;
            }
        };
        let Some(event) = event else {
            break;
        };
        match event {
            StreamEvent::Value(value) => {
                if absorb(&mut rows, &value, row_limit) {
                    dirty = true;
                }
            }
            StreamEvent::Failure(error) => failures.push(error),
        }
    }

    if dirty {
        repaint(&layout, &renderer, theme, &rows, &mut region);
    }
    failures
}

/// Drains `stream` at a terminal whose output may not be repainted (`--plain`, `TERM=dumb`, an
/// unnamed terminal): the same frames as [`show`], appended below one another instead of drawn
/// over each other (v0.7 §4.8, §5.6; ADR-1166).
///
/// A frame holds what changed since the one before: the rows added or changed, as a plain table
/// with its header, and a line `removed <identity>` for each row that left. The frame rule is
/// [`show`]'s — at most one per interval, none when nothing changed — and a value without an
/// identity, a journal line, is a row of the frame it arrived in. No cursor movement, no region
/// clear; the scrollback is the stream's history.
pub async fn append(stream: ValueStream, width: usize, theme: &Theme) -> Vec<ErrorValue> {
    let mut stream = stream;
    // The state each object was last shown in, so an event repeating it is not a change.
    let mut shown: BTreeMap<String, Value> = BTreeMap::new();
    let mut frame = Frame::default();
    let mut failures = Vec::new();
    let renderer = Renderer::new();
    let layout = Layout::new(width);

    let mut next_frame = tokio::time::Instant::now() + FRAME;
    loop {
        let event = tokio::select! {
            event = stream.recv() => event,
            () = tokio::time::sleep_until(next_frame) => {
                frame.write(&layout, &renderer, theme);
                next_frame = tokio::time::Instant::now() + FRAME;
                continue;
            }
        };
        let Some(event) = event else {
            break;
        };
        match event {
            StreamEvent::Value(value) => frame.absorb(&mut shown, value),
            StreamEvent::Failure(error) => failures.push(error),
        }
    }
    frame.write(&layout, &renderer, theme);
    failures
}

/// What changed since the last appended frame.
#[derive(Default)]
pub(crate) struct Frame {
    /// Added or changed rows, by object identity; a value without one gets a key of its own.
    rows: BTreeMap<String, Value>,
    /// The identities of rows that left, in the order they left.
    removed: Vec<String>,
    /// How many values without an identity arrived, which keys each one apart.
    unkeyed: usize,
}

impl Frame {
    fn absorb(&mut self, shown: &mut BTreeMap<String, Value>, value: Value) {
        let Ok(record) = value.as_record() else {
            return;
        };
        let carried = record
            .schema()
            .fields()
            .iter()
            .filter_map(|field| record.get(field.name()))
            .find(|inner| inner.as_record().is_ok())
            .cloned();
        let Some(object) = carried else {
            // A plain record — a journal entry — is a row of this frame, never compared.
            self.unkeyed += 1;
            self.rows
                .insert(format!("~{:020}", self.unkeyed), value.clone());
            return;
        };
        let key = object
            .as_record()
            .map(|inner| inner.identity().to_string())
            .unwrap_or_default();
        let kind = record
            .get("kind")
            .and_then(|kind| kind.as_str().ok())
            .unwrap_or("snapshot");
        if kind == "removed" {
            if shown.remove(&key).is_some() {
                self.rows.remove(&key);
                self.removed.push(key);
            }
        } else if shown.get(&key) != Some(&object) {
            shown.insert(key.clone(), object.clone());
            self.rows.insert(key, object);
        }
    }

    /// Takes in a table's state as a whole — a foregrounded job's rows by identity — against the
    /// state last `shown`: a row new or different since is a row of this frame, a row gone since
    /// is one `removed` line (ADR-1166, ADR-1188).
    pub(crate) fn compare(
        &mut self,
        shown: &mut BTreeMap<String, Value>,
        now: &BTreeMap<String, Value>,
    ) {
        for (key, value) in now {
            if shown.get(key) != Some(value) {
                shown.insert(key.clone(), value.clone());
                self.rows.insert(key.clone(), value.clone());
            }
        }
        let gone: Vec<String> = shown
            .keys()
            .filter(|key| !now.contains_key(*key))
            .cloned()
            .collect();
        for key in gone {
            shown.remove(&key);
            self.rows.remove(&key);
            self.removed.push(key);
        }
    }

    /// Writes the frame below the last one and empties it; nothing when nothing changed.
    pub(crate) fn write(&mut self, layout: &Layout, renderer: &Renderer, theme: &Theme) {
        if self.rows.is_empty() && self.removed.is_empty() {
            return;
        }
        let values: Vec<Value> = std::mem::take(&mut self.rows).into_values().collect();
        let mut out = std::io::stdout().lock();
        if !values.is_empty() {
            for line in layout.render_view_styled(
                renderer,
                &values,
                View::Table,
                theme,
                crate::terminal::profile().stdout(),
            ) {
                let _ = writeln!(out, "{line}");
            }
        }
        for identity in std::mem::take(&mut self.removed) {
            let _ = writeln!(out, "removed {}", ono_render::sanitise(&identity));
        }
        let _ = out.flush();
    }
}

/// Absorbs one value into the table model: an event as [`apply`] does, and a plain record —
/// a journal entry streaming from `journalctl -f` (spec v0.3 §1.37) — as a row of its own,
/// keyed by its identity, so a live stream of objects is a growing table (ADR-0059).
///
/// The model keeps only the newest `limit` such rows — a tail, as a log is read — so the
/// screen shows what just happened and a follower that never ends holds nothing it cannot show.
fn absorb(rows: &mut BTreeMap<String, Value>, value: &Value, limit: usize) -> bool {
    if apply(rows, value) {
        return true;
    }
    let Ok(record) = value.as_record() else {
        return false;
    };
    if is_event(value) {
        return false;
    }
    // Keyed by arrival, so the rows stay in the order they came and the oldest is the one a full
    // tail lets go: one more than the newest row's position, whatever the tail holds now
    // (FINAL-COD S4).
    let next = rows
        .keys()
        .next_back()
        .and_then(|key| key.split_once(':'))
        .and_then(|(position, _)| position.parse::<u64>().ok())
        .map_or(0, |position| position + 1);
    let key = format!("{next:020}:{}", record.identity());
    let changed = rows.insert(key, value.clone()) != Some(value.clone());
    while rows.len() > limit {
        let Some(oldest) = rows.keys().next().cloned() else {
            break;
        };
        rows.remove(&oldest);
    }
    changed
}

/// What a background job's drain tells whoever presents its live state (v0.9 §4.2; ADR-1471): a
/// passive observer of what the job's own fold already does. The evaluator reports to it and
/// never learns who listens, what is shown, or how it is followed or painted (v0.9 §5.2, §5.3).
#[cfg(feature = "deck")]
pub(crate) trait Watcher: Send + Sync + std::fmt::Debug {
    /// The job reached its live drain.
    fn reached_live(&self);
    /// The job folded `event` into its rows, changing them.
    fn applied_event(&self, event: &Value);
    /// The job kept `value`, a value with no row of its own.
    fn appended(&self, value: &Value);
    /// The job's live drain is over — its stream ended, failed or was cancelled — now.
    fn drained(&self);
}

/// The watcher of the job whose rows are `model`, if its live state is presented.
#[cfg(feature = "deck")]
pub(crate) fn watcher_of(model: &crate::session::LiveModel) -> Option<std::sync::Arc<dyn Watcher>> {
    crate::deck::feed::of(model).map(|feed| feed as std::sync::Arc<dyn Watcher>)
}

/// A background job is being spawned over `model` and its own handles (ADR-0958): where its live
/// state is presented, the presentation gets a view of them, and nothing else changes.
#[cfg(feature = "deck")]
pub(crate) fn job_spawned(
    model: &crate::session::LiveModel,
    link: Option<String>,
    status: &std::sync::Arc<std::sync::Mutex<Option<ono_core::ExitStatus>>>,
    failures: &std::sync::Arc<std::sync::Mutex<Vec<ErrorValue>>>,
    cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    crate::deck::feed::spawned(
        model,
        link,
        crate::deck::feed::JobHandles {
            status: std::sync::Arc::clone(status),
            failures: std::sync::Arc::clone(failures),
            cancel: std::sync::Arc::clone(cancel),
        },
    );
}

/// A live stream of the running command starts on `link` (`None`: this machine) — what a view of
/// it names as its source, also after the same line entered a link (v0.9 §20.3).
#[cfg(feature = "deck")]
pub(crate) fn stream_starts_on(link: Option<String>) {
    crate::deck::output::set_origin(link);
}

/// Whether `value` is an event record — of a `*-event` schema — rather than an object or a
/// projection, which a job keeps as values rather than folding into its table (ADR-0958).
pub(crate) fn is_event_record(value: &Value) -> bool {
    value
        .as_record()
        .is_ok_and(|record| record.schema_id().name().ends_with("-event"))
}

/// Whether a record is an event carrying an object, rather than an object itself.
fn is_event(value: &Value) -> bool {
    value.as_record().is_ok_and(|record| {
        record
            .schema()
            .fields()
            .iter()
            .filter_map(|field| record.get(field.name()))
            .any(|inner| inner.as_record().is_ok())
    })
}

/// Applies one event to the table model, answering whether anything changed.
///
/// Answers `false` for a value that is not an event at all, which is how a caller folding a
/// mixed stream tells events from ordinary values.
pub(crate) fn apply(rows: &mut BTreeMap<String, Value>, event: &Value) -> bool {
    let Ok(record) = event.as_record() else {
        return false;
    };
    let kind = record
        .get("kind")
        .and_then(|kind| kind.as_str().ok())
        .unwrap_or("snapshot");

    // The object the event carries is its first record-valued field, whatever the target calls
    // it — `process` on ono.process-event/1, `service` on a service event.
    let object = record
        .schema()
        .fields()
        .iter()
        .filter_map(|field| record.get(field.name()))
        .find_map(|value| value.as_record().ok().map(|_| value.clone()));
    let Some(object) = object else {
        return false;
    };
    let key = object
        .as_record()
        .map(|inner| inner.identity().to_string())
        .unwrap_or_default();

    match kind {
        "removed" => rows.remove(&key).is_some(),
        // Spec §4.4: a tick that changed nothing repaints nothing. An event carrying the same
        // state as the row already shows is applied, but it is not a change.
        _ => rows.insert(key, object.clone()) != Some(object),
    }
}

/// Repaints the table over the previous frame.
fn repaint(
    layout: &Layout,
    renderer: &Renderer,
    theme: &Theme,
    rows: &BTreeMap<String, Value>,
    region: &mut Region,
) {
    let values: Vec<Value> = rows.values().cloned().collect();
    let lines = layout.render_view_styled(
        renderer,
        &values,
        View::Table,
        theme,
        crate::terminal::profile().stdout(),
    );
    let _ = region.draw(&mut std::io::stdout().lock(), &lines);
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    fn event(kind: &str, pid: i128, name: &str) -> Value {
        let schemas = ono_value::builtin_schemas();
        let process_schema = schemas
            .get(&"ono.process/1".parse().expect("a schema id"))
            .expect("the process schema");
        let event_schema = schemas
            .get(&"ono.process-event/1".parse().expect("a schema id"))
            .expect("the event schema");
        let provenance = ono_value::Provenance::local("test", process_schema.id().clone());
        let process = ono_value::RecordValue::builder(process_schema, provenance.clone())
            .set("pid", Value::Int(pid))
            .and_then(|builder| builder.set("name", Value::string(name)))
            .expect("a process record")
            .build();
        let record = ono_value::RecordValue::builder(event_schema, provenance)
            .set("kind", Value::string(kind))
            .and_then(|b| b.set("at", Value::Null))
            .and_then(|b| b.set("process", Value::Record(std::sync::Arc::new(process))))
            .and_then(|b| b.set("source", Value::string("poll")))
            .expect("an event record")
            .build();
        Value::Record(std::sync::Arc::new(record))
    }

    fn process(pid: i128) -> Value {
        let schemas = ono_value::builtin_schemas();
        let schema = schemas
            .get(&"ono.process/1".parse().expect("a schema id"))
            .expect("the process schema");
        let provenance = ono_value::Provenance::local("test", schema.id().clone());
        let record = ono_value::RecordValue::builder(schema, provenance)
            .set("pid", Value::Int(pid))
            .expect("a process record")
            .build();
        Value::Record(std::sync::Arc::new(record))
    }

    #[test]
    fn should_keep_the_newest_records_of_a_full_tail_in_the_order_they_arrived() {
        // FINAL-COD S4: once the tail held its limit, every new record got the same position in
        // its key, so the rows sorted by identity and the eviction took the smallest identity —
        // `100` before `12` — not the oldest row: the newest entry was the one dropped.
        let mut rows = BTreeMap::new();
        for pid in [9, 10, 11, 12, 13, 14, 100] {
            absorb(&mut rows, &process(pid), 3);
        }
        let shown: Vec<i128> = rows
            .values()
            .map(|value| {
                value
                    .as_record()
                    .ok()
                    .and_then(|record| record.get("pid").cloned())
                    .and_then(|pid| match pid {
                        Value::Int(pid) => Some(pid),
                        _ => None,
                    })
                    .expect("a pid")
            })
            .collect();
        assert_eq!(shown, vec![13, 14, 100], "the newest three, oldest first");
    }

    #[test]
    fn should_report_no_change_when_an_event_repeats_the_shown_state() {
        // Spec §4.4: a tick that changed nothing repaints nothing.
        let mut rows = BTreeMap::new();
        assert!(apply(&mut rows, &event("snapshot", 1, "systemd")));
        assert!(
            !apply(&mut rows, &event("snapshot", 1, "systemd")),
            "the same state again is not a change"
        );
        assert!(
            apply(&mut rows, &event("changed", 1, "systemd-renamed")),
            "a different state is"
        );
        assert!(apply(&mut rows, &event("removed", 1, "systemd-renamed")));
        assert!(!apply(&mut rows, &event("removed", 1, "systemd-renamed")));
    }
}
