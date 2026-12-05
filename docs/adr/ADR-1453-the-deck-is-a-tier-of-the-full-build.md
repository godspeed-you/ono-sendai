# ADR-1453: The Deck is a tier of the full build, and the core build says so

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §0.5 ("If the Deck is removed, Ono must still be a complete shell"), §2 invariant 20, §42, §45 item 24, §47 question 19; v0.4.1 §44.2; ADR-0864, ADR-0910, ADR-0911, ADR-0924; issue #343
- Decided by: agent (autonomous)

## Context

The static core build (`scripts/build-core.sh`, x86_64 musl) measured 7,989,824 bytes at v0.7.1
against its budget `build.ono_core_stripped_bytes` = 7,999,999 (#343): about 10 KB of headroom.
The full build has 326,872 bytes of headroom (24,023,432 of 24,350,304). v0.8's host, its cell
buffer, the Deck composition and its auxiliary views would not fit the core budget, and the core
profile — container images, embedded targets (ADR-0910) — has no use for a full-screen
workspace. §0.5 already demands that Ono be a complete shell without the Deck.

## Decision

1. **A tier `deck`** in `crates/ono-cli/Cargo.toml`, part of `full`, which pulls in
   `ono-view-host`. Like every tier it is one decision with the others (ADR-0910): a build is
   `full` or `core`.
2. **In the core build `ono deck` refuses** with the message the other compiled-out surfaces use
   (`resolve.not_in_build`, ADR-0911), exit status 2, and writes no terminal mode bytes. It never
   falls back silently: a person who asked for the Deck learns the build has none.
3. **What reaches the core build** is only what the line editor itself needs: the terminal lease
   (ADR-1451), which replaces the guards it already compiled. #343's budget is not raised by this
   decision; the core build is measured after the lease lands, and if the lease costs bytes the
   size work or a recorded raise with its reason (ADR-0864) is part of #241, not deferred.
4. The full build's binary-size budget is unchanged; the Deck is measured against its 326 KB
   headroom from the first vertical slice on, and the ledger records the figure at each step.

## Consequences

- `xtask/tests/deck_evidence.rs` and `scripts/build-core.sh --check-record` together hold the
  core build free of the host: the host crate is not in the core dependency graph.
- A core-build acceptance case proves the refusal (#244).

## Alternatives considered

- Deck in every build, budget raised. Rejected: it spends the core budget on a surface the core
  profile's users cannot use, and #343 asks for a stated margin, not a bigger number.
