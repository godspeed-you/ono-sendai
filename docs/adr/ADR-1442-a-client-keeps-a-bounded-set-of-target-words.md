# ADR-1442: A client keeps a bounded set of target words from its peers

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §21.2, §21.4; v0.4.1 §12 (resource boundedness)
- Decided by: agent (autonomous)

## Context

A linked client mounts one provider per target the agent's `Accept` lists. `Provider::targets`
returns borrowed names, and the remote and agentless providers answer them from a process-wide
table that leaks one copy of each distinct name (`intern_target`, `crates/ono-remote/src/client.rs`).
Its comment assumed the names come from a small, closed vocabulary. They come from the peer: an
agent the user links to can advertise novel names on every handshake, and a long-running shell
that reconnects grows without bound (#335).

The trait could return owned names instead, but it has about sixty implementations; and dropping
every name outside the local vocabulary would hide targets a remote machine's own plugins
contribute, which the client cannot know in advance.

## Decision

`intern_target` keeps only *target words* — a lowercase ASCII letter, then lowercase letters,
digits, `-`, `_` or `.`, at most 64 bytes — and at most 1,024 distinct names per process. A name
that is not a target word, or a new name once the table is full, is not interned, and the provider
for it is not mounted; the rest of the link works. A name the table already holds is always
answered, so a target a session has used keeps working after the bound is reached.

## Consequences

- What a hostile peer can make a client keep forever is bounded by 1,024 × 64 bytes (64 KiB),
  however many handshakes it is given.
- A peer that fills the table first can keep a later peer's *novel* target names from mounting
  in that process. The core vocabulary is about a hundred names and a machine's plugins add tens,
  so the bound is reached only by a peer that is advertising junk; the user's remedy is to stop
  linking to it and start a new shell.
- Test: `crates/ono-remote/tests/target_names.rs::should_keep_a_bounded_set_of_target_words_whatever_peers_advertise`.

## Alternatives considered

- Owned names in `Provider::targets` — the clean fix, at the cost of every provider in the
  workspace; out of proportion to a patch release, and still worth doing if the trait changes for
  another reason.
- Interning per link and freeing on hang-up — needs the same trait change, because the borrowed
  name must outlive nothing but the provider.
- Admitting only the local vocabulary — breaks remote plugin targets.
