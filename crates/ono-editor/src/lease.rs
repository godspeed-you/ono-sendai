//! The terminal lease: exclusive, reversible ownership of the terminal's modes (v0.8 §3.8, §14,
//! §15; ADR-1451).
//!
//! One owner at a time holds the terminal's presentation modes — raw input, bracketed paste, the
//! alternate screen and the hidden cursor — and gives back exactly what it took. The line editor
//! holds an *inline* lease while a line is read; a full-screen view or the Deck a *full-screen*
//! one. A job the shell hands the terminal to is not a lease holder: job control keeps the
//! foreground process group (`ono_process::Terminal`, v0.8 §17.1), and the holder steps aside for
//! it with [`Lease::hand_off`] and takes the terminal back with [`Lease::reacquire`].
//!
//! The rules the module keeps:
//!
//! - **One owner.** A second [`Lease::acquire`] while one is held is refused (§5.6, §14.1), never
//!   nested: an inner release would otherwise switch off the outer owner's raw mode.
//! - **Unwind what was applied.** Acquisition records every step it applied, and a failing step
//!   unwinds exactly those, in reverse (§15.1).
//! - **Release is idempotent.** Releasing twice, or releasing what is handed off, writes nothing
//!   the second time (§15.2, §41.2).
//! - **Errors converge towards restoration** (§14.4): a release step that fails does not stop the
//!   steps after it.
//! - **A panic restores** (§15.3): the first acquisition installs a panic hook that releases the
//!   held modes — from atomics and constant bytes, without waiting for a lock the panicking thread
//!   may hold — before the previous hook runs. A holder that catches panics of code it calls marks
//!   the call with [`contain_panics`], so a contained panic leaves the terminal alone.

use std::cell::Cell;
use std::fmt;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, Once};

use crossterm::QueueableCommand;
use crossterm::cursor;
use crossterm::event;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};

/// How the holder uses the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    full_screen: bool,
    bracketed_paste: bool,
}

impl Mode {
    /// Raw input on the normal screen, where the line editor and the inline pickers draw.
    #[must_use]
    pub const fn inline() -> Self {
        Self {
            full_screen: false,
            bracketed_paste: false,
        }
    }

    /// Raw input on the alternate screen with the cursor hidden: a full-screen view.
    #[must_use]
    pub const fn full_screen() -> Self {
        Self {
            full_screen: true,
            bracketed_paste: false,
        }
    }

    /// The same mode, with the terminal asked to mark pastes (v0.7 §20.5).
    #[must_use]
    pub const fn with_bracketed_paste(mut self, on: bool) -> Self {
        self.bracketed_paste = on;
        self
    }

    /// Whether the holder owns the whole screen.
    #[must_use]
    pub const fn is_full_screen(self) -> bool {
        self.full_screen
    }
}

/// Where the lease stands (§14.4), for diagnostics and the host-state dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Nobody holds the terminal's modes.
    Unowned,
    /// A holder has the modes applied.
    Owned,
    /// The holder stepped aside for a job the terminal was handed to.
    ChildOwned,
}

impl State {
    /// The state's name as the host-state dump spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            State::Unowned => "unowned",
            State::Owned => "owned",
            State::ChildOwned => "child",
        }
    }
}

/// Why the lease could not be acquired.
#[derive(Debug)]
pub enum LeaseError {
    /// Another holder has the terminal (§5.6).
    Held,
    /// A step failed; every step applied before it has been undone.
    Step {
        /// The step that failed.
        step: Step,
        /// What the terminal said.
        error: io::Error,
    },
}

impl fmt::Display for LeaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LeaseError::Held => formatter.write_str("the terminal is already held by another view"),
            LeaseError::Step { step, error } => {
                write!(formatter, "the terminal refused {}: {error}", step.name())
            }
        }
    }
}

impl std::error::Error for LeaseError {}

impl From<LeaseError> for io::Error {
    fn from(error: LeaseError) -> Self {
        match error {
            LeaseError::Step { error, .. } => error,
            held @ LeaseError::Held => io::Error::other(held.to_string()),
        }
    }
}

/// One step of acquisition, in the order it is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The line discipline switched off.
    Raw,
    /// Pastes marked by the terminal.
    Paste,
    /// The alternate screen entered.
    Screen,
    /// The cursor hidden.
    Cursor,
}

impl Step {
    const ALL: [Step; 4] = [Step::Raw, Step::Paste, Step::Screen, Step::Cursor];

    const fn bit(self) -> u8 {
        match self {
            Step::Raw => 1,
            Step::Paste => 2,
            Step::Screen => 4,
            Step::Cursor => 8,
        }
    }

    /// The step's name, as `ONO_TEST_LEASE_FAULT` and the trace spell it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Step::Raw => "raw",
            Step::Paste => "paste",
            Step::Screen => "alternate-screen",
            Step::Cursor => "cursor",
        }
    }
}

/// The steps applied right now, as bits of [`Step::bit`]: what a panic or a signal must undo.
static APPLIED: AtomicU8 = AtomicU8::new(0);

/// The lease's state as a number: 0 unowned, 1 owned, 2 handed off.
static STATE: AtomicU8 = AtomicU8::new(0);

/// Where the mode bytes go: standard output unless a holder named the terminal's own descriptor
/// (the Deck, whose standard output is captured, ADR-1455).
static OUTPUT: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Whether faults may be injected from the environment (`ONO_TEST_LEASE_FAULT`), allowed only for
/// a run that reads its test hooks (ADR-1332).
static FAULTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static PANIC_HOOK: Once = Once::new();

/// Whether the terminal left a cursor-position question unanswered (§16.4).
static SILENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// Whether this thread acquired the lease. Not cleared at release: a thread that held it and
    /// panics later finds nothing applied, and the restore is then a no-op.
    static HOLDS: Cell<bool> = const { Cell::new(false) };
    /// Whether this thread is inside [`contain_panics`].
    static CONTAINED: Cell<bool> = const { Cell::new(false) };
}

/// Exclusive ownership of the terminal's modes, released when dropped.
#[derive(Debug)]
pub struct Lease {
    mode: Mode,
    /// The steps this holder applied and has not undone.
    applied: u8,
    released: bool,
}

impl Lease {
    /// Takes the terminal for `mode`.
    ///
    /// # Errors
    ///
    /// [`LeaseError::Held`] while another holder has it; [`LeaseError::Step`] when the terminal
    /// refuses a step, after every step applied before it has been undone.
    pub fn acquire(mode: Mode) -> Result<Self, LeaseError> {
        if STATE
            .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(LeaseError::Held);
        }
        install_panic_hook();
        let mut lease = Self {
            mode,
            applied: 0,
            released: false,
        };
        if let Err(error) = lease.apply() {
            lease.unapply();
            STATE.store(0, Ordering::SeqCst);
            lease.released = true;
            return Err(error);
        }
        HOLDS.with(|holds| holds.set(true));
        trace("terminal.acquire", mode);
        Ok(lease)
    }

    /// A lease that holds nothing: every operation on it does nothing. For a holder built without
    /// a terminal — a test of its state, which must not touch the developer's terminal.
    #[must_use]
    pub const fn released() -> Self {
        Self {
            mode: Mode::inline(),
            applied: 0,
            released: true,
        }
    }

    /// The mode this lease holds the terminal in.
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Steps aside for a job the terminal is about to be handed to (§16.3 steps 1–4): the cursor
    /// shown, the alternate screen left, pastes unmarked and the line discipline back on, so the
    /// program finds the terminal as a shell leaves it. The holder keeps the lease.
    pub fn hand_off(&mut self) {
        if self.released || STATE.load(Ordering::SeqCst) != 1 {
            return;
        }
        self.unapply();
        STATE.store(2, Ordering::SeqCst);
        trace("child.handoff.begin", self.mode);
    }

    /// Takes the terminal back after the job (§16.3 steps 8–9), re-applying the holder's modes;
    /// also what a holder does after `SIGCONT` (§17.3). The caller redraws in full afterwards.
    ///
    /// # Errors
    ///
    /// [`LeaseError::Step`] when a step is refused; the steps applied before it are undone and the
    /// lease stays handed off, so the caller can fall back rather than draw on a half-owned
    /// terminal.
    pub fn reacquire(&mut self) -> Result<(), LeaseError> {
        if self.released {
            return Ok(());
        }
        // `reacquire:<step>` injects a fault into this step alone, not the first acquisition.
        if let Err(error) = self.apply_as("reacquire") {
            self.unapply();
            return Err(error);
        }
        STATE.store(1, Ordering::SeqCst);
        trace("child.handoff.end", self.mode);
        Ok(())
    }

    /// Re-applies every mode of this holder whether or not the terminal still has it: after the
    /// process was stopped and continued, another program may have reset them (§17.3).
    ///
    /// # Errors
    ///
    /// As [`Lease::reacquire`].
    pub fn reapply(&mut self) -> Result<(), LeaseError> {
        if self.released {
            return Ok(());
        }
        self.unapply();
        self.reacquire()
    }

    /// Where the cursor stands on the terminal's main screen, read while the lease is handed off
    /// and the shell has the terminal (before a job gets it, or after it gave it back); `None`
    /// when the terminal does not answer.
    #[must_use]
    pub fn main_screen_cursor(&self) -> Option<(u16, u16)> {
        // A terminal that once left the question unanswered is not asked again this session:
        // every question waits up to two seconds for an answer that does not come.
        if STATE.load(Ordering::SeqCst) != 2 || SILENT.load(Ordering::SeqCst) {
            return None;
        }
        let answered = crossterm::cursor::position().ok();
        if answered.is_none() {
            SILENT.store(true, Ordering::SeqCst);
        }
        answered
    }

    /// Prepares the main screen for a program while the lease is handed off: what it shows goes up
    /// into the terminal's scrollback and the cursor stands at its top-left corner, so whatever
    /// the program prints moves the cursor — on a full screen output would scroll and leave it
    /// where it stood (v0.8 §16.4, ADR-1459). Returns where the cursor then stands, `None` when
    /// the terminal does not answer.
    pub fn clear_main_screen_for_a_program(&mut self) -> Option<(u16, u16)> {
        let (column, row) = self.main_screen_cursor()?;
        if (column, row) != (0, 0) {
            let rows = crossterm::terminal::size().map_or(row + 1, |(_, rows)| rows);
            // From the last row, one line feed per row in use scrolls them all off the screen.
            let mut bytes = format!("\x1b[{rows};1H");
            bytes.push_str(&"\n".repeat(usize::from(row) + 1));
            bytes.push_str("\x1b[H");
            let _ = with_output(|out| {
                out.write_all(bytes.as_bytes())?;
                out.flush()
            });
        }
        self.main_screen_cursor()
    }

    /// Writes `prompt` on the main screen and waits for one key, with raw input for just that key,
    /// while the lease is handed off — so what a program printed can be read before the holder
    /// takes the screen back (v0.8 §16.4, ADR-1459).
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to or read.
    pub fn wait_for_key_on_main_screen(&mut self, prompt: &str) -> io::Result<()> {
        if STATE.load(Ordering::SeqCst) != 2 {
            return Ok(());
        }
        with_output(|out| {
            out.write_all(prompt.as_bytes())?;
            out.flush()
        })?;
        crossterm::terminal::enable_raw_mode()?;
        let read = loop {
            match crossterm::event::read() {
                Ok(crossterm::event::Event::Key(key))
                    if key.kind != crossterm::event::KeyEventKind::Release =>
                {
                    break Ok(());
                }
                Ok(_) => {}
                Err(error) => break Err(error),
            }
        };
        let _ = crossterm::terminal::disable_raw_mode();
        // The prompt line goes again, so the main screen keeps only what the program printed.
        let _ = with_output(|out| {
            out.write_all(b"\r\x1b[2K")?;
            out.flush()
        });
        read
    }

    /// Gives the terminal back (§15.2). Idempotent: a second call writes nothing.
    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        self.unapply();
        STATE.store(0, Ordering::SeqCst);
        trace("terminal.release", self.mode);
    }

    fn apply(&mut self) -> Result<(), LeaseError> {
        self.apply_as("acquire")
    }

    /// [`Lease::apply`], with faults injected under `phase`'s name.
    fn apply_as(&mut self, phase: &str) -> Result<(), LeaseError> {
        for step in Step::ALL {
            let wanted = match step {
                Step::Raw => true,
                Step::Paste => self.mode.bracketed_paste,
                Step::Screen | Step::Cursor => self.mode.full_screen,
            };
            if !wanted || self.applied & step.bit() != 0 {
                continue;
            }
            apply_step(step, phase).map_err(|error| LeaseError::Step { step, error })?;
            self.applied |= step.bit();
            APPLIED.fetch_or(step.bit(), Ordering::SeqCst);
        }
        // A full-screen holder's switches leave with its first frame, in one write, so nobody — a
        // person or a test reading the terminal — sees an empty alternate screen between them.
        if !self.mode.full_screen {
            flush();
        }
        Ok(())
    }

    /// Undoes the applied steps in reverse; a step that fails does not stop the ones after it.
    fn unapply(&mut self) {
        for step in Step::ALL.iter().rev() {
            if self.applied & step.bit() == 0 {
                continue;
            }
            let _ = unapply_step(*step);
            self.applied &= !step.bit();
            APPLIED.fetch_and(!step.bit(), Ordering::SeqCst);
        }
        flush();
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.release();
    }
}

/// Where the lease stands now.
#[must_use]
pub fn state() -> State {
    match STATE.load(Ordering::SeqCst) {
        1 => State::Owned,
        2 => State::ChildOwned,
        _ => State::Unowned,
    }
}

/// Sends the mode bytes to `file` from now on, or back to standard output with `None` — for a
/// holder whose standard output is not the terminal while it holds it (ADR-1455).
pub fn write_to(file: Option<std::fs::File>) {
    if let Ok(mut output) = OUTPUT.lock() {
        *output = file;
    }
}

/// Lets this run inject lease faults from `ONO_TEST_LEASE_FAULT` (ADR-1451 decision 10).
pub fn allow_fault_injection() {
    FAULTS.store(true, Ordering::SeqCst);
}

/// Runs `body` with a panic in it treated as contained: the caller catches it and keeps the
/// terminal, so the panic hook leaves the modes alone (v0.8 §33.1).
pub fn contain_panics<T>(body: impl FnOnce() -> T) -> T {
    let was = CONTAINED.with(|contained| contained.replace(true));
    let result = body();
    CONTAINED.with(|contained| contained.set(was));
    result
}

/// The bytes that undo the presentation modes held right now, for a process about to end without
/// unwinding (a fatal signal): the cursor shown, the alternate screen left, pastes unmarked. Raw
/// input is the line discipline's, which the caller restores from its saved attributes.
#[must_use]
pub fn release_bytes() -> String {
    release_sequence(APPLIED.load(Ordering::SeqCst)).to_owned()
}

/// The switches that undo the steps in `applied`, in release order — cursor shown, alternate
/// screen left, pastes unmarked — as one constant, so the panic path allocates nothing.
const fn release_sequence(applied: u8) -> &'static str {
    let cursor = applied & Step::Cursor.bit() != 0;
    let screen = applied & Step::Screen.bit() != 0;
    let paste = applied & Step::Paste.bit() != 0;
    match (cursor, screen, paste) {
        (false, false, false) => "",
        (false, false, true) => "\x1b[?2004l",
        (false, true, false) => "\x1b[?1049l",
        (false, true, true) => "\x1b[?1049l\x1b[?2004l",
        (true, false, false) => "\x1b[?25h",
        (true, false, true) => "\x1b[?25h\x1b[?2004l",
        (true, true, false) => "\x1b[?25h\x1b[?1049l",
        (true, true, true) => "\x1b[?25h\x1b[?1049l\x1b[?2004l",
    }
}

#[cfg(feature = "host-hooks")]
fn injected(step: Step, phase: &str) -> io::Result<()> {
    if !FAULTS.load(Ordering::SeqCst) {
        return Ok(());
    }
    let Some(fault) = std::env::var_os("ONO_TEST_LEASE_FAULT") else {
        return Ok(());
    };
    let wanted = format!("{phase}:{}", step.name());
    if fault
        .to_str()
        .is_some_and(|fault| fault.split(',').any(|one| one == wanted))
    {
        return Err(io::Error::other(format!("fault injected at {wanted}")));
    }
    Ok(())
}

/// Without the `host-hooks` feature no fault is ever injected.
#[cfg(not(feature = "host-hooks"))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "the same signature as the injecting build's"
)]
const fn injected(_step: Step, _phase: &str) -> io::Result<()> {
    Ok(())
}

fn apply_step(step: Step, phase: &str) -> io::Result<()> {
    injected(step, phase)?;
    match step {
        Step::Raw => crossterm::terminal::enable_raw_mode(),
        Step::Paste => with_output(|out| out.queue(event::EnableBracketedPaste).map(drop)),
        Step::Screen => with_output(|out| out.queue(EnterAlternateScreen).map(drop)),
        Step::Cursor => with_output(|out| out.queue(cursor::Hide).map(drop)),
    }
}

fn unapply_step(step: Step) -> io::Result<()> {
    let injected = injected(step, "release");
    let undone = match step {
        Step::Raw => crossterm::terminal::disable_raw_mode(),
        Step::Paste => with_output(|out| out.queue(event::DisableBracketedPaste).map(drop)),
        Step::Screen => with_output(|out| out.queue(LeaveAlternateScreen).map(drop)),
        Step::Cursor => with_output(|out| out.queue(cursor::Show).map(drop)),
    };
    // An injected release fault is reported after the step was still undone: a failing release
    // step must not leave its mode behind (§14.4).
    injected.and(undone)
}

fn with_output(body: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    let mut guard = OUTPUT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.as_mut() {
        Some(file) => body(file),
        None => body(&mut io::stdout()),
    }
}

fn flush() {
    let _ = with_output(|out| out.flush());
}

fn install_panic_hook() {
    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // A panic a holder contains is expected and handled where it is caught: it neither
            // restores the terminal nor writes a message onto a screen the holder still draws.
            if CONTAINED.with(Cell::get) {
                return;
            }
            // Only a panic on the thread holding the lease restores the terminal here. A worker's
            // panic that its pool catches (a tokio task, a plugin's loader thread) leaves a live
            // holder's terminal alone (§33.1); a holder on another thread restores for the panics
            // that end it in its own hook (the Deck's, for the shell's thread).
            if HOLDS.with(Cell::get) {
                restore_after_panic();
            }
            previous(info);
        }));
    });
}

/// Switches off every mode a lease holds, on the terminal itself — through the descriptor the
/// lease writes to when standard output is redirected (the Deck's capture) — without waiting for a
/// lock a stopped writer may hold: the path a death by signal takes, which runs no `Drop`
/// (§14.3, §15.3; ADR-1451 decision 7).
pub fn restore_now() {
    restore_after_panic();
}

/// Undoes the held modes from a panicking thread: no waiting on a lock (a `try_lock` on the output,
/// standard output's own unlocked write otherwise), constant bytes, then cooked input.
fn restore_after_panic() {
    if APPLIED.load(Ordering::SeqCst) == 0 {
        return;
    }
    let bytes = release_sequence(APPLIED.load(Ordering::SeqCst));
    if !bytes.is_empty() {
        match OUTPUT.try_lock() {
            Ok(mut guard) if guard.is_some() => {
                if let Some(file) = guard.as_mut() {
                    let _ = file.write_all(bytes.as_bytes());
                    let _ = file.flush();
                }
            }
            _ => {
                let mut out = io::stdout();
                let _ = out.write_all(bytes.as_bytes());
                let _ = out.flush();
            }
        }
    }
    if APPLIED.load(Ordering::SeqCst) & Step::Raw.bit() != 0 {
        let _ = crossterm::terminal::disable_raw_mode();
    }
    APPLIED.store(0, Ordering::SeqCst);
    STATE.store(0, Ordering::SeqCst);
}

/// A trace event of the lease (v0.8 §36.1), in a build with the `host-hooks` feature.
#[cfg_attr(
    not(feature = "host-hooks"),
    allow(unused_variables, reason = "no trace without the feature")
)]
fn trace(event: &str, mode: Mode) {
    #[cfg(feature = "host-hooks")]
    ono_core::trace::event(
        event,
        &[(
            "mode",
            ono_core::trace::Field::Word(if mode.full_screen {
                "full-screen"
            } else {
                "inline"
            }),
        )],
    );
}
