# ADR-1338: A change block on standard error takes the width of standard error

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §15.2, §4.6, §20.1; v0.6 §23.3, §25.3, §37.3
- Issues: FINAL-ARC S4 (the final architecture review of v0.7 at `9025ffe7`), #228
- Decided by: agent (autonomous)
- Closes: ADR-1127 part b's row for the fixed-width change blocks ("#228 (the width)"), which
  ADR-1162 carried as still open

## Context

The apply summary and failure display (`change/lifecycle.rs`), the recovery verification block
and the cleanup preview (`change/recovery.rs`) were laid out at a literal 80 columns and written
to standard error with `diagnostic!`, whatever the terminal: wrapped at 40 columns, cut early at
200. ADR-1127 routed the row to #228, and no later record closed it; none of ADR-1141 decision 6
(`ASSUMED_*` is the one home), ADR-1153 or ADR-1177 legitimises it.

## Decision

These blocks are laid out at the width of standard error: the terminal's own when standard error
is a terminal (the line editor's live width), and otherwise a stated `COLUMNS` or the assumed 80
(`TerminalCapabilities::redirected_width`) — the rule every other rendering follows (ADR-0979).
One helper, `change::render::stderr_width`, decides it.

## Consequences

- `should_lay_the_cleanup_preview_out_at_the_width_it_is_shown_at`
  (`crates/ono-cli/tests/change_recovery_assets.rs`) holds it at 40 and 200 columns.
- ADR-1127's inventory row for the fixed-80 blocks is closed.
