# ADR-1311: A multiplexer's colour depth is what TERM and COLORTERM declare together

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §4.10, §20.1, §46.3, §47 "Interaction"
- Issues: #239 (FINAL-TST B1)
- Decided by: agent (autonomous)
- Amends: ADR-1277 (the oracle its multiplexer proofs judge colour depth by)

## Context

The multiplexer suite of ADR-1277 — `crates/ono-cli/tests/multiplexer_pty.rs` and case
`557-multiplexer-smoke` — asked ono for its capability record inside tmux and compared the `color`
it reported with the depth the pane's `TERM` *name* declares: `ansi256` for a `*256color*` name,
`ansi16` otherwise. The canonical CI runner installs tmux 3.6a, which sets `COLORTERM=truecolor`
in its panes; ono read it, as `TerminalCapabilities::detect` reads it for every terminal (§20.1,
ADR-1165), and reported `truecolor`. The test failed on the runner (CI run 46830894992,
`multiplexer_pty.rs:191`) and passed on the developer machine (tmux 3.4) and in the container
(tmux 3.3a), neither of which sets the variable. The product was right and the oracle was not: it
judged by one of the two facts the record is built from.

## Decision

1. **Inside tmux 3.6, `truecolor` is the correct depth.** A pane that says `COLORTERM=truecolor`
   (or `24bit`) declares direct colour, whatever its `TERM` name says, and ono honours it there as
   at any other terminal. A multiplexer is not a brand to special-case (§4.10).
2. **The oracle reads the same facts the record does.** Each proof asks the terminal ono runs in
   for both `TERM` and `COLORTERM` — from a child, which sees ono's own environment — and computes
   the expected depth by ADR-1165's rule: `COLORTERM` of `truecolor` or `24bit`, or a `-direct`
   `TERM`, is `truecolor`; a `*256color*` `TERM` is `ansi256`; any other terminal that is not dumb
   is `ansi16`. The comparison stays exact; nothing is loosened.
3. The same rule is case 557's `depth_of`, which now takes the `COLORTERM` its `size.sh` reports.

## Consequences

- The suite proves the record against tmux 3.3, 3.4 and 3.6 alike: a pane that sets `COLORTERM`
  is held to `truecolor`, one that does not to its `TERM` name.
- A future regression that ignores `COLORTERM` fails where the runner sets it; one that invents
  truecolor fails where it does not.
- Tests: `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_inside_tmux`,
  `::should_render_and_edit_inside_gnu_screen`, `::should_render_and_edit_over_ssh`; case
  `557-multiplexer-smoke`.

## Alternatives considered

- **Unset `COLORTERM` in the panes.** Rejected: it would prove ono against a terminal no tmux 3.6
  user has.
- **Accept any of `ansi256` and `truecolor`.** Rejected: a looser check is a weaker proof, and the
  record has one right answer for the facts it was given.
