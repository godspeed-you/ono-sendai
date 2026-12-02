# ADR-1298: The user's own Ctrl-C ends a command without an error line

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §18.4, §43.2, §43.3, §44.2, §29.5
- Issues: dogfood finding DF-10 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0008, ADR-1166, ADR-1188, ADR-1278

## Context

Ctrl-C at `watch process` printed `^Cono: error: Ono-Sendai-E0802 stream.cancelled interrupted` on
the `^C` line: a stop the user asked for, reported as a failure. ADR-0008 fixes the status of an
interrupted foreground command at 128+SIGINT, and the code comment beside `interrupted_flow`
already observed that "the message would only repeat what the ^C on the terminal already says".

The same finding saw `watch process` commit a whole frame per interval to tmux's history at a
capable terminal. Its cause is the region repainting from the screen's first row, which tmux's
`scroll-on-clear` takes for a clear of the whole screen (reproduced: 130 history lines in eight
seconds, 13 with `scroll-on-clear off`). ADR-1278 (on the #239 verification branch, commit
`7e02b420`) bounds a live table to `height − 4` rows so the region never takes the screen and is
never painted from its home position; it reaches this branch with the merge of `implementation`.

## Decision

1. The cancellation a foreground command raises because the user pressed Ctrl-C carries the
   metadata `interrupted_by_user: true`. At the top of a program such a failure sets the status
   — 128+SIGINT, unchanged — and prints nothing: the terminal's `^C` is the report.
2. Every other `stream.cancelled` — a package that ended its invocation as cancelled unasked
   (case 146), a cancellation nobody's Ctrl-C caused — is reported as before. `try`/`catch` still
   catches the user's interrupt, with its message.
3. The in-place repaint of a live view is ADR-1188's one region with ADR-1278's height rule; this
   record changes neither.

## Consequences

- `crates/ono-cli/tests/watch_live.rs::should_end_a_live_view_quietly_when_the_user_presses_ctrl_c`:
  no `stream.cancelled` and no `error:` after Ctrl-C, `$?` is 130.
- `should_render_in_place_at_a_terminal_and_stop_on_ctrl_c` passes unchanged.

## Alternatives considered

- **Quiet only inside `watch`.** Rejected: an interrupted `get process | each { sleep 1 }` is the
  same user action and earns the same silence.
- **Print a dim `interrupted` notice.** Rejected: the `^C` echo is already that line.
