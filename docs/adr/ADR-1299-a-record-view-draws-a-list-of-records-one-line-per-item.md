# ADR-1299: A record view draws a list of records, and a map, one line per item

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §14.2, §1.4, §15.3, §15.4
- Issues: dogfood finding DF-12 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1171 decision 2(a), 2(e), ADR-1246 decision 4

## Context

`get process 1 | inspect` at 200 columns drew `fields` — a list of maps, one per declared field —
as one line, `[{name: pid, type: int, access: known, value: 1}, {name: ppid, …`, cut with `...`;
`provenance`, a map, likewise. The record view puts a value too wide for the space beside its
label on the line below, and then cut that one line: every field after the first two of a
process was unreadable in the view whose purpose is to show them (§14.2, §1.4).

## Decision

1. A cell whose value is a non-empty list of records or maps, or a non-empty map, carries the lines
   its value reads as one item each — a record or map item as its one-line text, a map entry as
   `key: value` (`ono_render::Cell::items`). Its text is unchanged.
2. In the rich record view (one object, and stacked records), such a value that does not fit
   beside its label is drawn below it one item a line, indented two cells, each line cut on its
   own with the one marker (ADR-1143). One that fits beside its label stays on one line.
3. Tables are unchanged: a cell is one line (§43.5).

## Consequences

- `crates/ono-render/tests/rich_golden.rs::should_draw_a_list_of_records_in_a_record_one_line_per_item`.

## Alternatives considered

- **A nested table under the label.** Rejected for v0.7: the items of `fields` carry an error value
  where a read failed and differ in shape; one line per item reads every one of them and needs no
  second layout pass.
