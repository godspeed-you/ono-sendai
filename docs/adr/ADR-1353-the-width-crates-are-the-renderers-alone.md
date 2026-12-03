# ADR-1353: The width crates are the renderer's alone

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §10.6, §20.3, §45.5, §47 Unicode
- Issues: #228, #234 (FINAL-TST NOTE 13, NOTE 21)
- Decided by: agent (autonomous)
- Follows: ADR-1143 (one grapheme and display-width implementation)

## Context

"Every renderer, the editor caret and the diagnostic caret measure with one function" was proven by
tests of the renderers that call `ono_render::display_width`, not by anything that would notice a
second measure. The review found `chars().count()` used as a width in unit tests with ASCII
fixtures, and the plan view without a wide-text proof.

## Decision

1. **`unicode-width` and `unicode-segmentation` are `ono-render`'s dependencies alone** for
   shipped code. Another crate may take them as a dev-dependency — a test's independent oracle —
   and the testkit's screen model may use them.
2. **No shipped source outside `ono-render` names them**, and no shipped line counts characters
   (`.chars().count()`, `.graphemes(`) on a line that speaks of a width, a column, cells, padding,
   fitting, cutting or truncating. Counting characters for a budget that is no width (a suggestion's
   edit distance, an id prefix) stays legitimate.
3. Each renderer that lays data out to a width has a proof with wide and combining text; the plan
   view gains one.

## Consequences

- `xtask/tests/presentation_evidence.rs::should_measure_text_for_the_terminal_in_one_place`,
  `::should_report_a_second_width_implementation_in_a_mutated_copy`,
  `crates/ono-cli/tests/change_paths.rs::should_draw_a_plan_over_a_wide_path_inside_the_width`.
- The line rule is a heuristic: a character count assigned on one line and used as a width on
  another is not seen. The dependency rule is exact.

## Alternatives considered

- **Forbid `chars().count()` everywhere.** Rejected: most uses count characters on purpose.
