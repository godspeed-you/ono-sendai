# ADR-1233: The line editor draws for the terminal as it is now

- Status: accepted — amended by ADR-1290 (decision 2: a resize redraws a frame of more than one row)
- Date: 2026-12-01
- Spec refs: v0.7 §9.6, §10.5, §12.6, §45.4
- Issues: #232 (review finding T-REV S8)
- Decided by: agent (autonomous)
- Builds on: ADR-1202 decision 3 and ADR-1206 (the region takes half the terminal, 3 to 16 rows)

## Context

The guidance region's height was set once per prompt, and the editor's input loop dropped the
terminal's resize events. A region sized for a thirty-row window, redrawn after the window shrank
to ten, printed more rows than the screen holds: the terminal scrolled the edited line and the
region's own rows into the scrollback, where they stayed after the command was committed (§10.5:
nothing transient left behind; §45.4: resize is a normal event).

## Decision

1. The editor's height is read from the terminal before every frame, as its width already is, so
   the region is bounded by the window it is drawn in.
2. A resize is an input of its own (`Input::Resize`): the frame is drawn again at once, for the new
   size, rather than at the next key.
3. Nothing is reflowed by the shell: what the terminal did to the rows already on the screen is the
   terminal's; the next frame is drawn to fit.

## Consequences

- `crates/ono-cli/tests/guidance_pty.rs::should_leave_no_guidance_row_in_scrollback_when_the_terminal_shrinks_under_it`
  shrinks the terminal from thirty rows to ten under an open region and finds no guidance row and
  no copy of the edited line in the scrollback.
- `ono_testkit::Screen::resize` models a terminal's resize without reflow: the rows above the
  cursor move into the scrollback, the rows below it that no longer fit are dropped.
- Reading the size per frame is one `ioctl`, which the width already paid.

## Alternatives considered

- **Hide the region on resize.** Rejected: the user asked for it, and a redraw at the new size is as
  cheap as a hide.
