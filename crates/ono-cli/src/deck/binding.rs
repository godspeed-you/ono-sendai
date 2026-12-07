//! A Deck view bound to an execution's feed (v0.9 §4.2–§4.6, §7, §8, §10, §14; ADR-1471 …
//! ADR-1474).
//!
//! The binding is presentation state of the Deck's host thread and nothing else (§0.7): which
//! execution it shows (a job number, or the foreground command), whether it follows the latest
//! content or the person is browsing, the anchor and the selected identity, and what it last drew.
//! The rows and the records are the execution's (its feed, ADR-1471): the binding formats only the
//! rows it shows (§7.10), keeps no earlier version of a row (§17.1, §22.3), and asks nobody for
//! anything — it starts no provider call, runs nothing and is never serialised (§4.2, §5).

use std::sync::{Arc, PoisonError};
use std::time::SystemTime;

use ono_render::{Layout, Presentation, Renderer, Theme, View};
use ono_value::Value;

use super::feed::{Ending, Feed};
use super::retention::{Limits, Record};

/// Which execution a binding shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Execution {
    /// A background job, by its number.
    Job(u32),
    /// The foreground command the shell is running, by its Deck generation; `job` when it is a
    /// job brought to the foreground with `fg`.
    Foreground {
        /// The command's generation (ADR-1455 decision 7).
        generation: u64,
        /// The job `fg` brought forward, if it is one.
        job: Option<u32>,
    },
}

/// Whether the view tracks the latest content or the person reads older content (§4.3, §10.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Follow {
    /// The viewport tracks the newest display position.
    Following,
    /// The viewport is anchored away from it while updates go on.
    Browsing {
        /// The feed's update count when browsing began: what "+N updates" counts from (§4.6).
        since: u64,
        /// What the viewport is anchored on (§4.4).
        anchor: Anchor,
    },
}

/// A view cursor (§4.4): a stable identity, never a row number (§42.18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// The object identity of the first row shown in a state table.
    Row(String),
    /// The sequence of the first record shown in an append view.
    Record(u64),
}

/// What a frame of the view needs from the host.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// Columns.
    pub width: usize,
    /// Rows.
    pub height: usize,
    /// Whether the view has the keyboard.
    pub focused: bool,
    /// Whether Unicode may be drawn.
    pub unicode: bool,
    /// The presentation of the host's own text.
    pub presentation: Presentation,
    /// The theme.
    pub theme: &'a Theme,
    /// Whether this is a live frame the schedule let through — one that may take in what changed
    /// in the execution's rows and order them again. A frame drawn for a key is not: it draws the
    /// order the last live frame built, because typing outranks repainting (§12.4).
    pub live: bool,
}

/// How a live view's rows are counted and shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Rows by identity (§6.4 state projection).
    State,
    /// Records in order (§6.4 append projection).
    Append,
}

/// A Deck view of one execution.
#[derive(Debug)]
pub struct Binding {
    id: u64,
    feed: Arc<Feed>,
    execution: Execution,
    command: String,
    follow: Follow,
    /// The identity of the selected row of a state table (§7.7, §24.2).
    selected: Option<String>,
    /// What the view says once about its selection or its history.
    note: Option<String>,
    /// Whether records went by before this view was bound (§11.7).
    missed: bool,
    /// When the view first saw that its execution ended.
    ended_at: Option<SystemTime>,
    /// How many rows the last frame's body showed: what a page is.
    page: usize,
    /// Frames drawn, for the diagnostics of §33.4.
    pub(super) frames: u64,
    /// Rows and records formatted, for the proof that only those shown are (§7.10).
    pub(super) formatted: u64,
    /// How often the display order was built — never on a key or a key's frame (§12.4).
    pub(super) ordered: u64,
    /// The display order of a state table (§7.6).
    order: Order,
    /// Where the first row shown stood last: where the view stays when its anchor leaves.
    last_top: usize,
    /// Where a selected row stood when its object left: the next Up or Down moves from there
    /// to a neighbour, not to the first row (§7.7).
    vacated: Option<usize>,
    /// The identities whose rows drew widest, and the width they were drawn at: drawn with the
    /// rows shown, so the columns keep their widths while the view scrolls (§17.5).
    widest: (Vec<String>, usize),
}

/// How many rows hold a table's column widths while it scrolls: at most one a field.
const WIDTH_SAMPLES: usize = 16;

/// How often at most a table sorted by a changing field is reordered (§7.6).
const REORDER_AT_MOST: std::time::Duration = std::time::Duration::from_secs(1);

/// The display order of a state table: identities, in the order shown, and each one's place.
/// Presentation metadata proportional to the rows (§22.3), rebuilt — never versioned.
#[derive(Debug, Default)]
struct Order {
    keys: Vec<String>,
    index: std::collections::HashMap<String, usize>,
    /// The field rows are sorted by, or `None` for the object's identity.
    sort: Option<String>,
    /// When the order was built.
    built: Option<std::time::Instant>,
    /// The feed's membership count it was built at (`Feed::membership`).
    membership: u64,
}

/// What a row is ordered by: `field`'s value, or the object's first identity field.
fn order_key(value: &Value, field: Option<&str>) -> Value {
    let Ok(record) = value.as_record() else {
        return Value::Null;
    };
    let name = match field {
        Some(field) => Some(field.to_owned()),
        None => record
            .schema()
            .identity()
            .first()
            .map(|name| name.to_string()),
    };
    name.and_then(|name| record.get(&name).cloned())
        .unwrap_or(Value::Null)
}

/// Binding ids, process-wide: a late message for an id the host no longer holds is dropped
/// (§30.5, §30.6).
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Binding {
    /// Binds a view to `feed`, its display buffer bounded by `limits` (§22).
    #[must_use]
    pub fn new(feed: Arc<Feed>, execution: Execution, command: &str, limits: Limits) -> Self {
        let missed = feed.bind(limits);
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ono_core::trace::event(
            "live.bind",
            &[
                ("binding", ono_core::trace::Field::Count(id)),
                (
                    "job",
                    match execution {
                        Execution::Job(number)
                        | Execution::Foreground {
                            job: Some(number), ..
                        } => ono_core::trace::Field::Count(u64::from(number)),
                        Execution::Foreground { .. } => ono_core::trace::Field::Absent,
                    },
                ),
                ("missed", ono_core::trace::Field::Flag(missed)),
            ],
        );
        Self {
            id,
            feed,
            execution,
            command: command.trim().to_owned(),
            follow: Follow::Following,
            selected: None,
            note: None,
            missed,
            ended_at: None,
            page: 10,
            frames: 0,
            formatted: 0,
            order: Order::default(),
            ordered: 0,
            last_top: 0,
            vacated: None,
            widest: (Vec::new(), 0),
        }
    }

    /// The binding's id.
    #[must_use]
    #[cfg(test)]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// The execution it shows.
    #[must_use]
    pub const fn execution(&self) -> Execution {
        self.execution
    }

    /// The feed it reads.
    #[must_use]
    pub fn feed(&self) -> &Arc<Feed> {
        &self.feed
    }

    /// Whether it follows the latest content.
    #[must_use]
    pub fn following(&self) -> bool {
        self.follow == Follow::Following
    }

    /// The identity of the selected row.
    #[must_use]
    #[cfg(test)]
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The command it shows, as typed.
    #[must_use]
    #[cfg(test)]
    pub fn command(&self) -> &str {
        &self.command
    }

    fn shape(&self) -> Shape {
        let rows = self
            .feed
            .rows()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        // An execution that delivers records is an append view even while the view holds none —
        // after a reopen, say (§6.4, §11.7).
        if rows > 0 || !self.feed.appends() {
            Shape::State
        } else {
            Shape::Append
        }
    }

    /// Updates since browsing began, or `None` while following (§4.6).
    #[must_use]
    pub fn unseen(&self) -> Option<u64> {
        match &self.follow {
            Follow::Following => None,
            Follow::Browsing { since, .. } => Some(self.feed.updates().saturating_sub(*since)),
        }
    }

    /// Returns to the latest content (§8.5, `view.follow-latest`): the viewport moves; nothing is
    /// run, asked or changed anywhere else (§15.6).
    pub fn follow_latest(&mut self) {
        if !self.following() {
            ono_core::trace::event(
                "live.follow",
                &[("binding", ono_core::trace::Field::Count(self.id))],
            );
        }
        self.follow = Follow::Following;
        self.feed.touch();
    }

    fn browse(&mut self, anchor: Anchor) {
        let since = match &self.follow {
            Follow::Browsing { since, .. } => *since,
            Follow::Following => {
                ono_core::trace::event(
                    "live.browse",
                    &[("binding", ono_core::trace::Field::Count(self.id))],
                );
                self.feed.updates()
            }
        };
        self.follow = Follow::Browsing { since, anchor };
        self.feed.touch();
    }

    /// Takes in what changed in the execution since the last frame: a selected object that left
    /// is no longer selected, whatever takes its place on the screen (§7.7, §24.3, §24.4).
    fn absorb_changes(&mut self) {
        let changes = self.feed.take_changes();
        if let Some(selected) = &self.selected {
            let present = self
                .feed
                .rows()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(selected);
            if changes.overflowed || changes.removed.contains(selected) || !present {
                self.vacated = self.order.index.get(selected).copied();
                self.note = Some(format!(
                    "The selected row is gone: {} ended. Nothing is selected.",
                    ono_render::truncate(&ono_render::sanitise(selected), 40)
                ));
                self.selected = None;
            }
        }
        if self.ended_at.is_none() && self.feed.ending().is_some() {
            // When it ended, as the execution recorded it — not when this view looked (§14.9).
            self.ended_at = Some(self.feed.ended_at().unwrap_or_else(SystemTime::now));
        }
    }

    /// A key the view may take while it has the focus; answers whether it took it.
    pub fn key(&mut self, code: ono_editor::KeyCode) -> bool {
        use ono_editor::KeyCode;
        let page = self.page.max(1);
        match self.shape() {
            Shape::State => {
                if code == KeyCode::Char('s') {
                    self.next_sort();
                    return true;
                }
                if code == KeyCode::End {
                    self.follow_latest();
                    return true;
                }
                // What changed since the last frame is taken in before the key moves: a selected
                // row that left meanwhile is a place to move from, not a row to find (§7.7).
                self.absorb_changes();
                // A key moves over the order the last live frame built (§12.4).
                self.refresh_order(false);
                let count = self.order.keys.len();
                if count == 0 {
                    return false;
                }
                let at = self
                    .selected
                    .as_ref()
                    .and_then(|key| self.order.index.get(key).copied());
                let vacated = self.vacated.take();
                let position = match (code, at) {
                    (KeyCode::Home, _) => 0,
                    // The row that now stands where the one that left stood is the one after it.
                    (KeyCode::Down, None) => vacated.map_or(0, |at| at.min(count - 1)),
                    (KeyCode::Down, Some(at)) => (at + 1).min(count - 1),
                    (KeyCode::Up, None) => vacated.map_or(0, |at| at.saturating_sub(1)),
                    (KeyCode::Up, Some(at)) => at.saturating_sub(1),
                    (KeyCode::PageDown, at) => (at.unwrap_or(0) + page).min(count - 1),
                    (KeyCode::PageUp, at) => at.unwrap_or(0).saturating_sub(page),
                    _ => return false,
                };
                // The order is the last live frame's: a row that left since is still in it, and a
                // key passes over it in its own direction to a row that is there.
                let downward = !matches!(code, KeyCode::Up | KeyCode::PageUp);
                let landed = {
                    let rows = self
                        .feed
                        .rows()
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    let mut at = position;
                    loop {
                        if self
                            .order
                            .keys
                            .get(at)
                            .is_some_and(|key| rows.contains_key(key))
                        {
                            break Some(at);
                        }
                        if downward && at + 1 < count {
                            at += 1;
                        } else if !downward && at > 0 {
                            at -= 1;
                        } else {
                            break None;
                        }
                    }
                };
                let Some(position) = landed else {
                    return true;
                };
                let top = self.top_position();
                self.note = None;
                self.selected = self.order.keys.get(position).cloned();
                // The viewport moves only when the selection leaves it; leaving the top of the
                // table is browsing (§8.3, §10.6).
                if position < top || position >= top + page {
                    let first = if position < top {
                        position
                    } else {
                        position + 1 - page
                    };
                    if first == 0 {
                        self.follow = Follow::Following;
                    } else if let Some(key) = self.order.keys.get(first).cloned() {
                        self.browse(Anchor::Row(key));
                    }
                }
                self.feed.touch();
                true
            }
            Shape::Append => {
                let Some((oldest, newest)) = self.feed.with_retained(|retained| {
                    (
                        retained.oldest().map(|record| record.sequence),
                        retained.newest().map(|record| record.sequence),
                    )
                }) else {
                    return false;
                };
                let (Some(oldest), Some(newest)) = (oldest, newest) else {
                    return false;
                };
                let room = u64::try_from(page).unwrap_or(1);
                let latest_top = newest.saturating_sub(room - 1).max(oldest);
                let top = match &self.follow {
                    Follow::Browsing {
                        anchor: Anchor::Record(top),
                        ..
                    } => (*top).max(oldest),
                    _ => latest_top,
                };
                let wanted = match code {
                    KeyCode::Up => top.saturating_sub(1).max(oldest),
                    KeyCode::Down => top + 1,
                    KeyCode::PageUp => top.saturating_sub(room).max(oldest),
                    KeyCode::PageDown => top + room,
                    KeyCode::Home => oldest,
                    KeyCode::End => {
                        self.follow_latest();
                        return true;
                    }
                    _ => return false,
                };
                if wanted >= latest_top {
                    self.follow_latest();
                } else {
                    self.browse(Anchor::Record(wanted));
                }
                true
            }
        }
    }

    /// Where the first row shown stands in the order: the anchor's place while browsing (or,
    /// when the anchor left, the place it last had), the top while following.
    fn top_position(&mut self) -> usize {
        let count = self.order.keys.len();
        let top = match &self.follow {
            Follow::Browsing {
                anchor: Anchor::Row(key),
                ..
            } => self.order.index.get(key).copied().unwrap_or(self.last_top),
            _ => 0,
        };
        let top = top.min(count.saturating_sub(1));
        self.last_top = top;
        top
    }

    /// Lets the next frame reorder at once, as a second's wait would.
    #[cfg(test)]
    pub fn force_reorder_for_test(&mut self) {
        self.order.built = None;
    }

    /// The next order of §7.6: the object's identity, then each field of its schema in turn.
    fn next_sort(&mut self) {
        let fields: Vec<String> = self
            .feed
            .rows()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .next()
            .and_then(|value| {
                value.as_record().ok().map(|record| {
                    record
                        .schema()
                        .fields()
                        .iter()
                        .map(|field| field.name().to_owned())
                        .collect()
                })
            })
            .unwrap_or_default();
        self.order.sort = match &self.order.sort {
            None => fields.first().cloned(),
            Some(current) => fields
                .iter()
                .position(|field| field == current)
                .and_then(|at| fields.get(at + 1).cloned()),
        };
        self.order.built = None;
        self.feed.touch();
    }

    /// Builds the display order again when the rows' membership changed — an identity joined or
    /// left, also when as many joined as left (§7.4) — when the order is new, or, sorted by a
    /// field whose values change, at most once a second, so rows do not jump on every update
    /// (§7.6). Ties are broken by identity: the same rows give the same order. A frame or a key
    /// without a change in membership builds nothing (§12.4, §29.8).
    fn refresh_order(&mut self, may_reorder: bool) {
        let now = std::time::Instant::now();
        // Read before the rows: a change that lands in between is seen again at the next look.
        let membership = self.feed.membership();
        let rows = self
            .feed
            .rows()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let stale = self.order.built.is_none()
            || may_reorder
                && (membership != self.order.membership
                    || self.order.sort.is_some()
                        && self
                            .order
                            .built
                            .is_some_and(|built| now.duration_since(built) >= REORDER_AT_MOST));
        if !stale {
            return;
        }
        let field = self.order.sort.clone();
        let mut keyed: Vec<(Value, &String)> = rows
            .iter()
            .map(|(identity, value)| (order_key(value, field.as_deref()), identity))
            .collect();
        let descending = field.is_some();
        keyed.sort_by(|(one, first), (two, second)| {
            let by_value = match (one, two) {
                (Value::Null, Value::Null) => std::cmp::Ordering::Equal,
                (Value::Null, _) => std::cmp::Ordering::Greater,
                (_, Value::Null) => std::cmp::Ordering::Less,
                _ => {
                    let order = one.compare_to(two).unwrap_or(std::cmp::Ordering::Equal);
                    if descending
                        && matches!(
                            one,
                            Value::Int(_)
                                | Value::Float(_)
                                | Value::ByteSize(_)
                                | Value::Duration(_)
                        )
                    {
                        order.reverse()
                    } else {
                        order
                    }
                }
            };
            by_value.then_with(|| first.cmp(second))
        });
        self.order.keys = keyed
            .into_iter()
            .map(|(_, identity)| identity.clone())
            .collect();
        drop(rows);
        self.order.index = self
            .order
            .keys
            .iter()
            .enumerate()
            .map(|(at, key)| (key.clone(), at))
            .collect();
        self.order.built = Some(now);
        self.order.membership = membership;
        self.ordered = self.ordered.saturating_add(1);
    }

    /// The value of the selected row, for its details — through the history policy, as every
    /// value the view hands on or keeps (§16.8, §28.4; ADR-1473).
    #[must_use]
    pub fn selected_value(&self) -> Option<Value> {
        let selected = self.selected.as_ref()?;
        let value = self
            .feed
            .rows()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(selected)
            .cloned()?;
        Some(super::retention::redacted(&value))
    }

    /// Whether the execution ended since the view last looked: its state word changes (§14.6).
    pub fn ended_now(&mut self) -> bool {
        if self.ended_at.is_none() && self.feed.ending().is_some() {
            // When it ended, as the execution recorded it — not when this view looked (§14.9).
            self.ended_at = Some(self.feed.ended_at().unwrap_or_else(SystemTime::now));
            return true;
        }
        false
    }

    /// What the provenance view says about the live view (§8.6 of v0.8; v0.9 §22.5, §33.2):
    /// where it comes from, how it is live, what the view retains and how much it let go — counts
    /// and limits, never a row's values (§33.3).
    #[must_use]
    pub fn provenance(&self) -> Vec<String> {
        let mut lines = vec![
            format!("Live view of `{}`", ono_render::sanitise(&self.command)),
            self.source_line(),
            if self.feed.ending().is_none() {
                "Live: the execution's own state, updated as it delivers values. Browsing never pauses it; replacing or closing this view never stops it."
            } else {
                "No longer live: the execution's last state, as it was when it ended. Nothing updates it."
            }
            .to_owned(),
            format!("Updates applied: {}", self.feed.updates()),
        ];
        let rows = self
            .feed
            .rows()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        if rows > 0 {
            lines.push(format!(
                "Rows: {rows}, one current state each; no earlier versions are kept."
            ));
        }
        if let Some((kept, bytes, limits, evicted, oldest)) = self.feed.with_retained(|retained| {
            (
                retained.len(),
                retained.bytes(),
                retained.limits(),
                retained.evicted(),
                retained.oldest().map(|record| record.at),
            )
        }) {
            lines.push(format!(
                "Display history: {kept} of {} records · {} of {} (deck.live.max_records, deck.live.max_bytes)",
                limits.records,
                mib(bytes),
                mib(limits.bytes)
            ));
            if let Some(oldest) = oldest {
                lines.push(format!("Oldest record kept: {}", clock(Some(oldest))));
            }
            lines.push(format!(
                "Let go by this view: {evicted} — view truncation, not a gap in the source"
            ));
        }
        lines.push(format!("Frames drawn of this view: {}", self.frames));
        lines
    }

    /// The state word of §10.7, derived from the execution, never from the view (§14.6–§14.8).
    #[must_use]
    pub fn state(&self) -> String {
        match self.feed.ending() {
            Some(Ending::Ended) => format!("ENDED {}", clock(self.ended_at)),
            Some(Ending::Cancelled) => format!("CANCELLED {}", clock(self.ended_at)),
            // A lost link is not an ending: what the source did after it is unknown (§14.9,
            // §44.4, §42.16; ADR-1476).
            Some(Ending::LinkLost) => format!(
                "LINK LOST {} · continuity after that unknown",
                clock(self.ended_at)
            ),
            Some(Ending::Failed { status, reason }) => match reason {
                Some(reason) => format!(
                    "FAILED (exit {status}): {}",
                    ono_render::truncate(&ono_render::sanitise(&reason), 60)
                ),
                None => format!("FAILED (exit {status})"),
            },
            None => match self.unseen() {
                Some(unseen) => format!("BROWSING · +{unseen} updates · End: latest"),
                None => "LIVE".to_owned(),
            },
        }
    }

    /// The view's lines for `frame`: two header lines of facts, then the body (§10.7, §14.3).
    pub fn lines(&mut self, frame: Frame<'_>) -> Vec<String> {
        self.frames = self.frames.saturating_add(1);
        self.absorb_changes();
        let focus_mark = if frame.focused { " [focus]" } else { "" };
        let mut out = vec![
            ono_render::truncate(
                // The state first: a long command is cut, never the word that says whether the view
                // is current (§10.7, §27.2).
                &format!(
                    "Live view{focus_mark} · {} · {}",
                    self.state(),
                    ono_render::sanitise(&self.command)
                ),
                frame.width,
            ),
            ono_render::truncate(&self.source_line(), frame.width),
        ];
        if let Some(note) = &self.note {
            out.push(ono_render::truncate(note, frame.width));
        }
        let room = frame.height.saturating_sub(out.len()).max(1);
        let body = match self.shape() {
            Shape::State => self.state_body(frame, room),
            Shape::Append => self.append_body(frame, room),
        };
        out.extend(body);
        out
    }

    /// The facts of the source line (§14.3, §20.2, §28.5): where the execution runs, which it is,
    /// how its values arrive and when the last one came — each only where it is known.
    fn source_line(&self) -> String {
        // A live view over a link says whether the link is up: an execution that lost its link
        // fails at once (ADR-1476), so one still running has an uninterrupted link — the only
        // continuity Ono can prove, having no reconnect (§14.9, §20.1, §20.2, §28.5).
        let source = match (self.feed.origin(), self.feed.ending()) {
            (Some(link), None) => format!("Source {} (link up)", ono_render::sanitise(link)),
            (Some(link), Some(Ending::LinkLost)) => {
                format!("Source {} (link lost)", ono_render::sanitise(link))
            }
            (Some(link), _) => format!("Source {}", ono_render::sanitise(link)),
            (None, _) => "Source local".to_owned(),
        };
        // How to stop it is said only while there is something to stop (§11.3, §14.6).
        let stop = if self.feed.ending().is_none() {
            " · Ctrl-C stops it"
        } else {
            ""
        };
        let execution = match self.execution {
            Execution::Job(number) => format!("job #{number}"),
            Execution::Foreground {
                job: Some(number), ..
            } => format!("job #{number} in the foreground{stop}"),
            Execution::Foreground { job: None, .. } => format!("foreground command{stop}"),
        };
        let mut parts = vec![source, execution];
        match self.feed.source().as_deref() {
            Some("poll") => parts.push("by polling".to_owned()),
            Some("subscription") => parts.push("by subscription".to_owned()),
            _ => {}
        }
        // The time of the last update the execution applied — never of the last frame (§14.3,
        // §42.15); an absolute time, which an idle view need not repaint (§12.8).
        parts.push(match self.feed.last_update() {
            Some(at) => format!("updated {}", clock(Some(at))),
            None => "no update yet".to_owned(),
        });
        parts.join(" · ")
    }

    /// A state table's rows: only those shown are formatted (§7.10, §29.8).
    fn state_body(&mut self, frame: Frame<'_>, room: usize) -> Vec<String> {
        let rows_room = room.saturating_sub(2).max(1);
        self.page = rows_room;
        self.refresh_order(frame.live);
        let total = self.order.keys.len();
        let top = self.top_position();
        let shown: Vec<String> = self
            .order
            .keys
            .iter()
            .skip(top)
            .take(rows_room)
            .cloned()
            .collect();
        // The widest rows of earlier frames are drawn with the ones shown and then left out, so
        // the columns keep the widths the table needed (§17.5); a new width starts them afresh.
        if self.widest.1 != frame.width {
            self.widest = (Vec::new(), frame.width);
        }
        let samples: Vec<String> = self
            .widest
            .0
            .iter()
            .filter(|key| !shown.contains(key))
            .cloned()
            .collect();
        let (present, sampled): (Vec<(String, Value)>, Vec<(String, Value)>) = {
            let rows = self
                .feed
                .rows()
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (
                shown
                    .iter()
                    .filter_map(|key| rows.get(key).map(|value| (key.clone(), value.clone())))
                    .collect(),
                samples
                    .iter()
                    .filter_map(|key| rows.get(key).map(|value| (key.clone(), value.clone())))
                    .collect(),
            )
        };
        // The mark goes on the row drawn for the selected identity, counted among the rows drawn.
        let selected_at = self
            .selected
            .as_ref()
            .and_then(|key| present.iter().position(|(shown, _)| shown == key));
        let (drawn_keys, values): (Vec<String>, Vec<Value>) = present.into_iter().unzip();
        if values.is_empty() {
            return vec![
                String::new(),
                if self.feed.ending().is_some() {
                    "No rows.".to_owned()
                } else {
                    "Waiting for the first values…".to_owned()
                },
            ];
        }
        let mut drawn_values = values.clone();
        drawn_values.extend(sampled.iter().map(|(_, value)| value.clone()));
        // What is formatted: the rows shown and at most WIDTH_SAMPLES more, whatever the table's
        // size (§7.10, §29.8).
        self.formatted = self.formatted.saturating_add(drawn_values.len() as u64);
        let lines = Layout::new(frame.width.saturating_sub(2)).render_view_styled(
            &Renderer::new(),
            &drawn_values,
            View::Table,
            frame.theme,
            frame.presentation,
        );
        // For each field, the row whose value is widest among those drawn holds that column's
        // width for the next frames.
        let mut widest: Vec<String> = Vec::new();
        let candidates: Vec<(&String, &Value)> = drawn_keys
            .iter()
            .zip(values.iter())
            .chain(sampled.iter().map(|(key, value)| (key, value)))
            .collect();
        if let Some(Ok(first)) = candidates.first().map(|(_, value)| value.as_record()) {
            for field in first.schema().fields() {
                let width_of = |value: &Value| {
                    value
                        .as_record()
                        .ok()
                        .and_then(|record| record.get(field.name()))
                        .map_or(0, |cell| ono_render::display_width(&cell.to_string()))
                };
                if let Some((key, _)) = candidates.iter().max_by(|one, two| {
                    width_of(one.1)
                        .cmp(&width_of(two.1))
                        .then_with(|| two.0.cmp(one.0))
                }) && !widest.contains(key)
                    && widest.len() < WIDTH_SAMPLES
                {
                    widest.push((*key).clone());
                }
            }
        }
        self.widest.0 = widest;
        let header = usize::from(lines.len() > drawn_values.len());
        let mut out: Vec<String> = lines
            .iter()
            .take(header)
            .map(|line| format!("  {line}"))
            .collect();
        for (offset, line) in lines.iter().skip(header).take(values.len()).enumerate() {
            let mark = if selected_at == Some(offset) {
                if frame.focused {
                    "> "
                } else if frame.unicode {
                    "› "
                } else {
                    "* "
                }
            } else {
                "  "
            };
            out.push(format!("{mark}{line}"));
        }
        let sorted = match &self.order.sort {
            Some(field) => format!("sorted by {}", ono_render::sanitise(field)),
            None => "in identity order".to_owned(),
        };
        out.push(format!(
            "  Rows {}–{} of {total} · {sorted} · s: sort",
            top + 1,
            top + values.len()
        ));
        out
    }

    /// An append view's records, oldest at the top, with the truncation landmark where older
    /// records were let go (§8.7, §15.3) and a coverage gap where the execution delivered one
    /// (§15.2): two different things, worded differently (§4.8, §42.3).
    fn append_body(&mut self, frame: Frame<'_>, room: usize) -> Vec<String> {
        self.page = room.saturating_sub(1).max(1);
        let read = self.feed.with_retained(|retained| {
            let oldest = retained.oldest().map_or(1, |record| record.sequence);
            let newest = retained.newest().map_or(0, |record| record.sequence);
            (oldest, newest, retained.evicted())
        });
        let Some((oldest, newest, evicted)) = read else {
            return Vec::new();
        };
        let span = u64::try_from(room.max(1)).unwrap_or(1);
        let latest_top = newest.saturating_sub(span - 1).max(oldest);
        let wanted = match &self.follow {
            Follow::Browsing {
                anchor: Anchor::Record(top),
                ..
            } => *top,
            _ => latest_top,
        };
        let top = wanted.max(oldest);
        let mut out = Vec::new();
        if wanted < oldest {
            // §10.5: the anchor was let go; the view says so and stands at the oldest it has.
            self.note =
                Some("The record you were reading is no longer kept by this view.".to_owned());
        }
        if top == oldest && evicted > 0 {
            out.push(truncation_landmark(evicted, frame.unicode));
        } else if top == oldest && self.missed {
            out.push(
                "--- this view starts here; earlier records of the job were not kept for display ---"
                    .to_owned(),
            );
        }
        let records = self
            .feed
            .with_retained(|retained| retained.window(top, room.saturating_sub(out.len()).max(1)))
            .unwrap_or_default();
        self.formatted = self.formatted.saturating_add(records.len() as u64);
        out.extend(record_lines(&records, frame));
        out.truncate(room);
        out
    }
}

/// `--- older records were not kept by this view ---`: view truncation, never a coverage gap
/// (§4.8, §8.7, §8.8, §15.3).
fn truncation_landmark(evicted: u64, unicode: bool) -> String {
    let rule = if unicode { "───" } else { "---" };
    format!("{rule} older records were not kept by this view ({evicted} let go) {rule}")
}

/// The lines of `records`: a coverage gap as v0.5 draws one, text as text, every other record as
/// a row of one table over the window.
fn record_lines(records: &[Record], frame: Frame<'_>) -> Vec<String> {
    let width = frame.width.saturating_sub(2);
    let tabled: Vec<Value> = records
        .iter()
        .filter_map(|record| record.value.as_ref())
        .filter(|value| value.as_record().is_ok() && !is_gap(value))
        .cloned()
        .collect();
    let table = if tabled.is_empty() {
        Vec::new()
    } else {
        Layout::new(width).render_view_styled(
            &Renderer::new(),
            &tabled,
            View::Table,
            frame.theme,
            frame.presentation,
        )
    };
    let header = usize::from(table.len() > tabled.len());
    let mut out = Vec::new();
    if header == 1 {
        out.push(format!("  {}", table[0]));
    }
    let mut row = header;
    for record in records {
        match &record.value {
            None => out.push(format!(
                "  (a record of {} bytes, too large to keep for display)",
                record.bytes
            )),
            Some(value) if is_gap(value) => out.extend(gap_lines(value, width)),
            Some(value) if value.as_record().is_ok() => {
                if let Some(line) = table.get(row) {
                    out.push(format!("  {line}"));
                }
                row += 1;
            }
            Some(Value::String(text)) => out.push(format!(
                "  {}",
                ono_render::truncate(&ono_render::sanitise(text), width)
            )),
            Some(other) => out.push(format!(
                "  {}",
                ono_render::truncate(&ono_render::sanitise(&other.to_string()), width)
            )),
        }
    }
    out
}

/// Whether `value` is a v0.5 coverage gap (`ono.temporal-gap/1`).
fn is_gap(value: &Value) -> bool {
    value
        .as_record()
        .is_ok_and(|record| record.schema_id().to_string() == "ono.temporal-gap/1")
}

/// A coverage gap in v0.5's own words (§15.1, §15.2).
fn gap_lines(gap: &Value, width: usize) -> Vec<String> {
    #[cfg(feature = "temporal")]
    {
        ono_temporal_render::coverage_gap(
            gap,
            width,
            &ono_temporal_render::RenderOptions::default(),
        )
        .into_iter()
        .map(|line| format!("  {line}"))
        .collect()
    }
    #[cfg(not(feature = "temporal"))]
    {
        let _ = (gap, width);
        vec!["  ---- coverage gap ----".to_owned()]
    }
}

/// `bytes` in MiB with one decimal.
fn mib(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "a size shown to one decimal")]
    let value = bytes as f64 / (1024.0 * 1024.0);
    format!("{value:.1} MiB")
}

impl Drop for Binding {
    fn drop(&mut self) {
        // The view goes; its display buffer goes with it, and the execution runs on (§22.6).
        self.feed.unbind();
        ono_core::trace::event(
            "live.unbind",
            &[("binding", ono_core::trace::Field::Count(self.id))],
        );
    }
}

/// `at` as the local wall clock, `HH:MM:SS`.
fn clock(at: Option<SystemTime>) -> String {
    at.and_then(|at| jiff::Timestamp::try_from(at).ok())
        .map(|at| {
            at.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;
    use ono_editor::KeyCode;

    /// An `ono.process-event/1` of `kind` carrying the process `pid` started at `started`.
    fn event(kind: &str, pid: i128, started: i64, name: &str, cpu: f64) -> Value {
        let schemas = ono_value::builtin_schemas();
        let process_schema = schemas
            .get(&"ono.process/1".parse().expect("a schema id"))
            .expect("the process schema");
        let event_schema = schemas
            .get(&"ono.process-event/1".parse().expect("a schema id"))
            .expect("the event schema");
        let provenance = ono_value::Provenance::local("test", process_schema.id().clone());
        let started = jiff::Timestamp::from_second(started).expect("an instant");
        let process = ono_value::RecordValue::builder(process_schema, provenance.clone())
            .set("pid", Value::Int(pid))
            .and_then(|builder| builder.set("started", Value::Timestamp(started)))
            .and_then(|builder| builder.set("name", Value::string(name)))
            .and_then(|builder| builder.set("cpu", Value::Float(cpu)))
            .expect("a process record")
            .build();
        let record = ono_value::RecordValue::builder(event_schema, provenance)
            .set("kind", Value::string(kind))
            .and_then(|b| b.set("at", Value::Null))
            .and_then(|b| b.set("process", Value::Record(Arc::new(process))))
            .and_then(|b| b.set("source", Value::string("poll")))
            .expect("an event record")
            .build();
        Value::Record(Arc::new(record))
    }

    /// Applies `event` as an execution's drain does: to its rows, then to its feed.
    fn deliver(feed: &Feed, event: &Value) {
        let changed = crate::live::apply(
            &mut feed.rows().lock().unwrap_or_else(PoisonError::into_inner),
            event,
        );
        if changed {
            feed.applied_event(event);
        }
    }

    fn frame(theme: &Theme, height: usize) -> Frame<'_> {
        Frame {
            width: 100,
            height,
            focused: true,
            unicode: false,
            presentation: Presentation::Plain,
            theme,
            live: true,
        }
    }

    fn bound() -> (Arc<Feed>, Binding) {
        let feed = Arc::new(Feed::for_foreground(None));
        feed.reached_live();
        let binding = Binding::new(
            Arc::clone(&feed),
            Execution::Job(4),
            "watch process --every 1s",
            Limits::DEFAULT,
        );
        (feed, binding)
    }

    fn identity_of(pid: i128, started: i64) -> String {
        let value = event("snapshot", pid, started, "x", 0.0);
        let record = value.as_record().unwrap();
        record
            .get("process")
            .and_then(|process| {
                process
                    .as_record()
                    .ok()
                    .map(|inner| inner.identity().to_string())
            })
            .unwrap()
    }

    #[test]
    fn should_keep_the_selected_identity_through_any_reorder() {
        // §7.7, §24.2, §36.4: rows appear before and after the selected one and leave again; its
        // row number moves, the selection stays on its identity.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in [30, 40, 50] {
            deliver(&feed, &event("snapshot", pid, 1_000, "p", 1.0));
        }
        binding.lines(frame(&theme, 30));
        assert!(binding.key(KeyCode::Down), "Down selects the first row");
        assert!(binding.key(KeyCode::Down));
        let chosen = binding.selected().expect("a selection").to_owned();
        assert_eq!(chosen, identity_of(40, 1_000));
        let mut state: u64 = 7;
        for round in 0..200 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let pid = i128::from((state >> 40) % 90 + 1);
            if pid == 40 {
                continue;
            }
            let kind = if round % 3 == 0 { "removed" } else { "changed" };
            deliver(&feed, &event(kind, pid, 1_000, "churn", (round % 7).into()));
            deliver(&feed, &event("changed", 40, 1_000, "p", f64::from(round)));
            binding.lines(frame(&theme, 30));
            assert_eq!(
                binding.selected(),
                Some(chosen.as_str()),
                "round {round}: the selection follows the object, not its row"
            );
        }
    }

    #[test]
    fn should_order_rows_deterministically_and_keep_the_selection_through_a_resort() {
        // §7.6, §10.6, §36.4: rows stand in the order of their identity's value — process 9
        // before process 10, not after it as text — and sorted by a changing field they move,
        // at most once a second, ties broken by identity; the selection stays on its object.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in [100, 9, 10, 2] {
            deliver(
                &feed,
                &event(
                    "snapshot",
                    pid,
                    1_000,
                    "p",
                    f64::from(u32::try_from(pid).unwrap()),
                ),
            );
        }
        let lines = binding.lines(frame(&theme, 30));
        let order: Vec<usize> = [" 2 ", " 9 ", " 10 ", " 100 "]
            .iter()
            .map(|pid| {
                lines
                    .iter()
                    .position(|line| line.contains(pid))
                    .expect("a row")
            })
            .collect();
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "numeric order: {lines:?}"
        );
        while !binding
            .lines(frame(&theme, 30))
            .iter()
            .any(|line| line.contains("sorted by cpu"))
        {
            assert!(binding.key(KeyCode::Char('s')), "s cycles the sort field");
        }
        binding.key(KeyCode::Home);
        let first = binding.selected().unwrap().to_owned();
        assert_eq!(first, identity_of(100, 1_000), "the busiest first");
        deliver(&feed, &event("changed", 100, 1_000, "p", 0.5));
        binding.force_reorder_for_test();
        let lines = binding.lines(frame(&theme, 30));
        assert_eq!(
            binding.selected(),
            Some(first.as_str()),
            "the selection kept its object"
        );
        let marked = lines
            .iter()
            .position(|line| line.starts_with("> "))
            .expect("marked");
        let top_row = lines
            .iter()
            .position(|line| line.contains(" 10 "))
            .expect("row 10");
        assert!(
            marked > top_row,
            "the selected row moved down with its value: {lines:?}"
        );
    }

    /// Where each column of the table's header line starts.
    fn column_starts(lines: &[String]) -> Vec<usize> {
        let header = lines
            .iter()
            .find(|line| line.contains("PID") && line.contains("NAME"))
            .expect("the header line");
        ["PID", "NAME", "CPU"]
            .iter()
            .map(|label| header.find(label).expect("the column"))
            .collect()
    }

    #[test]
    fn should_keep_column_widths_while_values_change() {
        // §17.5, §17.6: scrolling a live table past its widest row, and that row's value
        // changing, leaves the columns where they were — widths follow the table, not whichever
        // rows a frame happens to show.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in 1..=60 {
            let name = if pid == 2 {
                "a-rather-long-process-name"
            } else {
                "p"
            };
            deliver(&feed, &event("snapshot", pid, 1_000, name, 1.0));
        }
        let first = column_starts(&binding.lines(frame(&theme, 20)));
        for _ in 0..3 {
            binding.key(KeyCode::PageDown);
            assert_eq!(
                column_starts(&binding.lines(frame(&theme, 20))),
                first,
                "scrolling past the widest row moves no column"
            );
        }
        deliver(&feed, &event("changed", 30, 1_000, "p", 99.5));
        assert_eq!(
            column_starts(&binding.lines(frame(&theme, 20))),
            first,
            "a value changing moves no column"
        );
    }

    #[test]
    fn should_clear_the_selection_when_its_lifetime_ends() {
        // §7.7, §24.3, §24.4, §36.5, §44.6: process 1842 is selected, exits, and a new process
        // reuses PID 1842 where the old row stood. The new lifetime does not inherit the selection.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        deliver(&feed, &event("snapshot", 1842, 1_000, "postgres", 4.0));
        deliver(&feed, &event("snapshot", 1900, 1_000, "nginx", 1.0));
        binding.lines(frame(&theme, 30));
        binding.key(KeyCode::Down);
        assert_eq!(binding.selected(), Some(identity_of(1842, 1_000).as_str()));
        deliver(&feed, &event("removed", 1842, 1_000, "postgres", 4.0));
        deliver(&feed, &event("added", 1842, 2_000, "rustc", 70.0));
        let lines = binding.lines(frame(&theme, 30));
        assert_eq!(
            binding.selected(),
            None,
            "nothing is selected after its lifetime ended"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Nothing is selected")),
            "the view says so: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|line| line.starts_with("> ") || line.starts_with("* ")),
            "no row is marked selected: {lines:?}"
        );
        // Even when the same identity comes back between two frames, the removal is honoured.
        binding.key(KeyCode::Down);
        let reused = binding.selected().unwrap().to_owned();
        deliver(&feed, &event("removed", 1842, 2_000, "rustc", 70.0));
        deliver(&feed, &event("added", 1842, 2_000, "rustc", 70.0));
        binding.lines(frame(&theme, 30));
        assert_ne!(binding.selected(), Some(reused.as_str()));
    }

    #[test]
    fn should_show_a_row_that_replaces_another_between_two_frames() {
        // §7.4, §10.7, §24.4: one process leaves and another arrives before the next frame — the
        // table has as many rows as before, and it shows the newcomer, not the one that left.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        deliver(&feed, &event("snapshot", 10, 1_000, "first", 1.0));
        deliver(&feed, &event("snapshot", 20, 1_000, "leaving", 1.0));
        deliver(&feed, &event("snapshot", 30, 1_000, "third", 1.0));
        binding.lines(frame(&theme, 30));
        deliver(&feed, &event("removed", 20, 1_000, "leaving", 1.0));
        deliver(&feed, &event("added", 25, 1_000, "newcomer", 1.0));
        let lines = binding.lines(frame(&theme, 30));
        assert!(
            lines.iter().any(|line| line.contains("newcomer")),
            "the process that arrived is shown: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("leaving")),
            "the process that left is not: {lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.contains("Rows 1–3 of 3")),
            "the footer counts the rows there are: {lines:?}"
        );
    }

    #[test]
    fn should_move_to_a_neighbour_of_a_selected_row_that_left() {
        // §7.7, §10.6: browsing far down a table, the selected process exits; the next Down
        // highlights the row that followed it and Up the one before — the view stays where the
        // reader is, browsing, and does not jump to the first row.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in 1..=60 {
            deliver(&feed, &event("snapshot", pid, 1_000, "p", 1.0));
        }
        binding.lines(frame(&theme, 14));
        for _ in 0..4 {
            binding.key(KeyCode::PageDown);
            binding.lines(frame(&theme, 14));
        }
        let chosen = binding.selected().expect("a selection").to_owned();
        let pid: i128 = (1..=60)
            .find(|pid| identity_of(*pid, 1_000) == chosen)
            .expect("one of the rows");
        assert!(pid > 20, "far down the table: process {pid}");
        deliver(&feed, &event("removed", pid, 1_000, "p", 1.0));
        binding.lines(frame(&theme, 14));
        assert_eq!(binding.selected(), None, "nothing is selected once it left");
        binding.key(KeyCode::Down);
        assert_eq!(
            binding.selected(),
            Some(identity_of(pid + 1, 1_000).as_str()),
            "Down highlights the row that followed the one that left"
        );
        let lines = binding.lines(frame(&theme, 14));
        assert!(
            lines[0].contains("BROWSING"),
            "the reader is still browsing there: {lines:?}"
        );
        deliver(&feed, &event("removed", pid + 1, 1_000, "p", 1.0));
        binding.lines(frame(&theme, 14));
        binding.key(KeyCode::Up);
        assert_eq!(
            binding.selected(),
            Some(identity_of(pid - 1, 1_000).as_str()),
            "Up highlights the row before"
        );
    }

    #[test]
    fn should_call_a_failure_a_lost_link_only_when_the_link_was_lost() {
        // §14.9, §28.3, ADR-1476: LINK LOST is a fact of the execution, not of a message's words —
        // a remote view that failed for another reason, whose message mentions an unreachable
        // remote, failed; it did not lose its link.
        let feed = Arc::new(Feed::for_foreground(Some("testbox".to_owned())));
        feed.reached_live();
        let binding = Binding::new(
            Arc::clone(&feed),
            Execution::Job(4),
            "watch file /srv",
            Limits::DEFAULT,
        );
        feed.finished(
            1,
            Some(
                "Ono-Sendai-E0402 provider.unsupported the agent answered: remote.unreachable \
                 is not a target here"
                    .to_owned(),
            ),
        );
        let state = binding.state();
        assert!(
            state.starts_with("FAILED") && !state.contains("LINK LOST"),
            "a failure whose words mention an unreachable remote is still a failure: {state}"
        );
    }

    #[test]
    fn should_show_a_selected_rows_details_through_the_history_policy() {
        // §16.8, §28.4, ADR-1473: Enter shows the selected object's fields; what the view hands
        // to the details passed the same policy as everything it keeps — a password in a command
        // line is not shown, as it is not in a result's details (v0.8).
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        let with_secret = event("snapshot", 77, 1_000, "mysql", 1.0);
        let with_secret = {
            let record = with_secret.as_record().unwrap();
            let process = record.get("process").unwrap().as_record().unwrap().clone();
            let schema = process.schema().clone();
            let mut builder = ono_value::RecordValue::builder(schema, process.provenance().clone());
            for field in process.schema().fields() {
                if let Some(value) = process.get(field.name()) {
                    builder = builder.set(field.name(), value.clone()).unwrap();
                }
            }
            let process = builder
                .set(
                    "command",
                    Value::List(
                        vec![Value::string("mysql"), Value::string("--password=hunter2")].into(),
                    ),
                )
                .unwrap()
                .build();
            let event_schema = record.schema().clone();
            let mut builder =
                ono_value::RecordValue::builder(event_schema, record.provenance().clone());
            for field in record.schema().fields() {
                if let Some(value) = record.get(field.name()) {
                    builder = builder.set(field.name(), value.clone()).unwrap();
                }
            }
            Value::Record(Arc::new(
                builder
                    .set("process", Value::Record(Arc::new(process)))
                    .unwrap()
                    .build(),
            ))
        };
        deliver(&feed, &with_secret);
        binding.lines(frame(&theme, 30));
        binding.key(KeyCode::Down);
        let details = binding.selected_value().expect("the selected row");
        assert!(
            !format!("{details:?}").contains("hunter2"),
            "the secret does not reach the details: {details:?}"
        );
    }

    #[test]
    fn should_move_to_a_neighbour_when_the_key_comes_before_the_next_frame() {
        // §7.7: the selected object leaves and the next key arrives before any frame is drawn —
        // the key still moves from where the row stood, not to the first row.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in 1..=60 {
            deliver(&feed, &event("snapshot", pid, 1_000, "p", 1.0));
        }
        binding.lines(frame(&theme, 14));
        for _ in 0..4 {
            binding.key(KeyCode::PageDown);
            binding.lines(frame(&theme, 14));
        }
        let chosen = binding.selected().expect("a selection").to_owned();
        let pid: i128 = (1..=60)
            .find(|pid| identity_of(*pid, 1_000) == chosen)
            .expect("one of the rows");
        deliver(&feed, &event("removed", pid, 1_000, "p", 1.0));
        binding.key(KeyCode::Down);
        assert_eq!(
            binding.selected(),
            Some(identity_of(pid + 1, 1_000).as_str()),
            "Down highlights the row that followed the one that left, frame or no frame"
        );
    }

    #[test]
    fn should_order_rows_only_in_live_frames_never_for_a_key() {
        // §12.4, §29.2: building a large table's order is the live frame's work, never a key's —
        // keys and the frames drawn for them use the order the last live frame built, so typing
        // beside a table whose rows come and go costs no reordering.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in 1..=2_000 {
            deliver(&feed, &event("snapshot", pid, 1_000, "p", 1.0));
        }
        binding.lines(frame(&theme, 30));
        let built = binding.ordered;
        deliver(&feed, &event("removed", 3, 1_000, "p", 1.0));
        deliver(&feed, &event("added", 5_000, 1_000, "newcomer", 1.0));
        for _ in 0..5 {
            binding.key(KeyCode::Down);
            binding.lines(Frame {
                live: false,
                ..frame(&theme, 30)
            });
        }
        assert_eq!(
            binding.ordered, built,
            "no key and no key's frame built an order"
        );
        assert!(
            binding
                .selected()
                .is_some_and(|selected| selected != identity_of(3, 1_000)),
            "a key passes over a row that left: {:?}",
            binding.selected()
        );
        let lines = binding.lines(frame(&theme, 30));
        assert_eq!(
            binding.ordered,
            built + 1,
            "the next live frame built it once"
        );
        assert!(
            lines.iter().any(|line| line.contains("of 2000")),
            "and counts the rows there are: {lines:?}"
        );
    }

    #[test]
    fn should_format_only_the_rows_shown() {
        // §7.10, §29.8, §37.1: a table of 100,000 objects formats the rows a frame shows, and
        // stays navigable.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        {
            let mut rows = feed.rows().lock().unwrap();
            for pid in 0..100_000 {
                crate::live::apply(&mut rows, &event("snapshot", pid, 1_000, "p", 0.0));
            }
        }
        feed.touch();
        let lines = binding.lines(frame(&theme, 40));
        assert!(lines.len() <= 40, "a frame fits its area: {}", lines.len());
        assert!(
            binding.formatted <= 40,
            "only the rows shown were formatted, not all 100,000: {}",
            binding.formatted
        );
        for _ in 0..50 {
            binding.key(KeyCode::PageDown);
            binding.lines(frame(&theme, 40));
        }
        assert!(
            binding.formatted <= 51 * (40 + WIDTH_SAMPLES as u64),
            "each frame formats the rows it shows and a fixed number of width samples: {}",
            binding.formatted
        );
        assert!(!binding.following(), "paging down is browsing");
        let lines = binding.lines(frame(&theme, 40));
        assert!(
            lines.iter().any(|line| line.contains("of 100000")),
            "the view says where in the table it stands: {lines:?}"
        );
    }

    #[test]
    fn should_retain_no_earlier_version_of_a_row() {
        // §17.1, §17.3, §22.3: a thousand updates of one object leave one row and no history.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for tick in 0..1_000 {
            deliver(&feed, &event("changed", 7, 1_000, "busy", f64::from(tick)));
        }
        binding.lines(frame(&theme, 20));
        assert_eq!(
            feed.rows().lock().unwrap().len(),
            1,
            "one current state per object"
        );
        assert_eq!(
            feed.with_retained(|retained| retained.len()),
            Some(0),
            "a state view keeps no records of its updates"
        );
    }

    #[test]
    fn should_count_unseen_updates_without_overflow() {
        // §4.6, §8.4, §22.2: browsing counts updates since it began, as updates, saturating.
        let theme = Theme::default();
        let feed = Arc::new(Feed::for_foreground(None));
        feed.reached_live();
        let mut binding = Binding::new(
            Arc::clone(&feed),
            Execution::Job(1),
            "tail file log",
            Limits::DEFAULT,
        );
        for index in 0..100 {
            feed.appended(&Value::string(&format!("line {index}")));
        }
        binding.lines(frame(&theme, 20));
        assert!(binding.key(KeyCode::PageUp), "PageUp scrolls back");
        assert_eq!(binding.unseen(), Some(0));
        for index in 0..37 {
            feed.appended(&Value::string(&format!("more {index}")));
        }
        assert_eq!(binding.unseen(), Some(37));
        assert!(
            binding.state().contains("+37 updates"),
            "{}",
            binding.state()
        );
        assert!(
            !binding.state().contains("events"),
            "updates, never events (§4.6)"
        );
        feed.saturate_updates_for_test();
        feed.appended(&Value::string("one more"));
        assert_eq!(feed.updates(), u64::MAX, "the count saturates");
    }

    #[test]
    fn should_keep_the_execution_and_the_context_through_any_navigation() {
        // §2 invariants 7–9, §38.2: follow → browse → follow never changes the execution, its
        // rows or its update count; the binding has no way to reach the context stack at all.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        for pid in 1..200 {
            deliver(&feed, &event("snapshot", pid, 1_000, "p", 0.0));
        }
        let rows_before = feed.rows().lock().unwrap().clone();
        let updates_before = feed.updates();
        let keys = [
            KeyCode::Down,
            KeyCode::PageDown,
            KeyCode::Up,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageUp,
        ];
        let mut state: u64 = 99;
        for _ in 0..2_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let key = keys[usize::try_from(state >> 61).unwrap() % keys.len()];
            binding.key(key);
            binding.lines(frame(&theme, 25));
            assert_eq!(binding.execution(), Execution::Job(4));
            assert!(Arc::ptr_eq(binding.feed(), &feed));
        }
        binding.key(KeyCode::End);
        assert!(binding.following(), "End returns to following");
        assert_eq!(
            *feed.rows().lock().unwrap(),
            rows_before,
            "navigation changed no row"
        );
        assert_eq!(
            feed.updates(),
            updates_before,
            "navigation applied no update"
        );
    }

    /// v0.5's own gap (`TemporalGap`) as v0.5 converts it to its record (§15.1, §38.5).
    #[cfg(feature = "temporal")]
    fn canonical_gap() -> Value {
        let boot =
            ono_spatial_core::BootIdentity::new("testbox", "4d0a1f2b-0000-4000-8000-000000000001");
        let gap = ono_temporal_core::TemporalGap {
            scope: ono_spatial_core::SpatialScope::host("testbox", boot),
            from: "2026-12-06T14:02:21Z".parse().unwrap(),
            until: "2026-12-06T14:02:25.200Z".parse().unwrap(),
            capability: "service.state".into(),
            reason: ono_temporal_core::GapReason::SourceDisconnected,
            source: ono_temporal_core::EvidenceSource::recorder(),
            detail: Some("source disconnected".into()),
        };
        Value::Record(Arc::new(
            ono_temporal_core::value::gap_record(&gap).unwrap(),
        ))
    }

    #[test]
    #[cfg(feature = "temporal")]
    fn should_show_a_coverage_gap_apart_from_view_truncation() {
        // §8.8, §15.2–§15.4, §36.7, §42.3: the view's own truncation and a real gap the source
        // reported are both shown, in different words — the landmark never says gap, the gap is
        // drawn as v0.5 draws it, and a later update does not erase it.
        let theme = Theme::default();
        let feed = Arc::new(Feed::for_foreground(None));
        feed.reached_live();
        let mut binding = Binding::new(
            Arc::clone(&feed),
            Execution::Job(2),
            "watch log",
            Limits {
                records: 10,
                bytes: Limits::DEFAULT.bytes,
            },
        );
        for index in 0..30 {
            feed.appended(&Value::string(&format!(
                "14:01:{index:02} info  record {index}"
            )));
        }
        feed.appended(&canonical_gap());
        for index in 0..3 {
            feed.appended(&Value::string(&format!(
                "14:02:2{} info  after the gap {index}",
                index + 5
            )));
        }
        binding.key(KeyCode::Home);
        let lines = binding.lines(frame(&theme, 30));
        let landmark = lines
            .iter()
            .position(|line| line.contains("older records were not kept by this view"))
            .expect("the truncation landmark is shown");
        let gap = lines
            .iter()
            .position(|line| line.contains("coverage gap: source disconnected"))
            .expect("the source's gap is shown");
        assert!(landmark < gap, "{lines:?}");
        assert!(
            !lines[landmark].contains("gap"),
            "truncation is never called a gap"
        );
        assert!(
            lines[gap].contains("4.20s"),
            "the gap's extent, in v0.5's words: {lines:?}"
        );
        assert!(lines.iter().any(|line| line.contains("after the gap 0")));
        binding.key(KeyCode::End);
        feed.appended(&Value::string("14:02:40 info  later"));
        let lines = binding.lines(frame(&theme, 30));
        assert!(
            lines.iter().any(|line| line.contains("coverage gap")),
            "a later update does not erase the gap: {lines:?}"
        );
    }

    #[test]
    fn should_state_currentness_from_facts_only() {
        // §14.2–§14.6, §42.15: no update yet says so; an update names how it came and when; an
        // ended execution stops claiming live; nothing says stale from the clock alone.
        let theme = Theme::default();
        let (feed, mut binding) = bound();
        let lines = binding.lines(frame(&theme, 20));
        assert!(lines[1].contains("no update yet"), "{lines:?}");
        assert!(lines[0].contains("LIVE"));
        deliver(&feed, &event("snapshot", 1, 1_000, "init", 0.0));
        let lines = binding.lines(frame(&theme, 20));
        assert!(lines[1].contains("by polling"), "{lines:?}");
        assert!(lines[1].contains("updated "), "{lines:?}");
        assert!(!lines.join("\n").to_lowercase().contains("stale"));
        feed.finished(0, None);
        let lines = binding.lines(frame(&theme, 20));
        assert!(
            lines[0].contains("ENDED") && !lines[0].contains("LIVE"),
            "{lines:?}"
        );
        assert_eq!(binding.command(), "watch process --every 1s");
        assert!(binding.id() > 0);
    }
}
