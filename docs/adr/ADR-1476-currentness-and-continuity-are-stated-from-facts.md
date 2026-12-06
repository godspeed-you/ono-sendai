# ADR-1476: Currentness and continuity are stated from facts; a lost link is a failure

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §4.10, §9, §14, §15, §19.2, §20, §26.5, §31.2, §36.7, §36.15, §42.11, §42.15, §42.16, §44.4, §44.5; v0.2 §16.5, §31.14; v0.5 §7.5, §11.7, §18; ADR-1469 (F4), ADR-1471, ADR-1472
- Decided by: agent (autonomous)

## Context

ADR-1469's finding F4: a remote watch whose link is lost ended as if its source had finished.
`ono_provider_api::EventStream` had no way to end with an error, and `RemoteProvider::subscribe`
dropped the link's failure (its comment read v0.2 §31.14's event envelope as "no error channel").
In the Deck such a view would say ENDED — an uninterrupted story the evidence does not support
(§14.9, §42.16, §44.4). Ono has no reconnect (`ono.link/1` knows `defined`, `connected`, `closed`),
and v0.9 must not invent one (§20.1, §42.11).

## Decision

1. **A subscription can end because its source failed.** `EventSink::fail(error)` ends a
   subscription with a structured error the consumer reads from `EventStream::failure()` once the
   stream ended; the event envelope is unchanged (v0.2 §31.14 governs events, not how a stream
   ends). The watch runtime reports that failure into its stream, as it reports every other
   failure (v0.2 §16.5), so the execution ends failed rather than finished.
2. **A remote subscription that ends without the consumer cancelling it ends with the failure it
   saw, or with the link's own failure when the link is down** (`Link::failure`). A failure frame
   on a subscription still concerns one item and leaves it running (v0.2 §16.5).
3. **What a live view says about continuity is what Ono can prove.** A view over a link says
   `Source NAME (link up)` while its execution runs: an execution whose link is lost now fails at
   once, so one that runs has an uninterrupted link — the only continuity Ono can prove. Once the
   link is lost the view says `LINK LOST HH:MM:SS · continuity after that unknown`, never ENDED,
   and it does not stitch a later execution onto it: running the command again is a new
   execution. A source's `subscription`/`poll` fact is shown as `by subscription` / `by polling`.
4. **Freshness is never inferred from the clock.** No universal "stale" (§14.2): the view states
   the time of the last update applied, the execution's state (LIVE, ENDED, CANCELLED, FAILED),
   and for a link whether it is up. Thresholds exist only where a contract declares a cadence, and
   no provider declares one today (ADR-1469's inventory), so v0.9 shows none.
5. **Gaps are v0.5's.** An `ono.temporal-gap/1` record in a live stream is drawn by
   `ono_temporal_render::coverage_gap`, in v0.5 §11.7's words, and stays where it is when later
   updates arrive; the view's truncation landmark is a different line in different words (§15.4).
6. **`map --live` keeps v0.5's controls** in the Deck (§9.2): the Deck hosts the view; pausing,
   stepping, gaps and returning to now are v0.5's own (`spatial::cursor`).

## Consequences

- `watch` over a link whose agent dies exits non-zero with `remote.unreachable` — a semantic
  change for a case that used to end in silence. A remote refusal to subscribe now ends the watch
  with that refusal instead of an immediately ending stream.
- Proofs: `crates/ono-cli/tests/live_continuity.rs` (the lost link at the process level and in the
  Deck, cancelled is not failed, the source kept across a context change, the live map's controls
  in the Deck); `deck::binding`'s unit tests of currentness and of a canonical v0.5 gap beside
  the truncation landmark. The core build stays at 7,998,048 bytes.

## Alternatives considered

- Let the Deck look up the link's state and relabel an ended job. Rejected: the execution itself
  would still have claimed success; presentation must not contradict the semantic result.
- A reconnect that resumes the subscription and stitches the streams. Rejected: §20.1, §42.11.
