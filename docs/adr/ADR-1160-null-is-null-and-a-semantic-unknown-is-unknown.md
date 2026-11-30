# ADR-1160: A null value reads `null`, a semantic unknown reads `unknown`, and nothing else

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 11, §8.1, §14.3, §14.4; v0.2 §10.5, §35.3; v0.5 §8.6; v0.6 §8.1,
  §19.2
- Issues: #227 (#235 and #237 adopt it)
- Decided by: agent (autonomous)
- Builds on: ADR-1133 (`ui.unknown` is distinct from `ui.value.null`)

## Context

v0.7 §14.3: "`null` MUST render distinctly from zero, empty string and false … An unknown or
unobserved semantic state MAY use a distinct marker, but the spelling MUST be documented and
consistent." ADR-1127 part d found six spellings: `null` (`ono-render`), `unknown`
(`ono-temporal-render/src/lib.rs`, `ono-change-render/src/assets.rs`, `ono-cli/src/change/render.rs`),
`""` (`ono-cli/src/kuang_views.rs`), `—` (`ono-spatial-render/src/view.rs`), `-`
(`ono-protocol/src/audit.rs`) and `<type>` (`ono-cli/src/report.rs`). The canonical earlier
contract is v0.2 §10.5: unknown is `null`, never fabricated or zero.

Two different things were being spelled. A `null` *value* is the absence of a value in data — a
cell, a record field, a list item. A semantic *unknown* is a renderer stating that a state could not
be established — a v0.5 view saying a field's prior value was not recorded, a v0.6 view saying a
plan's risk could not be classified — and v0.6's contracts already spell that state `unknown` as an
enum value (`risk`, `protection_level`, `confidence`).

## Decision

1. **Two spellings, each one way:** `ono_render::NULL_TEXT` = `null` is how a null value reads
   wherever data is drawn, painted `ui.value.null`; `ono_render::UNKNOWN_TEXT` = `unknown` is the one
   documented marker of a semantic unknown, painted `ui.unknown` (marker `?` where there is no
   colour, ADR-1133). They never stand for each other.
2. **The domain views say `unknown` from the one constant.** `ono-change-render`'s `UNKNOWN` and the
   null branch of `ono-temporal-render`'s `value_text` (a field whose value at a past instant was not
   recorded — v0.5's unobserved, not a value) read `ono_render::UNKNOWN_TEXT`.
3. **The other rows of part d are not null spellings**, and stay as they are: `—` in the spatial key
   bar is "no key is bound to this action"; `-` is an absent field of the audit *log line* format
   (#229's S13); `<type>` names a type in a diagnostic (#234); `""` in the KUANG/11 lens is #237's,
   which adopts this record when it parses lenses into the host tree.
4. **Documented for users** in `docs/guides/output.md`.

## Consequences

- A golden test fixes that `null`, `0`, `""` and `false` read four different ways, and that the two
  constants differ: `crates/ono-render/tests/plain_golden.rs::should_spell_null_and_unknown_one_way_each`.
- #235 renders risk, protection and proposed state with `UNKNOWN_TEXT` where a class is unknown;
  #230 paints `ui.unknown`.

## Alternatives considered

- **`?` or `—` as the unknown marker.** Rejected: neither is readable aloud, `—` is not ASCII, and
  v0.6's contracts already chose the word.
- **Spell a null value `unknown` everywhere.** Rejected: v0.2 §10.5 and §14.3's suggested spelling
  are `null`, and scripts that compare rendered output already read it.
