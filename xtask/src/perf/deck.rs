//! v0.8 §40's performance matrix for the Deck, measured as a person sees it (issue #252).
//!
//! The v0.7 keystroke rows ([`super::measure_keystrokes`]) time the editor inside this process and
//! leave the terminal out on purpose. §31.2's first budget is a different figure:
//!
//! > keypress -> visible editor update — <= 16 ms
//!
//! *Visible* is the word that matters, so everything here goes through the built `ono deck` at a
//! real pseudo-terminal of 120 × 40: a sample starts when the key is written to the pty and ends
//! when the bytes the Deck wrote back, replayed onto [`ono_testkit::Screen`], show what the key
//! asked for. The host thread, the row diff, the pty and this reader are all inside the figure.
//!
//! The five scenarios:
//!
//! - `deck.keystroke_static` (§40.1): a 100,000-value result in the primary view, drawn as the
//!   Deck draws it by default — v0.7's display preview of `render.table.max_rows` rows (ADR-1461)
//!   — and a fixed script typed character by character; each key until the editor row shows the
//!   new draft and the cursor stands after it.
//! - `deck.keystroke_live` (§40.2): the same script while `watch process --every 50ms` is the
//!   primary view, counting the live frames that changed the primary view while the keys were
//!   typed and the longest interval between two of them — coalescing is allowed, a stall is not.
//! - `deck.scroll_large_table` (§40.3): the 100,000-value result with `render.table.max_rows`
//!   raised to hold every row — the way ADR-1461 gives a user who wants to scroll through all of
//!   them — focused, and Down pressed for a bounded time; each key until the screen shows the next
//!   `Row N of M`. The resident set of the `ono` process is read before and after.
//! - `deck.resize_storm` (§40.4): many resizes of varying size, too small ones included, within a
//!   few seconds while the result is mounted; then the time from the last resize until the screen
//!   shows a composition of the final size, and whether the Deck is still there and echoes a key.
//! - `deck.redraw_bytes` (§40.7): the bytes written for one typed character against the bytes of
//!   a full redraw (Ctrl-L), each counted until the terminal is quiet again.
//!
//! §31.2 calls its figures "engineering targets, not protocol guarantees", so every comparison is
//! reported and none is gated. v0.9's live scenarios, which `perf --deck --live` adds, are in
//! [`live`].

use std::path::Path;
use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::{Guarded, Screen};

pub mod live;

/// The terminal every scenario starts at: §31.2's "typical 120x40".
pub const ROWS: u16 = 40;
/// See [`ROWS`].
pub const COLUMNS: u16 = 120;
/// How many values the large result holds: §40.1's "at least 100k logical rows".
pub const VALUES: usize = 100_000;
/// §31.2: keypress -> visible editor update, 95th percentile.
pub const KEYPRESS_P95_TARGET_MS: f64 = 16.0;
/// §31.2: resize -> useful redraw, 95th percentile.
pub const RESIZE_TARGET_MS: f64 = 100.0;
/// §40.3's "stable memory", stated as a bound: navigating a retained table for the scenario's
/// whole duration may grow the process's resident set by at most this much. Moving a selection
/// slices lines the view already holds (ADR-1461), so anything near this is a leak, not a cache.
pub const RSS_GROWTH_BOUND_BYTES: u64 = 16 * 1024 * 1024;
/// §40.7's "materially": a typed character's frame is at most this share of a full redraw.
pub const MATERIAL_SHARE: f64 = 0.25;
/// The size the resize storm ends at — a medium arrangement, so convergence means the Deck moved
/// from the wide layout it started in to another one (ADR-1457).
pub const FINAL_SIZE: (u16, u16) = (30, 100);

/// The lines typed, character by character: 235 keys, above §40.1's "type continuously" at the
/// 200 keys the run asks for.
pub const DECK_SCRIPT: &[&str] = &[
    "get process | where cpu > 10 | sort memory desc | take 5",
    "get service | where state == running | select name state",
    "get socket | where local_port < 1024 | sort local_port | count",
    "get file /etc | where size > 1KiB | select name size modified",
];

/// The command that mounts the large result: the fixture's JSON array decoded into values.
const MOUNT: &str = "cat big.json | from json\r";
/// The live view of §40.2: a synthetic existing stream, polled faster than a screen needs.
const LIVE: &str = "watch process --every 50ms\r";
const DOWN: &str = "\u{1b}[B";
/// Alt-O: next focus (ADR-1456).
const FOCUS: &str = "\u{1b}o";
const CLEAR_LINE: &str = "\u{15}";
const FULL_REDRAW: &str = "\u{c}";
const CTRL_C: &str = "\u{3}";
/// The end of a synchronized update: the Deck brackets every frame in mode 2026.
const FRAME_END: &[u8] = b"\x1b[?2026l";
/// The pace of §40.1's and §40.2's "type continuously": a key every 25 ms, 40 keys a second,
/// faster than a person types.
pub const KEY_INTERVAL: Duration = Duration::from_millis(25);
/// How long the terminal stays silent before a frame counts as complete.
const QUIET: Duration = Duration::from_millis(150);

/// How much of each scenario a run does.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckPlan {
    /// How many lines of [`DECK_SCRIPT`] are typed in §40.1 and §40.2.
    pub lines: usize,
    /// How long Down is pressed in §40.3.
    pub scroll: Duration,
    /// How many resizes §40.4 makes.
    pub resizes: usize,
    /// Within how long.
    pub storm: Duration,
    /// How many typed characters §40.7 counts.
    pub characters: usize,
    /// How many full redraws.
    pub redraws: usize,
}

impl DeckPlan {
    /// The recorded run: the whole script, Down for `seconds` (§40.3 says 30), 200 resizes within
    /// three seconds.
    #[must_use]
    pub fn recorded(seconds: u64) -> Self {
        Self {
            lines: DECK_SCRIPT.len(),
            scroll: Duration::from_secs(seconds),
            resizes: 200,
            storm: Duration::from_secs(3),
            characters: 20,
            redraws: 10,
        }
    }

    /// The test's run: every scenario, with small sample counts and ten seconds of navigation.
    #[must_use]
    pub fn short() -> Self {
        Self {
            lines: 1,
            scroll: Duration::from_secs(10),
            resizes: 20,
            storm: Duration::from_millis(400),
            characters: 3,
            redraws: 2,
        }
    }
}

/// What one run found. Times are milliseconds, sizes bytes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeckMeasurement {
    /// §40.1: each typed key beside the large result.
    pub keystroke_static: Vec<f64>,
    /// The editor row's draft when each line was typed: the script's line when it arrived whole.
    pub static_typed: Vec<String>,
    /// How many rows the large table has, read off the Deck's own `Row 1 of M`.
    pub table_rows: usize,
    /// §40.2: each typed key beside the live view.
    pub keystroke_live: Vec<f64>,
    /// See [`DeckMeasurement::static_typed`].
    pub live_typed: Vec<String>,
    /// Live frames that changed the primary view while the keys were typed.
    pub live_frames: usize,
    /// How long the typing took.
    pub live_ms: f64,
    /// The longest interval without a live frame while typing, from the first key on.
    pub live_longest_gap_ms: f64,
    /// §40.3: each Down until the next row was shown.
    pub scroll: Vec<f64>,
    /// The row selected when the time was up.
    pub scroll_last_row: usize,
    /// The `ono` process's resident set before navigating.
    pub rss_before: Option<u64>,
    /// And after.
    pub rss_after: Option<u64>,
    /// §40.4: how many resizes were made.
    pub resizes: usize,
    /// Within how long.
    pub storm_ms: f64,
    /// From the last resize until the screen showed a composition of the final size; `None` when
    /// it never did.
    pub converged_ms: Option<f64>,
    /// Whether the Deck was still running, still composed, and echoed a key after the storm.
    pub alive_after_storm: bool,
    /// §40.7: the bytes of each typed character's frame.
    pub character_bytes: Vec<usize>,
    /// The bytes of each full redraw.
    pub redraw_bytes: Vec<usize>,
    /// v0.9's live scenarios, when the run measured them ([`live::measure_live`]).
    pub live: Option<live::LiveMeasurement>,
}

/// Runs §40's scenarios against `binary` at a pseudo-terminal.
///
/// # Errors
///
/// Returns what could not be measured — the Deck did not start, or the screen never showed what a
/// step waited for — with the screen as it stood.
pub fn measure_deck(binary: &Path, plan: &DeckPlan) -> Result<DeckMeasurement, String> {
    let lines: Vec<&str> = DECK_SCRIPT.iter().copied().take(plan.lines).collect();
    let mut measured = DeckMeasurement::default();

    // §40.1, §40.7 and §40.4 share one session: the large result stays mounted throughout.
    let home = ono_testkit::scratch();
    write_fixture(home.path())?;
    let mut deck = Pty::start(binary, home.path(), &[])?;
    let prompt = deck.opened()?;
    deck.mount()?;
    (measured.keystroke_static, measured.static_typed) = type_lines(&mut deck, &prompt, &lines)?;
    redraw_bytes(&mut deck, &prompt, plan, &mut measured)?;
    resize_storm(&mut deck, &prompt, plan, &mut measured)?;
    deck.leave();
    drop(home);

    // §40.2.
    let home = ono_testkit::scratch();
    let mut deck = Pty::start(binary, home.path(), &[])?;
    let prompt = deck.opened()?;
    deck.send(LIVE)?;
    deck.wait_text("Live view")?;
    deck.pump_for(Duration::from_millis(500));
    deck.observe_primary(true);
    let started = Instant::now();
    (measured.keystroke_live, measured.live_typed) = type_lines(&mut deck, &prompt, &lines)?;
    measured.live_ms = millis(started.elapsed());
    deck.observe_primary(false);
    measured.live_frames = deck.primary_changes;
    measured.live_longest_gap_ms = deck.longest_gap_ms;
    deck.send(CTRL_C)?;
    deck.leave();
    drop(home);

    // §40.3.
    let home = ono_testkit::scratch();
    write_fixture(home.path())?;
    let rows = VALUES.to_string();
    let mut deck = Pty::start(
        binary,
        home.path(),
        &[("ONO_RENDER_TABLE_MAX_ROWS", rows.as_str())],
    )?;
    deck.opened()?;
    deck.mount()?;
    scroll(&mut deck, plan, &mut measured)?;
    deck.leave();
    drop(home);

    Ok(measured)
}

/// Writes the large result's source: a JSON array of [`VALUES`] small records.
fn write_fixture(home: &Path) -> Result<(), String> {
    let mut text = String::with_capacity(VALUES * 28);
    text.push('[');
    for id in 1..=VALUES {
        if id > 1 {
            text.push(',');
        }
        text.push_str(&format!("{{\"id\":{id},\"name\":\"row\"}}"));
    }
    text.push(']');
    std::fs::write(home.join("big.json"), text)
        .map_err(|error| format!("cannot write the fixture: {error}"))
}

/// Types `lines` character by character, timing every key until the editor row shows it; clears
/// the line after each, outside the timing. Returns the samples and each line as the editor row
/// showed it when its last key had arrived.
fn type_lines(
    deck: &mut Pty,
    prompt: &str,
    lines: &[&str],
) -> Result<(Vec<f64>, Vec<String>), String> {
    let mut samples = Vec::new();
    let mut typed = Vec::new();
    for line in lines {
        let mut draft = String::new();
        let mut previous: Option<Instant> = None;
        for character in line.chars() {
            draft.push(character);
            // Continuous typing at a steady pace, so keys land among the frames a live view
            // draws rather than in a burst between two of them.
            if let Some(previous) = previous {
                deck.pump_for(KEY_INTERVAL.saturating_sub(previous.elapsed()));
            }
            let sent = Instant::now();
            previous = Some(sent);
            deck.send(&character.to_string())?;
            deck.wait(&format!("the editor row showing `{draft}`"), |screen| {
                draft_shown(screen, prompt, &draft)
            })?;
            samples.push(millis(sent.elapsed()));
        }
        typed.push(current_draft(&deck.screen, prompt));
        deck.send(CLEAR_LINE)?;
        deck.wait("the editor row cleared", |screen| {
            draft_shown(screen, prompt, "")
        })?;
    }
    Ok((samples, typed))
}

/// §40.7: one typed character's frame and one full redraw's, each in bytes.
fn redraw_bytes(
    deck: &mut Pty,
    prompt: &str,
    plan: &DeckPlan,
    measured: &mut DeckMeasurement,
) -> Result<(), String> {
    deck.settle(QUIET);
    for _ in 0..plan.characters {
        let before = deck.received;
        deck.send("x")?;
        deck.wait("the typed character", |screen| {
            draft_shown(screen, prompt, "x")
        })?;
        deck.settle(QUIET);
        measured.character_bytes.push(deck.received - before);
        deck.send(CLEAR_LINE)?;
        deck.wait("the editor row cleared", |screen| {
            draft_shown(screen, prompt, "")
        })?;
        deck.settle(QUIET);
    }
    for _ in 0..plan.redraws {
        let before = deck.received;
        deck.send(FULL_REDRAW)?;
        deck.settle(QUIET);
        measured.redraw_bytes.push(deck.received - before);
    }
    Ok(())
}

/// §40.4: `plan.resizes` resizes of varying size within `plan.storm`, the last to
/// [`FINAL_SIZE`]; then how long until the screen shows that size composed.
fn resize_storm(
    deck: &mut Pty,
    prompt: &str,
    plan: &DeckPlan,
    measured: &mut DeckMeasurement,
) -> Result<(), String> {
    let (final_rows, final_columns) = FINAL_SIZE;
    // A fixed linear congruential sequence: the same storm on every run.
    let mut state: u32 = 0x2545_f491;
    let mut next = |below: u32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % below
    };
    let pause = plan.storm / u32::try_from(plan.resizes.max(1)).unwrap_or(u32::MAX);
    let started = Instant::now();
    let mut last = started;
    for index in 0..plan.resizes {
        let (rows, columns) = if index + 1 == plan.resizes {
            FINAL_SIZE
        } else {
            loop {
                // From far below the Deck's minimum (60 × 16) to well above the start.
                let rows = 8 + u16::try_from(next(56)).unwrap_or(0);
                let columns = 30 + u16::try_from(next(180)).unwrap_or(0);
                if (rows, columns) != FINAL_SIZE {
                    break (rows, columns);
                }
            }
        };
        deck.resize(rows, columns)?;
        last = Instant::now();
        measured.resizes += 1;
        // Reading keeps the pty from filling: a Deck blocked on its own writes is not a storm.
        deck.pump_for(pause);
    }
    measured.storm_ms = millis(last.saturating_duration_since(started));
    let composed = |screen: &Screen| composed_at(screen, prompt, final_rows, final_columns);
    if deck.wait("the final geometry", composed).is_ok() {
        measured.converged_ms = Some(millis(last.elapsed()));
    }
    // Alive: the process runs, a key still echoes, and the composition still stands.
    let echoed = deck.send("x").is_ok()
        && deck
            .wait("a key after the storm", |screen| {
                draft_shown(screen, prompt, "x")
            })
            .is_ok();
    measured.alive_after_storm = echoed && deck.alive() && composed(&deck.screen);
    let _ = deck.send(CLEAR_LINE);
    Ok(())
}

/// §40.3: the result focused, Down pressed for `plan.scroll`, each key until the next row shows.
fn scroll(deck: &mut Pty, plan: &DeckPlan, measured: &mut DeckMeasurement) -> Result<(), String> {
    deck.wait("the table's row count", |screen| {
        table_rows(&screen.text()).is_some()
    })?;
    let rows = table_rows(&deck.screen.text()).unwrap_or(0);
    measured.table_rows = rows;
    deck.send(FOCUS)?;
    let first = format!("Row 1 of {rows}");
    deck.wait("the result focused", |screen| {
        let text = screen.text();
        text.contains("[focus]") && text.contains(&first)
    })?;
    deck.settle(QUIET);
    measured.rss_before = resident(deck.pid());
    let started = Instant::now();
    let mut row = 1;
    while started.elapsed() < plan.scroll && row < rows {
        row += 1;
        let expected = format!("Row {row} of {rows}");
        let sent = Instant::now();
        deck.send(DOWN)?;
        deck.wait(&format!("`{expected}`"), |screen| {
            screen.text().contains(&expected)
        })?;
        measured.scroll.push(millis(sent.elapsed()));
    }
    measured.scroll_last_row = row;
    deck.settle(QUIET);
    measured.rss_after = resident(deck.pid());
    Ok(())
}

/// The `M` of the first `Row N of M` on the screen.
fn table_rows(text: &str) -> Option<usize> {
    let (_, rest) = text.split_once("Row ")?;
    let (_, rest) = rest.split_once(" of ")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Whether the editor row shows exactly `draft` after `prompt`, with the cursor after it.
fn draft_shown(screen: &Screen, prompt: &str, draft: &str) -> bool {
    let line = editor_row(screen);
    let expected = format!("{prompt}{draft}");
    line.starts_with(&expected)
        && line[expected.len()..].trim().is_empty()
        && screen.cursor_column() == prompt.chars().count() + draft.chars().count()
}

/// The draft the editor row shows.
fn current_draft(screen: &Screen, prompt: &str) -> String {
    let line = editor_row(screen);
    line.strip_prefix(prompt)
        .unwrap_or(&line)
        .trim_end()
        .to_owned()
}

/// The row the cursor stands on, padded with blanks up to the cursor: the screen model trims a
/// row's trailing blanks, and a prompt or a draft may end in one.
fn editor_row(screen: &Screen) -> String {
    let mut line = screen.cursor_line();
    let missing = screen.cursor_column().saturating_sub(line.chars().count());
    line.extend(std::iter::repeat_n(' ', missing));
    line
}

/// Whether the screen is the Deck composed at `rows` × `columns` (ADR-1457): the command rule a
/// full row wide two rows above the bottom, the editor row with the cursor below it, the status
/// line on the last row.
fn composed_at(screen: &Screen, prompt: &str, rows: u16, columns: u16) -> bool {
    let (rows, columns) = (usize::from(rows), usize::from(columns));
    let lines = screen.lines();
    if lines.len() != rows || rows < 3 {
        return false;
    }
    let rule = &lines[rows - 3];
    let ruled = rule.contains(" Command ")
        && (rule.starts_with('─') || rule.starts_with('-'))
        && rule.chars().count() == columns;
    ruled
        && screen.cursor_row() == rows - 2
        && lines[rows - 2].starts_with(prompt.trim_end())
        && !lines[rows - 1].trim().is_empty()
}

/// The resident set of a live process, from `/proc`.
fn resident(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok())
        .map(|kib| kib * 1024)
}

fn millis(elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() * 1000.0
}

/// `ono deck` at a pseudo-terminal, its bytes counted and replayed onto a screen model that
/// answers a cursor-position question as a terminal would.
pub(crate) struct Pty {
    session: Guarded<PtySession>,
    pub(crate) screen: Screen,
    /// Every byte the Deck wrote.
    received: usize,
    /// Synchronized frames completed.
    frames: usize,
    /// The last bytes read, so a frame's end split across two reads is still seen once.
    tail: Vec<u8>,
    /// The start of a UTF-8 character split across two reads.
    partial: Vec<u8>,
    patience: Duration,
    /// Whether frames that change the primary view are counted.
    observing: bool,
    primary: String,
    primary_changes: usize,
    last_change: Option<Instant>,
    longest_gap_ms: f64,
}

impl Pty {
    pub(crate) fn start(
        binary: &Path,
        home: &Path,
        environment: &[(&str, &str)],
    ) -> Result<Self, String> {
        let mut command = Command::new(binary)
            .arg("deck")
            .env("HOME", home.display().to_string())
            .env("XDG_CONFIG_HOME", home.join("xdg").display().to_string())
            .env("XDG_STATE_HOME", home.join("state").display().to_string())
            .env("XDG_DATA_HOME", home.join("data").display().to_string())
            .env("XDG_CACHE_HOME", home.join("cache").display().to_string())
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .env_remove("COLUMNS")
            .env_remove("LINES")
            .env_remove("ONO_CONFIG")
            .env_remove("ONO_CONFIG_DIR")
            .env_remove("ONO_RENDER_TABLE_MAX_ROWS")
            .env_remove(ono_core::trace::VARIABLE)
            .current_dir(home);
        for (name, value) in environment {
            command = command.env(*name, *value);
        }
        let session = Executor::detached()
            .run_pty(&command, WindowSize::new(ROWS, COLUMNS))
            .map_err(|error| format!("cannot start `{} deck`: {error}", binary.display()))?;
        Ok(Self {
            session: Guarded::new(session, PtySession::pid),
            screen: Screen::new(usize::from(ROWS), usize::from(COLUMNS)),
            received: 0,
            frames: 0,
            tail: Vec::new(),
            partial: Vec::new(),
            patience: ono_testkit::under_load(Duration::from_secs(60)),
            observing: false,
            primary: String::new(),
            primary_changes: 0,
            last_change: None,
            longest_gap_ms: 0.0,
        })
    }

    /// Waits for the empty Deck and returns the editor's prompt, as the editor row shows it.
    pub(crate) fn opened(&mut self) -> Result<String, String> {
        self.wait_text("No result yet")?;
        self.wait("the editor row", |screen| editor_row(screen).contains("> "))?;
        self.settle(QUIET);
        Ok(editor_row(&self.screen)
            .chars()
            .take(self.screen.cursor_column())
            .collect())
    }

    /// Mounts the large result and waits until the command has finished with it shown.
    fn mount(&mut self) -> Result<(), String> {
        self.send(MOUNT)?;
        self.wait("the large result retained and shown", |screen| {
            let text = screen.text();
            text.contains("Result @-1") && !text.contains("Running ")
        })?;
        self.settle(QUIET);
        Ok(())
    }

    pub(crate) fn pid(&self) -> u32 {
        self.session.pid()
    }

    pub(crate) fn send(&mut self, text: &str) -> Result<(), String> {
        self.session
            .write_all(text.as_bytes())
            .map_err(|error| format!("cannot type into the pty: {error}"))
    }

    pub(crate) fn resize(&mut self, rows: u16, columns: u16) -> Result<(), String> {
        self.session
            .resize(WindowSize::new(rows, columns))
            .map_err(|error| format!("cannot resize the pty: {error}"))?;
        self.screen.resize(usize::from(rows), usize::from(columns));
        Ok(())
    }

    /// Whether the process is still running.
    pub(crate) fn alive(&mut self) -> bool {
        matches!(self.session.try_wait(), Ok(None))
    }

    /// Reads what arrived within `budget`; `false` once the terminal is closed.
    fn pump(&mut self, budget: Duration) -> bool {
        let mut buffer = [0u8; 65536];
        match self.session.read_timeout(&mut buffer, budget) {
            Ok(Some(0)) | Err(_) => false,
            Ok(Some(count)) => {
                self.take(&buffer[..count]);
                true
            }
            Ok(None) => true,
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        self.received += bytes.len();
        let mut window = std::mem::take(&mut self.tail);
        window.extend_from_slice(bytes);
        let ended = window
            .windows(FRAME_END.len())
            .filter(|candidate| *candidate == FRAME_END)
            .count();
        self.tail = window[window.len().saturating_sub(FRAME_END.len() - 1)..].to_vec();
        self.frames += ended;

        self.partial.extend_from_slice(bytes);
        let text = match std::str::from_utf8(&self.partial) {
            Ok(text) => {
                let text = text.to_owned();
                self.partial.clear();
                text
            }
            Err(error) if error.error_len().is_none() => {
                let valid = error.valid_up_to();
                let text = String::from_utf8_lossy(&self.partial[..valid]).into_owned();
                self.partial.drain(..valid);
                text
            }
            Err(_) => {
                let text = String::from_utf8_lossy(&self.partial).into_owned();
                self.partial.clear();
                text
            }
        };
        let answers = self.screen.feed(&text);
        if !answers.is_empty() {
            let _ = self.session.write_all(answers.as_bytes());
        }
        if self.observing && ended > 0 {
            self.observe();
        }
    }

    /// Counts a frame that changed the primary view: the rows above the command rule, left of the
    /// auxiliary's frame.
    fn observe(&mut self) {
        let lines = self.screen.lines();
        let separator = lines
            .first()
            .and_then(|header| header.chars().position(|character| character == '│'));
        let primary: Vec<String> = lines
            .iter()
            .take_while(|line| !line.contains(" Command "))
            .map(|line| match separator {
                Some(at) => line.chars().take(at).collect(),
                None => line.clone(),
            })
            .collect();
        let primary = primary.join("\n");
        if primary != self.primary {
            self.primary = primary;
            let now = Instant::now();
            if let Some(last) = self.last_change {
                self.longest_gap_ms = self.longest_gap_ms.max(millis(now - last));
            }
            self.last_change = Some(now);
            self.primary_changes += 1;
        }
    }

    /// Starts or stops counting live frames; starting resets the count to this instant.
    fn observe_primary(&mut self, on: bool) {
        if on {
            self.observing = true;
            self.primary_changes = 0;
            self.longest_gap_ms = 0.0;
            self.last_change = Some(Instant::now());
            self.primary = String::new();
            self.observe();
            self.primary_changes = 0;
        } else {
            if let Some(last) = self.last_change {
                self.longest_gap_ms = self.longest_gap_ms.max(millis(last.elapsed()));
            }
            self.observing = false;
        }
    }

    /// Reads until `ready` holds for the screen, or fails naming `what` and the screen.
    pub(crate) fn wait(
        &mut self,
        what: &str,
        ready: impl Fn(&Screen) -> bool,
    ) -> Result<(), String> {
        let deadline = Instant::now() + self.patience;
        loop {
            if ready(&self.screen) {
                return Ok(());
            }
            if Instant::now() >= deadline || !self.pump(Duration::from_millis(5)) {
                return if ready(&self.screen) {
                    Ok(())
                } else {
                    Err(format!(
                        "the screen never showed {what}; it shows (cursor at row {}, column \
                         {}):\n{}",
                        self.screen.cursor_row(),
                        self.screen.cursor_column(),
                        self.screen.text()
                    ))
                };
            }
        }
    }

    pub(crate) fn wait_text(&mut self, needle: &str) -> Result<(), String> {
        self.wait(&format!("`{needle}`"), |screen| {
            screen.text().contains(needle)
        })
    }

    /// Reads for `budget`, whatever arrives.
    pub(crate) fn pump_for(&mut self, budget: Duration) {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if !self.pump(left.min(Duration::from_millis(5))) {
                return;
            }
        }
    }

    /// Reads until nothing has arrived for `quiet`.
    pub(crate) fn settle(&mut self, quiet: Duration) {
        let deadline = Instant::now() + self.patience;
        let mut last = self.received;
        let mut since = Instant::now();
        while Instant::now() < deadline {
            if !self.pump(Duration::from_millis(5)) {
                return;
            }
            if self.received == last {
                if since.elapsed() >= quiet {
                    return;
                }
            } else {
                last = self.received;
                since = Instant::now();
            }
        }
    }

    /// Leaves the Deck and the shell; what does not go in time ends with the guard.
    fn leave(mut self) {
        let _ = self.send("\u{7}\u{15}exit\r");
        self.pump_for(Duration::from_millis(300));
    }
}

impl DeckMeasurement {
    /// The report `perf --deck` prints: each figure beside §31.2's target, met or missed.
    #[must_use]
    pub fn report(&self) -> String {
        let verdict = |met: bool| {
            if met {
                "met"
            } else {
                "missed (reported, not gated)"
            }
        };
        let latency = |name: &str, samples: &[f64], what: &str| {
            let (median, p95) = super::KeystrokeLatency::figures(samples);
            format!(
                "  {name:<24} median {median:>8.3} ms  p95 {p95:>8.3} ms  over {} {what} — §31.2 \
                 keypress -> visible update p95 <= {KEYPRESS_P95_TARGET_MS} ms: {}",
                samples.len(),
                verdict(!samples.is_empty() && p95 <= KEYPRESS_P95_TARGET_MS)
            )
        };
        let mib = |bytes: Option<u64>| {
            bytes.map_or_else(
                || "unknown".to_owned(),
                |bytes| format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
            )
        };
        let growth = match (self.rss_before, self.rss_after) {
            (Some(before), Some(after)) => {
                let grown = after.saturating_sub(before);
                format!(
                    "grew {:.1} MiB, bound {} MiB: {}",
                    grown as f64 / 1_048_576.0,
                    RSS_GROWTH_BOUND_BYTES / 1_048_576,
                    if grown <= RSS_GROWTH_BOUND_BYTES {
                        "within"
                    } else {
                        "outside (reported, not gated)"
                    }
                )
            }
            _ => "not read".to_owned(),
        };
        let bytes_median = |samples: &[usize]| {
            let as_float: Vec<f64> = samples.iter().map(|bytes| *bytes as f64).collect();
            super::median(&as_float)
        };
        let (character, full) = (
            bytes_median(&self.character_bytes),
            bytes_median(&self.redraw_bytes),
        );
        let share = if full > 0.0 { character / full } else { 0.0 };
        let (rows, columns) = FINAL_SIZE;
        let whole = |typed: &[String]| {
            let arrived = !typed.is_empty()
                && typed
                    .iter()
                    .zip(DECK_SCRIPT)
                    .all(|(shown, line)| shown == line);
            format!(
                "  {:<24} {} lines typed at a key every {} ms, arrived whole: {}",
                "",
                typed.len(),
                KEY_INTERVAL.as_millis(),
                if arrived { "yes" } else { "no" }
            )
        };
        [
            format!(
                "{}\n{}",
                latency(
                    "deck.keystroke_static",
                    &self.keystroke_static,
                    &format!("keys beside a {VALUES}-value result (v0.7 display preview)"),
                ),
                whole(&self.static_typed)
            ),
            format!(
                "{}\n{}; {} live frames changed the primary view in {:.0} ms of typing ({:.1}/s), \
                 longest interval without one {:.0} ms",
                latency(
                    "deck.keystroke_live",
                    &self.keystroke_live,
                    "keys beside `watch process --every 50ms`",
                ),
                whole(&self.live_typed),
                self.live_frames,
                self.live_ms,
                if self.live_ms > 0.0 {
                    self.live_frames as f64 * 1000.0 / self.live_ms
                } else {
                    0.0
                },
                self.live_longest_gap_ms
            ),
            format!(
                "{}\n  {:<24} Row 1 -> Row {} of {}; RSS before {}, after {}: {growth}",
                latency(
                    "deck.scroll_large_table",
                    &self.scroll,
                    "Down keys (render.table.max_rows raised to hold every row)",
                ),
                "",
                self.scroll_last_row,
                self.table_rows,
                mib(self.rss_before),
                mib(self.rss_after),
            ),
            format!(
                "  {:<24} {} resizes in {:.0} ms ending at {columns}x{rows}; composed at the final \
                 size {} after the last resize — §31.2 resize -> useful redraw <= {RESIZE_TARGET_MS} \
                 ms: {}; alive and echoing afterwards: {}",
                "deck.resize_storm",
                self.resizes,
                self.storm_ms,
                self.converged_ms
                    .map_or_else(|| "never".to_owned(), |ms| format!("{ms:.3} ms")),
                verdict(self.converged_ms.is_some_and(|ms| ms <= RESIZE_TARGET_MS)),
                if self.alive_after_storm { "yes" } else { "no" },
            ),
            format!(
                "  {:<24} one typed character median {character:.0} bytes over {}, a full redraw \
                 (Ctrl-L) median {full:.0} bytes over {}: the character is {:.1} % of a full \
                 redraw (ratio {:.1}) — §40.7 damage redraw SHOULD materially reduce traffic \
                 (at most {:.0} %): {}",
                "deck.redraw_bytes",
                self.character_bytes.len(),
                self.redraw_bytes.len(),
                share * 100.0,
                if character > 0.0 { full / character } else { 0.0 },
                MATERIAL_SHARE * 100.0,
                verdict(full > 0.0 && share <= MATERIAL_SHARE),
            ),
            "  method: the built `ono deck` at a 120x40 pseudo-terminal; a sample runs from the \
             key written to the pty until the Deck's bytes, replayed onto a screen model, show its \
             effect — the editor row with the new draft and the cursor after it, or the next \
             `Row N of M`. Targets are §31.2's engineering targets: reported, not gated."
                .to_owned(),
        ]
        .into_iter()
        .chain(self.live.as_ref().map(live::LiveMeasurement::report))
        .collect::<Vec<_>>()
        .join("\n")
    }
}
