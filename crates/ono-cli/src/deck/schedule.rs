//! When a live view is painted (v0.9 §1.7, §4.9, §12, §13.2, §29.1, §33.4, §33.5; ADR-1475).
//!
//! The execution applies every update to its state as it arrives; the screen is painted from that
//! state at a bounded rate. Pending work is one flag — "the state changed since the last frame" —
//! never a queue entry per update (§12.7, §13.2), so a burst of any size costs at most one frame
//! more. A frame is due once the frame interval has passed since the last one; the interval
//! doubles while the view is not focused, grows with what the last frame cost to write — a slow
//! terminal gets fewer frames, not fewer updates (§12.9) — and while keys are typed the live view
//! waits: every keystroke frame already paints its current state, so typing is never queued behind
//! a live frame (§12.4, §29.1).

use std::time::{Duration, Instant};

/// The default frame ceiling (§12.3: "30 frames/s normal ceiling").
pub const DEFAULT_FPS: u32 = 30;

/// The safe ceiling a setting cannot raise it above (§12.3, §32.3).
pub const MAX_FPS: u32 = 60;

/// The frame scheduling of the Deck's live view, and its counters (§33.4).
#[derive(Debug, Clone)]
pub struct Schedule {
    /// The frame interval at the ceiling in force.
    interval: Duration,
    /// When the last live frame was painted.
    last_frame: Option<Instant>,
    /// When the last key was taken.
    last_input: Option<Instant>,
    /// What writing the last frame took.
    write_cost: Duration,
    /// The state changed since the last frame: the one pending flag.
    pending: bool,
    /// Live frames painted.
    pub painted: u64,
    /// Invalidations folded into a frame that was already pending: frames coalesced, which is
    /// never data dropped (§33.5).
    pub coalesced: u64,
    /// Bytes the live frames wrote.
    pub bytes: u64,
}

impl Schedule {
    /// A schedule painting at most `fps` frames a second, clamped to `1..=MAX_FPS`.
    #[must_use]
    pub fn new(fps: u32) -> Self {
        let fps = fps.clamp(1, MAX_FPS);
        Self {
            interval: Duration::from_secs(1) / fps,
            last_frame: None,
            last_input: None,
            write_cost: Duration::ZERO,
            pending: false,
            painted: 0,
            coalesced: 0,
            bytes: 0,
        }
    }

    /// The frame interval in force.
    #[must_use]
    #[cfg(test)]
    pub const fn interval(&self) -> Duration {
        self.interval
    }

    /// The view's state changed.
    pub fn invalidate(&mut self) {
        if self.pending {
            self.coalesced = self.coalesced.saturating_add(1);
        }
        self.pending = true;
    }

    /// Whether a frame waits to be painted.
    #[must_use]
    #[cfg(test)]
    pub const fn pending(&self) -> bool {
        self.pending
    }

    /// A key was taken at `now`.
    pub fn input(&mut self, now: Instant) {
        self.last_input = Some(now);
    }

    /// Whether the pending live frame may be painted at `now`.
    #[must_use]
    pub fn due(&self, now: Instant, focused: bool) -> bool {
        if !self.pending {
            return false;
        }
        let base = if focused {
            self.interval
        } else {
            self.interval * 2
        };
        // A terminal that took long to take the last frame gets the next one later (§12.9).
        let interval = base.max(self.write_cost * 2);
        let typing = self
            .last_input
            .is_some_and(|input| now.saturating_duration_since(input) < interval);
        !typing
            && self
                .last_frame
                .is_none_or(|last| now.saturating_duration_since(last) >= interval)
    }

    /// A frame carrying the live state was painted at `now`, `bytes` long, written in `cost`.
    pub fn painted(&mut self, now: Instant, bytes: usize, cost: Duration) {
        if self.pending {
            self.painted = self.painted.saturating_add(1);
            self.bytes = self
                .bytes
                .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
        }
        self.pending = false;
        self.last_frame = Some(now);
        self.write_cost = cost;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_hold_at_most_one_pending_frame() {
        // §12.7, §13.2, §37.1, §37.2: ten thousand invalidations are one pending frame and are
        // counted as coalesced, never queued.
        let mut schedule = Schedule::new(DEFAULT_FPS);
        let start = Instant::now();
        for _ in 0..10_000 {
            schedule.invalidate();
        }
        assert!(schedule.pending());
        assert_eq!(schedule.coalesced, 9_999);
        assert!(schedule.due(start, true));
        schedule.painted(start, 100, Duration::from_millis(1));
        assert!(!schedule.pending(), "one frame takes everything pending");
        assert_eq!(schedule.painted, 1);
    }

    #[test]
    fn should_keep_the_frame_rate_within_its_ceiling() {
        // §12.3, §32.3: a setting moves the ceiling inside 1..=60 frames a second, no further.
        assert_eq!(
            Schedule::new(1_000).interval(),
            Duration::from_secs(1) / MAX_FPS
        );
        assert_eq!(Schedule::new(0).interval(), Duration::from_secs(1));
        let mut schedule = Schedule::new(DEFAULT_FPS);
        let start = Instant::now();
        let mut frames = 0;
        for tick in 0..1_000u32 {
            let now = start + Duration::from_millis(u64::from(tick));
            schedule.invalidate();
            if schedule.due(now, true) {
                schedule.painted(now, 1, Duration::ZERO);
                frames += 1;
            }
        }
        assert!(
            frames <= 31,
            "one second paints at most the ceiling: {frames}"
        );
        assert!(frames >= 29, "and keeps up with it: {frames}");
    }

    #[test]
    fn should_paint_nothing_while_nothing_changes() {
        // §12.8, §29.4: no frame without a change.
        let schedule = Schedule::new(DEFAULT_FPS);
        assert!(!schedule.due(Instant::now() + Duration::from_secs(60), true));
    }

    #[test]
    fn should_let_typing_outrank_live_frames() {
        // §12.4: while keys arrive the live view waits; every key's frame paints its state anyway.
        let mut schedule = Schedule::new(DEFAULT_FPS);
        let start = Instant::now();
        schedule.invalidate();
        schedule.input(start);
        assert!(!schedule.due(start + Duration::from_millis(5), true));
        assert!(schedule.due(start + Duration::from_millis(40), true));
    }

    #[test]
    fn should_paint_less_where_writing_is_slow() {
        // §12.9: a terminal that took 200 ms to take a frame gets the next one 400 ms later.
        let mut schedule = Schedule::new(DEFAULT_FPS);
        let start = Instant::now();
        schedule.invalidate();
        schedule.painted(start, 50_000, Duration::from_millis(200));
        schedule.invalidate();
        assert!(!schedule.due(start + Duration::from_millis(100), true));
        assert!(schedule.due(start + Duration::from_millis(400), true));
    }
}
