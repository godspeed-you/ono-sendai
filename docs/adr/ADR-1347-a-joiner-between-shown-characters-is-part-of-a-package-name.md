# ADR-1347: A joiner between shown characters is part of a package's name

- Status: accepted
- Date: 2026-12-03
- Spec refs: K11P §8.3, §13; spec §31.7; v0.7 §2 invariant 12
- Issues: DELTA-REV N3 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Amends: ADR-1326 (a package's name is a display name)

## Context

ADR-1326 made the manifest boundary refuse every invisible format character in a package's
display name, so that no name could hide text or pass for another. It listed ZWNJ (U+200C), ZWJ
(U+200D) and the variation selectors (U+FE00–U+FE0F) among them. Those three are not only a way to
hide: Persian, Urdu and many Indic words are spelled with a ZWNJ or a ZWJ between two letters, an
emoji sequence (👩‍💻) is joined by ZWJ, and VS16 asks for an emoji's colour presentation (☕️).
The delta review found such names refused, with no way for a package that carries one to install.

## Decision

A ZWNJ or ZWJ is accepted in a display name **between two shown characters** — neither
whitespace, a control character nor an invisible one — and a variation selector **right after a
shown character**. Anywhere else — alone, leading or trailing a word, beside a space, or next to
another joiner or selector — each is still refused as ADR-1326 says. Every other rule of ADR-1326
stands.

## Consequences

- `should_accept_a_joiner_or_a_variation_selector_that_joins_visible_characters_in_a_name`
  (`crates/ono-kuang-protocol/tests/manifest_validation.rs`) accepts a Persian name with ZWNJ, a
  Devanagari conjunct with ZWJ, an emoji ZWJ sequence and an emoji with VS16, and refuses eight
  misplaced joiners and selectors.
- A joiner between shown characters adds no row, no space and no hidden word: it changes how the
  two characters beside it are drawn. The dialogue still writes the name through the sanitiser,
  which keeps a ZWJ that joins a shown character and writes a ZWNJ as its `\u{200c}` escape; the
  name is accepted, and where the terminal cannot be trusted to draw it, it is shown escaped
  rather than hidden.
