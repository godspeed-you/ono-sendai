# ADR-1336: A stacked record shows every field, and the note of hidden columns is bounded

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §15.4, §2 invariant 13, §44.1, §14.2
- Issues: FINAL-PUX S1 (the final performance and UX review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1254 (the note names the first few columns and counts the rest)

## Context

When a rich table of records did not fit, `render_rich` stacked the records — but only the
columns the width tier and the width budget had kept, and then listed every other field under
"hidden at this width". A vertical layout has no width pressure on how many fields it can show;
§15.4 prefers it for very wide records precisely so the fields stay shown. v0.6.6 stacked every
field. The note itself was wrapped without bound: under a table of 3 of 200 fields it took 99
lines, longer than the data it was about.

## Decision

1. **A stacked record shows every field of the table it stands for**, keyed and cut by the
   record rules of ADR-1246 and ADR-1299; no field of it is "hidden at this width", and
   `inspect presentation` reports every field as kept for a stacked arrangement.
2. **The note under a table names the first six columns it left out and counts the rest**
   (`hidden at this width: a, b, c, d, e, f, +34 more`).

## Consequences

- `should_stack_every_field_of_a_record_too_wide_for_a_table` and
  `should_name_a_few_hidden_columns_and_count_the_rest` (`crates/ono-render/tests/rich_golden.rs`)
  hold it; `should_drop_secondary_columns_before_identity` now expects the stacked records with
  every field.
- A table of very wide records still keeps the columns its tier and width allow; whether it
  should stack instead is a layout preference left to the dogfood findings (DF-2).
