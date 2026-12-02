# ADR-1247: A script at a terminal gets no progress unless it asks, and never a redrawn line

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §4.3, §18.3, §18.5, §28.2, §29.3
- Issues: #236 (review R-REV item 1)
- Decided by: agent (autonomous)
- Amends: ADR-1186 (where the progress line is drawn)

## Context

v0.7 §4.3: non-interactive execution — `ono -c '…'`, `ono script.ono` — "MUST NOT emit
cursor-motion control sequences unless an explicit human-rendering command intentionally targets a
terminal sink". ADR-1186 decided progress from standard error alone: a script run at a terminal
drew the in-place line (`\r…\e[K`, redrawn every 100 ms), and acceptance case 550 asserted exactly
that with `script -c "ono -c 'apply …'"`. The profile already knew the session was not interactive
(`TerminalFacts::interactive`) and did not ask.

## Decision

1. Progress is redrawn in place (`Progress::Live`) only in an **interactive session** — a person
   at a prompt — whose standard error is a terminal that may be driven richly, without reduced
   motion.
2. Non-interactive execution at a terminal gets **no progress** under `render.progress = auto`,
   and the **static lines** (one per phase boundary, ADR-1249) under `render.progress = on`: the
   explicit setting is §4.3's "explicit human-rendering command", and the static form moves no
   cursor. `off` is off everywhere, and a standard error that is not a terminal gets none, as
   before.
3. Acceptance case 550 runs `apply` at the prompt of an interactive session under script(1), and
   proves (p8) that `ono -c 'apply …'` at a terminal writes neither progress nor `\e[K`.

## Consequences

- Proofs: `crates/ono-render/tests/capabilities.rs::should_move_no_cursor_for_the_progress_of_a_script_at_a_terminal`,
  `crates/ono-cli/tests/progress_pty.rs::should_draw_no_progress_and_move_no_cursor_for_a_script_at_a_terminal`;
  the other progress PTY tests now type `apply` at a prompt.
- A long `apply` in a script is silent until it reports; a script that wants to watch it sets
  `render.progress = on`.

## Alternatives considered

- **Keep progress for scripts at a terminal, since a person may be watching.** Rejected: §4.3 is a
  MUST about cursor motion, and a script's output is often a typescript or a CI log that keeps
  every redraw.
- **Static lines by default for scripts.** Rejected: `auto` means "where it helps a person at the
  prompt"; a script's own output should not gain lines it did not ask for (§44.5).
