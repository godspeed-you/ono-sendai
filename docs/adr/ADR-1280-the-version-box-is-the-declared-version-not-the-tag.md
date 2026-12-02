# ADR-1280: "The version is 0.7.0" is proved by the declared version, not by the tag

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §48.9, §49; AGENTS.md §12.1, §15
- Issues: #239
- Canonical earlier contracts: ADR-1138 (the version is declared while the tranche is built)
- Decided by: agent (autonomous)

## Context

`docs/ACCEPTANCE.md` §4.13.17's box "The version is 0.7.0" asked that the workspace declare
`0.7.0` *and* that the release be tagged `v0.7.0` on the user's instruction. The tag is made after
the user promotes `implementation` to `main` (AGENTS.md §12.1), and `release.yml` runs on it. A box
that needs the tag can never be ticked inside the run, so `scripts/release-check.sh` — whose green
is the precondition of the promotion that makes the tag — could never pass: the box would wait for
an act that waits for the box.

## Decision

The box is about what the run delivers: the workspace declares `0.7.0` and the release note of
that version exists (ADR-1138). `xtask/tests/presentation_evidence.rs::should_declare_the_version_the_tranche_releases`
reads `[workspace.package]`'s version and the note's path; `cargo run -p xtask -- spec-check`
holds the note to the checklist. The tag is the maintainer's act after promotion, outside the run.
The box keeps its title; only its body changes.

## Consequences

- The version box no longer blocks `release-check.sh` on an act outside the run.
- Tagging stays where AGENTS.md §12.1 puts it: with the user's instruction to release.

## Alternatives considered

- **Leave the tag in the box.** Rejected: it makes the stopping rule unsatisfiable inside the run.
