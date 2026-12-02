# ADR-1291: An outcome field is safety state, whatever its value says

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §2 invariant 13, §14.3, §15.1, §15.2, §23.5, §44.2; v0.2 §11.5
- Issues: dogfood finding DF-1 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Amends: ADR-1253 (its "a table whose statuses are all `ok` lets STATUS go")
- Builds on: ADR-1171 decision 1, ADR-1246, ADR-1253

## Context

The v0.7 dogfooding session applied `plan remove file notes.txt` at a 120×40 rich terminal. The
`ono.action-result/1` table drew TARGET and OPERATION — its identity, both long — cut, and ended
`hidden at this width: status, changed, duration`. v0.6.6 cut the paths and kept `STATUS
success`. ADR-1253 protects a column only while one of its *shown* rows plays an alarm role, so a
mutation whose every action succeeded hid whether it had. v0.7 §15.1: "Narrowness is a
presentation problem, not permission to lose semantic honesty"; the outcome of a mutation is what
an operator reads its result for.

## Decision

1. A field whose contract lets a value of it play an alarm role — `ui.danger`, `ui.warning`,
   `ui.risk` or `ui.unknown`, the roles ADR-1253 names — is an **outcome** field, and an outcome
   field is safety state for every rendering: `FieldPresentation::is_protected` is true for it,
   so the width tier and the width never drop it and the fitting never cuts it (ADR-1171 2(b)–(c),
   ADR-1246). `ono.action-result/1`'s `status` (`failed: ui.danger`, `skipped: ui.warning`) is the
   case that matters; the contracts' other fields with such roles — a link's state, a plan's
   risk and protection, a proposed effect's confidence — are safety or uncertainty state already.
2. ADR-1253's value-based rule stays for columns no descriptor describes (a package's table): a
   column any shown row of which plays an alarm role is safety state for that rendering.
3. A field whose roles are all quiet (`ok: ui.success` alone, an accent) is not an outcome: §44.2's
   routine emphasis stays quiet and the column may still give way.

## Consequences

- `crates/ono-render/tests/rich_golden.rs::should_show_whether_each_action_succeeded_when_every_action_succeeded`
  holds `success` on screen for every row at every §47 width; the stacked golden of
  `should_drop_secondary_columns_before_identity` keeps `status ok` at 24 columns.
- At a narrow terminal an all-success table keeps one more column than ADR-1253 allowed; the
  identity beside it is cut (in the middle, ADR-1246) or the records stack.

## Alternatives considered

- **Cut identity before dropping any secondary column.** Rejected: ADR-1246 rejected it for a
  directory listing; the outcome is not an ordinary secondary column, and saying so is narrower.
- **Protect every field that declares any role.** Rejected by ADR-1253 and still: a quiet role
  alone does not make a field state a reader must not lose.
