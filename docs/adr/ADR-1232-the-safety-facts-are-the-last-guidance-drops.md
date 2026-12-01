# ADR-1232: The safety facts are the last the guidance region drops

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §13.3, §23.2, §23.3, §12.6
- Issues: #232 (review finding T-REV S7)
- Decided by: agent (autonomous)
- Builds on: ADR-1206 (candidates before facts), ADR-1209

## Context

The guidance region shows facts in the order usage, types, piped, mutation, missing, more, cut to
the first `MOST_FACTS` and to the rows the candidates leave (ADR-1206). At 24 rows with nine or more
candidates only three facts fit, and the cut dropped `mutation` and `missing` — the facts §23.2 and
§23.3 exist for — while keeping the synopsis and the types.

## Decision

When not every fact fits, the safety facts — the emphasised ones, which only a registry or v0.6
establishes (a mutation, a missing requirement) — are kept first, then the others in their order
until the rows are used. The facts kept are shown in the order they came, so the region reads the
same way whatever was dropped.

## Consequences

- `crates/ono-editor/tests/guidance.rs::should_keep_the_safety_facts_when_rows_run_short`: at 24
  rows and twenty candidates, `mutation` and `missing` are shown, in order, with `usage`.
- With room for every fact nothing changes.

## Alternatives considered

- **Reorder the facts, safety first.** Rejected: it changes the reading order of every region to
  solve a case that only arises under row pressure.
