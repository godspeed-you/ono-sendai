# ADR-1177: A rendering a command returns is laid out at eighty columns, whatever `COLUMNS` says

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariants 2, 4, 9, §4.9, §15.6, §27.1, §43.1; v0.2 §4.6, §12.3, §13, §50
- Decided by: agent (autonomous)
- Amends: ADR-0979 ("`COLUMNS`, where the environment states it, is the width of every view")

## Context

`format table` (and `format list`, `tree`, `raw`, `hex`) returns a rendering as a `String` value
that a variable, a pipe or a file receives (ADR-1163). It is laid out at a fixed 80 columns
(`REDIRECTED_WIDTH`, `ono-command`), while ADR-0979 says a stated `COLUMNS` is the width of every
view. The review of #226–#229 recorded the disagreement on the board.

## Decision

1. **A rendering a command returns is a value, and a value does not depend on the terminal.** It is
   laid out at eighty columns with or without `COLUMNS`, at a terminal or off one, in a script or
   at a prompt, so the same pipeline produces the same string everywhere (§2 invariants 2 and 4:
   "Commands do not branch on presentation profile"; v0.2 §50, deterministic redirected output).
   `COLUMNS` and the terminal's size are presentation inputs; `format` is a command.
2. **ADR-0979 applies to the views the shell draws at its own output boundary** — a result shown at
   the end of a pipeline, written to a redirected file, or drawn as a domain view — and to nothing a
   command returns. Its sentence "the width of every view" is read that way from now on.
3. No option is added: a user who wants another layout already has `to text`, `select` and the
   serialisers, and a width option would be new presentation syntax (v0.7 §39.3).

## Consequences

- Proof: `crates/ono-cli/tests/redirected_width.rs::should_lay_a_returned_rendering_out_at_eighty_columns_whatever_columns_says`
  (`COLUMNS=40`, `200` and none give one string, at a terminal and off one).
- The `docs/STATE.md` entry for it is closed.

## Alternatives considered

- **Honour `COLUMNS` in `format`.** Rejected: a string value would then differ between a CI runner
  that exports `COLUMNS` and a cron job that does not, with no visible cause.
- **Honour the terminal's width in `format` at a prompt.** Rejected for the same reason, and because
  the same pipeline in a script would answer differently.
