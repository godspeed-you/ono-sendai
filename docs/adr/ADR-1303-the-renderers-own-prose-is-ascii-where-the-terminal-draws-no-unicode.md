# ADR-1303: The renderer's own prose is ASCII where the terminal draws no Unicode

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §29.4, §46.6, §45.5
- Issues: dogfood finding DF-18 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0166, ADR-1141, ADR-1171 decision 4

## Context

At `TERM=dumb` or `LANG=C` (`unicode false`) the startup horizon and `look` printed `274 more
neighbours not shown — `near` lists them` and `unknown — still being read`: the place view wrote
an em dash of its own whatever the profile said. Plan text read `§34:` — that string is data, the
reason a recovery builder recorded, and stays the value's.

## Decision

The place view takes the map's `Charset` (`ono_spatial_render::place_view_cells_in`): the dash it
writes between a word and its detail — the hidden-neighbour disclosure, an exit's state and detail,
a landmark's reason and evidence, a tombstone — is `-` where the profile draws no Unicode and `—`
where it does. Text that comes from a value is the value's and is not transliterated.

## Consequences

- `crates/ono-spatial-render/tests/place_view.rs::should_spell_its_own_prose_in_ascii_where_the_terminal_draws_no_unicode`.

## Alternatives considered

- **Transliterate every line at an ASCII terminal.** Rejected: a file or process name is data, and
  rewriting it would show a name that does not exist.
