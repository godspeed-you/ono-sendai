//! The presentation port: where the sink's values and a live stream go while the Deck owns the
//! terminal (ADR-1455 decision 3, ADR-1471).
//!
//! The sink asks [`values`] first, and the live region asks [`foreground_feed`]; outside the Deck
//! both answer that nothing is open and the output path is byte for byte what it always was.
//! Inside, values are drawn by the same v0.7 path at the primary view's width and handed to the
//! host, and a live stream is drained into a feed the primary view binds — the command, the
//! evaluator and the values are untouched (§2.1, §46.1).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::Sender;

use ono_value::Value;

use super::message::{Drawn, ToHost};

struct Port {
    host: Sender<ToHost>,
    generation: u64,
}

static PORT: Mutex<Option<Port>> = Mutex::new(None);

/// The primary view's width, set by the host whenever its layout changes.
static PRIMARY_WIDTH: AtomicU16 = AtomicU16::new(80);

/// How many values the running command last handed to the Deck.
static SHOWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many values the running command handed to the Deck, and forgets it.
pub(super) fn take_shown() -> usize {
    SHOWN.swap(0, Ordering::Relaxed)
}

/// The primary view's height, beside its width.
static PRIMARY_HEIGHT: AtomicU16 = AtomicU16::new(24);

/// Opens the port to `host`.
pub(super) fn install(host: Sender<ToHost>) {
    if let Ok(mut port) = PORT.lock() {
        *port = Some(Port {
            host,
            generation: 0,
        });
        ACTIVE.store(true, Ordering::SeqCst);
    }
}

/// Whether the port is open, readable without the port's lock — a panic hook asks it (§33.2).
static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Closes the port: output goes to the standard streams again.
pub(super) fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut port) = PORT.lock() {
        *port = None;
    }
}

/// The command now running is `generation`.
pub(super) fn begin(generation: u64) {
    if let Ok(mut port) = PORT.lock()
        && let Some(port) = port.as_mut()
    {
        port.generation = generation;
    }
}

/// The primary view is now `width` columns wide.
pub(super) fn set_width(width: u16) {
    PRIMARY_WIDTH.store(width, Ordering::Relaxed);
}

/// The primary view is now `height` rows high.
pub(super) fn set_height(height: u16) {
    PRIMARY_HEIGHT.store(height, Ordering::Relaxed);
}

/// The primary view's size, columns by rows, for a view mounted in it.
pub(super) fn primary_size() -> (u16, u16) {
    (
        PRIMARY_WIDTH.load(Ordering::Relaxed),
        PRIMARY_HEIGHT.load(Ordering::Relaxed),
    )
}

/// The primary view's width.
pub(super) fn width() -> u16 {
    PRIMARY_WIDTH.load(Ordering::Relaxed)
}

/// Whether the Deck has the terminal.
#[must_use]
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Hands `values` to the Deck, drawn by `sink` at the primary view's width; `false` outside the
/// Deck, where the caller writes them as always.
pub fn values(sink: &crate::sink::Sink, values: &[Value]) -> bool {
    // The port's lock is held only to read where the values go, never while they are rendered:
    // a panic while rendering must not find the lock held by its own thread (§33.2).
    let (host, generation) = {
        let Ok(port) = PORT.lock() else {
            return false;
        };
        let Some(port) = port.as_ref() else {
            return false;
        };
        (port.host.clone(), port.generation)
    };
    // An empty result prints nothing at the prompt; in the Deck it leaves the primary view alone.
    if values.is_empty() {
        return true;
    }
    SHOWN.fetch_add(values.len(), Ordering::Relaxed);
    let width = width();
    let sink = sink.clone().with_width(usize::from(width));
    assert!(
        !super::fault("values-panic"),
        "a panic injected while a result is rendered for the Deck (ONO_TEST_DECK_FAULT)"
    );
    let lines = sink.render(values);
    let _ = host.send(ToHost::Values {
        generation,
        drawn: drawn(&sink, values, lines, None),
    });
    true
}

/// `lines`, the v0.7 rendering of `values` by `sink`, with the rows a selection can stand on: the
/// rows of a table of more than one value — its display preview when the table was cut
/// (ADR-1461) — under the one heading line v0.7's table renderer writes, with any note the
/// renderer adds below them left out of the selection.
pub(super) fn drawn(
    sink: &crate::sink::Sink,
    values: &[Value],
    lines: Vec<String>,
    shared: Option<std::sync::Arc<[Value]>>,
) -> Drawn {
    let table = matches!(
        sink.decisions(values).drawn_as,
        ono_render::ViewFamily::Table
    );
    let preview = sink.preview_rows(values.len());
    let rows = (table && values.len() > 1 && lines.len() > preview).then_some(preview);
    Drawn {
        header_lines: usize::from(rows.is_some()),
        preview: preview < values.len(),
        lines,
        rows,
        values: shared,
    }
}

/// Asks `question` in the Deck's own chrome and waits for the answer line: `None` outside the
/// Deck, where the caller asks at the terminal as always; `Some(None)` when it is declined
/// (§14.5, §30.2).
pub fn ask(question: &str) -> Option<Option<String>> {
    let host = {
        let port = PORT.lock().ok()?;
        port.as_ref()?.host.clone()
    };
    let (answer, answered) = std::sync::mpsc::channel();
    host.send(ToHost::Ask {
        question: ono_render::sanitise(question),
        answer,
    })
    .ok()?;
    Some(answered.recv().ok().flatten())
}

/// The display limits of the Deck's live views, read from the configuration when it opened.
static RETENTION: Mutex<Option<super::retention::Limits>> = Mutex::new(None);

/// The Deck's live views keep at most `limits` (v0.9 §8.6).
pub(super) fn set_retention(limits: super::retention::Limits) {
    if let Ok(mut retention) = RETENTION.lock() {
        *retention = Some(limits);
    }
}

/// The display limits a live view of the Deck is bound with.
pub(crate) fn retention() -> super::retention::Limits {
    RETENTION
        .lock()
        .ok()
        .and_then(|retention| *retention)
        .unwrap_or(super::retention::Limits::DEFAULT)
}

/// The Deck shows the running command's live stream: a feed for it, bound by the primary view
/// (v0.9 §4.2, ADR-1471); `None` outside the Deck, where the live region draws it as always.
pub fn foreground_feed() -> Option<std::sync::Arc<super::feed::Feed>> {
    let (host, generation) = {
        let port = PORT.lock().ok()?;
        let port = port.as_ref()?;
        (port.host.clone(), port.generation)
    };
    let feed = std::sync::Arc::new(super::feed::Feed::for_foreground(origin()));
    feed.reached_live();
    feed.shown_from_start(retention());
    host.send(ToHost::Bind {
        generation,
        feed: std::sync::Arc::clone(&feed),
        job: None,
    })
    .ok()?;
    Some(feed)
}

/// `fg` brought job `number` to the foreground: the primary view binds the job's own feed rather
/// than painting frames of it (ADR-1471 decision 1); `false` outside the Deck or for a job with no
/// feed, where `fg` draws as always.
pub fn foreground_job(number: u32, model: &crate::session::LiveModel) -> bool {
    // Only a job that is live is a live view; any other is the foreground wait it always was
    // (v0.9 §6.1, ADR-1472).
    let Some(feed) = super::feed::of(model).filter(|feed| feed.is_live()) else {
        return false;
    };
    let Ok(port) = PORT.lock() else {
        return false;
    };
    let Some(port) = port.as_ref() else {
        return false;
    };
    port.host
        .send(ToHost::Bind {
            generation: port.generation,
            feed,
            job: Some(number),
        })
        .is_ok()
}

/// The link the running command was started on, set by the Deck before it runs: what a live
/// view of it names as its source (v0.9 §20.3).
static ORIGIN: Mutex<Option<String>> = Mutex::new(None);

/// The running command starts on `link` (`None`: this machine).
pub(crate) fn set_origin(link: Option<String>) {
    if let Ok(mut origin) = ORIGIN.lock() {
        *origin = link;
    }
}

/// The link the running command was started on.
pub(crate) fn origin() -> Option<String> {
    ORIGIN.lock().ok().and_then(|origin| origin.clone())
}
