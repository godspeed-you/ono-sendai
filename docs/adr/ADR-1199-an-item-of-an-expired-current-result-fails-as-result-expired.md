# ADR-1199: An item of an expired current result fails as `result.expired`

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §17.3, §45.7, §46.5; v0.2 §6.4
- Issues: #233 (follow-up)
- Decided by: agent (autonomous)
- Canonical earlier contract: ADR-1192 (the `result` family, `Ono-Sendai-E2001 result.expired`),
  ADR-0033 (`@N` is item N of the current result)
- Amends: ADR-1192 decision 6

## Context

ADR-1192 made a `@-N` that no longer answers fail with its own error and kept `@N` — item N of the
current result — on `resolve.target_not_found`, because `@N` is not a result reference. That holds
for an item the current result does not have. It does not hold when the current result itself was
retained and has since aged out or been evicted: `set config limits.history_result_age_ms = 0;
<producer>; @1` answered "no item 1 in the current result", which is the lookup miss v0.7 §45.7
replaced for `@-N` ("Return an explicit existing/result-ref-specific expiry error") and the
"eviction looks like absence" defect ADR-1192 exists to end. §17.3: "Expired references MUST fail
explicitly."

## Decision

1. `@N` reads the newest retained result exactly as `@-1` would. When that result **expired**
   (ADR-1191's `Unavailable::Expired`: count, bytes, age, forgotten), `@N` fails with
   `result.expired`, its message and metadata built by the same function `@-N` uses, with
   `written` set to the `@N` the user typed.
2. When the result answers and has no item N, or no retained result exists at all (never produced,
   or withheld as sensitive), `@N` keeps `resolve.target_not_found` — an item of nothing is not
   found, which is decision 6 of ADR-1192 unchanged.
3. Nothing runs again and no provider is asked: the answer comes from the result history only.

## Consequences

- `crates/ono-cli/tests/results.rs::should_fail_an_item_of_an_expired_current_result_as_expired`
  and `::should_still_fail_an_item_past_the_end_of_a_live_result_as_not_found` hold both halves.
- `docs/contracts/language.yaml`'s `@N` entry says how it fails.
- `@N` inside a stage's expression is not changed here: the shell's stage scope never carries the
  current result's items, so `@N` there reads `null` whatever the history holds — a separate defect,
  recorded for the state board rather than fixed in this increment (AGENTS.md §4).

## Alternatives considered

- **`result.not_retained` for every miss.** Rejected: a live result without item N is a lookup miss
  in a result that exists, and a script tells the two apart.
