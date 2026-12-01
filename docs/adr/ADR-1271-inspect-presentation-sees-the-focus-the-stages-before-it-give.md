# ADR-1271: `inspect presentation` sees the focus the stages before it give

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §5.8, §38.2, §44.2
- Issues: #238
- Canonical earlier contracts: ADR-1172 (the user's focus is the key of a trailing `sort`, which a
  narrow rich table keeps after identity and safety state), ADR-0076 (a context frame fills in an
  argument the user did not type), ADR-1266, ADR-1267
- Decided by: agent (autonomous)

## Context

ADR-1266 recorded, as a consequence, that `inspect presentation` describes piped values without
the user's focus, because the focus is computed where a pipeline ends at the sink, from the bound
stages before it. The consequence is a wrong report, not a missing field: at a 58-column rich
terminal `get process | take 3 | sort memory` draws `PID NAME MEMORY`, while
`get process | take 3 | sort memory | inspect presentation` reported `memory` in
`dropped_for_tier` — §5.8's width-budget decision for those values, stated wrongly.

## Decision

1. **The evaluator hands the focus over.** After a foreground segment's stages are bound, a stage
   bound to `ono.presentation.inspect` is given the focus of the stages before it — the same
   `sort_focus` the sink's write uses — as the argument `focus`, the way a context frame fills in a
   selector nobody typed (ADR-0076). The contract declares no `--focus`, so the binder refuses it
   from a person; only the evaluator supplies it.
2. **The report uses it as the drawing does**: the sink it asks is built `with_focus`, so the
   descriptor's ranks, the width tier's field set and the width budget are the drawing's.
3. A stage reached through a function's composition (`assemble.rs`, one stage at a time) has no
   stages before it to read, and reports without a focus.

## Consequences

- ADR-1266's consequence about focus no longer holds; ADR-1266 is otherwise unchanged.
- Proof: `crates/ono-cli/tests/presentation_pty.rs::should_report_the_columns_a_sorted_rich_table_keeps`
  — at 58 columns both the drawing and the report keep `memory`.

## Alternatives considered

- **A declared `--focus` option.** A person would then type the sort key twice, and could state a
  focus the pipeline does not have, so the report would describe a drawing that cannot happen.
- **Leave it and document it.** A diagnostic that contradicts the screen it diagnoses is worse
  than none.
