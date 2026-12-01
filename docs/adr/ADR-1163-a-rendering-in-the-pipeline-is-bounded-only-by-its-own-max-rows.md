# ADR-1163: A rendering in the pipeline is bounded only by its own `--max-rows`

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §15.5, §15.6, §27.1, §27.3; v0.2 §12.3, §13.3, §13.4
- Issues: #227
- Supersedes: ADR-1159 decision 1 in part (that `format table` reads the configured default
  the shell hands it); ADR-0094 §6 in part (the same clause)
- Decided by: agent (autonomous)

## Context

ADR-1159 made `render.table.max_rows` a display preview: "a pipe, a redirected file and `ono -c`
writing to either get every value and no note". It kept one exception from ADR-0094 §6: `format
table` without `--max-rows` read the configured default, which the evaluator injected as if the
user had written `--max-rows`. But `format table` and `format list` produce a pipeline **value** —
a string — and that value goes wherever the pipeline sends it: a variable, `save`, a pipe, a file.
The independent architecture review (F1-ARC B2) reproduced the result:

```text
ono --no-config -c 'set config render.table.max_rows = 2; get process | format table' > out.txt
wc -l out.txt → 4 ; tail -1 → showing 2 of 511 values (509 more hidden from display only)
```

A file holding two of 511 rows and the sentence that the rest were hidden "from display only".
§15.5 requires the renderer to "make clear whether values were omitted only from presentation or
from pipeline execution", and §15.6 calls the difference critical; a value whose content depends
on a display setting is neither. Case 041 had been rewritten in the same range to assert exactly
that note from `format table` into a pipe.

## Decision

1. **A display preview never applies inside a value.** The evaluator no longer hands
   `render.table.max_rows` to `ono.data.format`. `format table`, `format list` and the other
   renderings are complete unless the user bounds them.
2. **`--max-rows N` is the user's bound and keeps the note.** `format table --max-rows 2` is a
   rendering the user cut on purpose; it ends with the same line ADR-1159 defines
   (`showing 2 of 431 values (429 more hidden from display only)`), which is true of it: the
   values were left out of this rendering, not out of the pipeline.
3. The configured preview bound remains what ADR-1159 says it is for every display: the sink at a
   terminal.

## Consequences

- `get process | format table > file` writes every process; so does `let t = (get process |
  format table)`.
- Tests that encoded the old clause change with this ADR, in its commit:
  `crates/ono-cli/tests/meta_config.rs` (an explicit table without `--max-rows` keeps every row;
  `--max-rows` bounds it with the note; the user file's setting is proven where it applies, at a
  terminal), and case `041-config-and-resolve` (its `format table` line asserts every row arrives,
  and the note is asserted from `format table --max-rows 1`).
- New proof: `crates/ono-cli/tests/presentation.rs::should_keep_every_value_in_a_rendering_the_pipeline_carries`.

## Alternatives considered

- **Keep the default and change the note to say the value was cut.** A value that changes with a
  display setting is still the defect; the note would only describe it.
- **Bound `format table` only when its value reaches a terminal.** The command cannot know where
  its value goes, and must not (§2 invariant 4).
