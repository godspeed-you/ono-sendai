# ADR-1339: A recovery asset's null plan reads `null`, and an absent one `unknown`

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §14.3, §2 invariant 11; v0.6 §11.1, §37.5; v0.2 §35.3
- Issues: a staged v0.7 defect (FINAL-TST note 10)
- Decided by: agent (autonomous)

## Context

ADR-1160 gives a null value one spelling in every view family, `null`, and a state nobody
established one marker, `unknown`. The `get recovery` table (`ono-change-render/src/assets.rs`)
drew the PLAN column of an asset whose `source_plan` is null — one that predates any plan
(§11.1) — as `none`, a word no other view uses for a null, and drew a record that does not carry
the field at all the same way, a claim the record did not make.

## Decision

The PLAN column reads the plan's short identity where the record holds one, `null` where it holds
a null, and `unknown` where the record does not carry the field.

## Consequences

`should_spell_the_null_plan_of_an_asset_that_predates_any_plan_as_null` replaces the v0.6 test
that expected `none` — its point, that `unknown` would claim otherwise, stands — and
`should_say_unknown_for_a_plan_the_record_does_not_carry` holds the absent field
(`crates/ono-change-render/tests/assets.rs`).
