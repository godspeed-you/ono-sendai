# ADR-1169: A joiner is shown unless it joins a picture, and invisible letters are shown

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariant 20), §32.1, §33.6
- Issues: #229
- Amends: ADR-1149 decision 2 (what "inside an emoji sequence" means for a joiner, and how long a
  flag's tags may run)
- Decided by: agent (autonomous)

## Context

ADR-1149 kept a zero-width joiner with "something after it" in the same grapheme cluster, reading
UAX #29 GB11 as the only rule that keeps a following character there. GB9 also keeps every
following Extend character and every further joiner, so `root` + ZWJ + U+FE0F drew as `root`, and
a run of joiners after any character was kept. The tag characters after a black flag were kept
however many there were — 400 000 invisible tags were reproduced (F1-SEC N2). The strengthened
`rendered-values` oracle of ADR-1151 found the joiner runs within a few thousand executions. The
review also named characters that are not `Cf` but draw nothing: the combining grapheme joiner
U+034F and the Hangul fillers U+115F, U+1160, U+3164 and U+FFA0.

## Decision

1. **A joiner is kept only where it joins a picture:** the character after it, inside its
   cluster, is drawn (at least one cell wide) and is not itself a format character or another
   joiner. A joiner before a variation selector, a mark or another joiner is shown as an escape.
2. **A subdivision flag carries at most seven tag characters** (the region, the subdivision and
   the cancel tag); a longer run after U+1F3F4 is shown, every tag of it.
3. **U+034F and the Hangul fillers are shown as escapes** like the format characters. The braille
   blank U+2800 stays: it is a real character for braille text, drawn one cell wide. Variation
   selectors stay: they belong to the character before them.
4. `\` is still not escaped (F1-SEC N1, the shown form's ambiguity): the renderer sanitises some
   text more than once on its way to the terminal (F1-ARC N1), and escaping the backslash would
   escape its own escapes a second time. That waits until a cell is sanitised exactly once.

## Consequences

- Proofs: `crates/ono-render/tests/sanitise.rs::should_show_a_joiner_that_joins_no_picture_and_an_endless_flag`,
  `crates/ono-render/tests/sanitise.rs::should_show_the_invisible_letters_a_name_can_hide_behind`,
  and the `rendered-values` fuzz target, whose oracle checks the same rule.

## Alternatives considered

- **Escape every joiner.** Family and profession emoji would show as codes; ADR-1149 rejected it.
- **A full Extended_Pictographic table.** The drawn width answers the same question for the
  characters that can follow a joiner inside a cluster, without a second Unicode table.
