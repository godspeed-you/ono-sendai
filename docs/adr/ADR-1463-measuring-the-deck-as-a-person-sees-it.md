# ADR-1463: The Deck's performance is measured as a person sees it, and reported against stated bounds

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §31.2, §40.1–§40.4, §40.7; v0.7 §30.2; ADR-1159, ADR-1386, ADR-1461
- Decided by: agent (autonomous)

## Context

§31.2 sets engineering targets for the Deck — "keypress -> visible editor update" at 16 ms p95,
"resize -> useful redraw" at 100 ms — and §40 lists the scenarios: a large table, a live view, 30
seconds of navigation, a resize storm and the bytes a damage redraw saves. v0.7's keystroke rows
time the editor inside the measuring process and leave the terminal out on purpose (§30.2), so they
cannot stand for a *visible* update. §40.3's "stable memory" and §40.7's "materially reduce" carry
no figure.

## Decision

1. `cargo run -p xtask -- perf --deck [--seconds N]` drives the built `ono deck` at a 120×40
   pseudo-terminal. A sample runs from the key written to the pty until the bytes the Deck wrote,
   replayed onto `ono_testkit::Screen`, show what the key asked for: the new draft in the editor
   row with the cursor after it, or the next `Row N of M`. The host thread, the row diff, the pty
   and the terminal model are inside every figure.
2. The large result is 100,000 values decoded from a generated JSON file. The keystroke scenarios
   draw it as the Deck does by default (the display preview, ADR-1461); the scroll scenario raises
   `render.table.max_rows` to hold every row — the route ADR-1461 gives a user who wants to scroll
   through all of them — so 30 seconds of Down keys walk real rows rather than a 1,000-row preview.
3. The bounds the specification leaves open are stated here: navigation may grow the resident set
   by at most 16 MiB over the run, since moving a selection slices lines the view already holds; a
   typed character's frame is "materially" smaller when it is at most 25 % of a full redraw
   (Ctrl-L); the resize storm is 200 resizes in about three seconds, too-small sizes included,
   ending at 100×30 so the Deck must leave the wide arrangement it started in.
4. Every figure is reported beside its target and none is gated: §31.2 calls them "engineering
   targets, not protocol guarantees". The rows are AMD-host figures; they are not v0.7 relative
   rows (ADR-1386), touch no frozen baseline, and do not adjudicate the i7 reference host's rows.
5. `xtask/tests/perf.rs::should_measure_the_deck_scenarios` runs a short plan of all five and
   asserts the measurement works — samples taken, lines arrived whole, the final geometry reached,
   the Deck alive — never the targets.

## Consequences

- The recorded run of the candidate goes into the run ledger with the host, build profile, load
  and the exact command; a figure that misses its target is reported as missed, not retried until
  it passes.
- The measurement found three defects in the Deck's handling of large results (fixed in
  `377248e3`): a cut preview could not be selected, the header counted the values result history
  kept rather than the values produced, and a redraw ignored the display preview.

## Alternatives considered

- Reusing v0.7's in-process keystroke timer. Rejected: it measures the editor, not the visible
  update §31.2 names.
- Gating on the targets. Rejected: §31.2 says they are not guarantees, and a shared VM's load would
  make the gate flaky without measuring the Deck.
