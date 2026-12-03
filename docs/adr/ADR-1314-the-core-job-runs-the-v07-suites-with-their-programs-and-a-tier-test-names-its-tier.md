# ADR-1314: The core job runs the v0.7 suites with their programs, and a tier test names its tier

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §46.3, §47 "Interaction", §48.9; v0.4.1 §38.2, §38.3; #127
- Issues: #239 (FINAL-TST B2)
- Decided by: agent (autonomous)
- Follows: ADR-0925 (the core build runs its suites whole, so a tier test that forgot its `cfg`
  fails there), ADR-1277 (the multiplexer suite uses the real programs)

## Context

Canonical CI was red on every v0.7 commit in the core job, and the job never got past its first
step: `cargo clippy --features core --all-targets` refused three helpers of
`presentation_security.rs` that only feature-gated tests use. Behind that step nobody had run the
core suites since v0.7 began. Run whole, with `--no-fail-fast`, they showed nineteen v0.7 tests
that drive a tier the core build leaves out — `get host` and `link host` (remote), the map and the
picker (spatial), `[PAST]` (temporal), an adapter plan in history (adapter) — and that fail there
with `resolve.not_in_build`, one of them hanging for good on a pipe nobody reads. They are tier
tests without their `cfg`, which is what ADR-0925 put the core job there to catch.

The same job does not install tmux, GNU screen or an SSH daemon. Once it runs, the multiplexer
suite would announce three skips that `expected_test_skips.yaml` declares but does not expect in
the canonical environment, and the skip verification of the core log would fail on them.

## Decision

1. **A test that drives a tier names it.** Each of those tests, and each helper only they use,
   carries `#[cfg(feature = "<tier>")]` for the tier whose command it types. The assertions are
   unchanged; the full build — the gate's `--all-features` — runs every one of them as before.
2. **The core job installs what the core suites drive.** It installs tmux, screen and the OpenSSH
   client and server before its suites, as the ono-cli part of the gate does, so the multiplexer
   proofs run in the core build too and no skip is taken that the register does not expect.

## Consequences

- The core job lints, runs its suites and reaches the static binary, its budget and the core
  acceptance profile on every push, and the skip verification reads its log.
- A future v0.7-style test that types a tier's command without the `cfg` fails the core job, as
  ADR-0925 intends.
- Tests: the core job's `cargo test --package ono-cli --no-default-features --features core`;
  `crates/ono-cli/tests/multiplexer_pty.rs` in both builds.

## Alternatives considered

- **Expect the multiplexer skips in the core run.** Rejected: it would declare lost coverage that
  one `apt-get` line restores (§38.2 prefers zero).
- **Exclude the v0.7 suites from the core job.** Rejected: ADR-0925 runs the suites whole so that
  the core build's own behaviour — the plain prompt, the editor, the sanitiser — is proved in it.
