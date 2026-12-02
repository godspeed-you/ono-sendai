# ADR-1300: The label's field joins a table whose rows would read alike

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §15.2 ("identity preservation"), §2 invariant 13, §14.1
- Issues: dogfood finding DF-13 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1246

## Context

`find file /usr/share/doc --depth 2 --name copyright | take 3` drew three rows `copyright  file …
root`. `ono.file/1` shows neither its identity (`device`, `inode`) nor its label's field
(`{path}`); ADR-1246 keeps two *cut* rows from reading alike, but these rows were not cut — the
default view simply holds nothing that tells them apart.

## Decision

When a table of records of one schema would draw two rows of different objects as the same text in
every column, and the user wrote no projection of their own, the first field the schema's labels
name that the default view does not show is added in front as a column (`PATH` for a file), as a
label column — cut in the middle where it must be cut (ADR-1246). Rich and plain tables both;
tables whose rows differ in what they show are unchanged.

## Consequences

- `crates/ono-render/tests/rich_golden.rs::should_show_the_label_where_two_objects_would_read_as_the_same_row`.
- `find file … --name copyright` shows each file's path; `get file dir/*` (distinct names) does not
  change.

## Alternatives considered

- **Show the path in `find`'s output always.** Rejected: a hint of one command; the rule is the
  renderer's, for any schema whose default view can draw two objects alike.
