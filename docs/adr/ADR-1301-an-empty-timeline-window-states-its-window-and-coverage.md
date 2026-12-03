# ADR-1301: An empty timeline window states its window and its coverage

- Status: accepted — amended by ADR-1340 (a retained timeline result keeps its window, and `@-N` replays it with it)
- Date: 2026-12-02
- Spec refs: v0.7 §25.1, §14.7; v0.5 §8.5, §9.6, §11.2, §11.4
- Issues: dogfood finding DF-14 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0778

## Context

With the recorder running and only session events stored, `timeline --since -5m` printed nothing at
all — no window line, no coverage, no gap — while a wider window printed both. §11.4 makes the value
a stream of events, so an empty window is the empty stream; ADR-0778 publishes the window for the
renderer, which drew it only beside at least one event. A reader saw a command that did nothing.

## Decision

1. Where the final result of a statement is empty and that statement's `timeline` published its
   window, the sink draws the window line (`window: … evidence: … coverage: …`, with gaps counted)
   instead of nothing. The value is still the empty stream; `| to json` is still `[]`.
2. The published window belongs to the statement that asked for it: it is forgotten at the start
   of every statement, and taken when drawn, so a later empty answer never repeats it.

## Consequences

- `crates/ono-cli/tests/timeline.rs::should_state_the_window_and_the_coverage_when_the_window_holds_no_event`.

## Alternatives considered

- **Emit a window record into the stream.** Rejected: §11.4 fixes the stream's element type, and
  `where kind == …` would meet a record of another schema.
