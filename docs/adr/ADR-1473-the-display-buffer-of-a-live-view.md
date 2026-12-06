# ADR-1473: The display buffer of a live view — bounds, eviction, redaction, release

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §4.7, §4.8, §8.6–§8.8, §13.3, §13.5, §15.3, §15.4, §16.8, §22, §28.4, §31.3, §32.4, §42.7, §42.17; v0.4.1 §21.2; v0.7 §17.4; ADR-0262, ADR-1235
- Decided by: agent (autonomous)

## Context

§8.6 and §22.2 recommend an append view keep at most 10,000 records or 16 MiB, "user-inspectable"
and with a hard ceiling (§32.4); §22.6 releases a view's buffers when it is unmounted; §16.8 and
§28.4 require that a display buffer keep only redacted values.

## Decision

1. **One buffer per bound view**, created when the view binds and dropped when it goes
   (`deck::retention::Retained`, held by the execution's feed only while a view is bound). Records
   arriving while no view is bound are not kept for display; a view bound later starts with a line
   saying earlier records were not kept for display (§11.7, §22.6).
2. **Bounds:** `deck.live.max_records` (default 10,000, from 10 to the hard ceiling 100,000) and
   `deck.live.max_bytes` (default 16 MiB, from 64 KiB to 256 MiB). The bytes are the v0.4.1 §21.2
   estimator's (`ono_value::estimated_size`) plus 64 bytes per record — the documented accounting
   slack is the estimator's own. Neither setting changes a provider, the recorder or result
   history (§32.4).
3. **Eviction:** the oldest record goes first until both bounds hold. A record larger than the
   whole byte bound is kept as its place only — "a record of N bytes, too large to keep for
   display" — never as a broken buffer (§31.3).
4. **The truncation landmark** is `--- older records were not kept by this view (N let go) ---`
   (ASCII; box-drawing rules with Unicode), shown above the oldest retained record once anything
   was let go. It never says "gap" or "coverage" (§4.8, §8.8, §15.3); a v0.5 coverage gap is drawn
   by `ono_temporal_render::coverage_gap` in v0.5's own words. A browsing anchor that was let go
   moves to the oldest retained record, and the view says so (§10.5).
5. **Redaction before retention:** every value passes the history policy retained results pass —
   the same replacement of every secret the policy names, and `<redacted>` for a value under a
   secret-named field (ADR-0262, ADR-1235) — before it enters the buffer. A unit test holds the
   buffer and `ResultHistory::retain_with` to the same output.
6. **Inspectable:** the provenance side view of a live view states the records and bytes kept
   against their bounds, the oldest record's time, and how many were let go, naming that as view
   truncation (§22.5, §33.2). Counts and limits only, never a value (§33.3).
7. **A state table keeps no buffer at all:** one current state per object, in the execution's own
   rows (§17.1, §22.3).

## Consequences

- Proven by `deck::retention`'s unit tests (bounds as a property, exact boundaries, ceilings,
  redaction), `deck::feed`'s release test and `crates/ono-cli/tests/live_retention.rs`.

## Alternatives considered

- Keep the buffer while the view is in the background. Rejected: §22.6 prefers release, and a
  job's semantic capture already holds what the job produced under v0.4.1 §23.4.
- Reuse `ono_history`'s redaction closure by moving it into a public function. Deferred: the
  history crate is part of the core build, whose size budget has 1,951 bytes left (#343); the
  equivalence is held by a test instead.
