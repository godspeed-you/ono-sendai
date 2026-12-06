//! v0.9's live scenarios for the Deck, measured as a person sees them (§12, §29.2, §29.7, §29.8,
//! §36.8, §36.9, §37.1, §37.2).
//!
//! Like the v0.8 rows beside it, everything goes through the built `ono deck` at a 120 × 40
//! pseudo-terminal, the provenance view as the side view (`deck.auxiliary = "provenance"`) and the
//! presentation trace on (`ONO_PRESENTATION_TRACE`), and each live source is a real one of the
//! shell's — a `watch file` over a directory this harness keeps changing, a `tail file` of a log it
//! appends to — so the update rate is whatever the kernel, the provider and the Deck achieve, read
//! back from the provenance view's own `Updates applied`.
//!
//! - `live.keystroke_heavy` (§29.2, §36.9): the script of `deck.keystroke_live` typed while
//!   `watch file heavy &` over [`HEAVY_FILES`] files is the primary view and a writer thread
//!   rewrites a few hundred of them continuously; each key until the editor row shows it, the live
//!   frames that changed the primary view meanwhile and the longest interval between two of them.
//! - `live.state_burst` (§29.7, §29.8, §37.1): `watch file burst &` over a directory of up to
//!   100,000 files — one row each, one logical object each — then a burst of rewrites at §37.1's
//!   10,000 updates a second; from the burst's start until the provenance view has applied every
//!   update the burst made, a few keys typed and the view paged and returned to the latest during
//!   the burst, each timed, and the process's resident set before and after.
//! - `live.append_burst` (§37.2): `tail file burst.log` in the foreground while the harness
//!   appends numbered records as fast as it can; from the first write until the newest record is
//!   shown, frames painted and coalesced against the records (the trace's `live.render`), the
//!   display records kept against their limit and the records let go (the provenance view), and
//!   the resident set before and after.
//!
//! §29.2's figures are "SHOULD" targets on reference hardware: reported, never gated.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ono_testkit::Screen;

use super::{
    CLEAR_LINE, CTRL_C, DECK_SCRIPT, FOCUS, KEY_INTERVAL, Pty, QUIET, ROWS, draft_shown,
    editor_row, millis, resident, type_lines,
};

/// §29.2: visible editor latency under heavy live load, 95th percentile.
pub const P95_TARGET_MS: f64 = 16.0;
/// §29.2: and 99th percentile.
pub const P99_TARGET_MS: f64 = 33.0;
/// The update rate `live.keystroke_heavy` aims for: what this harness calls heavy.
pub const HEAVY_RATE_TARGET: f64 = 2_000.0;
/// The files `live.keystroke_heavy`'s watched directory holds: one row each.
pub const HEAVY_FILES: usize = 2_000;
/// §37.1's burst rate: object updates a second.
pub const BURST_RATE: u32 = 10_000;
/// §37.1's table: logical objects.
pub const BURST_OBJECTS: usize = 100_000;

const PAGE_DOWN: &str = "\u{1b}[6~";
const END: &str = "\u{1b}[F";
const F2: &str = "\u{1b}OQ";
const BACK_TO_COMMAND: &str = "\u{7}";
const PROVENANCE: &str = "Where this result comes from";
const HEAVY: &str = "heavy";
const BURST: &str = "burst";
const CHURN: &str = "churn";
/// `live.state_churn`'s rate: identities that leave and join the table a second — the membership
/// changes that make the view order its rows again (ADR-1474).
pub const CHURN_RATE: u32 = 50;
const LOG: &str = "burst.log";
const TRACE: &str = "trace.jsonl";
/// The bytes of one appended record, its newline included.
const RECORD_BYTES: usize = 120;
/// How long the provenance view's count may stand still after the writer finished before the
/// burst counts as never converging.
const STALL: Duration = Duration::from_secs(10);

/// How much of each live scenario a run does.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePlan {
    /// How many lines of [`DECK_SCRIPT`] `live.keystroke_heavy` types.
    pub lines: usize,
    /// How many files `live.keystroke_heavy`'s writer rewrites in turn.
    pub heavy_rotation: usize,
    /// The writer's rewrites a second; `None` for as fast as it can.
    pub heavy_rate: Option<u32>,
    /// How many files, one logical object each, `live.state_burst`'s table holds.
    pub burst_objects: usize,
    /// How many rewrites its burst makes, at [`BURST_RATE`].
    pub burst_updates: usize,
    /// How many keys are typed during the burst.
    pub burst_keys: usize,
    /// How many times the view is paged down during the burst, before End.
    pub burst_pages: usize,
    /// How many records `live.append_burst` appends.
    pub records: usize,
    /// How many files, one row each, `live.state_churn`'s table holds.
    pub churn_objects: usize,
    /// How many keys are typed while its rows come and go.
    pub churn_keys: usize,
}

impl LivePlan {
    /// The recorded run: the whole script, §37.1's 100,000 objects and five seconds of its burst
    /// rate, 20,000 appended records.
    #[must_use]
    pub fn recorded() -> Self {
        Self {
            lines: DECK_SCRIPT.len(),
            heavy_rotation: 400,
            heavy_rate: Some(3_000),
            burst_objects: BURST_OBJECTS,
            burst_updates: 50_000,
            burst_keys: 40,
            burst_pages: 3,
            records: 20_000,
            churn_objects: BURST_OBJECTS,
            churn_keys: 40,
        }
    }

    /// The test's run: every scenario, with small counts.
    #[must_use]
    pub fn short() -> Self {
        Self {
            lines: 1,
            heavy_rotation: 400,
            heavy_rate: Some(3_000),
            burst_objects: 10_000,
            burst_updates: 10_000,
            burst_keys: 4,
            burst_pages: 2,
            records: 2_000,
            churn_objects: 10_000,
            churn_keys: 4,
        }
    }
}

/// What the live scenarios found. Times are milliseconds, sizes bytes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveMeasurement {
    /// `live.keystroke_heavy`: each typed key.
    pub heavy_keys: Vec<f64>,
    /// The editor row's draft when each line was typed.
    pub heavy_typed: Vec<String>,
    /// The rows the live view held, by the provenance view's `Rows:`.
    pub heavy_rows: Option<u64>,
    /// How many rewrites the writer made while the keys were typed.
    pub heavy_written: u64,
    /// How many updates the view applied meanwhile, by the provenance view.
    pub heavy_updates: Option<u64>,
    /// How long the typing took.
    pub heavy_ms: f64,
    /// Live frames that changed the primary view while the keys were typed.
    pub heavy_frames: usize,
    /// The longest interval without one, from the first key on.
    pub heavy_longest_gap_ms: f64,

    /// `live.state_burst`: the files, one logical object each.
    pub burst_objects: usize,
    /// How long creating them took, outside every figure.
    pub burst_prepare_ms: f64,
    /// The rows the view held before the burst.
    pub burst_rows: Option<u64>,
    /// From `watch file` entered until the view held a row for every file.
    pub burst_mount_ms: Option<f64>,
    /// How many rewrites the burst made.
    pub burst_written: u64,
    /// How long making them took.
    pub burst_write_ms: f64,
    /// How many updates the view applied from the burst's start until it converged or stalled.
    pub burst_updates: Option<u64>,
    /// From the burst's start until the provenance view had applied every update it made;
    /// `None` when it never did.
    pub burst_converged_ms: Option<f64>,
    /// Each key typed during the burst.
    pub burst_keys: Vec<f64>,
    /// Each PageDown and the End after them, in the focused view during the burst.
    pub burst_navigation: Vec<f64>,
    /// The resident set before the burst.
    pub burst_rss_before: Option<u64>,
    /// And after it converged.
    pub burst_rss_after: Option<u64>,

    /// `live.state_churn`: the rows the view held when its rows began to come and go.
    pub churn_rows: Option<u64>,
    /// Each key typed while they did.
    pub churn_keys: Vec<f64>,
    /// How many identities left or joined meanwhile.
    pub churn_changes: u64,
    /// Over how long.
    pub churn_ms: f64,

    /// `live.append_burst`: the records appended.
    pub append_records: u64,
    /// How long appending them took.
    pub append_write_ms: f64,
    /// From the first write until the newest record was shown; `None` when it never was.
    pub append_shown_ms: Option<f64>,
    /// Frames the live view painted during the burst, by the trace.
    pub append_painted: Option<u64>,
    /// Frames it coalesced.
    pub append_coalesced: Option<u64>,
    /// Bytes it wrote.
    pub append_bytes: Option<u64>,
    /// Display records the view kept, by the provenance view.
    pub append_kept: Option<u64>,
    /// Against this limit.
    pub append_limit: Option<u64>,
    /// Their estimated size in MiB.
    pub append_mib: Option<f64>,
    /// Against this limit.
    pub append_limit_mib: Option<f64>,
    /// Records the view let go.
    pub append_let_go: Option<u64>,
    /// The resident set before the burst.
    pub append_rss_before: Option<u64>,
    /// And after the newest record was shown.
    pub append_rss_after: Option<u64>,
}

/// Runs v0.9's live scenarios against `binary` at a pseudo-terminal.
///
/// # Errors
///
/// Returns what could not be measured — a fixture that could not be written, the Deck that did
/// not start, or a screen that never showed what a step waited for — with the screen as it stood.
/// A burst that never converges is a figure, not an error.
pub fn measure_live(binary: &Path, plan: &LivePlan) -> Result<LiveMeasurement, String> {
    let mut measured = LiveMeasurement::default();
    keystroke_heavy(binary, plan, &mut measured)?;
    state_burst(binary, plan, &mut measured)?;
    state_churn(binary, plan, &mut measured)?;
    append_burst(binary, plan, &mut measured)?;
    Ok(measured)
}

/// `live.keystroke_heavy`.
fn keystroke_heavy(
    binary: &Path,
    plan: &LivePlan,
    measured: &mut LiveMeasurement,
) -> Result<(), String> {
    let lines: Vec<&str> = DECK_SCRIPT.iter().copied().take(plan.lines).collect();
    let home = ono_testkit::scratch();
    let files = populate(&home.path().join(HEAVY), "h", HEAVY_FILES)?;
    let (mut deck, mut prompt) = start(binary, home.path())?;
    let job = mount_watch(&mut deck, &mut prompt, HEAVY, HEAVY_FILES)?;
    measured.heavy_rows = provenance(&deck.screen).rows;

    // The rows on the screen first, then others: rows are in identity order (device and inode),
    // not in name order, and a heavy view is one whose shown rows change.
    let shown = shown_names(&deck.screen, "h");
    let mut rotation: Vec<PathBuf> = files
        .iter()
        .filter(|path| shown.iter().any(|name| path.ends_with(name)))
        .cloned()
        .collect();
    rotation.extend(
        files
            .iter()
            .filter(|path| !rotation.contains(path))
            .take(plan.heavy_rotation.saturating_sub(rotation.len()))
            .cloned()
            .collect::<Vec<_>>(),
    );
    let writer = Rewriter::spawn(rotation, plan.heavy_rate, None);
    // The writer at its pace, and the view drawing it, before the first key.
    deck.pump_for(Duration::from_millis(500));
    let before = provenance(&deck.screen).updates;
    let written = writer.written();
    deck.observe_primary(true);
    let started = Instant::now();
    let typed = type_lines(&mut deck, &prompt, &lines);
    measured.heavy_ms = millis(started.elapsed());
    deck.observe_primary(false);
    measured.heavy_written = writer.written() - written;
    let after = provenance(&deck.screen).updates;
    let stopped = writer.stop();
    (measured.heavy_keys, measured.heavy_typed) = typed?;
    stopped?;
    measured.heavy_updates = after.zip(before).map(|(after, before)| after - before);
    measured.heavy_frames = deck.primary_changes;
    measured.heavy_longest_gap_ms = deck.longest_gap_ms;
    cancel(&mut deck, job)?;
    deck.leave();
    drop(home);
    Ok(())
}

/// `live.state_burst`.
fn state_burst(
    binary: &Path,
    plan: &LivePlan,
    measured: &mut LiveMeasurement,
) -> Result<(), String> {
    let home = ono_testkit::scratch();
    let started = Instant::now();
    let files = populate(&home.path().join(BURST), "f", plan.burst_objects)?;
    measured.burst_prepare_ms = millis(started.elapsed());
    measured.burst_objects = files.len();
    let (mut deck, mut prompt) = start(binary, home.path())?;
    let entered = Instant::now();
    let job = mount_watch(&mut deck, &mut prompt, BURST, files.len())?;
    measured.burst_mount_ms = Some(millis(entered.elapsed()));
    deck.settle(QUIET);
    let shown = provenance(&deck.screen);
    measured.burst_rows = shown.rows;
    let before = shown.updates.unwrap_or(0);
    measured.burst_rss_before = resident(deck.pid());

    // Every file rewritten once before any twice: the burst touches as many objects as it can.
    let total = plan.burst_updates as u64;
    let writer = Rewriter::spawn(files, Some(BURST_RATE), Some(total));
    let burst = Instant::now();
    let mut converged: Option<f64> = None;
    let check = |deck: &Pty, converged: &mut Option<f64>| {
        if converged.is_none()
            && provenance(&deck.screen)
                .updates
                .is_some_and(|updates| updates >= before + total)
        {
            *converged = Some(millis(burst.elapsed()));
        }
    };

    let interacted = burst_interactions(&mut deck, &prompt, plan, measured, &mut |deck| {
        check(deck, &mut converged);
    });
    // The writer first, so a failed interaction does not leave it running.
    let (written, write_ms) = writer.finish()?;
    interacted?;
    measured.burst_written = written;
    measured.burst_write_ms = write_ms;

    // Until every update the burst made is applied, or the count stands still well after the
    // writer finished.
    let target = before + written;
    let mut last = provenance(&deck.screen).updates;
    let mut since = Instant::now();
    while converged.is_none() {
        deck.pump_for(Duration::from_millis(20));
        let now = provenance(&deck.screen).updates;
        if now.is_some_and(|updates| updates >= target) {
            converged = Some(millis(burst.elapsed()));
        } else if now != last {
            last = now;
            since = Instant::now();
        } else if since.elapsed() >= STALL || !deck.alive() {
            break;
        }
    }
    measured.burst_converged_ms = converged;
    deck.settle(QUIET);
    measured.burst_updates = provenance(&deck.screen)
        .updates
        .map(|updates| updates.saturating_sub(before));
    measured.burst_rss_after = resident(deck.pid());
    cancel(&mut deck, job)?;
    deck.leave();
    drop(home);
    Ok(())
}

/// The keys typed and the navigation made while the burst runs; `check` after every echo.
fn burst_interactions(
    deck: &mut Pty,
    prompt: &str,
    plan: &LivePlan,
    measured: &mut LiveMeasurement,
    check: &mut dyn FnMut(&Pty),
) -> Result<(), String> {
    let keys: Vec<char> = DECK_SCRIPT[0].chars().take(plan.burst_keys).collect();
    let mut draft = String::new();
    let mut previous: Option<Instant> = None;
    for character in keys {
        draft.push(character);
        if let Some(previous) = previous {
            deck.pump_for(KEY_INTERVAL.saturating_sub(previous.elapsed()));
        }
        let sent = Instant::now();
        previous = Some(sent);
        deck.send(&character.to_string())?;
        deck.wait(&format!("the editor row showing `{draft}`"), |screen| {
            draft_shown(screen, prompt, &draft)
        })?;
        measured.burst_keys.push(millis(sent.elapsed()));
        check(deck);
    }
    deck.send(CLEAR_LINE)?;
    deck.wait("the editor row cleared", |screen| {
        draft_shown(screen, prompt, "")
    })?;

    deck.send(FOCUS)?;
    deck.wait("the live view focused", |screen| {
        primary_header(screen).contains("Live view [focus]")
    })?;
    check(deck);
    for _ in 0..plan.burst_pages {
        let top = first_row(&deck.screen);
        let sent = Instant::now();
        deck.send(PAGE_DOWN)?;
        deck.wait("the view a page further down", |screen| {
            first_row(screen) > top
        })?;
        measured.burst_navigation.push(millis(sent.elapsed()));
        check(deck);
    }
    let sent = Instant::now();
    deck.send(END)?;
    deck.wait(
        "the view back at the latest, its first row on top",
        |screen| {
            let header = primary_header(screen);
            header.contains("LIVE") && !header.contains("BROWSING") && first_row(screen) == Some(1)
        },
    )?;
    measured.burst_navigation.push(millis(sent.elapsed()));
    check(deck);
    deck.send(BACK_TO_COMMAND)?;
    deck.wait("the command line focused", |screen| {
        screen.text().contains("Command [focus]")
    })?;
    check(deck);
    Ok(())
}

/// `live.state_churn`: keys typed beside a large table whose rows come and go — files removed and
/// created at [`CHURN_RATE`] a second — so its membership changes between nearly every two frames
/// and the view orders its rows again for each (ADR-1474; the run's performance review measured this
/// path apart from §37.1's rewrites, which change no membership).
fn state_churn(
    binary: &Path,
    plan: &LivePlan,
    measured: &mut LiveMeasurement,
) -> Result<(), String> {
    let home = ono_testkit::scratch();
    let directory = home.path().join(CHURN);
    let files = populate(&directory, "c", plan.churn_objects)?;
    let (mut deck, mut prompt) = start(binary, home.path())?;
    let job = mount_watch(&mut deck, &mut prompt, CHURN, files.len())?;
    deck.settle(QUIET);
    measured.churn_rows = provenance(&deck.screen).rows;

    let halt = Arc::new(AtomicBool::new(false));
    let changes = Arc::new(AtomicU64::new(0));
    let churner = {
        let (halt, changes, directory) =
            (Arc::clone(&halt), Arc::clone(&changes), directory.clone());
        std::thread::spawn(move || -> Result<f64, String> {
            let started = Instant::now();
            let mut number = 0u64;
            while !halt.load(Ordering::Relaxed) {
                let due = started.elapsed().as_micros() * u128::from(CHURN_RATE) / 1_000_000;
                while u128::from(number) < due {
                    // One leaves, one joins: the table keeps its size, its membership changes.
                    let gone = directory.join(format!("c{number:06}"));
                    let new = directory.join(format!("n{number:06}"));
                    std::fs::remove_file(&gone)
                        .map_err(|error| format!("cannot remove {}: {error}", gone.display()))?;
                    std::fs::write(&new, "0\n")
                        .map_err(|error| format!("cannot write {}: {error}", new.display()))?;
                    number += 1;
                    changes.store(number * 2, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(millis(started.elapsed()))
        })
    };
    let typed = (|| -> Result<(), String> {
        let keys: Vec<char> = DECK_SCRIPT[0].chars().take(plan.churn_keys).collect();
        let mut draft = String::new();
        // The table's order is being rebuilt before the first key is timed.
        deck.pump_for(Duration::from_millis(500));
        for character in keys {
            draft.push(character);
            deck.pump_for(KEY_INTERVAL);
            let sent = Instant::now();
            deck.send(&character.to_string())?;
            deck.wait(&format!("the editor row showing `{draft}`"), |screen| {
                draft_shown(screen, &prompt, &draft)
            })?;
            measured.churn_keys.push(millis(sent.elapsed()));
        }
        deck.send(CLEAR_LINE)?;
        deck.wait("the editor row cleared", |screen| {
            draft_shown(screen, &prompt, "")
        })
    })();
    halt.store(true, Ordering::Relaxed);
    measured.churn_ms = churner
        .join()
        .map_err(|_| "the churner panicked".to_owned())??;
    measured.churn_changes = changes.load(Ordering::Relaxed);
    typed?;
    cancel(&mut deck, job)?;
    deck.leave();
    drop(home);
    Ok(())
}

/// `live.append_burst`.
fn append_burst(
    binary: &Path,
    plan: &LivePlan,
    measured: &mut LiveMeasurement,
) -> Result<(), String> {
    let home = ono_testkit::scratch();
    let log = home.path().join(LOG);
    std::fs::write(&log, "").map_err(|error| format!("cannot write {LOG}: {error}"))?;
    let (mut deck, _) = start(binary, home.path())?;
    deck.send(&format!("tail file {LOG}\r"))?;
    deck.wait("the follower as the primary view", |screen| {
        let header = primary_header(screen);
        header.contains("Live view") && header.contains("LIVE")
    })?;
    show_side(&mut deck, PROVENANCE)?;
    deck.settle(QUIET);
    let trace = home.path().join(TRACE);
    let before = render_counts(&trace);
    measured.append_rss_before = resident(deck.pid());

    let count = plan.records as u64;
    let appender = {
        let log = log.clone();
        std::thread::spawn(move || -> Result<f64, String> {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&log)
                .map_err(|error| format!("cannot open {}: {error}", log.display()))?;
            let started = Instant::now();
            // A record a write: a follower sees as many appends as there are records.
            for number in 1..=count {
                file.write_all(record(number).as_bytes())
                    .map_err(|error| format!("cannot append: {error}"))?;
            }
            Ok(millis(started.elapsed()))
        })
    };
    let started = Instant::now();
    let shown = deck.wait(&format!("record {count}"), |screen| {
        newest_record(screen).is_some_and(|shown| shown >= count)
    });
    let elapsed = millis(started.elapsed());
    measured.append_write_ms = appender
        .join()
        .map_err(|_| "the appender panicked".to_owned())??;
    measured.append_records = count;
    if shown.is_ok() {
        measured.append_shown_ms = Some(elapsed);
    }
    deck.settle(QUIET);
    // No `live.render` yet before the burst is no frame painted yet.
    let before = before.unwrap_or_default();
    if let Some(after) = render_counts(&trace) {
        measured.append_painted = Some(after.0.saturating_sub(before.0));
        measured.append_coalesced = Some(after.1.saturating_sub(before.1));
        measured.append_bytes = Some(after.2.saturating_sub(before.2));
    }
    let shown = provenance(&deck.screen);
    measured.append_kept = shown.records;
    measured.append_limit = shown.records_limit;
    measured.append_mib = shown.mib;
    measured.append_limit_mib = shown.limit_mib;
    measured.append_let_go = shown.let_go;
    measured.append_rss_after = resident(deck.pid());
    deck.send(CTRL_C)?;
    deck.wait("the follower stopped", |screen| {
        !primary_header(screen).contains("LIVE")
    })?;
    deck.leave();
    drop(home);
    Ok(())
}

/// The scratch home's configuration — the provenance view as the side view — and a Deck started
/// on it with the presentation trace on; returns the Deck and its prompt.
fn start(binary: &Path, home: &Path) -> Result<(Pty, String), String> {
    let directory = home.join("ono");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create the configuration directory: {error}"))?;
    std::fs::write(
        directory.join("config.ono"),
        "set config deck.auxiliary = \"provenance\"\n",
    )
    .map_err(|error| format!("cannot write the configuration: {error}"))?;
    let configuration = directory.display().to_string();
    let trace = home.join(TRACE).display().to_string();
    let mut deck = Pty::start(
        binary,
        home,
        &[
            ("ONO_CONFIG_DIR", configuration.as_str()),
            (ono_core::trace::VARIABLE, trace.as_str()),
        ],
    )?;
    let prompt = deck.opened()?;
    Ok((deck, prompt))
}

/// `watch file <directory> &`, waited for until it is the primary view with a row for each of
/// `files` and the provenance view beside it; returns the job's number and updates `prompt`,
/// which counts the shell's jobs.
fn mount_watch(
    deck: &mut Pty,
    prompt: &mut String,
    directory: &str,
    files: usize,
) -> Result<u32, String> {
    deck.send(&format!("watch file {directory} &\r"))?;
    deck.wait(
        "the watch as the primary view, named by its job",
        |screen| {
            let header = primary_header(screen);
            header.contains("Live view")
                && header.contains("LIVE")
                && screen.text().contains("job #")
        },
    )?;
    let job = job_number(&deck.screen.text())
        .ok_or_else(|| format!("the live view names no job number:\n{}", deck.screen.text()))?;
    show_side(deck, PROVENANCE)?;
    let files = files as u64;
    deck.wait(&format!("a row for each of the {files} files"), |screen| {
        provenance(screen).rows.is_some_and(|rows| rows >= files)
    })?;
    // The prompt gains the job's count (`+1`) once the shell has drawn it again; it is read
    // between frames, with the cursor back on the editor row.
    let editor = usize::from(ROWS) - 2;
    let at_editor = |screen: &Screen| {
        screen.cursor_row() == editor && editor_row(screen).trim_end().ends_with('>')
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline
        && !(at_editor(&deck.screen) && editor_prompt(&deck.screen) != *prompt)
    {
        deck.pump_for(Duration::from_millis(5));
    }
    deck.wait("the cursor on the empty editor row", at_editor)?;
    *prompt = editor_prompt(&deck.screen);
    Ok(job)
}

/// The editor row up to the cursor: the prompt, while the draft is empty.
fn editor_prompt(screen: &Screen) -> String {
    editor_row(screen)
        .chars()
        .take(screen.cursor_column())
        .collect()
}

/// Back to the command line and `kill %job`, waited for until the view no longer says LIVE.
fn cancel(deck: &mut Pty, job: u32) -> Result<(), String> {
    deck.send(BACK_TO_COMMAND)?;
    deck.send(CLEAR_LINE)?;
    deck.send(&format!("kill %{job}\r"))?;
    deck.wait("the job cancelled", |screen| {
        !primary_header(screen).contains("LIVE")
    })
}

/// Shows the side view titled `title`: F2 until it is there, each press waited for.
fn show_side(deck: &mut Pty, title: &str) -> Result<(), String> {
    // Six side views cycle (v0.8 §8): seven presses reach any of them from any other.
    for _ in 0..7 {
        let before = side_title(&deck.screen);
        if before.as_deref() == Some(title) {
            return Ok(());
        }
        deck.send(F2)?;
        deck.wait(&format!("the next side view after {before:?}"), |screen| {
            side_title(screen) != before
        })?;
    }
    Err(format!(
        "F2 never showed the side view `{title}`:\n{}",
        deck.screen.text()
    ))
}

/// Writes `count` small files named `<prefix><number>` into `directory`, in name order.
fn populate(directory: &Path, prefix: &str, count: usize) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    (0..count)
        .map(|number| {
            let path = directory.join(format!("{prefix}{number:06}"));
            std::fs::write(&path, "0\n")
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
            Ok(path)
        })
        .collect()
}

/// A thread that rewrites files in turn — each rewrite one closed write, one update of the
/// watched file's state — at `rate` a second (or as fast as it can), until halted or, with a
/// `total`, until it made that many.
struct Rewriter {
    halt: Arc<AtomicBool>,
    written: Arc<AtomicU64>,
    thread: JoinHandle<Result<f64, String>>,
}

impl Rewriter {
    fn spawn(files: Vec<PathBuf>, rate: Option<u32>, total: Option<u64>) -> Self {
        let halt = Arc::new(AtomicBool::new(false));
        let written = Arc::new(AtomicU64::new(0));
        let thread = {
            let (halt, written) = (Arc::clone(&halt), Arc::clone(&written));
            std::thread::spawn(move || {
                let started = Instant::now();
                let mut number = 0u64;
                let limit = total.unwrap_or(u64::MAX);
                while !halt.load(Ordering::Relaxed) && number < limit && !files.is_empty() {
                    let due = rate.map_or(number + 256, |rate| {
                        let due = started.elapsed().as_micros() * u128::from(rate) / 1_000_000;
                        u64::try_from(due).unwrap_or(u64::MAX)
                    });
                    let due = due.min(limit);
                    while number < due {
                        let index = usize::try_from(number).unwrap_or(0) % files.len();
                        number += 1;
                        let path = &files[index];
                        // A size that moves with every rewrite, so a shown row changes visibly.
                        let width = usize::try_from(number % 64).unwrap_or(0) + 1;
                        std::fs::write(path, format!("{number:0width$}\n")).map_err(|error| {
                            format!("cannot rewrite {}: {error}", path.display())
                        })?;
                        written.store(number, Ordering::Relaxed);
                    }
                    if rate.is_some() {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
                Ok(millis(started.elapsed()))
            })
        };
        Self {
            halt,
            written,
            thread,
        }
    }

    fn written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }

    /// Halts the writer and waits for it.
    fn stop(self) -> Result<(), String> {
        self.halt.store(true, Ordering::Relaxed);
        self.finish().map(|_| ())
    }

    /// Waits for the writer to finish its total; returns how many it made and in how long.
    fn finish(self) -> Result<(u64, f64), String> {
        let elapsed = self
            .thread
            .join()
            .map_err(|_| "the rewriter panicked".to_owned())??;
        Ok((self.written.load(Ordering::Relaxed), elapsed))
    }
}

/// Record `number`: the number first, ten digits, padded to [`RECORD_BYTES`] with its newline.
fn record(number: u64) -> String {
    let mut text = format!("{number:010} live append burst record ");
    while text.len() < RECORD_BYTES - 1 {
        text.push('x');
    }
    text.push('\n');
    text
}

/// The highest record number the primary view shows.
fn newest_record(screen: &Screen) -> Option<u64> {
    screen
        .lines()
        .iter()
        .filter_map(|line| {
            let primary = line.split('│').next().unwrap_or_default().trim_start();
            let digits = primary.get(..10)?;
            digits
                .chars()
                .all(|character| character.is_ascii_digit())
                .then(|| digits.parse().ok())?
        })
        .max()
}

/// The `A` of the state table's `Rows A–B of N` line: the first row the view shows. Rows are in
/// identity order — a file's device and inode, not its name — so the line is what says where the
/// viewport stands.
fn first_row(screen: &Screen) -> Option<u64> {
    screen.lines().iter().find_map(|line| {
        let primary = line.split('│').next().unwrap_or_default().trim_start();
        let rest = primary.strip_prefix("Rows ")?;
        rest.contains(" of ").then(|| leading_number(rest))?
    })
}

/// The names starting with `prefix` the primary view shows, one a row.
fn shown_names(screen: &Screen, prefix: &str) -> Vec<String> {
    screen
        .lines()
        .iter()
        .filter_map(|line| {
            let word = line.split('│').next()?.split_whitespace().next()?;
            word.starts_with(prefix).then(|| word.to_owned())
        })
        .collect()
}

/// The primary view's header: the first row, left of the side view's frame.
fn primary_header(screen: &Screen) -> String {
    let lines = screen.lines();
    let first = lines.first().cloned().unwrap_or_default();
    match first.split_once('│') {
        Some((primary, _)) => primary.trim_end().to_owned(),
        None => first.trim_end().to_owned(),
    }
}

/// The side view's title: the first row, right of the frame; `None` when no side view is shown.
fn side_title(screen: &Screen) -> Option<String> {
    let lines = screen.lines();
    let (_, side) = lines.first()?.split_once('│')?;
    let side = side.trim();
    let side = side.strip_suffix(" [focus]").unwrap_or(side);
    (!side.is_empty()).then(|| side.to_owned())
}

/// The side view's lines, wrapped lines joined back: a continuation is indented by two blanks.
fn side_lines(screen: &Screen) -> Vec<String> {
    let lines = screen.lines();
    let Some(at) = lines
        .first()
        .and_then(|first| first.chars().position(|character| character == '│'))
    else {
        return Vec::new();
    };
    let mut joined: Vec<String> = Vec::new();
    for line in &lines {
        if line.chars().nth(at) != Some('│') {
            break;
        }
        let side: String = line.chars().skip(at + 1).collect();
        match (side.strip_prefix("  "), joined.last_mut()) {
            (Some(rest), Some(last)) => {
                last.push(' ');
                last.push_str(rest.trim());
            }
            _ => joined.push(side.trim().to_owned()),
        }
    }
    joined
}

/// What the provenance view says about a live view (v0.9 §22.5).
#[derive(Debug, Default)]
struct Provenance {
    updates: Option<u64>,
    rows: Option<u64>,
    records: Option<u64>,
    records_limit: Option<u64>,
    mib: Option<f64>,
    limit_mib: Option<f64>,
    let_go: Option<u64>,
}

/// The provenance view's counts, when it is the side view of a live view.
fn provenance(screen: &Screen) -> Provenance {
    let mut shown = Provenance::default();
    if side_title(screen).as_deref() != Some(PROVENANCE)
        || !primary_header(screen).contains("Live view")
    {
        return shown;
    }
    for line in side_lines(screen) {
        if let Some(rest) = line.strip_prefix("Updates applied: ") {
            shown.updates = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Rows: ") {
            shown.rows = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Let go by this view: ") {
            shown.let_go = leading_number(rest);
        } else if let Some(rest) = line.strip_prefix("Display history: ") {
            // `K of L records · X MiB of Y MiB (…)`
            let words: Vec<&str> = rest.split_whitespace().collect();
            if let [
                kept,
                "of",
                limit,
                "records",
                "·",
                bytes,
                "MiB",
                "of",
                bytes_limit,
                "MiB",
                ..,
            ] = words.as_slice()
            {
                shown.records = kept.parse().ok();
                shown.records_limit = limit.parse().ok();
                shown.mib = bytes.parse().ok();
                shown.limit_mib = bytes_limit.parse().ok();
            }
        }
    }
    shown
}

fn leading_number(text: &str) -> Option<u64> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The `N` of the first `job #N` in `text`.
fn job_number(text: &str) -> Option<u32> {
    let (_, rest) = text.split_once("job #")?;
    leading_number(rest).and_then(|number| u32::try_from(number).ok())
}

/// The last `live.render` counters of the trace: frames painted, coalesced, bytes written.
fn render_counts(trace: &Path) -> Option<(u64, u64, u64)> {
    let text = std::fs::read_to_string(trace).ok()?;
    let last = text
        .lines()
        .rfind(|line| line.contains("\"event\":\"live.render\""))?;
    let field = |name: &str| -> Option<u64> {
        last.split(&format!("\"{name}\":"))
            .nth(1)?
            .split([',', '}'])
            .next()?
            .trim()
            .parse()
            .ok()
    };
    Some((
        field("frames_painted")?,
        field("frames_coalesced")?,
        field("bytes_written")?,
    ))
}

/// Median, 95th and 99th percentile and maximum of `samples`, by nearest rank.
fn figures(samples: &[f64]) -> (f64, f64, f64, f64) {
    (
        crate::perf::percentile(samples, 50.0),
        crate::perf::percentile(samples, 95.0),
        crate::perf::percentile(samples, 99.0),
        samples.iter().copied().fold(0.0, f64::max),
    )
}

fn verdict(met: bool) -> &'static str {
    if met {
        "met"
    } else {
        "missed (reported, not gated)"
    }
}

fn mib(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || "unknown".to_owned(),
        |bytes| format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    )
}

fn count<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |value| value.to_string())
}

fn per_second(count: f64, milliseconds: f64) -> f64 {
    if milliseconds > 0.0 {
        count * 1000.0 / milliseconds
    } else {
        0.0
    }
}

impl LiveMeasurement {
    /// The rows `perf --deck --live` adds: each latency with its median, 95th and 99th percentile,
    /// maximum and sample count beside §29.2's targets, and each burst's figures.
    #[must_use]
    pub fn report(&self) -> String {
        let latency = |name: &str, samples: &[f64], what: &str| {
            let (median, p95, p99, max) = figures(samples);
            format!(
                "  {name:<24} median {median:>8.3} ms  p95 {p95:>8.3} ms  p99 {p99:>8.3} ms  max \
                 {max:>8.3} ms  over {} {what} — §29.2 p95 <= {P95_TARGET_MS} ms: {}; p99 <= \
                 {P99_TARGET_MS} ms: {}",
                samples.len(),
                verdict(!samples.is_empty() && p95 <= P95_TARGET_MS),
                verdict(!samples.is_empty() && p99 <= P99_TARGET_MS),
            )
        };
        let rss = |before: Option<u64>, after: Option<u64>| {
            let grown = match (before, after) {
                (Some(before), Some(after)) => format!(
                    " ({:+.1} MiB)",
                    (after as f64 - before as f64) / 1_048_576.0
                ),
                _ => String::new(),
            };
            format!("RSS before {}, after {}{grown}", mib(before), mib(after))
        };
        let arrived = !self.heavy_typed.is_empty()
            && self
                .heavy_typed
                .iter()
                .zip(DECK_SCRIPT)
                .all(|(shown, line)| shown == line);
        let heavy_rate = self
            .heavy_updates
            .map(|updates| per_second(updates as f64, self.heavy_ms));
        let heavy = format!(
            "{}\n  {:<24} {} lines typed at a key every {} ms, arrived whole: {}; meanwhile the \
             writer made {} rewrites ({:.0}/s) and the view applied {} updates ({}/s; heavy means \
             >= {HEAVY_RATE_TARGET:.0}/s: {}); {} live frames changed the primary view in {:.0} \
             ms of typing ({:.1}/s), longest interval without one {:.0} ms",
            latency(
                "live.keystroke_heavy",
                &self.heavy_keys,
                &format!(
                    "keys beside `watch file {HEAVY} &` over {HEAVY_FILES} files ({} rows)",
                    count(self.heavy_rows)
                ),
            ),
            "",
            self.heavy_typed.len(),
            KEY_INTERVAL.as_millis(),
            if arrived { "yes" } else { "no" },
            self.heavy_written,
            per_second(self.heavy_written as f64, self.heavy_ms),
            count(self.heavy_updates),
            heavy_rate.map_or_else(|| "unknown".to_owned(), |rate| format!("{rate:.0}")),
            if heavy_rate.is_some_and(|rate| rate >= HEAVY_RATE_TARGET) {
                "yes"
            } else {
                "no (reported, not gated)"
            },
            self.heavy_frames,
            self.heavy_ms,
            per_second(self.heavy_frames as f64, self.heavy_ms),
            self.heavy_longest_gap_ms,
        );
        let burst = format!(
            "  {:<24} {} logical objects (files, created in {:.0} ms; §37.1 asks {BURST_OBJECTS}), \
             the view held {} rows {} after `watch file {BURST} &`; a burst of {} rewrites in \
             {:.0} ms ({:.0}/s, §37.1 {BURST_RATE}/s): the view applied {} of them and showed \
             every one applied {}\n{}\n{}\n  {:<24} {}",
            "live.state_burst",
            self.burst_objects,
            self.burst_prepare_ms,
            count(self.burst_rows),
            self.burst_mount_ms
                .map_or_else(|| "never".to_owned(), |ms| format!("{ms:.0} ms")),
            self.burst_written,
            self.burst_write_ms,
            per_second(self.burst_written as f64, self.burst_write_ms),
            count(self.burst_updates),
            self.burst_converged_ms.map_or_else(
                || "never (reported, not gated)".to_owned(),
                |ms| format!("{ms:.0} ms after the burst began"),
            ),
            latency("", &self.burst_keys, "keys typed during the burst"),
            latency(
                "",
                &self.burst_navigation,
                "PageDown and End in the focused view during the burst",
            ),
            "",
            rss(self.burst_rss_before, self.burst_rss_after),
        );
        let painted = self.append_painted.unwrap_or(0);
        let append = format!(
            "  {:<24} {} records appended in {:.0} ms ({:.0}/s) to `tail file {LOG}` in the \
             foreground; the newest shown {}; frames painted {}, coalesced {} ({} records a \
             painted frame), {} bytes written; display history {} of {} records, {} of {} MiB, \
             let go {}; {}",
            "live.append_burst",
            self.append_records,
            self.append_write_ms,
            per_second(self.append_records as f64, self.append_write_ms),
            self.append_shown_ms.map_or_else(
                || "never (reported, not gated)".to_owned(),
                |ms| format!("{ms:.0} ms after the first write"),
            ),
            count(self.append_painted),
            count(self.append_coalesced),
            if painted > 0 {
                format!("{:.1}", self.append_records as f64 / painted as f64)
            } else {
                "unknown".to_owned()
            },
            count(self.append_bytes),
            count(self.append_kept),
            count(self.append_limit),
            count(self.append_mib),
            count(self.append_limit_mib),
            count(self.append_let_go),
            rss(self.append_rss_before, self.append_rss_after),
        );
        let churn = format!(
            "{}\n  {:<24} the view held {} rows; {} identities left or joined in {:.0} ms ({:.0}/s, \
             each a change of the table's membership)",
            latency(
                "live.state_churn",
                &self.churn_keys,
                &format!("keys beside `watch file {CHURN} &` while its rows came and went"),
            ),
            "",
            count(self.churn_rows),
            self.churn_changes,
            self.churn_ms,
            per_second(self.churn_changes as f64, self.churn_ms),
        );
        [
            heavy,
            burst,
            churn,
            append,
            "  method (live): real live sources of the shell — `watch file` over a directory the \
             harness rewrites, `tail file` of a log it appends to — with the provenance view as \
             the side view and the presentation trace on; update counts are the provenance view's \
             `Updates applied`, frame counts the trace's `live.render`. §29.2's targets are \
             SHOULDs on reference hardware: reported, not gated."
                .to_owned(),
        ]
        .join("\n")
    }
}
