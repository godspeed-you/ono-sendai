# ADR-1138: The workspace declares 0.7.0 while the v0.7 tranche is being built

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §46, §49; v0.4.1 §66.8, §66.9; ADR-0577, ADR-0612
- Issues: #225 (the checklist acceptance criterion)
- Decided by: agent (autonomous)

## Context

#225 writes `docs/ACCEPTANCE.md` §4.13, v0.7's definition of done, before the work it defines; its
boxes are open the moment they are written. `xtask spec-check` runs
`xtask::scan::check_release_notes` (ADR-0577), which requires `docs/releases/v<workspace
version>.md` to exist, to open by naming that version, and to name every open box of the checklist —
so a reader learns what is unfinished from the notes or from nowhere. With the workspace at 0.6.6,
v0.7's open boxes would have to be written into the notes of v0.6.6, a release that shipped on
2026-11-30, which is the one thing those notes must not say.

ADR-0612 met the same collision when v0.5's checklist was written, and decided it the way this
record does.

## Decision

**The workspace declares `0.7.0` from the commit that writes §4.13's first open box on**, and
`docs/releases/v0.7.0.md` opens by saying the tranche is in progress and names every open box of
§4.13. The version is a statement about what is being built on `implementation`. It is not a
release: no tag is created, nothing is published, and nothing is promoted to `main` — AGENTS.md
§12.1 leaves all three to the user.

The documents that state the workspace version follow it in the same commit: the verification
sequence in `README.md` (held by `xtask::verification::check_document`) and the generated
`docs/reference/release-verification.md`. The README's statement of the *current release* stays
`v0.6.6`, because that is what is published; the delivery boxes of §4.13.17 bring the rest of the
README, `docs/MIGRATION.md` and the notes' final form at release time.

## Consequences

- Every increment that changes a §4.13 box's title or opens a new box updates
  `docs/releases/v0.7.0.md` in the same commit, or `spec-check` refuses it.
- `ono --version` on `implementation` reports `0.7.0` from here on.
- Until v0.7 is released, the README's verification sequence names a version with no published
  artifacts yet; the README says which release is current.

## Alternatives considered

- **Write v0.7's open boxes into `docs/releases/v0.6.6.md`.** Rejected: it would rewrite the notes
  of a published release.
- **Exempt a later tranche's boxes from `check_release_notes`.** Rejected: it narrows a referee to
  make a commit green, which AGENTS.md §14 forbids, and ADR-0612 already chose the other route.
