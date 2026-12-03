# ADR-1170: A setting nothing reads yet says it is reserved

- Status: accepted — superseded by ADR-1186 (in part: decision 3 for `render.progress` and `render.reduced_motion`, which are no longer reserved)
- Date: 2026-11-30
- Spec refs: v0.7 §9.4, §13, §18.3, §28.1, §28.2, §29.3
- Issues: #228
- Follows: ADR-1142 (a setting that silently does nothing is the failure to avoid)
- Decided by: agent (autonomous)

## Context

#228 put `render.density`, `render.progress`, `render.reduced_motion` and `completion.guidance`
into the settings catalogue, typed and layered, with descriptions of what each does ("`compact`
for fewer fields and tighter guidance", "progress is static rather than animated"). The
independent architecture review (F1-ARC S8) found that no production code reads any of them yet:
the profile carries them, but no view asks `density()`, `progress()` or `guidance()`, and the
descriptor's density hint has no setter. The generated reference promised effects that do not
exist. The views that will read them are #230 (the rich renderer), #232 (guidance) and #236
(progress and live views).

## Decision

1. The four settings stay in the catalogue — typed, refused when misspelt, layered, shown by
   `get config`, settable by flag or file — because their place in the precedence order is part
   of #228's contract and changing it later would be the breaking change.
2. Their descriptions say **"Reserved"** first and name what will read them, instead of describing
   an effect: the generated `docs/reference/configuration.md` is derived from those descriptions,
   so the reference no longer claims an effect that is not there.
3. The issue that wires a setting replaces "Reserved" with the effect in the same commit as the
   reader, and its test proves the effect.

## Consequences

- Unwired today: `render.density`, `render.progress`, `render.reduced_motion`,
  `completion.guidance` — for #230, #236, #230/#236 and #232.
- No test changes: the catalogue tests assert a description exists, not its words.

## Alternatives considered

- **Remove the settings until their readers exist.** The precedence and the typing #228 proved
  would have to be re-proved, and a configuration file written today would start failing later.
- **Wire them now.** Each belongs to a view that does not exist yet; wiring one into nothing is
  the pretence the review found.
