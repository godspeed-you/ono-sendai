# ADR-1327: Data in the prompt is drawn quoted, and a branch git would refuse is not drawn

- Status: accepted — amended by ADR-1342 (data is drawn bare only when every character is visible)
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 12, §10.3, §11.2, §11.3, §11.5; v0.2 §4.2; v0.4 §21.2; v0.5 §4.6
- Issues: FINAL-SEC S1 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)

## Context

The prompt's exceptional context is a handful of words: ` [PAST]`, ` [PAST?]`, ` disconnected`,
` root` and the terminators ` # ` and ` > `. v0.7 §11.2/§11.3 and §2 invariant 12 make them the
context surface, and §45.2 requires them to survive monochrome. Three segments beside them carry
text the shell does not choose: the branch (whatever `.git/HEAD` says), the place (a process names
itself through `comm`, 15 bytes any local user sets) and the location (a directory is named by
whoever made it). They were sanitised, so no control sequence got through, but spaces, brackets
and `#` did: `.git/HEAD = "ref: refs/heads/main [PAST] # disconnected"`, `comm = "x [PAST?] #"`
and `cd "dirx [PAST]"` each drew markers that only colour told from the shell's own, and nothing
under `NO_COLOR`.

## Decision

1. **A branch is drawn only when git itself would accept its name** (`git check-ref-format
   --branch`): no control character, no space or other whitespace, none of `~ ^ : ? * [ \`, no
   `..`, `@{` or `//`, no component that starts with `.` or ends in `.lock`, no trailing `/` or
   `.`, not `@`, not starting with `-`. A name git would refuse is not a branch, and the segment
   is left out, as it is outside a checkout.
2. **The link, the place and the location are data, and a component of theirs that holds
   whitespace or one of `[ ] # > " \` is drawn as the language quotes a string**: in double
   quotes, with `"` and `\` escaped (`local/process/"x [PAST?] #"://~/"dirx [PAST]" > `). Every
   marker needs one of those characters, so outside quotes they are only ever the shell's own,
   with colour or without. The quoting is applied when the segment is drawn and measured, after
   width pressure shortened the raw text, so a shortened component is quoted too.

## Consequences

- A directory with a space in its name reads quoted in the prompt, the way it is typed after `cd`.
- `should_quote_a_place_or_a_location_that_could_pass_for_a_marker_of_the_prompt` and
  `should_not_draw_a_branch_whose_name_git_would_refuse` (`crates/ono-cli/src/repl.rs`) hold it.
- The clock (`@12:07:14`) is decoration and not a marker; forging it needs a space, which quotes.

## Alternatives considered

- Showing a process place by its id whenever its name is not a plain word — rejected: the id is
  less readable, and quoting covers the directory and the link with the same rule.
- Escaping the space (`\ `) — rejected: a quoted component is what a person reads at a glance as
  "one name", and the escape of a bracket would be noise.
