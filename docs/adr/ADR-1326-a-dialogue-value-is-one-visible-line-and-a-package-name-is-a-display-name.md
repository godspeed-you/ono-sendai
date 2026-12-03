# ADR-1326: A dialogue value is one visible line, and a package's name is a display name

- Status: accepted — amended by ADR-1347 (a joiner between shown characters is part of a name)
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 12, §32.1; K11P §8.3, §13, §20; spec §31.7
- Issues: FINAL-SEC B1 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1164 (its "exactly one line" held for the bytes, not for the rows a person reads)

## Context

ADR-1164 made `report::say!` sanitise the composed line whole, so a newline a value carries is
shown as `\u{a}` and never starts a line of its own. The final security review found that a value
can still start a *visual* row: padded with spaces to the terminal's width, it soft-wraps, and its
next words stand in the first column of a row of their own. A package's name padded so read
`Publisher trust: system-trusted` and `Signature: valid` above the real trust facts of the install
dialogue, and a program argument a plugin passes to `process.exec` forged rows of the
just-in-time consent prompt. The proofs of ADR-1164 used `\n` only and could not see it.

## Decision

1. **The manifest boundary refuses a name that is not a display name.** `package.name` is at
   most 64 characters, words separated by single spaces, with no other whitespace, no control
   character and no invisible format character (zero-width, bidirectional, variation selector,
   tag, Hangul filler). `package.version` holds only semantic-version identifier characters
   (`[0-9A-Za-z.+-]`) after its numeric core. The refusal is `package.invalid` and does not repeat
   the refused text.
2. **Every untrusted value a dialogue interpolates is one visible line** (`report::one_line`):
   sanitised, and every run of whitespace one space — the name, the publisher, a catalog's and a
   system package's names, the isolation statement, a permission's title, purpose and scope (a
   path may hold spaces), a delta's detail, and a program and its arguments.
3. **A dialogue line is no wider than the terminal.** At a terminal `say!` cuts the composed line
   to the line editor's width with the visible cut marker (`...`), so no value — trusted, collapsed
   or not — can wrap onto a row of its own. Off a terminal nothing wraps, and the line is kept
   whole for the log that reads it.

## Consequences

- A manifest whose name ADR-1164's proof used — `users\n\nPublisher trust: …` — no longer
  installs; that proof now carries its newline in a scope path, the free text the dialogue still
  shows. `should_refuse_a_package_name_that_is_not_one_short_display_line` and
  `should_refuse_a_version_whose_suffix_is_not_made_of_semantic_version_identifiers`
  (`crates/ono-kuang-protocol/tests/manifest_validation.rs`) hold the boundary;
  `should_keep_a_padded_scope_path_of_the_install_dialogue_on_one_row_at_every_width` and
  `should_keep_a_padded_argument_of_the_consent_prompt_on_one_row_at_every_width`
  (`crates/ono-cli/tests/permissions.rs`) replay the PTY bytes on a screen model at 60, 100 and
  140 columns.
- A dialogue line longer than the terminal loses its tail behind `...`; `details` shows the
  exact record.
- An installed package from an earlier release whose name breaks the rule no longer loads; no
  shipped or catalogued package does.

## Alternatives considered

- Collapsing whitespace in the whole composed line — rejected: the dialogue's own format strings
  align with double spaces (`[o] once  [s] this session`).
- Laying the dialogue out with `Layout` — rejected for the size of the change; the cut is the
  invariant that matters, and it holds for every line.
