# ADR-1158: The host view tree is `ono_render::Node`, and ordinary output is built as it

- Status: accepted — amended by ADR-1312 (the host-only `Notice` form has no producer in v0.7; notes are the reporter's)
- Date: 2026-11-30
- Spec refs: v0.7 §3.3, §5.1, §7.1–§7.10, §8.1, §8.3, §33.1, §48.3; v0.2 §13.2, §13.6, §22.4, §31.27
- Issues: #227
- Decided by: agent (autonomous)
- Builds on: ADR-1130 (one host view tree whose variants are the KUANG/11 components), ADR-1135
  (a notice's severity is host-only)

## Context

ADR-1130 decides that `ono-render` gets one typed host node enum — the fourteen component names of
`docs/contracts/kuang/contributions.v1.yaml` plus host-only `List`, `Notice` and `Progress` — that the
core renderer renders it, and that the KUANG/11 JSON is parsed into it. It leaves the enum's shape,
the plain rendering of each variant and the order of the work open. #227 introduces the enum and
moves ordinary output onto it; #237 owns the plugin path.

## Decision

1. **`ono_render::Node`** is the enum, its variant names spelled as the contract spells its
   components (`Node::component()` returns that spelling). `CONTRACT_COMPONENTS` and
   `HOST_ONLY_FORMS` name the two sets; `Node::is_host_only()` is true exactly for `List`, `Notice`
   and `Progress`. A node carries text, cells, values and numbers — never a callback (§7.10).
2. **A table node keeps its values** (§7.5): `TableNode::value_of_row(i)` is the value row `i` was
   drawn from, the hierarchy's rows included, so a selection or drill-down built on the node acts
   on the value, never on the cells.
3. **Ordinary output is built as nodes and drawn by one renderer.** `Renderer::nodes` builds the
   nodes of a descriptor (ADR-1156); `Layout::render_nodes` and `render_nodes_styled` draw them; the
   built-in views of `Layout::render_view` go through the same path (table → `Table`, list → `List`
   of `KeyValue`, tree → `Tree` per value, raw → `Text`, hex → `LogStream`), and the sink draws a
   domain family's lines as a `Text` node and a graph as a `Graph` node. `Table`, `Layout` and the
   column widths stay as implementation details of this one tree (§7.3).
4. **Plain rendering of every variant is linear, ASCII-safe and free of control bytes** (§8.3):
   a sparkline uses the levels `_.-=+*#`, a gauge `[####----] 50%`, tabs a title row with the active
   title in brackets, a split its panes one after another, a picker `> ` before the selected row, a
   notice its textual severity (`note: `, `warning: `, ADR-1135), progress `3 of 10 (30%)`. `Text`
   is never shortened (it is copyable as it stands); every other line is fitted to the width with
   the visible marker.
5. **Parsing KUANG/11 view JSON into `Node` is #237's**, which owns the plugin path and its
   sanitisation; `crates/ono-cli/src/kuang_views.rs` is untouched by #227. Until #237 lands, the
   plugin lens keeps its own interpretation, and ADR-1127's crosswalk row "constrained view tree"
   stays *partial* for the plugin half only. `docs/ACCEPTANCE.md` §4.13.2's box "One host view
   tree" stays open until the parse exists.

## Consequences

- The plain renderer, a future rich renderer (#230) and a Deck (v0.8) draw the same nodes.
- `Timeline` gains a plain rendering, so #237 can render what it accepts.
- Tests: `crates/ono-render/tests/view_tree.rs` — every contract component and host form draws in
  plain output without a control byte, the contract's names match `CONTRACT_COMPONENTS`, table rows
  keep their values, and only a hierarchy is indented. Every earlier `ono-render` test passes
  unchanged through the node path.

## Alternatives considered

- **Parse the KUANG/11 JSON in this increment.** Rejected: the parse is where plugin text meets the
  sanitiser, which #229 is rewriting in parallel; doing it twice would be the conflict both issues
  exist to avoid.
- **One generic `Lines` node for every domain view.** That is what `Text` is for the domain
  families today; moving their layout onto `Table`/`KeyValue` nodes is #230's and #235's.
