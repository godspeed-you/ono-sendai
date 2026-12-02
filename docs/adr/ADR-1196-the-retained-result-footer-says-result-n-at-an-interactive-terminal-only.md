# ADR-1196: The retained-result footer says `result N` at an interactive terminal only

- Status: accepted; amended by ADR-1302 (the footer is for records whose schema names objects)
- Date: 2026-11-30
- Spec refs: v0.7 §6.6, §8.3, §16.3, §17.1, §38.1, §44.2, §52; v0.2 §6.4; v0.8 §12.4
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (decision 5: the human form of a `ResultRef` must not reuse `@N`),
  ADR-1158 (output is built as `ono_render::Node`), ADR-1159 (display-only metadata exists only at
  a terminal), ADR-1191

## Context

v0.7 §38.1 shows a retained result followed by an optional line of presentation metadata —
`3 Process values` — and §52 extends it with a reference: `2 Process values  result @17`, then
`@17 | sort memory desc`. §6.6 keeps such metadata "separate" and forbids it to "masquerade as
pipeline columns"; §44.2 asks that routine successful commands "remain visually quiet"; §8.3 and
§2 invariant 9 keep it out of pipes, files and scripts.

`@17` already means *item 17 of the current result* (v0.2 §6.4, ADR-0009, ADR-0033), and ADR-1132
forbids new reference syntax in v0.7. A footer that printed `@17` would teach a spelling that, typed
back, picks a row instead of a result.

## Decision

1. **The human spelling of a `ResultRef` is `result N`** — the word and the number, as
   `ResultRef`'s `Display` writes it and as the expiry errors of ADR-1192 name it. It is a label,
   not syntax: nothing parses it.
2. **The footer** is one line after the rendered rows (and after ADR-1159's preview note, when
   there is one):

   ```text
   2 Process values  result 17 (@-1)
   ```

   the count, the type (the schema's name where the values share one), the reference, and the
   relative spelling that reaches it *now* — the only syntax that does, so the footer teaches what
   to type. It is an `ono_render::Node::StatusLine` in `Token::Dim`, drawn by the same renderer as
   the rows: never a column, never part of the values, plain ASCII in the plain profile.
3. **It is shown only when all of these hold** — the quiet default §44.2 asks for:
   - the session is interactive (the prompt loop at a terminal; never `-c`, a script or a pipe
     into `ono`) and standard output is that terminal (ADR-1159's display rule);
   - the command's result was retained under a reference and is reusable (not withheld, not
     empty);
   - the values are records of a schema — the results a user reuses (`get process | …`); a scalar
     or a list of plain values stays without one;
   - `render.result_footer` is `true` (the default; a new bool setting turns it off).
4. **A redirected, piped or `-c` run is byte-identical to what it was.**

## Spec deviation

- Section: v0.7 §52
- Text: "2 Process values  result @17" and "prod-eu-1:/srv/app > @17 | sort memory desc"
- Instead: the footer reads `2 Process values  result 17 (@-1)`, and a prior result is reached by
  the relative `@-N` it names. `@17` keeps meaning item 17 of the current result.
- Why: §52 is "non-normative" in its visual details but uses `@17` as syntax, which collides with
  v0.2 §6.4's `@3` = "item 3 of current displayed result" and ADR-0033; §17.5 and §39.3 leave result
  syntax to the existing decisions, and ADR-1132 decision 5 forbids reusing `@N` for a reference.

## Consequences

- `crates/ono-cli/tests/results.rs::should_show_the_retained_result_footer_only_at_an_interactive_terminal`
  proves the line on a pseudo-terminal and its absence through a pipe and under `-c`; case
  `536-result-reference-survives-the-next-command` proves it in the container through `script(1)`.
- v0.8's history view and `result` handle (§12.4) find the spelling decided.

## Alternatives considered

- **A footer after every result.** Rejected by §44.2: a scalar or a short list of names does not
  need a line about itself.
- **`#17` or `$17`.** Rejected: both read as syntax the language does not have.
- **No footer.** Rejected: #233 asks for it, and without it the stable number of a result is
  invisible until v0.8.
