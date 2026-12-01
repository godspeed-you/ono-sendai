# ADR-1227: A link frame whose connection died reads `disconnected` on the prompt

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §11.2, §11.6, §10.3; v0.4 §35.2, §19.1
- Issues: #231 (review finding T-REV S2)
- Decided by: agent (autonomous)
- Builds on: ADR-1136 (the prompt is a projection of the context sources), ADR-1200 (the budget)

## Context

v0.7 §11.2: "Historical or proposed-state context, degraded link state and elevated destructive
context MUST receive stronger presentation than routine local present-state operation. v0.7 MUST
reuse the canonical context/status vocabulary established by the specification that owns that
semantic state rather than inventing new prompt tokens." The prompt projected only the link frame's
identity, so a link frame whose agent had died looked exactly like a live one. ADR-1136 covers
§11.4 and said nothing of §11.2's link half.

## Decision

1. **The vocabulary is v0.4 §35.2's link-map states** (`ono.link-place/1`: `connected`,
   `disconnected`, `stale`). A session cannot stand in a `stale` link — that is a link it has
   detached from — so the prompt can meet two: `connected`, the routine case that adds nothing, and
   `disconnected`.
2. **A link frame is `disconnected` when its connection is gone**: the session holds no connection
   for the frame's link, or the agent link has seen a transport failure or a hang-up
   (`is_alive()`, which sends nothing). The agentless fallback of v0.4 §21.3 holds no connection to
   lose and reads as connected.
3. **The prompt says the word**: `testbox disconnected://~ >`, after the path the link and its
   place spell and before ` root`, painted with the theme's warning role. The word carries the
   meaning without colour (§45.2). Like the link identity, it is never dropped under width pressure.
4. Nothing reconnects or probes because the prompt asked: the next command over the link fails as
   it already did, and `leave` returns to `local`.

## Consequences

- `crates/ono-cli/tests/prompt_context.rs::should_tell_a_dead_link_from_a_live_one_without_colour`
  and `::…_with_colour` kill the link's agent under a real terminal and read the prompt row;
  case `526-prompt-names-local-and-remote` does the same in the container.

## Alternatives considered

- **`[DEGRADED]` or a glyph.** Rejected: §11.2 forbids inventing a token where the owning
  specification has a word.
- **Probe the link on every prompt.** Rejected: network I/O on the prompt path (§30.2, ADR-1226's
  rule); the link already knows when its transport failed.
