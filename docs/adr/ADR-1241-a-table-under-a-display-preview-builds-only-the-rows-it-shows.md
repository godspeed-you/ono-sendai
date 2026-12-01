# ADR-1241: A table under a display preview builds only the rows it shows

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §15.5, §30.4, §46.7; v0.2 §13.3
- Issues: #227, #230 (§46.7 "large results"), routed by the #230 review to this run
- Decided by: agent (autonomous)
- Builds on: ADR-1159 (the row limit is a display preview), ADR-1171 (the rich projection)

## Context

v0.7 §30.4: the renderer "SHOULD stream or incrementally format large result sets where compatible
with the semantic execution model, while obeying display preview limits. It MUST avoid building
unnecessarily huge terminal strings in memory solely for alignment." §46.7 makes "large human
results obey preview/width policies without excessive allocation" an acceptance criterion. The
sink's table built a `Cell` — sanitised text, a token — for every value and then laid out the
first `render.table.max_rows`: drawing a 50-row preview of 100 000 values allocated 72 MB.

## Decision

1. **The preview limit reaches the node builder.** `Layout::render_described_styled` (the sink's
   path) passes its `max_rows` to `Renderer::view_nodes`; a flat table builds cells for the first
   `max_rows` values only and records how many it withheld (`Table::with_withheld`). The preview
   note counts the withheld rows, so it still says `showing 50 of 100000 values`.
2. **Everything that decides the layout already looked only at the shown rows** — column widths,
   the rich projection's kept columns, the single-object record (which needs `omitted == 0`) — so
   the drawing is unchanged byte for byte.
3. **Not limited**: a hierarchy (whose order needs every value), a list view, a live view and a
   browsed view with a cursor (which scrolls over every row) build as before.
4. **The measurement is an allocation count**, by a counting global allocator in the rich goldens
   (test-only `unsafe`, each call forwarded to the system allocator): a 50-row preview of 100 000
   values must allocate less than twice what one of 1 000 does. Before: 762 014 bytes (1 000)
   against 71 633 342 (100 000); after: about 99 500 for both.

## Consequences

- Tests: `crates/ono-render/tests/rich_golden.rs::should_allocate_in_proportion_to_the_preview`.

## Alternatives considered

- **Peak RSS of the binary.** Rejected as the gate's measure: it includes the values themselves,
  which the pipeline holds whatever the renderer does, and it is noisy on a loaded host.
