# ADR-1236: A diagnostic reads severity, code, message, span, reference, causes and help — each only where it is carried

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §7.8, §10.6, §26.1–§26.5, §32.1, §20.3; v0.2 §16.1–§16.3, §43; v0.4.1 §54.1
- Issues: #234
- Decided by: agent (autonomous)
- Builds on: ADR-1135 (an error is severity `error` by type; no second taxonomy), ADR-1143 (one
  display width), ADR-0938 (the refusal census decides which metadata a refusal shows), ADR-1155
  (the register of terminal writers)

## Context

v0.7 §26.2 asks that rich and plain renderers preserve, "where the underlying diagnostic provides
them", severity, stable code, message, source span, causes, actionable hints and related
references, and that "missing fields MUST remain missing". §7.8 makes the severity text-level and
colour a supplement. §10.6 and §26.3 put a caret under the span, measured "with the same Unicode
display-width implementation as the renderer".

`ono_cli::report::Reporter` (the canonical earlier contract is v0.2 §16.2's terse error form over
`ono.error/1` and `ono_parser::Diagnostic`) printed `ono: <code> <name> <message>`, then a refusal's
details and census metadata, then the help line unlabelled. It printed no severity word, never the
cause chain (`ErrorValue::cause`) and never the target (`ErrorValue::target`); a parse diagnostic
showed its code without the dotted name, and its caret run took as many *characters* as the span
had *bytes*, so `where 語 >` underlined `語 >`.

## Decision

1. **One headline per diagnostic:** `ono: error: <code> <name> <message>`. The word `error` is
   ADR-1135's severity by type, written as a word in every projection; `ui.danger` colours it at a
   colour terminal and adds no marker beside it, because the word already says it. A parse
   diagnostic adds its place `(line L, column C)`, as before, and now its dotted name too.
2. **Below it, in this order and each only where the value carries it:** a refusal's `details`
   (ADR-0211) and the census metadata (ADR-0938), unchanged; `target: <reference>` from
   `ErrorValue::target`; one `caused by: <code> <name> <message>` per error of the chain, outermost
   first, each indented two more columns and followed by its own `target:` where it has one —
   at most eight, the chain staying whole on the value; `help: <text>` from the `help` field,
   labelled with the field's name. A parse diagnostic shows the source line and the caret run
   between its headline and its help. Nothing else is shown: no hint is composed from the code,
   the message or the metadata (§26.4), and an error whose message mentions a span keeps it in the
   message — the reporter does not parse messages for one.
3. **The caret run covers the characters the span covers on its line**, however many bytes each
   takes, and both the indent and the run are measured with `ono_render::display_width` over the
   sanitised text (ADR-1143): a CJK character is two cells, a combining mark none.
4. **Rich, no-colour and plain read the same words.** The rich projection of a diagnostic is the
   same lines with the severity, the code and the help coloured; a terminal without colour and a
   redirected standard error get the lines without colour. Several diagnostics keep the order their
   producer gave them (§26.5): the parser's order for a parse, one report per error otherwise.
5. **The lines are composed by `Reporter::error_lines` and `Reporter::diagnostic_lines`**, public so
   the goldens read exactly what a person reads, and written by `error` and `diagnostic`. The
   register of terminal writers names each composer as its writer's boundary, and the boundary scan
   now holds every `format!` a registered composer of the writer's own file makes to the statement
   rule — so the sanitiser is checked where the line is composed rather than not at all
   (`xtask/tests/presentation_evidence.rs`; the mutated-copy test still finds an unsanitised
   `error.message()`).

## Consequences

- Every error a person reads now begins `ono: error: `. Scripts that match the code
  (`Ono-Sendai-E…`) or the dotted name are unaffected; three acceptance cases that quoted the whole
  prefix (161, 162, 163) and two guide excerpts now quote the new one.
- A help line reads `help: …`, so it is told from a refusal's detail lines without colour.
- Tests: `crates/ono-cli/tests/diagnostics_golden.rs` — every kind (parse, type, provider,
  execution, refusal) in rich, no-colour and plain; the caret under CJK and combining text; the
  order of several diagnostics at the real binary; no help where none exists; value text inert;
  cases `542-diagnostics-in-plain-and-rich` and `543-caret-under-wide-text`.

## Alternatives considered

- **A `severity` field on `ono.error/1`.** Rejected by ADR-1135.
- **A rich layout with box-drawing gutters, as compilers draw.** Rejected: §44.2 keeps routine
  output quiet, and a second layout for the same fields is a second thing to keep in step with the
  plain one; colour already marks the parts.
- **Show the target only when the message does not already contain it.** Rejected: deciding that
  is reading the message, which §26.4's "derived from … established metadata" rules out; the field
  is shown because the error carries it.
