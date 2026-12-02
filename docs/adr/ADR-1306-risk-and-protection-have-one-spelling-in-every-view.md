# ADR-1306: Risk and protection have one spelling in every view

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §14.6, §38.5; v0.6 §19.2, §20.2
- Issues: dogfood finding DF-21 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1133, ADR-1157

## Context

`get plan` (several plans) listed `protected`, `compensatable`, `unknown`; the single-plan view
showed `PROTECTED`, `COMPENSATABLE`, `UNKNOWN`. v0.7 §14.6 and §38.5 show the upper-case spelling
(`protection   PARTIALLY_PROTECTED`).

## Decision

A field annotated `risk` or `protection` (ADR-1157) is drawn as the plan view spells it — upper
case, `-` as `_` (`PARTIALLY_PROTECTED`) — in every table, list and record view. The value keeps
the contract's spelling; `to json` and `where risk == "high"` are unchanged.

## Consequences

- `crates/ono-render/tests/rich_golden.rs::should_spell_risk_and_protection_as_the_plan_view_does`;
  `crates/ono-render/tests/descriptor.rs` now reads `HIGH` in the table and the list.

## Alternatives considered

- **Lower-case the plan view.** Rejected: §14.6 and §38.5 draw it upper case, and the plan view's
  goldens and cases already hold that.
