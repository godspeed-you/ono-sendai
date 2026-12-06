# ADR-1477: A live table's columns keep their widths while it scrolls

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §7.10, §17.5, §17.6, §22.3, §29.8; ADR-1474
- Decided by: agent (autonomous)

## Context

ADR-1474 formats only the rows a frame shows (§7.10). The table renderer sizes each column to the
rows it is given, so a column jumped as soon as the row that made it wide scrolled away — the
jitter §17.5 calls especially distracting in live tables. The renderer has no fixed-width mode, and
it belongs to the core build (#343), so v0.9 does not add one.

## Decision

The binding keeps, for each field of the rows, the identity of the row whose value was widest among
those drawn — at most sixteen identities, current values only, no earlier version of any row — and
draws those rows with the rows shown, then leaves their lines out. The columns therefore keep the
widths the widest rows need; they grow when a wider value appears, follow a widest value that
shrinks or leaves, and start afresh when the terminal's width changes. Numeric alignment stays the
renderer's (§17.6). What a frame formats is the rows it shows and at most sixteen more, whatever the
table's size (§29.8).

## Consequences

- `deck::binding`'s `should_keep_column_widths_while_values_change` (RED: the CPU column moved from
  offset 36 to 14 when the long-named row scrolled away) and the 100,000-row test, whose bound
  counts the samples.

## Alternatives considered

- A fixed-width mode in the renderer. Rejected for v0.9: a core-build change for a SHOULD.
- Keep the longest values seen. Rejected: retained earlier versions of rows (§17.1, §22.3).
