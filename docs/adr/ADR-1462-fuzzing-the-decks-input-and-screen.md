# ADR-1462: The Deck's fuzz target covers the key mapping Ono owns and the host's screen

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §41.5, §18.6, §19.5, §30.1, §33.4; v0.7 §33.6; v0.4.1 §41.2; ADR-0313, ADR-1151, ADR-1452
- Decided by: agent (autonomous)

## Context

v0.8 §41.5: "Terminal input decoding and untrusted text sanitization SHOULD be fuzzed."

The bytes a terminal sends become key events inside `crossterm`, whose escape-sequence parser is
private to that crate: Ono cannot hand it bytes without a terminal, and does not reimplement it.
What Ono owns after it is the mapping from a reported key to the editor's `KeyPress`
(`ono_editor::key_press`, which every key of the Deck passes through) and the Deck's key table on
top of it. Untrusted text reaches the terminal through v0.7's sanitiser, which the
`rendered-values` target already fuzzes (ADR-1151), and then through the Deck's own screen
(`ono_view_host::fit`, `Screen`), which places text in cells, cuts it at segment edges, diffs rows
and writes them.

## Decision

1. One target, `deck-input`, registered like every other: `TARGETS`, the area and §41.2 lists of
   `fuzz/tests/corpus.rs`, a `[[bin]]` in the coverage-guided crate, the nightly matrix, and a seed
   corpus from `fuzz/corpus/generate.py`. The gate runs 400 iterations of it.
2. Its first 48 bytes spell up to eight key events — every `crossterm` key code Ono maps or
   ignores, any character, any function number, any modifier set, press, repeat and release — and
   hold `key_press` to its promises: a release is no press, a character arrives as typed (a
   Ctrl/Alt chord folded to lower case), and nothing inserts a control character into a draft.
3. The rest chooses a screen size and untrusted text pieces. Each piece is fitted at several
   widths; all are placed on a screen at columns and rows the bytes choose, flushed, resized,
   placed again, invalidated and flushed again. Every row must be exactly its width in the one
   width function, with no control character and no escape but a complete SGR sequence; every
   byte flushed must be either row text or one of the host's own sequences (cursor position,
   clear, cursor visibility, synchronised update, SGR).
4. The byte-level escape-sequence decoder stays `crossterm`'s and is not fuzzed by Ono; the PTY
   suites drive it with real terminal input (`deck_focus.rs`, `deck_security.rs`, cases 614 and
   622).

## Consequences

- The first runs found a real defect in the Deck's screen, fixed with regression tests in
  `crates/ono-view-host/tests/screen.rs`: text measured before its control characters were
  dropped could join into a narrower character afterwards (`👨`, controls, a zero-width joiner,
  `👩`), and two lines side by side could join at their seam, leaving a row short and shifting
  the side view's border.
- A finding is replayed from `fuzz/artifacts/deck-input/` by the corpus test, as for every target.

## Alternatives considered

- Vendoring or reimplementing a terminal input parser to fuzz it. Rejected: a second parser beside
  the one the shell uses would be fuzzed instead of the one that runs.
- Fuzzing the Deck's key table in `ono-cli`. Rejected: the fuzz crate would depend on the whole
  shell for a `match`; its keys are covered by `deck/keys.rs`'s unit tests and the PTY suites.
