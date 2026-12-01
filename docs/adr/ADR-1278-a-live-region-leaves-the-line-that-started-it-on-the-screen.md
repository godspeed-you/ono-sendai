# ADR-1278: a live view's region leaves the line that started it on the screen

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §9.5, §9.6, §18.3, §18.4, §36.10, §46.3, §47 "Height"
- Issues: #239 (found while proving §47 "Height" and §46.3)
- Canonical earlier contracts: ADR-0024 (the live table), ADR-1166 (a region only where the
  profile allows repainting), ADR-1186 (progress is one transient line), ADR-1206 (guidance keeps to
  half the screen)
- Decided by: agent (autonomous)

## Context

The live table of `watch` and of a foregrounded live job showed `height − 3` rows: with its header
and its preview note that is `height − 1` lines, and with the line the cursor waits on, the whole
screen. The line that started the view scrolled away, and every frame was repainted from the
screen's first row: cursor up, then "erase below" at the home position.

Two things follow. §9.5 asks that transient presentation be bounded by the terminal's height, and
§47 proves it at 10, 24 and 50 rows; a region that is the whole screen is not bounded. And under
tmux — whose `scroll-on-clear` (on by default since 3.3) moves a screen cleared from its home
position into the history — every frame of the live view landed in the scrollback: thirteen copies
of the table after five seconds at 10 or 24 rows, against §36.10 ("No replacement for ordinary
scrollback") and §46.3's tmux scenario.

## Decision

A live table shows `height − 4` rows, and at least one: the line that started it, its header, its
preview note and the line the cursor waits on keep theirs, so the region never takes the screen
and is never painted from its first row. `crate::live::rows_for` is the one place that says so,
for `watch` and for a live job brought to the foreground alike.

The other transient regions are bounded already: the guidance region keeps to half the screen
(ADR-1206), and progress is one line (ADR-1186). The v0.6 completion listing that
`completion.guidance = off` brings back is not the default (§9.5 bounds the default), and it is
what that setting asks for.

## Consequences

- A live table shows one row fewer than before. Its values, its frames into a pipe and its
  retained result are unchanged (§18.4): only the display is a row shorter.
- `presentation_pty.rs::should_bound_transient_regions_by_the_terminal_height` holds the guidance
  region, a live view and a foregrounded live job to the rule at 10, 24 and 50 rows; it failed at 10
  rows before this change. Under tmux, the history after a live view holds its table once
  (`multiplexer_pty.rs`).

## Alternatives considered

- **Repaint with line-by-line erases instead of "erase below".** Rejected: it hides the tmux
  symptom, not the cause — the region would still take the whole screen and push the line that
  started it away.
- **Keep `height − 3` and leave tmux's option to the user.** Rejected: `scroll-on-clear` is tmux's
  default, and §46.3 asks for the basic tmux scenario to pass as the user meets it.
