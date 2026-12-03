# ADR-1350: A table that fits keeps its reduced columns; records stack only when it does not

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §15.1, §15.2, §15.4, §2 invariant 13
- Issues: DELTA-REV N1 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Confirms: ADR-1336 (a stacked record shows every field, and the hidden note is bounded)

## Context

The delta review re-ran PUX S1's reproduction — `wide200.json`, records of 200 fields, at 40
columns — and found a table of three columns, 197 fields hidden under the bounded note
`hidden at this width: field_003, …, +191 more`, rather than stacked records. It asked whether
ADR-1336's stacked-record fallback should apply there.

## Decision

It does not. ADR-1336 stacks the records of a table that does not fit, and shows every field when
it does. A table of three columns fits 40 columns. §15.4 prefers "column reduction or vertical
record layout" for very wide records — both, as alternatives — and §15.2 asks for a deterministic
column budget by importance and identity; column reduction is the first of the two, and the note
says, boundedly, what it reduced. Stacking 200 fields of every record would turn a screenful of
rows into hundreds of lines per record, which is the scrollback cost §15.4 is written against.
Which records deserve the vertical layout although their table fits is a layout preference that
belongs to the tier field sets of DF-2, not to this fallback.

## Consequences

- No behaviour changes. `should_stack_every_field_of_a_record_too_wide_for_a_table` and
  `should_name_a_few_hidden_columns_and_count_the_rest`
  (`crates/ono-render/tests/rich_golden.rs`) keep holding ADR-1336.
- A person who wants every field of a wide record asks for it: `format list`, `--view record`,
  or `select` with the fields.
