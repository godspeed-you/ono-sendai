# ADR-1354: The fuzz target holds every laid-out view to its width

- Status: accepted — decision 2 discharged: the plain terminal's tree marks its label before the cut and is held to its width; the exemption and the `#[ignore]` are gone
- Date: 2026-12-03
- Spec refs: v0.7 §15.3, §33.6 ("render width calculations and hostile control characters"),
  §48.9
- Issues: #229 (FINAL-TST NOTE 8)
- Decided by: agent (autonomous)
- Follows: ADR-1151 (the render-sanitise target), ADR-1149, ADR-0979

## Context

The `rendered-values` target asserted width only for the truncation helper and the host nodes; a
table, a list and a tree of hostile values were held to inertness alone. Holding them to the width
found that a tree drawn for a plain terminal is cut first and painted after, and the plain
presentation's null marker is written by the painting: `virtual_mem: null` at 20 columns is drawn
`+-- virtual_mem: null ...`, 25 cells, with the marker inside the cut
(`ono-render/src/table.rs`, `Layout::render_tree_styled`).

## Decision

1. **Width-correct** means: at any width the shell lays out for (20 columns and more; narrower is
   the assumed width, ADR-0979), every line of a table, a list, a tree and every host node is no
   wider than the width, measured in the cells the terminal draws after colour is removed. The raw
   view is one canonical value per line and is never shortened (v0.2 §13.2).
2. **The plain terminal's tree is exempt until it is fixed**, and only it: the exemption is named
   in the target, and `crates/ono-render/tests/plain_golden.rs::should_keep_a_plain_tree_inside_its_width_where_a_null_is_cut`
   is the ignored red proof of the defect. The box "A fuzz target holds the boundary" stays open
   while the exemption exists.

## Consequences

- `fuzz/tests/corpus.rs::should_replay_the_render_sanitise_corpus` now fails on a table, a list or
  a tree that overruns its width; the scheduled campaign runs the same target.
- When `render_tree_styled` cuts after painting (or counts the marker), the exemption and the
  `#[ignore]` go together.

## Alternatives considered

- **Leave trees out of the width rule.** Rejected: §15.3 and the tree renderer's own contract
  ("no wider than `width`") say otherwise; the exemption is a recorded defect, not a rule.
