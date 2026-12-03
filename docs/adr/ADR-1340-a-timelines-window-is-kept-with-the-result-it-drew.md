# ADR-1340: A timeline's window is kept with the result it drew

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariants 6 and 11, §5.5, §49 item 9; v0.5 §11.2, §11.4, §11.7
- Issues: FINAL-ARC S6 (the final architecture review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1301 (the window is the statement's, and the retained result's)

## Context

`timeline` answers a stream of `ono.temporal-event/1` (v0.5 §11.4) and states the window, the
coverage and the gaps its rows rest on through the renderer: the command publishes the window
into a process-wide slot the sink reads (ADR-1301 clears it per statement). The final
architecture review found that this is the only "command hint" tier of the descriptor and that
it lives outside the value: `@-N`, replaying a retained timeline result, drew the events as rows
without the window they are a statement about, and nothing tied a window to the events it was
published for.

## Decision

1. **The window belongs to the result it drew.** When a result is retained while the statement's
   `timeline` window applies to its values, the session keeps the window with the result's
   number; a window is dropped with its result.
2. **`@-N` replays a timeline with its own window**: resolving the reference publishes that
   result's window for the replaying statement, so its rows are drawn with their own bounds,
   coverage and gaps — never another run's.
3. A stream of events from anywhere else in a later statement — `find event`, a saved list — has
   no window published for it, and is drawn as rows (ADR-1301 decision unchanged).

## Consequences

- `should_replay_a_retained_timeline_with_the_window_it_was_drawn_from`
  (`crates/ono-cli/tests/timeline.rs`) holds both halves.
- The slot stays the statement's channel from `timeline` to the sink; the window's lifetime is
  the retained result's.
