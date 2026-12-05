# ADR-1458: The workspace declares 0.8.0 while the v0.8 tranche is built

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §45; v0.4.1 §66.8, §66.9; ADR-0577, ADR-0612, ADR-1138
- Decided by: agent (autonomous)

## Context

`docs/ACCEPTANCE.md` §4.14 opens 137 boxes the moment it exists, and `spec-check`'s
`check_release_notes` (ADR-0577) requires the notes of the declared workspace version to name every
open box. At 0.7.1 that would write v0.8's unfinished work into the notes of a published security
release. ADR-0612 (v0.5) and ADR-1138 (v0.7) met the same situation the same way.

## Decision

**The workspace declares `0.8.0` from the commit that writes §4.14's first open box on**, and
`docs/releases/v0.8.0.md` opens by saying the tranche is in progress and names every open box of
§4.14 between its `open-boxes` markers. The version states what is being built on
`implementation`; nothing is tagged, published or promoted (AGENTS.md §12.1). The README's
verification sequence and the generated `docs/reference/release-verification.md` follow the
version; the README's statement of the current release stays `v0.7.1`.

## Consequences

- Every increment that ticks, opens or renames a §4.14 box updates the open-box list of
  `docs/releases/v0.8.0.md` in the same commit, or `spec-check` refuses it.
- `ono --version` on `implementation` reports `0.8.0` from here on.

## Alternatives considered

- Keep 0.7.1 until the release. Rejected for the reason above; ADR-1138's alternatives apply.
