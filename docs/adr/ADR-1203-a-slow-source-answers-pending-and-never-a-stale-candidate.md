# ADR-1203: A slow completion source answers "pending", one read at a time, and never a stale candidate

- Status: superseded by ADR-1230 (in part: decision 4, completion of provider values inside a link frame from this machine's providers)
- Date: 2026-11-30
- Spec refs: v0.7 §12.5, §12.6, §30.2, §30.3, §40.4, §40.5, §45.3, §46.7; v0.4.1 §36.2; v0.4 §9.4
- Issues: #232
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-0252 and ADR-0550 (provider values: a detached read, a soft
  and a hard budget, a cache only a whole read fills), ADR-0944 (the partial-set marker),
  ADR-1032 (readers that must not wait read published snapshots; #311)

## Context

Provider-backed completion was already bounded: the keystroke waits at most the soft budget for a
read running on a thread of its own, and only a whole read fills the cache. Two gaps remained
(audit `interaction.md` §2, Risk 1–2):

- **Reads accumulated.** Every Tab that missed the cache started another detached read, so a
  provider that never answers — a source on a hung mount, a pipe nobody writes — gathered one
  blocked thread per keystroke, and when it finally answered, a later, emptier read could land in
  the cache after a fuller one.
- **Spatial completion degraded silently.** `places_here` and `relations_here` try-locked the
  spatial state and answered an empty, *complete* set while discovery behind the prompt held it —
  the #311 failure shape, which ADR-1032 fixed for the prompt but not for completion.

## Decision

1. **One read per target in flight.** A Tab that misses the cache while a read of the same target
   is still running starts no second one: it answers at once with an empty set marked partial —
   pending, ADR-0944's `…` — and the read already running fills the cache when it ends. A slow
   source therefore costs the first keystroke at most the soft budget and every later one nothing.
2. **Results are never pushed to the screen.** A read that lands late only fills the cache; a later
   Tab filters it for the text then under the cursor. Guidance narrows what it holds as the word is
   typed and hides when the word is left (ADR-1202). No candidate computed for older text is shown
   for newer text (§40.5), and nothing a read found is ever inserted without a Tab.
3. **Busy is pending, not empty.** When the spatial state is held, the neighbourhood of `enter`,
   `jump`, `map` and `follow` answers what it has — nothing — marked partial, so the listing ends
   with `…` instead of claiming the place has no neighbours. The neighbourhood is not in the
   published standing (ADR-1032 publishes the place and the host), and publishing it would move the
   index into the snapshot on every command; "pending" is the honest answer the spec allows
   (§45.3: "discard or mark delayed candidates").
4. **Remote completion** stays as it is: a session standing on a link completes values from the
   providers of this machine, with the same budgets; nothing in v0.7 asks a remote provider per
   keystroke. Recorded as a finding for the state board rather than changed here.

## Consequences

- `crates/ono-cli/tests/guidance_pty.rs::should_keep_typing_responsive_beside_a_slow_provider`
  holds decisions 1 and 2 with a pipe standing in for `~/.ssh/config`: keystrokes echo promptly
  while the read is blocked, and once it answers, `get host b<Tab>` completes `beta` and nothing
  of the older answer appears.
- `crates/ono-cli/src/spatial/complete.rs` holds decision 3 as a unit test over a held state.
