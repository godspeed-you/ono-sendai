# ADR-1149: One sanitisation boundary for every rendered untrusted value

- Status: accepted — amended by ADR-1169 (decision 2: when a joiner shows, and how long a flag's tags may run)
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariants 9, 20), §32.1, §32.2, §32.3, §33.6, §47 (Security row);
  v0.2 §49; v0.4.1 §6
- Issues: #229
- Canonical earlier contracts: `ono_render::sanitise` (ADR-0015 T1: controls become visible
  `\u{…}` escapes), ADR-0211 (lines are data, not newlines in a message)
- Decided by: agent (autonomous)

## Context

`ono_render::sanitise` escaped every `char::is_control` character, which covers C0 (ESC, BEL,
CR, BS, newline, tab), DEL and C1 (the one-byte CSI/OSC/ST). It did not cover the Unicode format
characters: bidirectional overrides and isolates reorder what is drawn (Trojan Source), and
zero-width characters make two different names look the same. Three other sanitisers existed —
`kuang_views::clean` (controls become blanks: invisible), `ono_editor::frame::display_char` (its own
copy of the spelling) and `ono_kuang_protocol::sanitize` (strips; leaves an OSC payload readable).
The audit listed seventeen render paths that bypass the boundary altogether (`render-path.md` §6.3).

## Decision

1. `ono_render::sanitise` (its own module now) is the one boundary between value text and the
   terminal, on the rich and the plain path alike. It replaces with its visible spelling
   `\u{<hex>}`: every C0 control **including newline and tab**, DEL, every C1 control, the bidi
   controls (U+061C, U+200E/F, U+202A–202E, U+2066–2069), every other Unicode `Cf` character
   (zero-width space and non-joiner, word joiner and invisible operators, U+FEFF, the soft hyphen,
   …) and the line and paragraph separators U+2028/2029. Meaning is preserved and copyable (§2
   invariant 20): a reader sees that a control was there, and which.
2. Two format characters are what they look like and are kept: a zero-width joiner *inside* an
   emoji sequence (UAX #29 keeps a following character in the cluster only then), and the tag
   characters of a subdivision flag (after U+1F3F4). A joiner that joins nothing is shown.
3. **Newlines are not an exception.** A value never decides where a line ends; a layout that
   legitimately breaks lines splits first and sanitises each line — the KUANG/11 `Text`
   component's paragraphs are the one such layout today. ESC is never passed, so no CSI, OSC
   (title, OSC 8 hyperlink, OSC 52 clipboard) or DCS can begin from a value: only
   renderer-generated sequences reach the terminal (§32.2), and ordinary rendering emits no
   clipboard sequence at all (§32.3).
4. The other sanitisers call it: `kuang_views::clean` *is* `sanitise` (a control is now shown, no
   longer blanked), and the editor shows typed and pasted text through it, by grapheme.
   `ono_kuang_protocol::sanitize` keeps stripping for text the protocol stores and bounds; where
   that text is shown it passes through `sanitise` again on the way out.
5. **Sanitisation happens at the presentation boundary only.** Values, pipelines, `to json`,
   `to yaml`, `to text` and every serialiser keep the original bytes: making a value safe is a
   property of drawing it, not of the value.

## Consequences

- A KUANG/11 view that sent a control character now shows `\u{1b}` where it showed a blank.
- Tests: `crates/ono-render/tests/sanitise.rs` (CSI, OSC incl. 52 and 8, bare ESC, C0, C1, DEL,
  bidi, zero-width; emoji, flags and RTL text untouched), the bypass tests of ADR-1150, and the
  fuzz target of ADR-1151.

## Alternatives considered

- Stripping controls (what `ono_kuang_protocol::sanitize` does) — loses meaning and hides that a
  value was hostile; v0.7 §2 invariant 20 wants it inspectable.
- Letting newlines through for multi-line values — a filename may contain one, and a forged table
  row is exactly the attack (ADR-0015 T1).
- Escaping every zero-width joiner — breaks every emoji family into three people and two codes.
