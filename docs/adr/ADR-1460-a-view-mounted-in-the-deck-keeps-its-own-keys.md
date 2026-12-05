# ADR-1460: A full-screen view mounted in the Deck keeps its own keys, Esc included

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §10.5, §10.6, §21.2, §21.3, §39.7; ADR-1456
- Decided by: agent (autonomous)

## Context

ADR-1456 made Esc in a primary or auxiliary view the way back to the command line. A full-screen
view mounted in the primary slot — the map, the timeline, a KUANG/11 view — has keys of its own,
and Esc (with Ctrl-C) is how the map and the timeline close. Taking Esc from them inside the Deck
would make the same view behave differently inside and outside it, which §39.7 asks the tests to
rule out ("identical spatial semantics").

## Decision

While a full-screen view is mounted in the primary slot and has the focus, every key goes to it,
Esc and Ctrl-C included, except the host's reserved recovery keys: **Ctrl-G** returns to the command
line, **F6/Alt-O** moves the focus, F10/Alt-Q leaves the Deck, Ctrl-L redraws. The status line says
so while a view is mounted. For the Deck's own result views (tables, text) ADR-1456 stands: Esc goes
back to the command line. This amends ADR-1456's row for Esc; nothing else of it changes.

## Consequences

- §10.5's escape hatch is Ctrl-G everywhere, which no view can take (dispatch step 1).
- The map closes with Esc inside the Deck as outside, and the primary slot shows what it showed
  before the map opened.

## Alternatives considered

- Esc always the host's. Rejected: §39.7.
