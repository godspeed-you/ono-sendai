# ADR-1334: A full history appends, and is compacted once it is a tenth over its limit

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.2 §30.1, §31.3, §16.5; v0.7 §42.3
- Issues: FINAL-PUX S2 (the final performance and UX review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)

## Context

`HistoryStore` kept the file at exactly `history.max_entries` (20,000 by default). Once full,
every command dropped one entry and marked the file stale, and the flush after it rewrote the
whole file through a temporary — two unbuffered writes per entry, a migration per entry, an
`fsync` and a rename — on the path between Enter and the next prompt. The review measured about
1.3 s per command in a v0.7 release build at 20,000 entries, and v0.7's larger format-2 entries
made it worse than v0.6.6.

## Decision

1. **The file may hold up to a tenth more than the limit.** At the limit, each command's entry is
   appended, as below the limit; memory and every reader keep the newest `limit` entries.
2. **The file is compacted to the limit once the next flush would take it past that margin** —
   once per tenth of the limit, through the same temporary, `fsync` and rename as before, so a
   reader still never sees a half-written history.
3. **Every write is buffered**: an append is one write of its lines, a rewrite one stream.

## Consequences

- Enter-to-prompt of `raw true` with 20,000 entries (6.8 MB), release build, 15 runs each,
  interleaved twice on a 4-core host: median 486 / 456 ms before, 8.7 / 9.9 ms after (p90 596 /
  500 ms before, 10.3 / 12.3 ms after).
- `should_append_at_its_limit_and_compact_only_once_it_is_a_tenth_over`
  (`crates/ono-history/tests/history.rs`) holds the file's identity across appends at the limit,
  the reader's view, and the compaction.
- A limit below ten has no margin, and behaves as before.
