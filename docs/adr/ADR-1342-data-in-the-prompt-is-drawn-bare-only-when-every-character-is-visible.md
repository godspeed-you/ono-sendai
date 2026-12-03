# ADR-1342: Data in the prompt is drawn bare only when every character of it is visible

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 12, §10.3, §11.2, §11.3, §11.5, §45.2; v0.2 §4.2
- Issues: DELTA-REV SF1 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Amends: ADR-1327 (its trigger for quoting was a list of characters; it is now the complement
  of a list of visible ones, and the branch is quoted rather than only refused)

## Context

ADR-1327 quoted a component of the link, the place or the location when it held whitespace or
one of `[ ] # > " \`, and drew a branch only when git would accept its name. Every marker of the
prompt — ` [PAST]`, ` [PAST?]`, ` disconnected`, ` root`, ` +N`, ` # `, ` > ` — stands after a
blank, and "whitespace" was taken to be every blank. It is not: U+2800 BRAILLE PATTERN BLANK draws
as an empty cell, is not whitespace, survives the sanitiser, and git accepts it in a branch name.
`.git/HEAD = ref: refs/heads/main⠀#⠀disconnected`, `cd 'x⠀disconnected'` and a process named
`⠀disconnected` each drew markers no colour told from the shell's own. A list of the characters
that draw blank cannot be finished: fonts disagree, and Unicode adds to it.

## Decision

1. **Data is drawn bare only when every character of it is visible**: a printable ASCII
   character, a letter or digit of any script (`char::is_alphanumeric`) other than the fillers
   that draw nothing (U+115F, U+1160, U+17B4, U+17B5, U+3164, U+FFA0), or the `…` width pressure
   writes. Anything else — every space, every blank that is not a space, every format, joiner and
   variation character, every symbol and punctuation mark outside ASCII — puts the component in
   double quotes, as the language writes a string, with `"` and `\` escaped. This is the rule
   for the link, the place, the location and, newly, the branch.
2. ADR-1327's own triggers stay: a component of the link, the place or the location holding
   `[ ] # > " \` is quoted too. A branch keeps `#`, which people use for issue numbers and which
   git accepts, and is quoted for `"`; git's own rule still decides whether it is drawn at all.

The guarantee is structural rather than a blacklist: a marker needs a blank before it, and bare
data cannot hold a character that draws as one; inside quotes nothing is read as a marker.

## Consequences

- `should_quote_data_that_holds_a_character_drawn_blank_before_a_marker_of_the_prompt`
  (`crates/ono-cli/src/repl.rs`) draws every marker after U+2800, U+3164, U+115F, U+1160, U+FFA0,
  U+2000, U+2005, U+200A, U+205F, U+00A0, U+180E, U+3000, U+200B and U+17B5, in the link, the place,
  the location and the branch, and finds each only inside quotes; plain names, letters of other
  scripts and `feature/v0.7-fix#12` stay bare.
- A directory whose name holds an emoji, a combining accent written as its own character, or a
  symbol outside ASCII is drawn quoted, as it would be typed after `cd`. It reads as one name; the
  quotes are the price of a rule that needs no list of blanks.

## Alternatives considered

- Adding U+2800 and its relatives to the quoting list — rejected: the reviewer found the one the
  list missed, and the next font finds the next.
- Refusing such a branch rather than quoting it — rejected: the quoted branch is still the truth
  about the checkout, and the same rule then serves every data segment.
