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

/// The newest frame a view drew and the host has not taken yet (v0.9 §13.2, §26.3): one slot,
/// however fast the view draws, so a view that outruns the screen costs one frame, never a queue.
#[derive(Debug, Default)]
pub struct FrameSlot {
    frame: std::sync::Mutex<Option<Vec<String>>>,
    /// Whether a message telling the host is on its way.
    told: std::sync::atomic::AtomicBool,
}

impl FrameSlot {
    /// The newest frame, if one waits; the next frame tells the host again.
    pub fn take(&self) -> Option<Vec<String>> {
        self.told.store(false, std::sync::atomic::Ordering::SeqCst);
        self.frame
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// Puts `lines` in the slot over any frame waiting there; answers whether the host still
    /// has to be told.
    fn put(&self, lines: &[String]) -> bool {
        *self
            .frame
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(lines.to_vec());
        !self.told.swap(true, std::sync::atomic::Ordering::SeqCst)
    }
}

/// A view mounted in the primary slot.
pub struct DeckSurface {
    host: Sender<ToHost>,
    events: Receiver<HostEvent>,
    size: (u16, u16),
    slot: std::sync::Arc<FrameSlot>,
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
        Ok(Self {
            host,
            events,
            size,
            slot: std::sync::Arc::default(),
        })
    }
}

impl Surface for DeckSurface {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn present(&mut self, lines: &[String]) -> std::io::Result<()> {
        // The host paints the newest frame when it can; frames it had no time for are coalesced
        // into it, which is presentation, never data the view loses (v0.9 §12.6, §26.3).
        if self.slot.put(lines) {
            self.host
                .send(ToHost::Frame(std::sync::Arc::clone(&self.slot)))
                .map_err(|_| std::io::Error::other("the Deck is closing"))?;
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    /// The frame a message holds for the host.
    fn newest_frame(message: &ToHost) -> Option<Vec<String>> {
        match message {
            ToHost::Frame(slot) => slot.take(),
            _ => None,
        }
    }

    #[test]
    fn should_hold_one_pending_frame_however_fast_a_view_draws() {
        // v0.9 §13.2, §26.3: a view — a KUANG/11 package's among them — may submit frames faster
        // than the host paints; the host coalesces them: one waiting frame, the newest, never a
        // queue of every frame submitted.
        let (host, from_surface) = std::sync::mpsc::channel();
        let mut surface = DeckSurface::mount(host).expect("mounted");
        let mounted = from_surface.recv().expect("the mount message");
        assert!(matches!(mounted, ToHost::Mount(_)));
        for frame in 0..10_000 {
            surface
                .present(&[format!("frame {frame}")])
                .expect("presented");
        }
        let waiting: Vec<ToHost> = from_surface.try_iter().collect();
        assert_eq!(waiting.len(), 1, "one message tells the host a frame waits");
        assert_eq!(
            newest_frame(&waiting[0]),
            Some(vec!["frame 9999".to_owned()]),
            "the host takes the newest frame"
        );
    }
}
