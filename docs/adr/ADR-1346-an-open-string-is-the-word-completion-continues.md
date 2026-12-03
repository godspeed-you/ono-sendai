# ADR-1346: An open string is the word completion continues

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §12.3, §32.1; v0.2 §15.1; `docs/contracts/grammar.ebnf` (`string`)
- Issues: DELTA-REV SF5 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Amends: ADR-1329 (a completed name is inserted as the language quotes it)

## Context

ADR-1329 inserts a name that is not a bare word as a double-quoted string, and said that a quoted
directory is not descended into, and that "typing on and completing again is the way in". The
delta review showed that this was false, and that the limit was wider:

- before `dup one.txt` and `dup two.txt`, `get file du<Tab>` inserts their common prefix `"dup `,
  which is an open string; Tab after it completed nothing (`--complete 'get file "dup'` answered
  `[]`), and Enter left the editor in continuation;
- a string the person opened themselves disabled completion, and in `get file "zz;` the `;`
  inside it was read as the end of a statement, so verbs were offered.

Shared prefixes with spaces are ordinary (`Screenshot from …`, `Copy of …`), so the dead end was
an everyday one.

## Decision

1. **An open string is the word being completed.** When the line before the cursor ends inside a
   string — the language's own lexer says so, so a `;` inside it is text — the word starts at the
   string's quote, and the text completed is what the string holds so far. A double-quoted string
   whose text holds a backslash or a `$` is not completed this way: an escape or an interpolation
   is the person's to finish, and reading one back would need a second decoder of strings in the
   size-bounded core build (ADR-0912).
2. **What may stand there is what may stand where the string begins**: the registries are asked
   whether a path can stand before the quote, and paths are offered. A verb, a target or a field
   is not text a string holds; a provider's value is offered bare or quoted at the start of a word
   as before (ADR-1329), and not inside a string the person opened.
3. **Every candidate keeps the person's quote**: a raw string (`'…'`) where the name can be one —
   no `'`, nothing the sanitiser escapes — and a double-quoted string otherwise, escaped as
   ADR-1329 says.
4. **A directory leaves its quote open**, whether the word was quoted or the name needed quoting:
   `"My Documents/` is not a whole name yet, and the next Tab goes on inside it. A file closes its
   quote. A common prefix that is an open string is therefore a place completion continues from,
   not a dead end.

## Consequences

- `should_complete_a_word_that_opens_a_string_inside_the_string`
  (`crates/ono-cli/tests/complete_surface.rs`) holds the answers — narrowing inside the string, the
  raw string, the `;` that is text, the open directory and the descent into it — and
  `should_complete_on_inside_a_common_prefix_that_opened_a_string`
  (`crates/ono-cli/tests/completion.rs`) types `get file du<Tab>o<Tab>` and
  `get file My<Tab><Tab>` at a pseudo-terminal and runs each line.
- A line ending in a quoted directory's open string is incomplete, as in bash: Enter waits for the
  closing quote. The listing shows the open quote, so it says what Tab inserts.

## Alternatives considered

- Never inserting a common prefix that is an open string — rejected: the prefix is real progress,
  and with the string completable it is a step, not a trap.
- Closing a directory's quote and recognising a closed string before the cursor as the word —
  rejected: `"My Documents/"` followed by more text is two words to the language, so the closed
  form cannot be continued by typing.
