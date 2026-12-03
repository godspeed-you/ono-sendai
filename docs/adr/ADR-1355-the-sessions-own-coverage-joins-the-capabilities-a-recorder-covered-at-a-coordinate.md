# ADR-1355: The session's own coverage joins the capabilities a recorder covered, at a coordinate too

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §11.3, §25.1; v0.5 §8.3, §8.5, §8.6, §10.7
- Issues: #231 (FINAL-TST S20)
- Decided by: agent (autonomous)
- Follows: ADR-0777 (the session's partial coverage joins the record's capabilities), ADR-1136,
  ADR-1210

## Context

The box "`[PAST]` and `[PAST?]` stay distinct" was proven end to end for `[PAST?]` only; `[PAST]`
appeared in unit tests. The evidence pass recorded that no shipped source writes complete
coverage. Writing a ledger the way a complete recorder would — complete coverage of process and
service existence over the window — still showed `[PAST?]` after `at -5m`: `resolve` in
`crates/ono-cli/src/temporal/coordinate.rs` added the session's own `partial` interval under a
capability of its own, `session.events`, and `CoverageSummary::headline` is `complete` only when
every composed capability is. So `[PAST]` could never be shown by any shell, whatever a recorder
covered. ADR-0777 found and fixed exactly this for the spatial layer's evidence
(`SessionEvidence::coverage`), and the coordinate kept the old composition.

## Decision

1. **At a coordinate, as in the spatial layer, the session's partial interval joins the
   capabilities the record already speaks about**, and brings `session.events` only where no
   other source covered anything. A partial interval under a capability a complete source covers
   weakens nothing: it adds a source.
2. **What proves the distinction end to end** is a ledger written as a recorder that claims
   complete coverage would write it (the fixture form of `tests/temporal_objects.rs`): over it the
   prompt shows `[PAST]` and never `[PAST?]`, and over the same window covered partially `[PAST?]`
   and never `[PAST]`. No source the shell ships claims `complete` today, so with shipped sources
   alone the prompt shows `[PAST?]` — the honest marker for what they cover.

## Consequences

- `crates/ono-cli/tests/prompt_context.rs::should_show_past_only_where_the_coverage_is_complete`
  (red before the fix, at v0.6.6 too), beside the existing `[PAST?]` proofs.
- A recorder that one day claims complete coverage of what it watches is shown as `[PAST]`
  without another change.

## Alternatives considered

- **Record that `[PAST]` is unreachable and prove it in unit tests only.** Rejected: it was
  unreachable because of a composition defect, not because of what the sources cover.
