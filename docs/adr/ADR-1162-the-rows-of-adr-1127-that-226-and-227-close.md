# ADR-1162: The rows of ADR-1127's crosswalk and inventory that #226 and #227 close

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §48.1, §48.2, §48.3; v0.7 §3.1–§3.3, §6, §7, §8, §14.3, §15.5
- Issues: #226, #227
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1156 … ADR-1161

## Context

ADR-1127 routes crosswalk rows and inventory rows to #226 and #227 and asks each increment to say
which it closed. This record is that statement for both issues, so a reviewer of #228 … #237 finds
what is left without re-reading eight commits.

## Decision

**Crosswalk rows.**

| Row | Now | By |
|---|---|---|
| renderer hints — three tables beside the schema contract | closed: the sink's schema-id switch, `declared_label`'s arms and `outcome_token` are schema keys (`default_view.view`, `default_view.label`, field `roles`), read through `ono_value::presentation_of` | ADR-1157, ADR-1156 |
| `PresentationDescriptor` | complete: `ono_render::PresentationDescriptor` | ADR-1156 |
| host view tree | partial: `ono_render::Node`; ordinary output and the sink's families draw through it; the KUANG/11 parse into it is #237's | ADR-1158 |
| constrained view tree | partial, for the plugin half only (#237) | ADR-1158 |
| null / unknown spelling | complete for the renderer and the domain views (`NULL_TEXT`, `UNKNOWN_TEXT`); the lens's `""` is #237's | ADR-1160 |
| row / preview limit | complete: a display preview with a display-only note; pipes and files get every value | ADR-1159 |
| theme tokens and semantic roles | the mapping is #226's and done (`annotation_token`, field `roles`, three gap tokens); drawing is #230's | ADR-1156, ADR-1133 |

**Inventory rows.**

- Part b: `ono-recovery-zfs/src/render.rs` removed (ADR-1161); `builtin.rs` help pages and
  `print_safely`, and `context.rs`'s `linked …` report, go through the sink as text nodes; the sink
  itself is consolidated on the descriptor. Still open and routed as ADR-1127 says:
  `change/lifecycle.rs` and `change/recovery.rs` recovery blocks at a fixed width (#228 for the
  width).
- Part c: `ono-spatial-query/src/resolve.rs` and `ono-recovery-zfs/src/render.rs` closed; every
  other site legitimised and routed by ADR-1161, held closed by
  `xtask/tests/presentation_evidence.rs::should_find_no_ad_hoc_column_layout_outside_the_renderer`.
  `ono-cli/src/change/render.rs`'s own `fit` carries no padded column and is #229's helper to
  replace.
- Part d (null spellings): closed by ADR-1160; `—`, `-` and `<type>` are not null spellings.
- Part f: "table layouter" — the one layouter is `ono_render::Layout` behind `Node::Table`; the
  domain families keep theirs as renderers (ADR-1161). "Tree drawer" — `Node::Tree` is the one
  tree; `value.rs`'s hierarchy draws a `Table` node whose rows keep their values; the spatial map
  and the lens trees are #236's and #237's.
- Part g: "the row-limit note truncates redirected files" closed (ADR-1159); "domain views never
  receive the theme" — they are now painted through the host tree with the session theme, and
  carrying semantic colour inside them is #230's.

## Consequences

- #230 starts from `Node` and the descriptor's importance; #235 from the annotations the descriptor
  carries; #237 from `Node` and `CONTRACT_COMPONENTS`.

## Alternatives considered

- **Editing ADR-1127's tables.** Rejected: ADR-1127 asks for exactly this — corrections and closures
  in the closing increment's record, the inventory itself left as the audit found it.
