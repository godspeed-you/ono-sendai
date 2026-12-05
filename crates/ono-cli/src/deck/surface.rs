//! The Deck's primary slot as a full-screen view's surface (v0.8 §21.2, §24, §39.7; ADR-1452).
//!
//! A full-screen view — the map, the timeline, a KUANG/11 view — opens its surface through
//! `ono_view_host::open()`. While the Deck runs it registers this provider, so the view draws into
//! the primary view and reads the keys the host forwards while the primary view has the focus. The
//! view keeps its own loop on the main thread and cannot tell the difference: one behaviour inside
//! and outside the Deck (§39.7). It never takes the terminal; the Deck already holds it (§5.6).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use ono_view_host::{HostEvent, Surface};

use super::message::ToHost;

/// A view mounted in the primary slot.
pub struct DeckSurface {
    host: Sender<ToHost>,
    events: Receiver<HostEvent>,
    size: (u16, u16),
}

impl DeckSurface {
    /// Mounts a view: the host makes room in the primary slot and forwards its keys here.
    pub fn mount(host: Sender<ToHost>) -> std::io::Result<Self> {
        let (to_view, events) = channel();
        host.send(ToHost::Mount(to_view))
            .map_err(|_| std::io::Error::other("the Deck is closing"))?;
        // The view has the primary area under the host's one line (ADR-1457).
        let (columns, rows) = super::output::primary_size();
        let size = (columns, rows.saturating_sub(1));
        Ok(Self { host, events, size })
    }
}

impl Surface for DeckSurface {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn present(&mut self, lines: &[String]) -> std::io::Result<()> {
        self.host
            .send(ToHost::Frame(lines.to_vec()))
            .map_err(|_| std::io::Error::other("the Deck is closing"))
    }

    fn next_event(&mut self, patience: Duration) -> std::io::Result<Option<HostEvent>> {
        match self.events.recv_timeout(patience) {
            Ok(HostEvent::Resize(columns, rows)) => {
                self.size = (columns, rows);
                Ok(Some(HostEvent::Resize(columns, rows)))
            }
            Ok(event) => Ok(Some(event)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(None),
            // The host is gone: the view is closed (lifecycle `closed`, §4.3).
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Ok(Some(HostEvent::Close)),
        }
    }

    fn redraw(&mut self) {}
}

impl Drop for DeckSurface {
    fn drop(&mut self) {
        let _ = self.host.send(ToHost::Unmount);
    }
}
