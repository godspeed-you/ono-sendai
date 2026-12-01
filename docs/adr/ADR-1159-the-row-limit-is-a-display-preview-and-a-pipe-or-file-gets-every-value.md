# ADR-1159: The row limit is a display preview, and a pipe or a file gets every value

- Status: superseded by ADR-1163 (in part: that `format table` without `--max-rows` reads the configured default the shell hands it)
- Date: 2026-11-30
- Spec refs: v0.7 §8.1, §15.5, §15.6, §27.1, §27.3, §28.2, §33.5; v0.2 §4.6, §13.3, §30
- Issues: #227
- Decided by: agent (autonomous)
- Builds on: ADR-1129 decision 4 (`render.table.max_rows` is v0.7's preview bound); amends the
  behaviour ADR-0094 §6 gave the setting

## Context

`render.table.max_rows` (default 1000; 0 for all) cut every rendered table — at a terminal, in a
pipe and in a file — and ended it with `... N more` (`crates/ono-render/src/table.rs`). ADR-1127
part g records the defect: "The row-limit note truncates redirected files and does not say it is
presentation-only". v0.7 §15.5 lets a renderer "show a bounded preview with a message such as
`showing 50 of 8,241 values`" but "MUST make clear whether values were omitted only from
presentation or from pipeline execution"; §15.6 makes the difference from `get process | take 50`
"critical". §8.1 names redirected output and logs as what plain text is the canonical
representation *for*, and §27.3 keeps decorative status material out of non-human paths. A file
silently holding the first thousand of eight thousand rows is the worst of both: it looks complete.

## Decision

1. **The bound applies to a display only.** The sink applies `render.table.max_rows` when its
   standard output is a terminal (`Presentation::Terminal` or `Plain`). A pipe, a redirected file
   and `ono -c` writing to either get every value and no note. `format table` is the exception the
   user asked for: an explicit human rendering into the pipeline, which keeps its `--max-rows` and
   the configured default the shell hands it (ADR-0094 §6), and says so with the same note.
2. **The note is one line, after the rows:**

   ```text
   showing 2 of 431 values (429 more hidden from display only)
   ```

   It names how many were shown, how many exist and that the rest were left out of the display
   only. `take N` prints nothing of the kind, so the two cannot be confused. The note is ASCII and
   in `ui.dim`. The same note ends a bounded `List`.
3. **No separate preview setting** (ADR-1129): `render.table.max_rows` is v0.7 §28.2's
   `render.max_preview_rows`, and its description in the settings catalogue now says what it bounds.

## Consequences

- `ono -c 'get process' > procs.txt` writes every process; at a terminal the same command shows
  the first thousand and the note.
- Tests whose assertions encoded the old contract change in the commit that changes it:
  `crates/ono-cli/tests/meta_config.rs` (a pipe now gets every row; the user-file setting is proven
  through `format table`), `crates/ono-render/tests/value_hierarchy.rs` (the note's wording), and
  case `041-config-and-resolve` (a pipe gets every row; `format table` shows the note).
- Proofs: `crates/ono-cli/tests/presentation.rs::should_tell_a_display_preview_from_take` (a
  pseudo-terminal shows the note, `take 2` shows none, a pipe gets everything) and case
  `518-preview-is-not-take`.

## Alternatives considered

- **Keep the bound in files and print the note on stderr.** Rejected: the file still looks
  complete to whoever opens it later, which is the defect.
- **`... N more (display only)`.** Rejected: "showing N of M" is the spelling §15.5 suggests, and
  naming the total is what tells a reader how much a `take` would have had to drop.
