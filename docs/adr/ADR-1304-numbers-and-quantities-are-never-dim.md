# ADR-1304: Numbers and quantities are never dim

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §29.2, §44.2, §20.1
- Issues: dogfood finding DF-19 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1133, ADR-1141

## Context

Quantities (CPU, MEMORY) were painted `ui.value.unit` as dim grey (`2;38;5;244`); under sixteen
colours (`TERM=xterm` without `COLORTERM`) a number became bright black (`90`) and a quantity
`2;90` — the column the user sorted by was the faintest text on screen. §29.2 asks for sufficient
contrast; a number is what a reader came for.

## Decision

In the default theme `ui.value.number` is xterm 186 and `ui.value.unit` xterm 250, neither dim:
at 256 colours and above a light khaki and a light grey; at sixteen their nearest ANSI colour is
white (`37`), never the terminal's grey (`90`). Dim stays for metadata — `ui.dim`, table keys,
hints, an unknown — whose quietness is its meaning.

## Consequences

- `crates/ono-render/tests/rich_golden.rs::should_draw_numbers_and_quantities_in_a_readable_colour_at_every_depth`.

## Alternatives considered

- **Special-case the sixteen-colour mapping.** Rejected: a dim quantity is faint at 256 colours too.
