//! What the shell's main thread and the Deck's host thread tell each other (ADR-1455).
//!
//! The main thread owns the session and runs every command through the unchanged evaluator; the
//! host thread owns the terminal. Nothing semantic crosses to the host: it receives presentation —
//! painted lines, counts, names, times — and shared, read-only result values to draw.

use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

use ono_core::ExitStatus;
use ono_value::Value;

/// Which standard stream captured text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// Standard output.
    Out,
    /// Standard error.
    Err,
}

/// Where a result shown in the primary view comes from: the facts its header states (§12.4, §27).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Provenance {
    /// What it is and how much: `Processes · 3 results`.
    pub title: String,
    /// Where and when: `Result @17 · captured 12:41:08 · local`.
    pub source: String,
    /// Whether the header must say the result is historical rather than current.
    pub historical: bool,
    /// The result number, when the result is retained.
    pub number: Option<u64>,
}

/// A result's values as the primary view holds them.
#[derive(Debug, Clone)]
pub struct Drawn {
    /// The lines of the v0.7 rendering, painted, at `width`.
    pub lines: Vec<String>,
    /// How many values the lines show, one line each after `header_lines` lines of headings,
    /// when the rendering is a table a row can be selected in.
    pub rows: Option<usize>,
    /// How many heading lines precede the rows.
    pub header_lines: usize,
    /// Whether the rows are a display preview of more values (ADR-1461).
    pub preview: bool,
    /// The values, shared with the result history when retained (§32.1).
    pub values: Option<Arc<[Value]>>,
}

/// One history entry as the history view lists it (§8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    /// When it ran, `HH:MM:SS`.
    pub time: String,
    /// The command text, as history recorded it (secrets already redacted there).
    pub command: String,
    /// Its exit status.
    pub status: u8,
    /// How long it ran.
    pub duration: String,
    /// The retained result's number, and whether it can still be opened.
    pub result: Option<(u64, bool)>,
    /// Where it ran: the link, or `local`.
    pub host: String,
}

/// One job as the jobs view lists it (§8.5; v0.9 §21.4, §21.5).
#[derive(Debug, Clone)]
pub struct JobLine {
    /// `#4`.
    pub id: String,
    /// The command.
    pub command: String,
    /// `running`, `stopped`, `exited 0`, `done`, `failed`, `cancelled`.
    pub state: String,
    /// The job's number, for one of the shell's own jobs, which a live view can show (ADR-1471).
    pub number: Option<u32>,
    /// That job's feed: what reopening it binds — the job's own state, never a rerun (§11.7).
    pub feed: Option<Arc<super::feed::Feed>>,
}

impl PartialEq for JobLine {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.command == other.command
            && self.state == other.state
            && self.number == other.number
            && match (&self.feed, &other.feed) {
                (Some(one), Some(two)) => Arc::ptr_eq(one, two),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Eq for JobLine {}

/// The state the auxiliary views and the status line project, read from the session's own owners
/// after each command (§8.2–§8.5): copies of presentation facts, never a second store.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// `(label, value)` pairs of the context view.
    pub context: Vec<(String, String)>,
    /// The newest history entries, newest last.
    pub history: Vec<HistoryLine>,
    /// The jobs.
    pub jobs: Vec<JobLine>,
    /// `local`, or the link's host.
    pub link: String,
    /// The working directory or context frame, as the prompt shortens it.
    pub place: String,
    /// Whether the session runs with elevated privilege.
    pub privileged: bool,
    /// The newest retained result's number: what `@N` and `@-1` reach now.
    pub newest_result: Option<u64>,
}

/// From the main thread to the host.
pub enum ToHost {
    /// The prompt for the next command.
    Prompt(ono_editor::Prompt),
    /// The projected state.
    Snapshot(Box<Snapshot>),
    /// A command started.
    Started {
        /// The command's generation (§34.3).
        generation: u64,
    },
    /// A command's values, drawn.
    Values {
        /// The command's generation.
        generation: u64,
        /// The drawing.
        drawn: Drawn,
    },
    /// Text a native command wrote to a standard stream, or a job's captured output, waits:
    /// the host takes it from `waiting` (bounded, §31.1).
    Output {
        /// Which stream.
        stream: Stream,
        /// The text read and not yet taken, unsanitised.
        waiting: std::sync::Arc<super::port::Waiting>,
    },
    /// A question a command asks the person — a change gate, a permission — answered in the
    /// Deck's own chrome; `None` when it is declined or the Deck ends (§14.5, §30.2).
    Ask {
        /// The question, sanitised.
        question: String,
        /// Where the answer goes.
        answer: std::sync::mpsc::Sender<Option<String>>,
    },
    /// The running command's live stream is drained into `feed`: the primary view binds it
    /// (v0.9 §4.2, ADR-1471).
    Bind {
        /// The command's generation.
        generation: u64,
        /// The feed the command's drain reports to.
        feed: Arc<super::feed::Feed>,
        /// The job `fg` brought forward, when the command is one.
        job: Option<u32>,
    },
    /// A line of command `generation` became background job `number`; once its feed reaches a
    /// live drain it is the primary view, unless another command's output took that place first
    /// (v0.9 §11.4, §35.1).
    JobStarted {
        /// The command's generation.
        generation: u64,
        /// The job's number.
        number: u32,
        /// The line as it was typed.
        command: String,
        /// The job's feed.
        feed: Arc<super::feed::Feed>,
    },
    /// A command ended.
    Finished {
        /// The command's generation.
        generation: u64,
        /// Its status.
        status: ExitStatus,
        /// How long it ran.
        elapsed: Duration,
        /// The header facts of its retained result, when it retained one.
        provenance: Option<Provenance>,
        /// The retained values, shared, so the primary view can be selected in (§7.1).
        values: Option<Arc<[Value]>>,
        /// The program the terminal was handed to, when a job had it (§16.4).
        program: Option<String>,
    },
    /// A historical result to show in the primary view (§7.2), or `None` values when it expired.
    Opened {
        /// The header facts.
        provenance: Provenance,
        /// Its drawing, or `None` when the reference expired (§7.5).
        drawn: Option<Drawn>,
    },
    /// A result drawn again for a new width.
    Redrawn {
        /// The result.
        number: u64,
        /// Its drawing.
        drawn: Drawn,
    },
    /// Lines for the help view (§8.4).
    Help(Vec<String>),
    /// A value's fields, for the details view of a selected row.
    Details(Vec<String>),
    /// A full-screen view opens in the primary slot and takes its events from here (§21.2).
    Mount(std::sync::mpsc::Sender<ono_view_host::HostEvent>),
    /// The mounted view drew a frame: the newest waits in the slot, painted and sanitised by its
    /// renderer (v0.9 §26.3).
    Frame(Arc<super::surface::FrameSlot>),
    /// The mounted view closed.
    Unmount,
    /// The terminal is about to be handed to a job: stop writing and answer (§16.3, §34.5).
    HandOff(SyncSender<()>),
    /// The shell has the terminal back: reacquire, redraw, answer. `stopped` when the job
    /// stopped rather than ended.
    TakeBack(SyncSender<()>, bool),
    /// The session is over or the Deck is left: release the terminal and end.
    Shutdown,
}

/// From the host to the main thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToShell {
    /// Run this line.
    Submit(String),
    /// Leave the Deck; the draft goes back to the normal prompt.
    Leave(String),
    /// End of input on an empty line: the session ends.
    Exit,
    /// Help for this word (the command being typed), or the keys when empty.
    Help(String),
    /// Reopen this retained result.
    Open(u64),
    /// The fields of the value at `index` of result `number`.
    Details {
        /// The result shown.
        number: u64,
        /// The selected row.
        index: usize,
    },
    /// Draw result `number` again at `width` (§19.2).
    Redraw {
        /// The result shown.
        number: u64,
        /// The primary view's width now.
        width: u16,
    },
}
