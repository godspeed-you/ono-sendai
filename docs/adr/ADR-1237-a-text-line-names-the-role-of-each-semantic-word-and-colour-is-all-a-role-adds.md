# ADR-1237: A text line names the role of each semantic word, and colour is all a role adds

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariant 12, §7.1–§7.4, §9.2, §29.1, §29.4, §44.2; v0.2 §44
- Issues: #235
- Decided by: agent (autonomous)
- Builds on: ADR-1133 (a semantic role is a `ui.*` token), ADR-1158 (one host view tree; a
  domain view is drawn as a `Text` node), ADR-0558 (markers where a person reads without colour)

## Context

The v0.4–v0.6 domain views (`ono-change-render`, `ono-temporal-render`, `ono-spatial-render`) lay
out their own lines, and the sink drew them as a `Text` node of plain cells: a plan's `MODERATE`, a
`PARTIALLY_PROTECTED`, an unknown boundary and a correlation were all the ordinary foreground.
v0.7 §7.4 asks for semantic roles, §44.2 reserves emphasis for risk, unknown state,
historical/proposed context and the like, and §2 invariant 12 forbids colour being the only signal.
A `Cell` carried one token for its whole text, which is the right shape for a table cell and the
wrong one for a line in which one word is a risk class.

## Decision

1. **`ono_render::Cell::styled(segments)`** builds one line from `(text, token)` segments: the text
   is the segments joined, each sanitised on its own, and every segment whose token is not
   `ui.fg` is recorded as a *role* — a byte range of the sanitised text and its token. No second
   node type and no second tree: a `Text` node holds such cells (§7.3).
2. **A role adds colour and nothing else.** The renderer colours each range in its token where
   colour is allowed (`Theme::colour`) and writes the text unchanged everywhere else; it sets no
   marker beside the word, because the word is the meaning and a marker would move the columns the
   view laid out. A line without roles is drawn exactly as before, markers included.
3. **Cutting keeps roles honest.** `Cell::shortened_to(text)` takes a cut of the cell's own text (a
   prefix and perhaps the truncation marker): a role keeps the part of its word still shown, a role
   past the cut is dropped, and the marker plays none. `Cell::prefixed` moves the roles with an
   indent.
4. **Domain views name roles, never colours** (§7.4): each view decides which word plays which
   `ui.*` token from the record it draws (ADR-1238, ADR-1239) and returns cells; its existing
   `Vec<String>` entry point is the cells' text, so every earlier caller and test reads the same
   words.

## Consequences

- A domain view's colour can be checked by stripping it: the text with colour removed equals the
  plain, no-colour, pipe and file renderings, byte for byte.
- Tests: `crates/ono-render/tests/styled_text.rs`.

## Alternatives considered

- **Markers beside role words in a no-colour terminal.** Rejected: the words already say risk,
  partial and unknown; a marker would shift every column a plan view aligned.
- **A `Styled` node beside `Text`.** Rejected: a second text form in the one host tree (§7.3); the
  cell already is the unit a node draws.
- **Painting words by searching the line for them.** Rejected: a role must come from the field
  that produced the word, not from whatever text happens to match it (§1.5, §23.1).
