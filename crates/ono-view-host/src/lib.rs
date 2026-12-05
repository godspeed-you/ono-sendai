//! The Ono-Sendai full-screen host (v0.8 §4.4, §18, §19, §34; ADR-1452).
//!
//! One screen, one writer: every full-screen presentation of Ono — the spatial map, the timeline,
//! the KUANG/11 views and the Deck — draws through this crate's [`Screen`], which fits sanitised,
//! painted text into cells with the one width function of v0.7 and writes only the rows that
//! changed. Terminal ownership is the lease of `ono_editor::lease`; this crate holds a full-screen
//! lease while a [`FullScreen`] surface is open.
//!
//! The crate knows nothing of processes, services, places, events, plans or history (§4.5): a view
//! gives it lines, and the host gives the view keys, sizes and its lifecycle.

mod screen;
mod surface;

pub use screen::{Rect, Screen, fit, unpainted};
pub use surface::{FullScreen, HostEvent, Surface, open, set_provider};
