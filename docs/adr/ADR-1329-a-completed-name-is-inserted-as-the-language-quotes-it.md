# ADR-1329: A completed name is inserted as the language quotes it

- Status: accepted — amended by ADR-1346 (an open string is the word completion continues) and ADR-1349 (a completed name names its file, or is not offered)
- Date: 2026-12-03
- Spec refs: v0.7 §12.3, §32.1; v0.2 §15.1; `docs/contracts/grammar.ebnf` (`WORD`, `string`)
- Issues: FINAL-SEC S2 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)

## Context

A path candidate was the file's raw name, and the editor inserts a candidate's text verbatim. In a
directory holding `zz; echo INJECTED`, `get file zz<Tab><Enter>` ran a second statement; a name
holding a newline was inserted as a line break, and one holding `[` left the editor in
continuation. Bash and zsh quote here. A value a provider offers — a user's, a unit's, a
process's name — and a place of the spatial neighbourhood are the same kind of text.

The language has two ways to carry such text: a backslash inside a bare word (`My\ Documents`),
which only the words mode removes — `get file a\ b` looks for `a\ b` — and the double-quoted
string, which every mode reads alike and which has an escape for every character
(`"\\"`, `"\""`, `"\$"`, `"\u{…}"`).

## Decision

1. **A path, a value and a place are inserted as the line must hold them to mean that text and
   nothing more**: as they stand when they are a bare word — letters, digits and
   `_ - . / + % : @ ~`, not beginning with `-` or `@` — and otherwise as a double-quoted string
   with `\`, `"` and `$` escaped and every control character written as its `\u{…}` escape.
2. The candidate's text is what is shown, quotes included, so the listing says what Tab inserts.
3. `ono --complete` answers the same texts: it is the same pipeline (ADR-0945).

## Consequences

- `should_insert_a_completed_name_that_holds_syntax_as_one_quoted_argument`
  (`crates/ono-cli/tests/completion.rs`) completes and runs names holding `;`, `|`, a newline, a
  quote and `$(…)` at a pseudo-terminal, and each names its file.
- A quoted directory is not descended into by the next Tab: the word under the cursor then starts
  inside the quotes. Typing on and completing again is the way in; it is a limit of the word
  boundary, never an injection.
- While a listing narrows as the user types, a quoted candidate no longer matches the unquoted
  word and leaves the listing; Tab asks again.

## Alternatives considered

- Backslash escapes — rejected: the expression mode keeps the backslash in the word, so the
  completed name would name a different file.
- Refusing to offer such names — rejected: they are real files a person may need to reach.
