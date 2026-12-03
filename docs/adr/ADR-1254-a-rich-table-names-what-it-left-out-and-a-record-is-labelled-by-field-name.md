# ADR-1254: A rich table names what it left out, and a record is labelled by field name

- Status: accepted — amended by ADR-1336 (a stacked record hides nothing; the note names six columns and counts the rest)
- Date: 2026-12-01
- Spec refs: v0.7 §9.4, §14.2, §15.2, §15.5, §35.2, §38.2, §44.5
- Issues: #230, #237 (review R-REV item 8)
- Decided by: agent (autonomous)
- Amends: ADR-1171 (the rich table's last line, a record's labels), ADR-1174 (what a package's
  table keeps at a narrow terminal)
- Builds on: ADR-1246 (the column that stands for the object)

## Context

The width tier's field set and the overflow loop (ADR-1171 2(b)–(c)) drop columns, and nothing on
the screen said so: a column left out silently reads as a value the object does not have. A
package's table (`kuang_views`, plain `Column::new`) has no descriptor, so every one of its columns
was droppable, which ADR-1174 did not say — and v0.6.6 drew every column. And a single row became
a record labelled by its headers lowercased: a camelCase name lost its case, and a package's `ID`
and `Id` columns read the same.

## Decision

1. **The table names what it left out.** When the rich projection leaves columns out — by the
   width tier or for width — its last line, painted `ui.dim`, says `hidden at this width:` and the
   fields' names in their order (`hidden at this width: owner, note`), wrapped at the width rather
   than cut. Nothing is added when every column is shown (§44.5), and plain output never drops a
   column. §38.2's example ("may become") gains the line `hidden at this width: cpu`.
2. **A record is labelled by field name.** `Column::named` carries the field's name where the
   header spells it otherwise; a column without one is labelled by its header as given. The rich
   one-object record, the stacked records and the hidden-columns line use that label: a schema's
   field names, a map's keys, a package column's own name (`ID`, `Id`, `lastSeen`). The plain
   stacked form keeps its lowercase headers (ADR-0073), unchanged.
3. **A package's table at a narrow terminal** (amending ADR-1174): its first column stands for the
   row (ADR-1246) and is never dropped; the others follow the width tier and the overflow like any
   secondary column, and the line of (1) names those left out. A package that needs every column
   reaches it with `--plain`, a wider terminal or the value itself; the lens's data is unchanged.

## Consequences

- Proofs: `crates/ono-render/tests/rich_golden.rs::should_say_which_columns_the_rich_table_left_out`
  and `should_label_a_record_by_its_field_names`; the goldens of §38.2 and of
  `should_drop_secondary_columns_before_identity` show the line.
- A narrow rich table is one line longer when it left something out.

## Alternatives considered

- **A count only (`2 columns hidden`).** Rejected: the reader then has to guess which.
- **Keep every column of a package's table, as v0.6.6 did.** Rejected: the same width policy for
  every table is the point of §35.2's "the same rich/plain policy"; the line keeps it honest.
