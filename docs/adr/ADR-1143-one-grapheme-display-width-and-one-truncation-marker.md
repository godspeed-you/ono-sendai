# ADR-1143: One grapheme and display-width implementation, one visible truncation marker

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §10.6, §15.3, §20.3, §45.5; v0.2 §13.3
- Issues: #228
- Canonical earlier contracts: `ono_render::Layout`'s `...` marker (v0.2 §13.3), ADR-0073
- Follows: PHASE-A D2 (ADR-1127 crosswalk)
- Decided by: agent (autonomous)

## Context

The audit (`render-path.md` §9) found about eight width/fit implementations: `ono-render`'s
`shorten` (display width, `...`), `ono-change-render::fit` (display width, `...`),
`ono-spatial-render::fit`/`clip` and `ono-temporal-render::fit` (characters, **no marker**),
`ono-temporal-render::pad` and `kuang_views::fit` (characters, `…`), `change/render.rs::fit` and
`timeline_view::clip` (characters, no marker), and the editor's own per-scalar width. None
segmented grapheme clusters, so a combining accent or an emoji sequence was measured per scalar,
and three renderers truncated invisibly, against §15.3. The parse-diagnostic caret counted
characters, against §10.6.

## Decision

1. `ono-render` owns the one implementation: `graphemes`, `grapheme_width`, `display_width`,
   `truncate`, `truncate_start` (keeps the end, for paths), `pad` and `fit`. The unit is the
   extended grapheme cluster (UAX #29) and a cluster's width is `unicode-width`'s width of the
   cluster, so `e` + U+0301 is one cell, a ZWJ family and a flag are two, `❤️` (VS16) is two.
2. **East Asian ambiguous characters are one cell** — what a terminal outside a CJK locale draws.
   Where the Unicode capability is low, §45.5's answer is the ASCII fallback (`render.unicode`,
   ADR-1141), not a wider guess.
3. **One marker: `...`** (`TRUNCATION_MARKER`), ASCII-safe, one cell per dot. Where not even the
   marker fits, as much of it as fits is shown: a cut value is never drawn as though whole. `…`
   (U+2026) is retired everywhere it marked a cut.
4. Every renderer uses it: the table and tree layouts, the domain renderers (change, spatial,
   temporal), the KUANG/11 view renderer, the change resolution block, the timeline overlay, the
   editor's frame, prompt and caret, and the diagnostic caret.
5. `unicode-segmentation` becomes a direct dependency of `ono-render` (the workspace pins `1.13`).
   It was already in the graph through `convert_case`, is MIT OR Apache-2.0 (allowed by
   `deny.toml`), and has no dependencies of its own.

## Consequences

- Renderer snapshots that cut a line now show `...` (spatial `widths.rs` at 40 columns).
- Tests: `crates/ono-render/tests/display_width.rs` (ASCII, accented Latin, CJK, combining marks,
  emoji and ZWJ sequences, ambiguous width; truncation never overruns or splits),
  `crates/ono-editor/tests/graphemes_and_paste.rs` (caret), `crates/ono-cli/tests/diagnostic_width.rs`,
  and the marker tests of each domain renderer.

## Alternatives considered

- Measuring ambiguous characters as two — wrong on every non-CJK terminal, which is most of them.
- `…` as the marker — not ASCII-safe; one width table may call it ambiguous.
- Writing a grapheme segmenter — UAX #29 is large; the crate is already in the graph.
