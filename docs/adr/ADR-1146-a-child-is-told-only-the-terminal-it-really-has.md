# ADR-1146: A child is told only the terminal it really has

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §43.4, §20.5, §19.4, §41.3
- Issues: #228
- Canonical earlier contracts: ADR-0013 (raw mode is dropped before a command runs), the session
  environment of spec v0.2 §17
- Decided by: agent (autonomous)

## Context

v0.7 §43.4: "Child processes SHOULD receive conventional terminal-related environment variables
consistent with actual terminal state. Ono MUST NOT claim a terminal capability to children that
it has not actually made available."

## Decision

1. A child receives the session environment as it is: `TERM`, `COLORTERM`, `COLUMNS` and `LINES`
   are passed when the session has them and never invented. The capability record reads them; it
   writes none of them back. `--plain`, `--no-color` and `render.*` change Ono's own output and
   say nothing to a child (a person who wants children plain sets `NO_COLOR`, which they inherit).
2. Every terminal mode Ono switches on for its own editor — raw mode, bracketed paste — is held
   only while a line is read and released before a command runs, so a child finds the terminal as
   it would under any other shell.

## Consequences

- Tests: `crates/ono-cli/tests/terminal_presentation.rs`
  `should_tell_a_child_only_the_terminal_it_really_has` (a child at a dumb terminal sees
  `TERM=dumb` and no `COLORTERM`, `COLUMNS` or `LINES`) and
  `should_hold_a_pasted_newline_until_enter_and_release_paste_mode_before_running`.

## Alternatives considered

- Exporting `COLUMNS`/`LINES` from the measured size — they go stale on resize, and a child that
  needs the size asks the terminal.
- Rewriting `TERM` to `dumb` under `--plain` — would claim less than the terminal is, and break
  a child that legitimately drives it.
