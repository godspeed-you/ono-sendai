# ADR-1315: A checklist's `::name` shorthand belongs to the file named before it in its box

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §48.9, §49; v0.4.1 §38.1
- Issues: #225 (FINAL-TST S8)
- Decided by: agent (autonomous)
- Follows: ADR-0401 (a checklist names its proofs in backticks), ADR-1126 (§4.13's referee)

## Context

`docs/ACCEPTANCE.md` names a second test of one file as `` `::should_b` `` after
`` `path/file.rs::should_a` `` — §4.7 does it dozens of times, §4.13 thirteen. The referee
(`xtask::evidence`) read such a token as a path proof with an empty path, which matched no root and
was dropped without a word. A shorthand proof could be renamed, deleted or `#[ignore]`d and every
evidence suite stayed green, against §4.13's own rule that a ticked box's proofs are checked.

## Decision

1. A backticked `::name` in a box is a proof of `name` in the file the same box named last —
   a path or a bare `file.rs`, not a directory — and is held to everything a full
   `path::name` is: the file declares `fn name`, and the declaration is not `#[ignore]`d.
2. A `::name` with no file before it in its box is reported, not dropped.

## Consequences

- Every shorthand of §4.11, §4.12 and §4.13 resolves today; the rule found nothing broken, it
  closes the hole for the next rename.
- Tests: `xtask/tests/presentation_evidence.rs::should_resolve_a_shorthand_proof_against_the_file_named_before_it`,
  `::should_report_a_ticked_v07_box_whose_shorthand_proof_nobody_wrote`,
  `::should_report_a_ticked_v07_box_whose_shorthand_proof_is_ignored`,
  `::should_report_a_ticked_v07_box_whose_shorthand_names_no_file_before_it`,
  `::should_report_a_shorthand_proof_of_the_real_v07_checklist_renamed_away`.

## Alternatives considered

- **Forbid the shorthand and spell every path out.** Rejected: it rewrites hundreds of lines of
  released checklists to fix what one rule in the referee fixes.
