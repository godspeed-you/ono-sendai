# ADR-1229: Guidance's on/off identity is proved at the terminal, both ways

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §12.1, §12.2, §33.4
- Issues: #232 (review finding T-REV S4)
- Decided by: agent (autonomous)
- Builds on: ADR-1137 decision 4 (guidance changes how candidates are shown, never which)

## Context

The proof of the §4.13.7 box "Guidance changes no candidate" — `tests/guidance.rs` and case 533 —
compared `ono --complete` with `ONO_COMPLETION_GUIDANCE` on and off. `--complete` never reads
that setting; only the interactive editor does. The comparison could not fail, and S3 (stale
narrowing after Backspace) showed the box false while its proof stayed green.

Two remedies were open: make `--complete` honour the setting, or drive the interactive path.

## Decision

1. **The proof drives the interactive path both ways.** `--complete` is the completer's
   machine-readable answer and stays independent of a presentation setting (it is not a
   presentation surface); the setting changes only what the editor draws, so that is where the
   identity is observed.
2. The test reads the candidates a person sees below the line — the guidance region's rows with it
   on, v0.6's listing with it off — and requires the same texts in the same order, for the line
   as asked and for the line reached by narrowing and by Backspace (ADR-1228).
3. Case 533 does the same in the container through `script(1)`: `where co`, Tab, Tab, Backspace
   with guidance on against `where c`, Tab, Tab with it off.

## Consequences

- `crates/ono-cli/tests/guidance.rs::should_offer_the_same_candidates_with_guidance_on_and_off`
  now fails on the code before ADR-1228 (`["command", "container"]` against the five fields of
  `where c`), which the old comparison never could.
- The type checks of case 533 still read `--complete`, where the types are the completer's own.

## Alternatives considered

- **Make `--complete` honour `completion.guidance`.** Rejected: it would make the comparison able
  to fail only by giving a machine interface a presentation mode it has no use for, and it would
  still not observe what the editor draws.
