# ADR-1269: v0.7 adds no syntax for presentation, and a test holds the grammar to v0.6.6's

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §39.2, §39.3, §43.1, §50
- Issues: #238
- Canonical earlier contracts: `docs/contracts/grammar.ebnf` and `docs/contracts/language.yaml` as
  released in v0.6.6; v0.2 §13.6 (the views `format` and `view` name), ADR-0009 (words-mode
  arguments), ADR-1266
- Decided by: agent (autonomous)

## Context

v0.7 §39.3: "An ADR is required before adding new language syntax solely to express presentation
that existing `select`, `inspect`, serializer or view operations can already represent." Every
presentation request of the tranche — a user's projection (`select`), a view (`format`, `view`),
conservative output (`--plain`, `--no-color`, `render.*`), introspection (`inspect presentation`,
ADR-1266) — is a command, an option or a setting. Nothing has proved that it stays that way.

## Decision

1. **No syntax.** v0.7 adds no keyword, operator, sigil, literal or production for presentation.
   A value is described by piping it into `inspect presentation`; a view is asked for with `--view`
   on that command, a word in words mode (ADR-0009), exactly as `format` takes one.
2. **The grammar is held to v0.6.6's.** `xtask/tests/presentation_evidence.rs::
   should_find_the_grammar_unchanged_by_presentation` compares the SHA-256 of
   `docs/contracts/grammar.ebnf` with the file released in v0.6.6 and the keyword lists of
   `docs/contracts/language.yaml` with v0.6.6's, and finds no `console` anywhere in either. A later
   change to the grammar updates the recorded digest in the same commit as the ADR that justifies
   it, which is the review §39.3 asks for.

## Consequences

- `@-N` and `@N` changed meaning in `language.yaml`'s prose (ADR-1192, ADR-1199) without a change
  of syntax; the test reads the keyword lists, not the prose, so documentation stays free to move.
- Proof: `xtask/tests/presentation_evidence.rs::should_find_the_grammar_unchanged_by_presentation`.

## Alternatives considered

- **A `| inspect --presentation` flag or a `::presentation` postfix.** Syntax, or a second meaning
  of an existing command, for what a target already says (ADR-1266).
- **No test.** §39.3 is a rule about future changes; without a check it is enforced by memory.
