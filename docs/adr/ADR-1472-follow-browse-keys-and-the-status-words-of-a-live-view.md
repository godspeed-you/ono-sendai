# ADR-1472: Follow, browse, their keys, and the words a live view states its status in

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §1.6, §4.3–§4.6, §8.2–§8.5, §10, §14.3, §15.6, §16.3, §16.7, §27.2, §27.6, §32.5, §35.2, §35.4, §42.10, §42.19; v0.8 §10, ADR-1456
- Decided by: agent (autonomous)

## Context

§10.1 allows a generic live view two presentation states, FOLLOWING and BROWSING, and no third;
§8.5 names a `view.follow-latest` action whose key "is configurable through normal view keymap
policy"; §10.7 recommends literal status words. The Deck's result view (v0.8, ADR-1456) already
answers Up, Down, PageUp, PageDown, Home and End when it has the focus.

## Decision

1. **The keys are the view's existing navigation keys** (§32.5: no second keybinding system).
   With the live view focused (F6), Up, Down, PageUp and PageDown move; End is
   `view.follow-latest`; Home goes to the oldest retained record or the first row; Enter shows the
   selected row's fields from the execution's own row; Esc and Ctrl-G go back to the command line.
2. **An append view** follows by default (§8.2): the newest records at the bottom. Any key that
   moves the viewport away from the newest records is browsing (§8.3); the first record shown is
   the anchor, by its sequence in the view, so arriving records never move the viewport (§10.3).
3. **A state table** follows while its first row is at the top. Up and Down move the selection by
   object identity; the viewport moves only when the selection leaves it, and leaving the top of
   the table is browsing, anchored on the identity of the first row shown (§10.6). Following never
   forces the cursor to the first row.
4. **Returning to latest** moves the viewport and nothing else: no rerun, no provider call, no
   change of shell or temporal context (§8.5, §15.6).
5. **The status words** of the first header line: `LIVE`; `BROWSING · +N updates · End: latest`,
   where N counts semantic updates the execution applied since browsing began — "updates", never
   "events" (§4.6) — saturating; `ENDED HH:MM:SS`, `CANCELLED HH:MM:SS`, `FAILED (exit S): reason`,
   from the execution's own outcome (§10.7, §14.6–§14.8). The second line states facts only: the
   source (`local` or the link), the execution (`job #N`, `foreground command · Ctrl-C stops it`
   while there is something to stop), how values arrive where the events say (`by polling`, `by
   subscription`), and `updated HH:MM:SS` — the time of the last update applied, never of the last
   frame (§14.3, §42.15). Every state is a word, readable without colour or Unicode (§27.2).
6. **No pause key** (§10.2, §42.10). Ctrl-Z suspends the whole shell (ADR-1459), which is job
   control, not a stream pause.

## Consequences

- `crates/ono-cli/src/deck/binding.rs` holds the state machine; its unit tests and
  `crates/ono-cli/tests/live_follow.rs` prove it.

## Alternatives considered

- A dedicated function key for "latest". Rejected: End already means the end of the view
  everywhere in the Deck, and a key nobody needs while following would crowd the status line.
