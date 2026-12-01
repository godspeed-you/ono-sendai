# ADR-1252: A tree node and a timeline instant are made inert before they are measured

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §32.1, §35.2, §2 invariant 18
- Issues: #237 (review R-REV items 6 and 7)
- Decided by: agent (autonomous)
- Builds on: ADR-1149 (one sanitisation boundary, made inert before measured), ADR-1174 decision 4,
  ADR-1179 (A7, S6)

## Context

ADR-1149 sanitises a column header in `Column::new`, before anything measures it. Two node kinds
were measured raw: the styled tree layout cut `indent + key + label` to the width and only then
let the theme make it inert, so a package label holding ESC, BEL or U+202E grew into `\u{1b}`-style
escapes past the width (it wrapped, and scrolled the alternate screen of a lens); and a timeline
padded its rows by the raw width of each instant, so a hostile instant misaligned every row. The
tests used width 60 and the fuzz oracle left `Tree` and `Graph` out.

## Decision

1. `TreeNode::new`, `TreeNode::with_key` and `TreeNode::relation` sanitise their text, as
   `Column::new` does: every tree and graph — a process tree, a `trace`, a package's `Tree` or
   `Graph` component — holds inert text from the moment it is built.
2. A timeline's instants are sanitised before the widest is measured.
3. The fuzz oracle of `render_hostile_text` (`fuzz/src/targets.rs::text_nodes`) draws a `Tree` and a
   `Graph` whose labels, keys and relations are the fuzzed text, held to "inert and within the
   width".

## Consequences

- Proofs: `crates/ono-render/tests/view_tree.rs::should_measure_a_tree_and_a_graph_after_making_their_labels_inert_at_a_narrow_width`
  (widths 12–40, every presentation, plain and rich) and
  `should_align_a_timeline_whose_instant_is_hostile`.
- `docs/ACCEPTANCE.md` §4.13.12's "plugin strings … within the width" holds for Tree and Graph.
