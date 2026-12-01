# ADR-1243: The rows of ADR-1127's crosswalk and inventory that #234 and #235 close

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §48.1, §48.2; v0.7 §10.6, §14.3–§14.8, §23–§26, §30.4, §44.2
- Issues: #234, #235
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1236 … ADR-1242

## Context

ADR-1127 routes to #234 the crosswalk row "diagnostics presentation", the error-renderer and
reporter rows of part f and one defect of part g; to #235 the projection of the spatial, temporal
and change rows, the unknown spelling and timestamp rows, the HUD half of the `[PAST]` defect and,
through the #230 review, the uncoloured domain views. Each is said here, as ADR-1162, ADR-1198 and
ADR-1216 did for their issues.

## Decision

| ADR-1127 row | Was | Now | Proof |
|---|---|---|---|
| crosswalk diagnostics presentation (§26) | partial | **complete**: severity as a word, code and name, message, span with a display-width caret, target, the cause chain and help, each only where carried (ADR-1236) | `crates/ono-cli/tests/diagnostics_golden.rs` |
| part g: caret by char count from a byte length; causes and target not printed | defect | **closed** (ADR-1236) | `diagnostics_golden.rs::should_place_the_caret_under_wide_and_combining_text`, `::should_render_every_diagnostic_kind_in_every_profile` |
| part f error renderer | four | **one for a terminal**: `Reporter::error_lines` draws every reported error; `ErrorValue::render_full` stays the `inspect` form; `Layout::render_error` still has no production caller and is left to the tranche's dead-code sweep | as above |
| part f reporter construction | sixteen copies | **one**: `terminal::reporter()` (already so after #228) | — |
| crosswalk change plan, risk, protection, recovery (projected) | uncoloured words; `UNKNOWN` for an absent field; no confidence class shown | **projected**: words with the roles their contracts give, proposed effects with their class, validated assets, no label without a field (ADR-1238) | `crates/ono-change-render/tests/presentation.rs` |
| crosswalk observations, events, coverage, gaps (projected) | `changes` undated; a correlation's evidence unstated | **projected** (ADR-1239) | `crates/ono-temporal-render/tests/presentation.rs` |
| crosswalk spatial place, trail, relationships (projected) | link states uncoloured | **projected**: unconnected links and tombstones play the warning role (ADR-1242); provenance and mixed links get one line (ADR-1240) | `crates/ono-spatial-render/tests/presentation.rs`, `crates/ono-render/tests/rich_golden.rs::should_keep_provenance_inspectable` |
| crosswalk null / unknown spelling — #235 adopts it | partial | **adopted**: the change views say `unknown` only where a field says it and `no … was recorded` where none does | `presentation.rs::should_drop_a_label_whose_source_field_is_gone` |
| part g: domain views uncoloured on every terminal | defect | **closed** for the default plan view, a recovery asset, `changes`, `why` and the place view; the map, the timeline, the recorder status and the gap frame keep their lines | the four `presentation.rs` suites |
| part f timestamp formatting | two | **unchanged**: `ono-temporal-render` still formats at the fixed offset the sink computes; its new dated window uses the same offset. Left open | — |
| part g: the HUD can say `[PAST]` without the coverage rule (#235's half) | defect | **not taken**: the HUD is edited by the interaction-review remediation in parallel, which owns `hud.rs` | — |
| §46.7 large results (routed by the #230 review) | open | **closed** (ADR-1241) | `rich_golden.rs::should_allocate_in_proportion_to_the_preview` |

## Consequences

- ADR-1127's table is not edited (accepted ADRs are history); this record is where a reader finds
  the rows' state after #234 and #235.
