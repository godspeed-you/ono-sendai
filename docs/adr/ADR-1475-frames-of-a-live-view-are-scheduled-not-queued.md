# ADR-1475: Frames of a live view are scheduled, not queued

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §1.7, §2 invariants 2, 12, 21, §4.9, §5.4, §12, §13.1, §13.2, §13.7, §29.1–§29.4, §30.3, §30.4, §31.4, §32.3, §33.4, §33.5; v0.8 ADR-1455
- Decided by: agent (autonomous)

## Context

§12.2 separates collection cadence from rendering cadence; §13.2 asks that pending render work be
bounded coalescing state rather than a queue of updates; §12.4 puts typing first; §12.9 asks for
fewer bytes on a slow terminal; §32.3 lets the user lower the frame rate within a safe ceiling.

## Decision

1. **The execution applies, the host paints.** Every value is applied to the execution's state by
   its own drain as it arrives (§5.4); the feed raises one flag, and the Deck's host paints the
   current state when a frame is due. No message, frame or animation is queued per update (§12.7,
   §13.2); the drain never waits on the terminal and the host never holds the execution's lock
   while it writes (§13.7, §30.4): rows are cloned out under the lock and formatted after it.
2. **A frame is due** when the frame interval has passed since the last live frame:
   `1/deck.live.max_fps` (default 30, from 1 to the ceiling of 60), twice that while the live view
   is not focused, and at least twice what the last frame took to write — a terminal that takes
   long gets fewer frames, never fewer updates (§12.3, §12.9). While keys are typed no live-only
   frame is painted: each keystroke's frame already paints the current state (§12.4).
3. **An idle view paints nothing**: no update, no frame; the header states an absolute time, so
   nothing ticks (§12.8).
4. **Counters** (§33.4): frames painted, frames coalesced — invalidations folded into a pending
   frame, which is never data dropped (§33.5) — and bytes written, traced as `live.render` under
   `ONO_PRESENTATION_TRACE`.
5. Terminal write failure stays v0.8's: the host ends the Deck and the normal shell continues
   (§31.4); nothing retries in a loop.

## Consequences

- `crates/ono-cli/src/deck/schedule.rs` and its unit tests; the PTY proofs in
  `crates/ono-cli/tests/live_scheduler.rs`; the measured rows of `xtask perf --deck`.

## Alternatives considered

- Keep the live region's 250 ms frame (ADR-0024) inside the Deck. Rejected: a fixed interval
  neither slows for a slow terminal nor yields to typing.
