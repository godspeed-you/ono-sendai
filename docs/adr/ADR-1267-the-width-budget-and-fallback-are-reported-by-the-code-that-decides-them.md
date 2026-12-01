# ADR-1267: The width budget and the fallback are reported by the code that decides them

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §5.6, §5.7, §5.8, §9.4, §14.2, §15.2–§15.4, §45.2
- Issues: #238
- Canonical earlier contracts: ADR-0073 (the plain table's widths and stacking), ADR-1171 (the rich
  projection spends the width by rank), ADR-1159 (the display preview), ADR-1167 and ADR-1173 (the
  fallback chain and its stand-in), ADR-1156 (one descriptor per rendering), ADR-1266
- Decided by: agent (autonomous)

## Context

§5.8 asks the diagnostic to expose "width-budget decisions" and "fallback decisions". Both are
made inside the renderer: the rich table chooses its columns in `Layout::kept_columns` and their
widths in `rich_widths`, the plain one in `column_widths`, and `Sink::render` walks §5.6's chain.
A second implementation that predicts them would drift from the first the day either changes
(ADR-1127's reason for one owner per concept).

## Decision

1. **`ono_render::Layout::budget`** answers, for values drawn as a descriptor says, at a
   presentation, what the very same layout decides: the arrangement (`table`, `record` — one object
   in the rich projection, §14.2 — `stacked` — no table fits, §15.4 — or `lines` for a view that
   draws no table), the columns kept, those the width tier's field set leaves out (§9.4), those
   dropped because the kept columns' widths overflowed (§15.2), and those cut with the marker
   (§15.3). It runs the same view nodes, the same display preview, the same markers and the same
   functions the drawing runs — `kept_columns` now records why a column went, and nothing else
   changes — so the report and the table cannot disagree. Columns are named by the descriptor's
   field names.
2. **`Sink::decisions`** is the sink's one resolution path, shared with `render`: the request it
   builds, the descriptor it compiles, the family that draws (a family that cannot draw the values
   leaves them to the built-in view — `drawn_as`), the layout's budget, and the fallback.
3. **The fallback is observed, not predicted.** The values are drawn once through the isolation of
   ADR-1167 and the lines are discarded: `none`, `plain` (the styled rendering failed and the plain
   one drew), or `unrendered`. The probe writes nothing and reports no notice — the record says it;
   `ONO_TEST_RENDER_FAILURE` (ADR-1173) makes either answer reproducible in a debug build.
4. **The budget is the budget of the session's standard output**: its width, its profile's rich or
   plain projection and density, its display preview (`render.table.max_rows`, published with the
   profile). A family the tiers draw (place, plan, timeline, …) reports `layout: lines` and no
   columns: its renderer lays out its own lines (ADR-1161).

## Consequences

- `ono_render`'s public surface gains `WidthBudget` and `Arrangement`; the drawing is unchanged, which
  the existing golden suites (`rich_golden.rs`, `plain_golden.rs`, `table_layout.rs`) hold.
- Proofs: `crates/ono-render/tests/budget.rs` (the rich tiers, a width drop, a cut, a record, a
  stacked table, a plain table) and
  `crates/ono-cli/tests/presentation_introspection.rs::should_report_the_fallback_a_failing_renderer_took`.

## Alternatives considered

- **Predict the decisions from the descriptor's ranks and the width tier in `ono-cli`.** A second
  copy of ADR-1171's algorithm; rejected for the reason above.
- **Record the last rendering's decisions in the sink for a later query.** That is runtime state
  kept only for diagnostics, and §5.8 forbids diagnostics becoming runtime state; the values to
  describe are given explicitly instead.
