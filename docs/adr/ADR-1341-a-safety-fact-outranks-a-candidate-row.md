# ADR-1341: A safety fact outranks a candidate row on a short terminal

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §12.6, §23.2, §23.3
- Issues: docs/STATE.md *Found, not yet filed* (a terminal under eight rows showed no fact)
- Decided by: agent (autonomous)
- Amends: ADR-1206 (the facts' share of the region has a floor of one row)

## Context

ADR-1206 gives the guidance facts the rows the candidates leave, and at least a quarter of the
region. Below eight terminal rows the region is three rows, a quarter of it rounds to none, and
beside many candidates Tab Tab drew candidates only — neither `mutation` nor `missing`, the facts
ADR-1232 makes the last to go.

## Decision

Whenever there are facts, the region keeps at least one row for them; ADR-1232's order decides
which, so it is a safety fact where there is one. The candidates keep the rest, paged as before.

## Consequences

`should_keep_a_safety_fact_beside_many_candidates_on_a_short_terminal`
(`crates/ono-editor/tests/guidance.rs`) holds it at 6 and 7 rows.
