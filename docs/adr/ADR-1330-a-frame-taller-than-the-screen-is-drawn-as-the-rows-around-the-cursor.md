# ADR-1330: A frame taller than the screen is drawn as the rows around the cursor

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §9.6, §10.4, §10.5, §20.5
- Issues: FINAL-COD S1 (the final code-quality review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)

## Context

The editor's `Renderer` moved up over the previous frame by the cursor's row in it and drew
every row of the new one. A cursor movement stops at the screen's first row, so once a frame is
taller than the screen every redraw started below the frame's real top and scrolled its head
into the scrollback again. Since bracketed paste (ADR-1145) a pasted 40-line script is one
statement in the editor, so five keys after the paste left five more copies of its first rows
in the scrollback: transient prompt state committed to scrollback, against §9.6 and §10.4.

## Decision

1. **The renderer knows the terminal's height** (`Renderer::set_height`, set beside the
   editor's at every frame of the prompt loop) and draws a frame taller than it as the rows that
   fit around the cursor: from the cursor's row down as far as the screen allows, and the rows
   above it in what is left. It moves up over what it drew, never over more.
2. **The committed statement is drawn whole, once.** At the commit boundary of §10.5 — Enter,
   and end of input — the height is cleared and the frame drawn in full, so the statement's
   rows reach the scrollback exactly once, as a terminal's own wrap would leave them
   (ADR-1310).

## Consequences

- Typing in a statement taller than the screen shows the rows around the caret; the rows above
  the screen are not shown until the statement is committed.
- `should_not_copy_a_statement_taller_than_the_screen_into_the_scrollback_on_every_key`
  (`crates/ono-editor/tests/terminal.rs`) and
  `should_not_copy_a_pasted_statement_taller_than_the_screen_into_the_scrollback_per_key`
  (`crates/ono-cli/tests/presentation_pty.rs`) hold it.

## Alternatives considered

- Clamping only the upward movement to the screen — rejected: the redraw of a frame taller than
  the screen still scrolls its head away on every key.
- A "N more rows" marker row — rejected for now: it would take a row from a statement that
  already does not fit, and the prompt row itself is what is missing from the top.
