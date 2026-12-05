//! The only part of the editor that knows a terminal exists.
//!
//! Everything above this module is decided by [`crate::Editor`]. This layer translates a
//! `crossterm` event into a [`KeyPress`], and paints a [`Frame`] where the previous one stood.
//! It holds no editing state and makes no editing decision, which is what keeps the editor
//! testable without a PTY.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crossterm::cursor;
use crossterm::event::{Event, KeyEvent, KeyEventKind, KeyModifiers, read};
use crossterm::terminal::{Clear, ClearType, disable_raw_mode, enable_raw_mode, size};
use crossterm::{QueueableCommand, event};

use crate::frame::Frame;
use crate::key::{KeyCode, KeyPress, Modifiers};

/// Translates a terminal key event into a key press the editor understands.
///
/// Returns `None` for an event the editor has no use for — a key release, or a key the terminal
/// reports that has no editing meaning.
#[must_use]
pub fn key_press(key: KeyEvent) -> Option<KeyPress> {
    if matches!(key.kind, KeyEventKind::Release) {
        return None;
    }
    let code = match key.code {
        event::KeyCode::Char(character) => KeyCode::Char(character),
        event::KeyCode::Enter => KeyCode::Enter,
        event::KeyCode::Tab => KeyCode::Tab,
        event::KeyCode::BackTab => KeyCode::BackTab,
        event::KeyCode::Backspace => KeyCode::Backspace,
        event::KeyCode::Delete => KeyCode::Delete,
        event::KeyCode::Insert => KeyCode::Insert,
        event::KeyCode::Left => KeyCode::Left,
        event::KeyCode::Right => KeyCode::Right,
        event::KeyCode::Up => KeyCode::Up,
        event::KeyCode::Down => KeyCode::Down,
        event::KeyCode::Home => KeyCode::Home,
        event::KeyCode::End => KeyCode::End,
        event::KeyCode::PageUp => KeyCode::PageUp,
        event::KeyCode::PageDown => KeyCode::PageDown,
        event::KeyCode::Esc => KeyCode::Esc,
        event::KeyCode::F(number) => KeyCode::Function(number),
        _ => return None,
    };
    let mut modifiers = Modifiers::NONE;
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        modifiers = modifiers.with_ctrl();
    }
    if key.modifiers.contains(KeyModifiers::ALT) {
        modifiers = modifiers.with_alt();
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        modifiers = modifiers.with_shift();
    }
    Some(KeyPress::new(code, modifiers))
}

/// Blocks until the terminal reports a key the editor can use.
///
/// # Errors
///
/// Fails when the terminal cannot be read.
pub fn read_key() -> io::Result<KeyPress> {
    loop {
        if let Event::Key(key) = read()?
            && let Some(press) = key_press(key)
        {
            return Ok(press);
        }
    }
}

/// What the line editor reads: a key, or a paste the terminal delimited (v0.7 §20.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A key the editor can act on.
    Key(KeyPress),
    /// Text the terminal says was pasted rather than typed.
    Paste(String),
    /// The terminal changed size: a frame of more than one row is drawn again for the size it is
    /// now (ADR-1233, ADR-1290).
    Resize,
}

/// Blocks until the terminal reports a key the editor can use, or a bracketed paste.
///
/// # Errors
///
/// Fails when the terminal cannot be read.
pub fn read_input() -> io::Result<Input> {
    loop {
        let held = HELD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let event = match held {
            Some(event) => event,
            None => read()?,
        };
        match event {
            Event::Key(key) => {
                if let Some(press) = key_press(key) {
                    return Ok(Input::Key(press));
                }
            }
            Event::Paste(text) => return Ok(Input::Paste(with_its_tail(text)?)),
            Event::Resize(columns, rows) => {
                trace_resize(columns.into(), rows.into());
                return Ok(Input::Resize);
            }
            _ => {}
        }
    }
}

/// A resize read while a paste's tail was collected: the next read's.
static HELD: std::sync::Mutex<Option<Event>> = std::sync::Mutex::new(None);

/// `text` with what was already waiting behind it when its end was read. A paste-end sequence
/// inside the pasted data cannot be told from the real one — a terminal or a multiplexer that
/// passes ESC through ends the paste there — and the rest of the paste is then already waiting:
/// it arrived in the same write. So everything the terminal holds at that moment is the paste's —
/// a character is text, CR, LF, Ctrl-J and Ctrl-M are pasted newlines, held until Enter, and any
/// other key (Ctrl-U, Backspace, an arrow, Esc) is dropped rather than read as typed: it ends
/// nothing, so what follows it stays the paste's too. A resize is kept for the next read. Only a
/// key that arrives after what was waiting, the Enter a program sends to run the paste, is a key
/// (v0.7 §20.5; FINAL-SEC N3, DELTA-REV SF2 and SF3, RE-REV S1, ADR-1344, ADR-1391).
fn with_its_tail(mut text: String) -> io::Result<String> {
    // Asked with the shortest look the reader knows, which hands over only what is waiting.
    while event::poll(SHORTEST_LOOK)? {
        let event = read()?;
        match &event {
            Event::Key(key) if key.kind == KeyEventKind::Release => {}
            Event::Key(key) => text.extend(pasted(key)),
            Event::Paste(more) => text.push_str(more),
            Event::Resize(..) => {
                *HELD
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(event);
            }
            _ => {}
        }
    }
    Ok(text)
}

/// The character `key` stands for in pasted text, where it is one: in raw mode a line feed
/// arrives as Ctrl-J and a carriage return as Enter or Ctrl-M, and each is a newline of the paste.
fn pasted(key: &event::KeyEvent) -> Option<char> {
    let modifiers = key.modifiers - KeyModifiers::SHIFT;
    match key.code {
        event::KeyCode::Char('j' | 'm') if modifiers == KeyModifiers::CONTROL => Some('\n'),
        _ if !modifiers.is_empty() => None,
        event::KeyCode::Char(character) => Some(character),
        event::KeyCode::Enter => Some('\n'),
        event::KeyCode::Tab => Some('\t'),
        _ => None,
    }
}

/// v0.7 §34.2's `presentation.resize`: the size the terminal now reports (ADR-1268).
fn trace_resize(columns: u64, rows: u64) {
    ono_core::trace::event(
        "presentation.resize",
        &[
            ("columns", ono_core::trace::Field::Count(columns)),
            ("rows", ono_core::trace::Field::Count(rows)),
        ],
    );
}

/// Bracketed paste, switched off again when this value is dropped (v0.7 §20.5, ADR-1145).
///
/// The terminal then marks a paste, and a newline inside it reaches the editor as text rather
/// than as Enter. It is held only while a line is being read: a program the shell runs finds the
/// terminal without it, as it would under any other shell, so Ono never leaves a child a mode it
/// did not ask for (v0.7 §43.4).
#[derive(Debug)]
pub struct BracketedPaste {
    _private: (),
}

impl BracketedPaste {
    /// Asks the terminal to mark pastes.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn enable() -> io::Result<Self> {
        let mut out = io::stdout();
        out.queue(event::EnableBracketedPaste)?;
        out.flush()?;
        PASTE_ON.store(true, Ordering::SeqCst);
        Ok(Self { _private: () })
    }
}

impl Drop for BracketedPaste {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let _ = out.queue(event::DisableBracketedPaste);
        let _ = out.flush();
        PASTE_ON.store(false, Ordering::SeqCst);
    }
}

/// Whether a [`BracketedPaste`] guard holds the terminal in paste mode right now.
static PASTE_ON: AtomicBool = AtomicBool::new(false);

/// Whether an [`AlternateScreen`] guard holds the terminal on the alternate screen right now.
static SCREEN_ON: AtomicBool = AtomicBool::new(false);

/// The bytes that switch off every terminal mode a guard of this module holds on right now —
/// bracketed paste, the alternate screen and its hidden cursor — or nothing.
///
/// For a process ending without unwinding, whose guards' `Drop` never runs: a signal that ends the
/// shell at the prompt must not leave the terminal it goes back to in paste mode or on the
/// alternate screen (v0.7 §20.5, §43.4; ADR-1145 decision 2). The caller writes them where the
/// guards wrote, standard output, without taking its lock.
#[must_use]
pub fn modes_to_release() -> String {
    // What the terminal lease holds, then what a guard of this module still holds.
    let mut release = crate::lease::release_bytes();
    if PASTE_ON.load(Ordering::SeqCst) {
        release.push_str("\x1b[?2004l");
    }
    if SCREEN_ON.load(Ordering::SeqCst) {
        release.push_str("\x1b[?25h\x1b[?1049l");
    }
    release
}

/// The switches for the terminal modes a program may leave behind that are safe to reset whatever
/// it did: the cursor visible, normal cursor keys and a numeric keypad, mouse and focus reporting
/// off (v0.7 §41.3, §45.8; ADR-1189), and autowrap on (ADR-1308). Each is idempotent — a terminal
/// already in that mode is not changed — which is why the alternate screen is not among them:
/// leaving it where nobody entered it restores a saved cursor position on many terminals.
#[must_use]
pub const fn modes_after_child() -> &'static str {
    "\x1b[?25h\x1b[?1l\x1b>\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?7h"
}

/// The attribute reset written after a program had the terminal where output may be coloured, so
/// the prompt is not drawn in a reverse video the program left (ADR-1308). Where colour is off —
/// `--plain`, `NO_COLOR` — no SGR sequence is written at all (v0.7 §29.1).
#[must_use]
pub const fn attributes_after_child() -> &'static str {
    "\x1b[0m"
}

/// The switches `set terminal sane` writes beyond [`modes_after_child`]: the main screen, bracketed
/// paste off, autowrap on, attributes reset, the G0 character set ASCII and shifted in (what a
/// `cat` of a binary leaves), insert mode off, the screen not reversed, and the scroll region the
/// whole screen with the cursor kept where it is (v0.7 §45.8; ADR-1190, ADR-1251). Asked for by a
/// person who sees the terminal is wrong, so leaving an alternate screen nobody entered is theirs
/// to risk. Tab stops, the G1 to G3 designations and the palette are not reset: `reset(1)` does
/// that, and clears the screen to do it.
#[must_use]
pub const fn modes_to_recover() -> &'static str {
    "\x1b[?1049l\x1b[?2004l\x1b[?7h\x1b[0m\x1b(B\x0f\x1b[4l\x1b[?5l\x1b7\x1b[r\x1b8"
}

/// The terminal's size in columns and rows.
///
/// # Errors
///
/// Fails when the size cannot be determined.
pub fn terminal_size() -> io::Result<(usize, usize)> {
    let (columns, rows) = size()?;
    // Asking the size is also how the answer is established: a view built at this size is a view
    // that must be told when the terminal stops being it, and `read_event_timeout` compares
    // against what was last asked for (issue #6).
    remember_terminal_size(columns as usize, rows as usize);
    Ok((columns as usize, rows as usize))
}

/// The terminal's size in columns and rows, without recording it as the size a view was drawn
/// at — the question the capability layer asks, which must not acknowledge a resize a view has
/// not acted on yet (issue #6).
///
/// The kernel is asked, and nothing else: `None` where no terminal answers. crossterm's `size`
/// falls back to running `tput cols` and `tput lines` when there is no controlling terminal, and
/// the capability layer reads the size at every profile it derives — a dozen programs started
/// for one statement in a container or under `setsid`, where there is no window to measure at all
/// (v0.7 §30.5, ADR-1153).
#[must_use]
pub fn window_size() -> Option<(usize, usize)> {
    crossterm::terminal::window_size()
        .ok()
        .map(|size| (size.columns as usize, size.rows as usize))
}

/// What the terminal reported: a key, or a new window size.
///
/// A line editor only ever needs the first; a full-screen view needs both, because §43.4 of the
/// v0.4 specification requires a resize to preserve the place and the focus, which is only
/// possible for a view that is told the size changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalEvent {
    /// A key the editor or a view can act on.
    Key(KeyPress),
    /// The terminal is now this many columns by this many rows.
    Resize(usize, usize),
}

/// The shortest time the terminal is actually asked for.
///
/// The reader behind [`read_event_timeout`] waits on the terminal and the resize signal with
/// `poll(2)` (ADR-0920), and it treats a zero timeout as "do not look" rather than "look, but do
/// not wait": it returns before asking the terminal anything. A view that asks for a key without
/// patience — the map while a provider is slow (ADR-0424) — means the second, so the least it
/// asks for is one millisecond, the finest wait `poll(2)` knows.
const SHORTEST_LOOK: std::time::Duration = std::time::Duration::from_millis(1);

/// Waits up to `patience` for the terminal to report something usable.
///
/// `Ok(None)` means the time ran out with nothing to report, which is how a live view gets to do
/// its own work between key presses without a thread of its own. A zero `patience` still looks:
/// a key that is already waiting is handed over.
///
/// # Errors
///
/// Fails when the terminal cannot be read.
pub fn read_event_timeout(patience: std::time::Duration) -> io::Result<Option<TerminalEvent>> {
    if let Some(resized) = resize_since_the_last_read() {
        return Ok(Some(resized));
    }
    let deadline = std::time::Instant::now() + patience;
    loop {
        let left = deadline
            .saturating_duration_since(std::time::Instant::now())
            .max(SHORTEST_LOOK);
        if !event::poll(left)? {
            return Ok(None);
        }
        match read()? {
            Event::Key(key) => {
                if let Some(press) = key_press(key) {
                    return Ok(Some(TerminalEvent::Key(press)));
                }
            }
            Event::Resize(columns, rows) => {
                trace_resize(columns.into(), rows.into());
                return Ok(Some(TerminalEvent::Resize(columns as usize, rows as usize)));
            }
            _ => {}
        }
        if std::time::Instant::now() >= deadline {
            return Ok(None);
        }
    }
}

/// The next input — a key, a paste or a resize — waiting at most `patience`; `None` when nothing
/// arrived. What [`read_input`] reads, for a host that also has other work (the Deck, v0.8
/// §4.6): an event the editor has no use for is dropped, never an error (§33.4).
///
/// # Errors
///
/// Fails when the terminal cannot be read.
pub fn read_input_timeout(patience: std::time::Duration) -> io::Result<Option<Input>> {
    if resize_since_the_last_read().is_some() {
        return Ok(Some(Input::Resize));
    }
    let deadline = std::time::Instant::now() + patience;
    loop {
        let left = deadline
            .saturating_duration_since(std::time::Instant::now())
            .max(SHORTEST_LOOK);
        if !event::poll(left)? {
            return Ok(None);
        }
        match read()? {
            Event::Key(key) => {
                if let Some(press) = key_press(key) {
                    return Ok(Some(Input::Key(press)));
                }
            }
            Event::Paste(text) => return Ok(Some(Input::Paste(text))),
            Event::Resize(columns, rows) => {
                trace_resize(columns.into(), rows.into());
                return Ok(Some(Input::Resize));
            }
            _ => {}
        }
        if std::time::Instant::now() >= deadline {
            return Ok(None);
        }
    }
}

/// The column the terminal's cursor stands in, as the terminal itself reports it (`ESC [ 6 n`).
///
/// `None` when no report came back: crossterm waits a bounded two seconds for it, and a key typed
/// meanwhile is kept for the next read rather than lost.
#[must_use]
pub fn cursor_column() -> Option<usize> {
    cursor::position()
        .ok()
        .map(|(column, _)| usize::from(column))
}

/// The size the terminal was last known to have, as `columns << 32 | rows`; zero until the first
/// read establishes it.
static LAST_SIZE: AtomicU64 = AtomicU64::new(0);

/// Records that a view has drawn itself at this size, so a later change to it is a change.
///
/// A resize is reported for as long as it is unacknowledged, because a reader that discards one
/// has not handled it. `ready_key` in the map loop asks for a *key* and a resize is not one; a
/// resize it dropped used to be a resize the view never heard about, which is issue #6 — sessions
/// whose whole key history was `Down`, `Esc` and whose map went on drawing at the size it opened
/// with. Acknowledging is what ends the report, and only the code that acts on a resize can
/// acknowledge it.
pub fn remember_terminal_size(columns: usize, rows: usize) {
    let packed = ((columns as u64) << 32) | (rows as u64 & 0xffff_ffff);
    LAST_SIZE.store(packed, Ordering::Relaxed);
}

/// A resize the terminal has already had and no signal delivered.
///
/// `SIGWINCH` is the fast path and it is not a guarantee. The signal is delivered to whatever
/// handler is installed *at the moment it arrives*, and a full-screen view installs one when it
/// first polls — so a resize between opening the view and that first poll reaches the default
/// handler and is gone. Issue #6 is that hole seen from the outside: a map opened at thirty rows,
/// resized to twenty while it was still painting its first frame, went on drawing thirty-row
/// frames for the rest of the session, and §43.4 was not held by anything.
///
/// So the size is compared as well as signalled. One `ioctl` per read is cheaper than a lost
/// resize, and it makes the view's correctness a property of what the terminal *is* rather than
/// of what it managed to say.
fn resize_since_the_last_read() -> Option<TerminalEvent> {
    let (columns, rows) = size().ok()?;
    let (columns, rows) = (columns as usize, rows as usize);
    let packed = ((columns as u64) << 32) | (rows as u64 & 0xffff_ffff);
    let previous = LAST_SIZE.load(Ordering::Relaxed);
    // Nothing is recorded here. The change stands until somebody acts on it and says so with
    // `remember_terminal_size`, so a reader that only wanted a key cannot swallow it. A view that
    // has never asked the size has nothing drawn to be the wrong size, so zero reports nothing.
    (previous != 0 && previous != packed).then_some(TerminalEvent::Resize(columns, rows))
}

/// The alternate screen buffer, left when this value is dropped.
///
/// A full-screen view borrows the terminal rather than scrolling the shell's own screen away:
/// entering the alternate buffer saves what was there, and leaving it puts it back, which is what
/// §49.8 and §52.2 of the v0.4 specification mean by a view that is entered deliberately and left
/// cleanly. The cursor is hidden while the view owns the screen and shown again afterwards.
#[derive(Debug)]
pub struct AlternateScreen {
    _private: (),
}

impl AlternateScreen {
    /// Enters the alternate screen buffer.
    ///
    /// The switch is *queued* rather than flushed, so the first [`paint`] after it leaves with
    /// it in one write. Nobody — a person or a test reading the terminal — ever sees an empty
    /// alternate screen between the two.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn enter() -> io::Result<Self> {
        let mut out = io::stdout();
        out.queue(crossterm::terminal::EnterAlternateScreen)?;
        out.queue(cursor::Hide)?;
        SCREEN_ON.store(true, Ordering::SeqCst);
        Ok(Self { _private: () })
    }
}

impl Drop for AlternateScreen {
    fn drop(&mut self) {
        // Giving the screen back matters more than reporting that it could not be given back.
        let mut out = io::stdout();
        let _ = out.queue(cursor::Show);
        let _ = out.queue(crossterm::terminal::LeaveAlternateScreen);
        let _ = out.flush();
        SCREEN_ON.store(false, Ordering::SeqCst);
    }
}

/// Paints `lines` over the whole alternate screen, one per row.
///
/// # Errors
///
/// Fails when the terminal cannot be written to.
pub fn paint(lines: &[String]) -> io::Result<()> {
    let mut out = io::stdout();
    out.queue(cursor::MoveTo(0, 0))?;
    for (row, line) in lines.iter().enumerate() {
        out.queue(cursor::MoveTo(0, u16::try_from(row).unwrap_or(u16::MAX)))?;
        out.queue(Clear(ClearType::CurrentLine))?;
        out.write_all(line.as_bytes())?;
    }
    out.queue(Clear(ClearType::FromCursorDown))?;
    out.flush()
}

/// Raw mode, released when this value is dropped.
///
/// A line editor must see every key press itself, so the terminal's own line discipline is
/// switched off while the prompt is up — and switched back on however the shell leaves.
#[derive(Debug)]
pub struct RawMode {
    _private: (),
}

impl RawMode {
    /// Puts the terminal into raw mode.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be reconfigured.
    pub fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        Ok(Self { _private: () })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // Leaving the terminal cooked matters more than reporting that it could not be done:
        // there is nowhere left to report it to.
        let _ = disable_raw_mode();
    }
}

/// Paints frames where the previous frame stood.
///
/// ```
/// use ono_editor::{Editor, Renderer};
/// use ono_render::{Presentation, Theme};
/// let editor = Editor::new().with_prompt("ono> ");
/// let frame = editor.frame(80, Presentation::Plain, &Theme::default());
/// let mut renderer = Renderer::new(Vec::new());
/// renderer.draw(&frame).expect("a vector never fails to accept bytes");
/// assert!(String::from_utf8_lossy(renderer.output()).contains("ono> "));
/// ```
#[derive(Debug)]
pub struct Renderer<W: Write> {
    out: W,
    rows_above_cursor: usize,
    /// How many rows the terminal has, where it says; a frame taller than that is drawn as the
    /// rows around the cursor that fit.
    height: Option<usize>,
}

impl<W: Write> Renderer<W> {
    /// A renderer writing to `out`.
    pub const fn new(out: W) -> Self {
        Self {
            out,
            rows_above_cursor: 0,
            height: None,
        }
    }

    /// Tells the renderer how tall the terminal is. A frame taller than that is drawn as the rows
    /// around the cursor that fit: drawn whole, every redraw would scroll its head into the
    /// scrollback again (v0.7 §9.6, §10.4; FINAL-COD S1). `None` — nobody can say, or a frame
    /// being committed — draws every row.
    pub fn set_height(&mut self, rows: Option<usize>) {
        self.height = rows.filter(|rows| *rows > 0);
    }

    /// What has been written so far, for a caller that is inspecting rather than displaying.
    pub const fn output(&self) -> &W {
        &self.out
    }

    /// Starts a new prompt on a line of its own; called once, before the prompt's first frame.
    ///
    /// A frame starts by clearing the row the cursor stands on, and a program the shell ran may
    /// have left the cursor after output that ends without a newline — `printf abc` — which would
    /// be cleared with it (issue #132). `column` is where the terminal reports the cursor:
    /// anywhere but the first column, the prompt moves to the next line first. Output that ended
    /// in a newline left the cursor in the first column and gains no blank line, and `None` — a
    /// terminal that did not say — writes nothing, because nothing is known.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn start_prompt(&mut self, column: Option<usize>) -> io::Result<()> {
        if column.is_some_and(|column| column > 0) {
            self.out.write_all(b"\r\n")?;
        }
        Ok(())
    }

    /// Draws `frame` over the frame drawn before it and leaves the terminal cursor where the
    /// frame says it belongs.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn draw(&mut self, frame: &Frame) -> io::Result<()> {
        // The frame is composed whole and handed to the terminal in one write: row by row, a
        // line-buffered standard output flushed at every newline, and a terminal could show the
        // erased region before the rows arrived (v0.7 §10.4, §46.2; FINAL-PUX S3).
        let mut bytes: Vec<u8> = Vec::new();
        // The sequences are crossterm's own, `MoveToPreviousLine` (CSI n F), `Clear` (CSI 2 K,
        // CSI J) and `MoveToColumn` (CSI n+1 G), written straight into the frame's bytes.
        if self.rows_above_cursor > 0 {
            write!(bytes, "\x1b[{}F", row_count(self.rows_above_cursor))?;
        }
        // The frame's first row is erased as a line, and what is below it from the row's second
        // column: an erase to the end of the screen that starts at the first column of the first
        // row is, to tmux (`scroll-on-clear`), a whole-screen clear whose screen it moves into its
        // history — once per frame of a prompt that stands on the screen's first row (v0.7 §10.4;
        // ADR-1281).
        bytes.extend_from_slice(b"\x1b[2K\x1b[2G\x1b[J\x1b[1G");
        // The rows that fit the screen, the cursor's among them: from the cursor's row down as far
        // as the screen allows, and the rows above it in what is left.
        let shown = self.height.unwrap_or(usize::MAX).min(frame.lines.len());
        let top = frame
            .cursor_row
            .saturating_sub(shown.saturating_sub(1))
            .min(frame.lines.len() - shown);
        let cursor_row = frame.cursor_row - top;
        for (index, line) in frame.lines[top..top + shown].iter().enumerate() {
            if index > 0 {
                bytes.extend_from_slice(b"\r\n");
            }
            bytes.extend_from_slice(line.as_bytes());
        }
        let last = shown.saturating_sub(1);
        let up = last.saturating_sub(cursor_row);
        if up > 0 {
            write!(bytes, "\x1b[{}F", row_count(up))?;
        }
        write!(bytes, "\x1b[{}G", frame.cursor_column + 1)?;
        self.out.write_all(&bytes)?;
        self.out.flush()?;
        self.rows_above_cursor = cursor_row;
        Ok(())
    }

    /// Clears the whole screen, homes the cursor and paints `frame` at the top.
    ///
    /// This is what `Outcome::Redraw` asks for: the scrollback above the prompt goes, the
    /// typed line stays where the frame puts it.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn redraw_from_top(&mut self, frame: &Frame) -> io::Result<()> {
        self.out.queue(Clear(ClearType::All))?;
        self.out.queue(cursor::MoveTo(0, 0))?;
        self.rows_above_cursor = 0;
        self.draw(frame)
    }

    /// Moves below the frame so the shell's own output starts on a fresh line.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn finish(&mut self, frame: &Frame) -> io::Result<()> {
        let below = frame.lines.len().saturating_sub(frame.cursor_row + 1);
        for _ in 0..below {
            self.out.write_all(b"\r\n")?;
        }
        self.out.write_all(b"\r\n")?;
        self.out.flush()?;
        self.rows_above_cursor = 0;
        Ok(())
    }
}

/// Clamps a row or column count to what a terminal command can carry.
fn row_count(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}
