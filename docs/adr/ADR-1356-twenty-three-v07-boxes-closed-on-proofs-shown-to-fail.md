# ADR-1356: Twenty-three v0.7 boxes closed on proofs shown to fail

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §46, §47, §48.9, §49; v0.4.1 §66.8, §66.9
- Issues: #225–#239 (FINAL-TST S2, S5, S6, S9, S11, S16, S19, S20, NOTE 5–21)
- Decided by: agent (autonomous)
- Follows: ADR-1316 (a box is ticked only on a proof that can fail), ADR-1351 … ADR-1355

## Context

ADR-1316 opened 39 boxes of `docs/ACCEPTANCE.md` §4.13 whose proofs could not fail on what the box
rules out. Each box closed here names a proof that now can, and the record of how each was shown to
fail belongs beside the tick rather than only in a session's notes.

## Decision

A box is ticked when its named proof runs un-ignored in the gate, passes, and was seen to fail
against a broken implementation or the 0.6.6 release. The demonstration for each, run on this
branch with the change reverted afterwards (mutations were guarded by a flag file so one build
served several):

| Box | Shown to fail by |
|---|---|
| No second presentation registry | the mutated-copy test: a schema-to-token table in four sites |
| The descriptor answers presentation questions only | the density line removed; a failed status reordering the fields |
| Annotations survive every view family | the historical annotation skipped by the descriptor |
| One terminal capability record | the record rebuilt on a setting change; stdin and stderr answered for each other |
| The render settings are typed, inspectable and ordered | the 0.6.6 binary |
| Configuration stays declarative | a configuration file allowed to run programs |
| One grapheme and display-width implementation | the plan view and the diagnostic caret measuring by characters; the mutated-copy scan |
| Width tiers are centralised and deterministic | the full tier moved to 79; a profile turned plain under 60 columns; the mutated-copy scan |
| Rich never shows what plain redacts | retention skipping redaction when standard output is a terminal |
| Truncation is always visible | the plan view's cut without its marker |
| Colour depths degrade, §47 Color | a sixteen-colour terminal sent palette indices |
| Quiet by default | a bold routine number written after its colour (`38;5;186;1`) |
| `[PAST]` and `[PAST?]` stay distinct | red before ADR-1355's fix, and at 0.6.6 |
| Context inspection is not the prompt | the ground frame carrying the prompt's spelling at a terminal |
| Slow completion never freezes typing | a keystroke that finds a read running waiting three hard budgets |
| `watch` and live updates are not regressed | each line into a pipe ending in a carriage return |
| Plugin strings are untrusted value text | a lens laid out at 60 columns whatever the width |
| §47 Width | the full tier moved to 79 (the exact 79-column golden) |
| §47 Height | the guidance region allowed the whole height |
| §47 Unicode | as the width-implementation box |
| §47 Interaction | bracketed paste not switched on (tmux runs the pasted lines) |
| §46.3 Dumb terminal | `TERM=dumb` read as a capable terminal |

The boxes left open, and why:

- **One spelling for null and one for unknown** — `ono-change-render/src/assets.rs` writes a null
  `source_plan` as `none`, and a v0.6 test asserts it; that is the product branch's to settle
  (spell it `null`, or record it as a stated fact the way ADR-1160 decision 3 does). §49 item 1
  stays open with it.
- **Capability detection is cheap and bounded** — "does not regress against the baseline" is the
  §4.13.15 performance gate's, which is not run in the gate yet.
- **One sanitisation boundary on every path to a terminal** — eight writers that interpolate data
  have no hostile-text proof (the reporter's note, notice, warning and parse diagnostic; the
  external fallback note; the permission question; the result footer; the live and job tables;
  the view browser; the picker by number; the prompt's segments; `--complete`'s words), and
  `ono_editor::terminal::paint` writes its lines unchanged, so its callers carry the boundary.
- **A fuzz target holds the boundary** — the plain terminal's tree overruns its width (ADR-1354).
- **Guidance is registry metadata, never invented** — FINAL-TST NOTE 17's four gaps are not closed.
- **Every label has a source field** — the spatial renderer draws a stateless link
  `never connected` (`ono-spatial-render`), the product branch's.

## Consequences

- `docs/releases/v0.7.0.md` lists the sixteen open boxes; `scripts/release-check.sh` still fails
  on them.
- Tests: the proofs each closed box names.

## Alternatives considered

- **Tick on a stronger proof without showing it fail.** Rejected: ADR-1316's rule is that a proof
  must be able to fail, and the only evidence of that is a failure.
