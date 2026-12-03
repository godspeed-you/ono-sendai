# ADR-1246: Identity outlasts the secondary columns, and two objects never draw as one row

- Status: accepted — amended by ADR-1328 (the change renderer's plan lines cut a path in the middle too)
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariant 13, §14.2, §15.2–§15.4, §47 "Width"; v0.2 §13.2
- Issues: #230 (review R-REV B1)
- Decided by: agent (autonomous)
- Supersedes: ADR-1171 decision 2(d) and the "half the terminal, identity included" cut it states
- Builds on: ADR-0073, ADR-1143 (one marker), ADR-1171, ADR-1172

## Context

The independent review of #230 (R-REV, finding B1) reproduced two files whose long names share a
prefix — `get file dir/*` at a rich terminal — drawn as the same line, character for character, at
60, 80 and 120 columns: `very-long-shared-prefix-very...  file  0 B  <modified>  william`.
ADR-1171 decision 2(d) cut "first a column wider than half the terminal … identity included",
*before* any secondary column gave way, and cut it at the end, where the two names differ; the
golden `rich_golden.rs::should_cut_a_very_wide_value_at_half_the_terminal…` enshrined that order.
And `ono.file/1` shows neither its identity (`device`, `inode`) nor the field its label names
(`{path}`), so its name column was an ordinary secondary column. v0.7 §2 invariant 13: "Narrow
terminals remove secondary presentation before obscuring identity, uncertainty or safety-critical
state"; §15.3: "A truncated value MUST NOT be visually indistinguishable from the full value."

## Decision

1. **Key columns.** A rich table's *key* columns are its identity fields, the fields the schema's
   labels name, and — where no identity field is shown — the column that *stands for the object*:
   the first field the labels name, else the first column (`ono.file/1`'s name; a package table's
   first column). A standing column is protected like identity: never dropped, by the width tier or
   for width.
2. **The order of giving way.** Which columns are kept is ADR-1171 2(b)–(c), unchanged. The kept
   columns are then fitted in this order: (i) the *secondary* columns — neither key nor safety
   state — widest first, never narrower than eight cells nor than their header; (ii) the key
   columns, widest first, never narrower than eight cells (a single column: four); safety state is
   never cut. No key column is cut while a secondary one can still give way.
3. **A key cell is cut in the middle.** A cut identity or label value keeps its beginning and its
   end around the one marker `...` (`ono_render::truncate_middle`): the end is what tells two files,
   two paths or two mounts apart, and the beginning says what it is. Secondary cells keep the
   end-cut of ADR-1143.
4. **Never two rows alike.** If, after the cut, two rows whose values differ would read as the same
   line, the table is not drawn: every record stacks (ADR-1171 2(e)), and in a stacked record a key
   value is never cut — it continues on further lines indented two cells. A one-object record
   (§14.2) shows its key values whole the same way.
5. Plain output (`Layout::new`, ADR-0073) is unchanged.

## Consequences

- The review's repro reads `very-long-shared-prefix...ong-shared-prefix-alpha` and `…-omega` at 80
  columns, with MODIFIED cut to its header first; at 120 both names are whole. Proof:
  `crates/ono-render/tests/rich_golden.rs::should_never_draw_two_different_objects_as_the_same_row`
  (every §47 width; a pair differing only in the middle stacks), and
  `should_cut_a_very_wide_identity_after_the_secondary_columns_and_keep_both_its_ends` (the
  golden that enshrined the old order, rewritten here: a 110-cell mount point at 120 columns keeps
  `FILESYSTEM` and `SOURCE` whole and is cut in the middle). `golden(80)` of
  `should_drop_secondary_columns_before_identity` now cuts the label's path in the middle.
- A table may still show a key value cut — when the secondary columns are at their floor — but the
  cut never makes two different objects look the same; the full value is one `to json` away.
- `docs/ACCEPTANCE.md` §4.13.5 "Width loss removes decoration before meaning" is proved by these
  goldens and by acceptance case 520.

## Alternatives considered

- **Drop every secondary column before cutting any key column.** Rejected: one long file name would
  leave a directory listing with nothing but names; §15.4 allows "column reduction or vertical
  record layout", and a secondary column at its header's width still says something a name does
  not. The middle cut and the stacking rule keep identity distinguishable without that loss.
- **Cut identity at its start (`truncate_start`).** Rejected: a name's beginning says what kind of
  object it is; keeping both ends serves paths and names alike.
- **Stack whenever a key column would be cut.** Rejected: a wide directory listing would become
  hundreds of record lines for one long name.
