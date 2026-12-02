# ADR-1239: A change window is dated, and a correlation states its evidence and plays the inferred role

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §14.7, §25.1–§25.3, §44.2, §46.4; v0.5 §13.3, §13.4, §15.5, §15.6, §16.5, §16.6,
  §45.3
- Issues: #235
- Decided by: agent (autonomous)
- Builds on: ADR-1157 (`ono.temporal-change/1` `from_time` is annotated `historical`), ADR-1237

## Context

v0.7 §14.7: historical values "SHOULD visibly indicate their historical timestamp/context when
there is a realistic chance they could be mistaken for present state". `changes` (v0.5 §13.3) draws
`state  running -> failed` and nowhere says from when `running` is: the window lives on the records
(`from_time`, `to_time`) and was not drawn. §25.3: "Causal confidence and evidence MUST remain
visible … Styling MUST NOT make a weak correlation look like a proven causal edge." The causal view
already keeps causes and correlations in separate sections with different connectors (v0.5 §45.3),
and shows the evidence of the chain's links — but not of a correlation.

## Decision

1. **`changes` opens with its window**, from the first change's own fields:
   `since 2026-08-31 12:17:00  until 2026-08-31 12:25:00`, dated because a window may start on
   another day, in the session's zone as every clock of the crate. The `since` instant plays the
   token of its field's annotation (`historical` → `ui.dim`, `ono_render::annotation_token`). A
   change without `from_time` gets no such line.
2. **A correlation states its evidence**: under `correlation only  <rule>` a line
   `evidence <source>   <strength>` from the link's own fields, as the chain's evidence lines do.
3. **Roles follow the structure, never the prose**: the label of a link whose `is_causal` is true
   plays `ui.graph.edge`; the label of a non-causal connector and `correlation only` play
   `ui.graph.edge_inferred`; an unknown cause `ui.unknown`; a coverage gap `ui.warning`. A
   correlation can therefore never be coloured as a proven edge.
4. The sink draws `changes` and `why` with these roles (`changes_cells`,
   `causal_explanation_cells`); `timeline`, the recorder status, the gap frame and the HUD keep
   their lines (the HUD's `[PAST]` belongs to #231's follow-up).

## Consequences

- Tests: `crates/ono-temporal-render/tests/presentation.rs`; cases
  546-historical-value-shows-its-time and 547-causal-hypothesis-beside-evidence (with the sink
  increment).

## Alternatives considered

- **Mark every `before` value with its instant.** Rejected: §13.3's layout repeats one window for
  every row; one dated line says it once (§44.1).
- **A role table for `strength`.** Rejected for now: `is_causal` already is the structural
  distinction §15.5 keys every other part of the view on, and a strength role would be a second
  axis the words already carry.
