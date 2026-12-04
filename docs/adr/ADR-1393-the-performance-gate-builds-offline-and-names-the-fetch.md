# ADR-1393: The performance gate builds offline, and names the fetch a missing crate needs

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.4.1 §37.1, §45; v0.7 §46.7
- Issues: RE-REV N3 (the bounded re-review of `b5ea5b01..788f66d8`)
- Decided by: agent (autonomous)
- Amends: ADR-1386 (the v0.7 performance gate is relative to v0.6.6), ADR-1392

## Context

`scripts/perf-gate.sh`, part of `scripts/release-check.sh`, exports the previous release's tree
and builds it with `cargo build --release --locked`. Without `--offline`, a tag whose lockfile
names a crate absent from the local cargo cache is fetched silently: the release check then
depends on the network and on the registry answering, and nothing in its log says so. The same
holds, less likely, for the build of this tree.

## Decision

1. **Every cargo call of the gate is offline.** The previous release is first checked with
   `cargo fetch --locked --offline --target <host>` — only the host's crates, which are what the
   build needs — and then built with `cargo build --release --locked --offline`; this tree is
   built `--offline` too.
2. **A reference whose crates are not cached fails the gate** (exit 1) with a message that says
   so and names the explicit step: `(cd target/perf-reference/<tag> && cargo fetch --locked)`.
   The gate does not fetch on its own: reaching the network is a decision the person running the
   release check takes, in a separate step whose log is theirs.

## Consequences

- `perf_gate.rs::should_build_offline_and_name_the_fetch_when_the_previous_release_is_not_cached`
  holds it with a stand-in `cargo` that refuses an offline build of a reference it has not cached.
- On the run's host the cache holds v0.6.6's crates (the reference was built there before), so
  the gate runs as it did; a fresh machine needs the one fetch the message names.
- A build failure for another reason is reported by cargo itself after the fetch check passed.

## Alternatives considered

- Fetching in a clearly logged step of the script — rejected: it is the silent dependency again,
  only louder; a release check that passes or fails depending on the registry's availability is
  not reproducible (§37.1).
- Vendoring the reference's crates into the repository — rejected: hundreds of megabytes of
  third-party source for one comparison, and `cargo deny` would have to cover a second tree.
