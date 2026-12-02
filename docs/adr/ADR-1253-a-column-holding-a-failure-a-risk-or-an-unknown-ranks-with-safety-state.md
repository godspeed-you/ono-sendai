# ADR-1253: A column holding a failure, a risk or an unknown ranks with safety state

- Status: accepted; amended by ADR-1291 (a field that can report a failure is safety state whatever the shown rows say)
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariant 13, §14.3, §44.2, §15.2
- Issues: #230 (review R-REV item 9)
- Decided by: agent (autonomous)
- Builds on: ADR-1157 (annotations), ADR-1171 decision 1 (annotated fields are protected), ADR-1246

## Context

ADR-1171 protects identity and *annotated* fields (risk, protection, uncertainty — ADR-1157).
A field whose values carry a role only through `roles` — `status: failed` playing `ui.danger` —
was an ordinary column: at a standard 80 columns the golden dropped STATUS, the one column that
said a step had failed, while it cut TARGET. §2 invariant 13 keeps "identity, uncertainty or
safety-critical state", and §44.2 reserves emphasis for risk, error, unknown state and a degraded
link — what a reader must not lose to the width.

## Decision

In the rich projection, a column any shown row of which holds a value playing `ui.danger`,
`ui.warning`, `ui.risk` or `ui.unknown` is safety state for that rendering: never dropped by the
width tier or for width, and never cut (ADR-1171 2(b)–(c), ADR-1246's fitting). The decision is
made per rendering from the rows shown: a table whose statuses are all `ok` lets STATUS go like any
secondary column, and one whose second row failed keeps it. A null (`ui.value.null`) is not an
alarm; it is unknown *data*, not a semantic unknown (ADR-1160).

## Consequences

- `rich_golden.rs::should_keep_a_failure_whole_at_every_width` holds `failed` on screen, whole, at
  every §47 width; `should_drop_secondary_columns_before_identity`'s goldens show STATUS kept at
  80, 79, 60, 59 and 40 columns.
- Whether a column is kept can depend on the values shown; that is the point — the state is what
  the reader came for — and it is deterministic for the same values.

## Alternatives considered

- **Protect every field that declares a role.** Rejected: `ok` playing `ui.success` would then
  hold its column at every width, which is the routine emphasis §44.2 asks to keep quiet.
- **Annotate `status` fields in the contracts.** Rejected: annotations are risk, protection and
  uncertainty (ADR-1157); a failure is a value's role, and it must hold for package schemas too.
