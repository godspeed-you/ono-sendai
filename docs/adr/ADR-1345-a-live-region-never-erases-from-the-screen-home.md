# ADR-1345: A live region never erases from the screen's home position

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 8, §9.5, §10.4, §18.4, §46.3
- Issues: DELTA-REV SF4 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Applies: ADR-1281 (a prompt frame is never erased from the screen's home position) to
  `live::Region`; completes ADR-1337

## Context

ADR-1337 bounded a frame drawn in place to the screen less one row. The `view` browser's frame
now reaches that bound, so `Region::draw`'s move up over its previous frame lands on the screen's
first row, column one, and its `ESC[0J` erases below from the home position. tmux (3.3 and later,
`scroll-on-clear`) takes that for a clear of the whole screen and moves the screen into its
history: at 100x24 with the inspect pane open, every Down key added a 23-row frame (history 1, 24,
47, 70, 93, 116). The live table draws through the same region and did the same whenever its
first row was the screen's (`printf '\033[H'; watch process`). ADR-1281 found and cured this
pattern in the line editor and said every region drawn over its own frame must keep the rule;
`Region` did not.

## Decision

`Region::draw` begins a frame as the editor's renderer does: up over the previous frame, erase its
first row as a line (`ESC[2K`), erase everything below from that row's second column (`ESC[2G`,
`ESC[J`), and return to the first column (`ESC[1G`) before painting. Together the two erases clear
exactly what `ESC[0J` cleared from column one, and the erase-below never starts at the home
position.

## Consequences

- `should_keep_each_frame_of_the_view_browser_out_of_tmux_history` (100x24, inspect pane open,
  Down five times) and `should_keep_each_frame_of_a_live_table_out_of_tmux_history`
  (`printf '\033[H'; watch process` for three seconds of process churn)
  (`crates/ono-cli/tests/multiplexer_pty.rs`) hold it with the real tmux.
- The browser, the live table of a stream and the live table of a foregrounded job all draw
  through `Region`, so all three keep it.
