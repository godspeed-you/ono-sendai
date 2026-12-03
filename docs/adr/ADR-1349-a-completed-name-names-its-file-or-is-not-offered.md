# ADR-1349: A completed name names its file, or is not offered

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §12.3, §13, §32.1; v0.4.1 §36.2; v0.2 §15.1
- Issues: DELTA-REV N4 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Amends: ADR-1329 (a completed name is inserted as the language quotes it)

## Context

The delta review found three edges of ADR-1329's completed names:

- **A name that is not UTF-8** was read lossily, so `bad\xffname` was offered as `"bad�name"`,
  which names no file, or a different file if one is called that. A string of the language is
  UTF-8 text, and no escape of it writes a byte that is not: `\x..` and `\u{…}` write characters.
- **A file named `~`** completed to a bare `~`, which `cd` reads as the home directory.
- **The listing order**: candidates were sorted by the text they insert, so every quoted name
  (`"b c"`) came before every bare one.

## Decision

1. A name that is not UTF-8 is **not offered**, and the answer says it is not every name there is:
   `--complete` reads `complete: false`, the listing ends with the partial-set marker of v0.4.1
   §36.2, and the guidance region states the fact — `paths: a name here is not UTF-8: the language
   cannot write it, so it is not offered`.
2. A name **beginning with `~`** is quoted (`"~"`), so it names the file rather than the home
   directory.
3. Candidates are **sorted by the name**: the text without the quote it opens with, then the whole
   text among equals (which keeps equal texts together for the de-duplication after it).

## Consequences

- `should_offer_a_name_as_it_names_its_file_and_list_names_in_their_order`
  (`crates/ono-cli/tests/complete_surface.rs`) completes in a directory holding `alpha`, `b c`,
  `delta`, `~` and `bad\xffname` (made on a tmpfs: a `utf8only` dataset refuses such a name) and
  reads `alpha`, `"b c"`, `delta`, `"~"`, with the set marked incomplete.
- A file whose name is not UTF-8 is reached with a glob or a program, as before; the shell no
  longer offers a candidate that would name something else.
- The core binary stays at 7,998,016 bytes.

## Alternatives considered

- Inserting an escape that reads back to the same bytes — not possible: the language has none.
