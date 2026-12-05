//! The surface a full-screen view draws on and reads from (v0.8 §4.4, §14.6, §21.2; ADR-1452).
//!
//! A full-screen view — the map, the timeline, a KUANG/11 view — keeps its own loop and asks its
//! surface for the next event and to present the next frame. Outside the Deck the surface is
//! [`FullScreen`]: the terminal lease in full-screen mode, one [`Screen`] and the terminal's input.
//! Inside the Deck it is the Deck's primary slot, which the Deck registers with
//! [`set_provider`]; the view cannot tell, and so has one behaviour in both (§39.7).
//!
//! A view never writes to the terminal itself (§14.5, §18.4): it hands painted lines to
//! [`Surface::present`], and the surface fits them into its cells and writes the rows that changed.

use std::io::{self, Write};
use std::sync::Mutex;
use std::time::Duration;

use ono_editor::lease::{Lease, Mode};
use ono_editor::{KeyPress, TerminalEvent};

use crate::screen::Screen;

/// What a surface tells its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    /// A key for the view.
    Key(KeyPress),
    /// The view's area is now this many columns by rows; the view redraws at the new size.
    Resize(u16, u16),
    /// The view gained or lost the focus (v0.2 lifecycle `focused ↔ background`, §4.3).
    Focus(bool),
    /// The host is closing the view; it should return (lifecycle `closed`).
    Close,
}

/// Where a full-screen view draws and reads.
pub trait Surface: Send {
    /// The view's area, columns by rows.
    fn size(&self) -> (u16, u16);

    /// Shows `lines`, painted and sanitised by the v0.7 path, one per row of the area.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    fn present(&mut self, lines: &[String]) -> io::Result<()>;

    /// The next event, waiting at most `patience`.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be read.
    fn next_event(&mut self, patience: Duration) -> io::Result<Option<HostEvent>>;

    /// Discards everything cached about the terminal, so the next frame is drawn whole (§33.3).
    fn redraw(&mut self);
}

/// The process's surface provider: set by a host that owns the terminal for a longer time — the
/// Deck — so a view opened under it draws into the host's slot instead of taking the terminal.
type Provider = Box<dyn Fn() -> io::Result<Box<dyn Surface>> + Send>;

static PROVIDER: Mutex<Option<Provider>> = Mutex::new(None);

/// Registers the surface provider, or removes it with `None`.
pub fn set_provider(provider: Option<Provider>) {
    if let Ok(mut slot) = PROVIDER.lock() {
        *slot = provider;
    }
}

/// Opens the surface a full-screen view draws on: the registered provider's when a host has one,
/// otherwise the terminal itself through the lease.
///
/// # Errors
///
/// Fails when the terminal cannot be taken — another holder has it, or a step was refused; every
/// step applied before the failure has been undone.
pub fn open() -> io::Result<Box<dyn Surface>> {
    if let Ok(slot) = PROVIDER.lock()
        && let Some(provider) = slot.as_ref()
    {
        return provider();
    }
    Ok(Box::new(FullScreen::open()?))
}

/// The terminal itself as a surface: a full-screen lease, a screen and the terminal's input.
#[derive(Debug)]
pub struct FullScreen {
    lease: Lease,
    screen: Screen,
}

impl FullScreen {
    /// Takes the terminal for a full-screen view.
    ///
    /// # Errors
    ///
    /// As [`open`].
    pub fn open() -> io::Result<Self> {
        let lease = Lease::acquire(Mode::full_screen())?;
        let (columns, rows) = ono_editor::terminal_size().unwrap_or((80, 24));
        ono_editor::remember_terminal_size(columns, rows);
        Ok(Self {
            lease,
            screen: Screen::new(clamp(columns), clamp(rows)),
        })
    }

    /// The lease this surface holds, for a view that hands the terminal to a program.
    pub fn lease(&mut self) -> &mut Lease {
        &mut self.lease
    }
}

impl Surface for FullScreen {
    fn size(&self) -> (u16, u16) {
        (self.screen.width(), self.screen.height())
    }

    fn present(&mut self, lines: &[String]) -> io::Result<()> {
        let area = self.screen.area();
        self.screen.put(area, lines);
        let mut out = io::stdout().lock();
        self.screen.flush(&mut out, None)?;
        out.flush()
    }

    fn next_event(&mut self, patience: Duration) -> io::Result<Option<HostEvent>> {
        match ono_editor::read_event_timeout(patience)? {
            Some(TerminalEvent::Key(key)) => Ok(Some(HostEvent::Key(key))),
            Some(TerminalEvent::Resize(columns, rows)) => {
                // Coalesced: only the size in force now matters (§19.4, §34.4).
                let (columns, rows) = ono_editor::terminal_size().unwrap_or((columns, rows));
                ono_editor::remember_terminal_size(columns, rows);
                self.screen.resize(clamp(columns), clamp(rows));
                Ok(Some(HostEvent::Resize(clamp(columns), clamp(rows))))
            }
            None => Ok(None),
        }
    }

    fn redraw(&mut self) {
        self.screen.invalidate();
    }
}

fn clamp(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}
