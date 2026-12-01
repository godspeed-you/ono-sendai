# ADR-1191: A `ResultRef` is issued once, and eviction leaves an expired state

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 15, §3.10, §16.3, §17.1–§17.4, §31.1, §31.2, §45.7; v0.2 §20.1,
  §20.2, §6.4; v0.4.1 §24.1–§24.3
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (decision 3, 4: a `ResultRef` is a stable result number owned by
  `ono-history`, and `@-N` is relative sugar), ADR-1134 (decision 3), ADR-0249, ADR-0262

## Context

ADR-1132 decides *what* a `ResultRef` is — the monotonic per-session number of a retained result,
owned by `ono-history` as the evolution of `ResultHistory`, with the positional API retired rather
than kept beside it. It leaves the shape of that evolution to #233: what a reference reports
(v0.7 §17.2), which limits retention considers (§31.1: count, approximate size, sensitivity, age,
active references), and how an evicted reference is told from one that never existed (§31.2).

`ResultHistory` kept recent results in positional slots: `previous(n)`, `was_truncated(n)` and
`retention_of(n)` all took "n back", so an index past the ring and an index that never existed
answered the same `None`, and a slot evicted between two commands was silently re-pointed at
whatever then stood n back.

## Decision

1. **`ono_history::ResultRef` is a `u64` result number**, issued by `ResultHistory` from 1 in
   retention order and never reissued — the counter only rises, whatever `set_limits` does. A
   result with no values gets no number (there is nothing to reuse, and `@-1` keeps meaning "the
   last result that had values", as it did). `ResultRef::from_number` and `number()` are its only
   constructors and accessors; its `Display` is the human spelling of ADR-1196.
2. **The positional API is gone.** `relative(back)` maps `@-back` to the reference it names at
   evaluation time (`None` when the session never produced a result that far back), and
   `resolve(reference)` answers the values or an `Unavailable`:
   - `Expired { expiry, summary }` — retained once, gone now; `expiry` says which limit did it
     (`Count`, `Bytes`, `Age`, or `Forgotten` once the tombstone horizon below is passed);
   - `Withheld { summary }` — produced and excluded as sensitive (ADR-1193);
   - `NeverRetained` — no result of the session ever had the number.
   `resolve` never answers another result's values and never re-runs anything (§17.3).
3. **`inspect(reference)` answers §17.2** as a `ResultState`: which result (`reference`), the type
   or schema identity and count (`summary`, a `ResultSummary` — ADR-1194), `is_materialised`,
   `is_expired`/`expiry`, `secrecy` (`Clear`, `Redacted`, `Withheld`) and `truncated` (the v0.4.1
   §24.3 retention restriction).
4. **Eviction leaves a tombstone, never a gap.** An evicted slot leaves its number, its expiry and
   its `ResultSummary` — never a value — in a ring of the 256 most recent evictions, so an expired
   reference can still say what it was and why it went; an older one still answers `Expired`, with
   `Forgotten`. Numbers below the next one and absent from the slots are expired by construction,
   which is what makes §31.2 a property rather than a promise.
5. **The five dimensions of §31.1** are:
   - *count* — `limits.history_results` (v0.4.1 §24.1, unchanged);
   - *approximate size* — `limits.history_items_per_result`, `limits.history_bytes_per_result`,
     `limits.history_bytes_total` (unchanged);
   - *age* — the new `limits.history_result_age_ms`, default one day (86 400 000 ms), range
     0–30 days; zero keeps nothing reusable, the meaning zero has in every other retention limit.
     A result past it answers `Expired { Age }` at once and is dropped at the next retention;
   - *sensitivity* — the history `Policy` and `history.exclude_sensitive_results` (ADR-1193);
   - *active references* — the retained values are one `Arc<[Value]>`. Resolving a reference hands
     out the shared slice, so a running pipeline or a background job that resolved a result keeps
     exactly the values it was given after the history evicts them, and the history's own byte
     budget counts only what it still holds. Eviction never reaches into a value a running stage
     is using, and never pins one the history no longer accounts for.
6. **One door stays one door** (v0.4.1 §31.3): `Session::retain` applies the configured limits and
   the history policy and calls `ResultHistory::retain_with`; no evaluator site decides what fits.

## Consequences

- `crates/ono-history/tests/results.rs` proves the reference: what it reports, expired against
  never-retained, age expiry, redaction and exclusion, and the §31.2 property over 64 seeded runs
  of random limits, narrowing and result sizes — an issued reference answers its own values or
  `Expired`, is never issued twice, and never comes back once expired.
- `crates/ono-history/tests/result_history.rs` keeps every v0.4.1 §24 assertion; the two helpers
  that stood for the retired `previous(n)` and `was_truncated(n)` resolve through `relative` and
  `inspect`, which is the contract change this record makes.
- A job snapshot clones the history cheaply: the slots share their values.

## Alternatives considered

- **Keep `previous(n)` beside the reference.** Rejected by ADR-1132: two handles for one result.
- **Renumber on eviction / reuse freed numbers.** Rejected: that is exactly the stale-data hazard
  §31.2 forbids.
- **No tombstones.** Workable — expiry is decidable from the counter alone — but an error that can
  say "result 3 (12 Process values) expired: `limits.history_results`" is the explanation §45.7
  asks for, at a cost of a few words per eviction.
- **An age of "unlimited" by default.** Rejected: v0.4.1 §2.4 and §55.2 never let a retention bound
  be absent, and a day-old result reused as though current is the stale-result hazard §16.6 names.
