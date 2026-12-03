# ADR-1337: A frame drawn in place fits the screen less one row

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 8, §9.5, §18.4, §47 "Height"
- Issues: FINAL-ARC S1 (the final architecture review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1188 (the region owns the height rule as well as the repaint)

## Context

ADR-1188 makes `live::Region` the owner of frames drawn over their previous self, but each caller
kept the height rule: the live table through `rows_for` (ADR-1278), the `view` browser through
its page of `height - 6` rows — and nothing for the inspect pane, which appended the whole list
view of the value, or for the tree mode, which drew every value's whole tree. A frame taller
than the screen scrolls; the region moved up over what it painted, stopped at the screen's
first row, and every key left a frame in the scrollback (10 to 146 lines of tmux history for
five keys at 100x24).

## Decision

1. **`Region` knows the terminal's height** and never paints more than the screen less one row:
   a taller frame keeps its first rows, a row that counts what it left out, and its last line —
   a view's own key line.
2. **The `view` browser lays its frame out for that room**: the rows above, the inspect pane in
   what they leave — a tree takes no more than half the room while the pane is open — each cut
   with a row that counts the rest, and the key line.

## Consequences

- `should_keep_every_frame_of_the_browser_within_the_screen` (`crates/ono-cli/tests/view.rs`)
  holds it on a 24-row screen model: five keys with the pane open add nothing to the scrollback.
- The live table's `rows_for` stays the finer rule for its own frame; the region's bound is the
  floor every caller gets.
