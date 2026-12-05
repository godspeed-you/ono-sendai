# ADR-1461: Large results keep v0.7's display preview in the Deck, and typeahead waits its turn

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §7.6, §9.6, §31.1, §31.4, §32.1, §40.1, §40.3; v0.7 §15.5, §15.6; ADR-1159, ADR-1455
- Decided by: agent (autonomous)

## Context

§7.6 asks the host to render large results viewport-aware with bounded caches and not to duplicate
a large collection merely to scroll; §40.1 and §40.3 measure typing and navigation beside a table of
at least 100,000 logical rows. At a terminal, v0.7 already bounds what a table draws:
`render.table.max_rows` (default 1,000) rows and a `showing N of M values` note that says the rest
were left out of the display only — the values are intact, retained under their `ResultRef`, and
reachable by explicit commands (ADR-1159).

The first vertical slice also refused a line submitted while a command ran, where every shell runs
typeahead after the running command.

## Decision

1. **The Deck draws a result through the same sink, with the same display preview.** The primary
   view holds the result's `ResultRef` and the shared values (`Arc`, no copy, §32.1) and the lines
   the v0.7 renderer drew for its first `render.table.max_rows` rows, with the v0.7 note under
   them. Moving the selection or scrolling slices those lines; nothing is formatted again per key
   (§31.4). Rows past the preview are reached as at the prompt — `@-1 | skip 5000 | take 50` — or by
   raising the setting. The Deck adds no second, Deck-only viewport over the values.
2. **Typeahead waits its turn.** A line submitted while a command runs is queued — one line, named
   in the status line — and submitted when the command ends; a second one is refused with a notice
   and stays in the draft. Ctrl-C still stops the running command.

## Consequences

- §40.1 and §40.3 are measured with a 100,000-value result mounted; the rendering they pay for is
  bounded by the preview, which is what the user sees.
- A user who wants to scroll through all rows of a huge result in the Deck raises
  `render.table.max_rows`; the cost then grows with the rows drawn, as it does at the prompt.

## Alternatives considered

- A Deck viewport that renders rows on demand from the values. Rejected for v0.8: it is a second
  layout path beside the v0.7 table renderer (§4.2, §19.5), and column widths computed from a window
  would move as one scrolls.
- Refusing typeahead. Rejected: unlike every shell, and it lost the user's Enter.
