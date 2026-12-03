# ADR-1396: The last product-backed v0.7 boxes closed on proofs shown to fail

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.7 §6.5, §12.2, §13.1–§13.5, §14.3, §23.1, §23.3, §33.6, §48.9, §49; v0.4.1 §66.8,
  §66.9
- Issues: #227, #229, #232, #235, #239 (FINAL-TST NOTE 8, NOTE 10, NOTE 17)
- Decided by: agent (autonomous)
- Follows: ADR-1316 (a box is ticked only on a proof that can fail), ADR-1356 (its table of
  demonstrations, which this record continues), ADR-1339, ADR-1354, ADR-1367

## Context

ADR-1356 left five boxes of `docs/ACCEPTANCE.md` §4.13 open on product defects, and with one of
them §49 item 1, which a test refuses while a box of §4.13.2 is open. The product remediation fixed
the defects on `implementation`: `d688999a` (the `get recovery` table drew a null plan `none`),
`9b718aee` (a plain terminal's tree marked its null after the line was cut), `943bdb31` (completion
under an alias or a function offered the shadowed command's options) and `92ef0c1a` (a link without
a state was drawn `never connected`). A fix is not a tick: each box closes only when its named proof
runs un-ignored in the gate, passes, and was seen to fail on the defect it rules out.

## Decision

1. **Where a box's named proofs could not see its defect, the box also names the proof that can**,
   and keeps every proof it named; nothing is taken out of a box's text but the note that a named
   test was ignored, which is no longer true.
   - *One spelling for null and one for unknown* names the `get recovery` table among the renderers
     and its two tests (`crates/ono-change-render/tests/assets.rs`): the four proofs it named never
     draw that table.
   - *Every label has a source field* names
     `crates/ono-spatial-render/tests/presentation.rs::should_not_say_a_link_without_a_state_was_never_connected`:
     `should_draw_no_state_a_link_does_not_carry` stays green with `never connected` drawn — it
     asserts that no escape byte is written, and the word is drawn without colour.
2. **The demonstrations**, run on `implementation-v070-final` at `788f66d8`, each mutation reverted
   afterwards; the patches and logs are the `boxes3-*` files under the run's `logs/` directory:

| Box | Shown to fail by |
|---|---|
| One spelling for null and one for unknown | the renderer's null drawn as the empty string (`plain_golden.rs`, five tests, and `results_matrix.rs`); a package lens's null drawn empty (`kuang_views.rs`); `d688999a`'s `assets.rs` reverted (both recovery tests) |
| A fuzz target holds the boundary | `9b718aee`'s `table.rs` reverted with the oracle kept: the replay of the persisted corpus finds `+-- virtual_mem: null ...`, 25 cells at 20 columns, from the seed `zero-width.bin` |
| Guidance is registry metadata, never invented | the completer no longer resolving the stage's head (`943bdb31` undone): under `alias get = stop`, `get process --` lists `get process`'s options beneath facts about `stop process` |
| Every label has a source field | a plan without `risk` drawn `UNKNOWN`; a change without `from_time` given its `since` from `to_time`; `92ef0c1a` reverted (the new spatial proof fails; the old one stays green) |
| §49 item 1 | the box ticked while *One spelling for null and one for unknown* was open: `should_tick_the_coherent_path_only_when_every_box_of_4_13_2_is` reports it |

## Consequences

- §4.13 keeps the four boxes of the release delivery open at this record — the release note, the
  run record, the reviews and the release check — and the release note lists them.
- No named proof of §4.13 is ignored any more; `docs/STATE.md`'s *Deferred* holds no v0.7 entry.

## Alternatives considered

- **Tick on the fixes' own commits.** Rejected: a fix shows that one test turned green, not that the
  box's named proof can fail on the defect (ADR-1316).
- **Replace a weak named proof instead of adding the strong one beside it.** Rejected: each weak
  proof still proves part of its box, and removing a named proof reads as weakening the box.
