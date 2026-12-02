//! The transient progress line of v0.7 §18.3: an operation that already counts its steps says how
//! far it is, at the terminal, while it runs — and the line is gone before its result is shown.
//!
//! Nothing here observes anything. The operation calls [`ProgressLine::report`] with the counts
//! of the loop it runs anyway (v0.7 §7.9, §18.1; ADR-1186), and the line is drawn from them as the
//! host view tree's `Progress` node: `Preparing protection  2/3  00:01.8` (§38.7), a count and
//! the time since the operation began, never a percentage. Where it goes is the profile's
//! (`TerminalProfile::progress`): redrawn in place on standard error at a terminal that may be
//! driven, written as plain lines — a phase's start and its end — under reduced motion or
//! `render.progress = on` at a terminal that may not (v0.7 §29.3; ADR-1249), and nowhere at all
//! when standard error is not a terminal (§18.5) or the session is a script (§4.3; ADR-1247).
//!
//! A program that inherits the terminal while the line is up suspends it first (§19.4, §41.3):
//! the line is cleared and stays down for the rest of the operation, because the program's output
//! is now on the screen and a line redrawn over it would erase it.
//!
//! Only the operation the person is waiting for has a line (§18.2's "foreground execution
//! progress"): a background job's apply reports into nothing, because its line would be drawn
//! over the line being edited at the prompt (ADR-1248). Each line belongs to the operation, and
//! to the thread, that started it.

use std::cell::RefCell;
use std::io::Write as _;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use ono_render::{Layout, Node, Presentation, Progress, Theme};

/// How often a line drawn in place is redrawn while nothing is reported, so its clock moves.
const TICK: Duration = Duration::from_millis(100);

thread_local! {
    /// The lines of the operations this thread runs, so a program one of them is about to hand
    /// the terminal to can suspend them — and only them (ADR-1248).
    static ACTIVE: RefCell<Vec<Weak<Shared>>> = const { RefCell::new(Vec::new()) };
}

/// What the line says now, and what is on the screen.
#[derive(Default)]
struct State {
    /// The last report: what is progressing, how many steps are done, how many there are.
    report: Option<(&'static str, usize, usize)>,
    /// The last report written as a static line, so an unchanged one is not written twice.
    written: Option<(&'static str, usize, usize)>,
    /// Whether a line drawn in place is on the screen.
    drawn: bool,
    /// Whether a program has had the terminal since the line was started.
    suspended: bool,
    /// Whether the operation has finished.
    closed: bool,
}

struct Shared {
    mode: Progress,
    started: Instant,
    layout: Layout,
    theme: Arc<Theme>,
    presentation: Presentation,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Draws the current report: over the line in place, or below as a line of its own.
    fn show(&self, state: &mut State) {
        let Some(report) = state.report else {
            return;
        };
        if state.suspended || state.closed {
            return;
        }
        match self.mode {
            Progress::Off => {}
            Progress::Live => {
                draw(self, report, true);
                state.drawn = true;
            }
            // A phase's start and its end, and nothing between: at most two lines a phase,
            // however many steps it counts (§18.3 "bounded"; ADR-1249).
            Progress::Static => {
                let (label, done, total) = report;
                let starts = state.written.is_none_or(|(written, ..)| written != label);
                if (starts || done == total) && state.written != Some(report) {
                    draw(self, report, false);
                    state.written = Some(report);
                }
            }
        }
    }
}

/// Writes one progress line to standard error: over the line the cursor stands on, or as a line
/// of its own. The text is the host view tree's `Progress` node, drawn by the one renderer.
fn draw(shared: &Shared, (label, done, total): (&'static str, usize, usize), in_place: bool) {
    let node = Node::Progress {
        label: label.to_owned(),
        done: u64::try_from(done).unwrap_or(u64::MAX),
        total: Some(u64::try_from(total).unwrap_or(u64::MAX)),
        elapsed: in_place.then(|| shared.started.elapsed()),
    };
    let lines = shared.layout.render_nodes_styled(
        std::slice::from_ref(&node),
        &shared.theme,
        shared.presentation,
    );
    let Some(line) = lines.first() else {
        return;
    };
    let mut out = std::io::stderr().lock();
    let _ = if in_place {
        write!(out, "\r{line}\x1b[K")
    } else {
        writeln!(out, "{line}")
    };
    let _ = out.flush();
}

/// Takes a line drawn in place off the screen: the cursor back to the first column and the row
/// erased, so whatever is written next starts where the line stood.
fn clear() {
    let mut out = std::io::stderr().lock();
    let _ = write!(out, "\r\x1b[K");
    let _ = out.flush();
}

/// The progress line of one foreground operation, taken off the screen when dropped.
pub struct ProgressLine {
    shared: Option<Arc<Shared>>,
    ticker: Option<std::thread::JoinHandle<()>>,
}

impl ProgressLine {
    /// Starts the line of an operation, as the session's profile allows it; a line that may not
    /// be shown reports into nothing.
    #[must_use]
    pub fn start() -> Self {
        let profile = crate::terminal::profile();
        // A background job's operation is not the one the person waits for, and the line under
        // the cursor is theirs (§18.2; R-REV B2).
        let mode = if ono_core::children::is_background_thread() {
            Progress::Off
        } else {
            profile.progress()
        };
        if mode == Progress::Off {
            return Self {
                shared: None,
                ticker: None,
            };
        }
        // One column short of the width, so a line drawn in place never wraps and `\r` always
        // reaches its start.
        let shared = Arc::new(Shared {
            mode,
            started: Instant::now(),
            layout: Layout::new(profile.width().saturating_sub(1).max(20)),
            theme: crate::terminal::theme(),
            presentation: profile.stderr(),
            state: Mutex::new(State::default()),
        });
        ACTIVE.with(|active| active.borrow_mut().push(Arc::downgrade(&shared)));
        let ticker = (mode == Progress::Live).then(|| {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(TICK);
                    let mut state = shared.state();
                    if state.closed {
                        break;
                    }
                    shared.show(&mut state);
                }
            })
        });
        Self {
            shared: Some(shared),
            ticker,
        }
    }

    /// Says that `done` of the `total` steps of `label` have finished.
    pub fn report(&self, label: &'static str, done: usize, total: usize) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut state = shared.state();
        state.report = Some((label, done, total));
        shared.show(&mut state);
    }
}

impl Drop for ProgressLine {
    fn drop(&mut self) {
        let Some(shared) = self.shared.take() else {
            return;
        };
        let drawn = {
            let mut state = shared.state();
            state.closed = true;
            std::mem::take(&mut state.drawn)
        };
        if let Some(ticker) = self.ticker.take() {
            let _ = ticker.join();
        }
        // The result is the operation's; the line was only ever transient (§18.3).
        if drawn {
            clear();
        }
        ACTIVE.with(|active| {
            active
                .borrow_mut()
                .retain(|line| line.strong_count() > 0 && line.as_ptr() != Arc::as_ptr(&shared));
        });
    }
}

/// Takes the progress lines of the operations this thread runs off the screen before a program
/// one of them starts inherits the terminal, and keeps them down for the rest of the operation
/// (v0.7 §19.4, §41.3; ADR-1186, ADR-1248).
pub fn suspend_for_child() {
    let lines: Vec<Arc<Shared>> =
        ACTIVE.with(|active| active.borrow().iter().filter_map(Weak::upgrade).collect());
    for shared in lines {
        let mut state = shared.state();
        state.suspended = true;
        if std::mem::take(&mut state.drawn) {
            clear();
        }
    }
}
