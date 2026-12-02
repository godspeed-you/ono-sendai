# ADR-1295: A one-value result stands for its value in a reference argument

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §17.5, §52, §3.10; v0.2 §6.4
- Issues: dogfood finding DF-5 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0937, ADR-1132, ADR-1191, ADR-1196

## Context

The retained-result footer teaches `(@-1)` for `plan remove file notes.txt` (`1 ChangePlan value
result 23 (@-1)`). `impact @-1` then failed `type.mismatch … declared ref<ono.change-plan/1>, and its
value is a list`, while `@-1 | impact` worked. `@-N` names a *result* (ADR-1132), and a result is
a list of values; a `ref<…>` parameter names one object.

## Decision

When an evaluated argument bound to a parameter declared `ref<…>` — not a list, not repeatable — is
a list of exactly one value, it binds as that value (ADR-0937's conformance, `ono-command`
`bind.rs`). A result of several values stays a type mismatch: which one was meant is not the
shell's to guess. `@-N` keeps meaning a result (ADR-1132); nothing about retention or expiry
changes (ADR-1191).

## Consequences

- `crates/ono-cli/tests/change_plan_resolution.rs::should_take_a_one_plan_result_reference_as_the_plan_it_holds`:
  `plan remove file …; impact @-1` answers the plan's impact.
- `apply @-1` after a one-plan result works the same way.

## Alternatives considered

- **Only change the error's help to name `@-1 | impact`.** Rejected: the footer teaches `@-1` as
  the way to reach the result, and the one-object case is the common one.
- **Unwrap any one-item list for any scalar parameter.** Rejected: a list literal written for a
  scalar is more likely a mistake than a reference, and only references name objects.
