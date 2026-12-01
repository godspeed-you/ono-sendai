# ADR-1179: The rows of ADR-1127's crosswalk and inventory that #230 and #237 close

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §48.1, §48.5; v0.7 §7, §9, §15.3, §35
- Issues: #230, #237
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1162, ADR-1198; ADR-1171 … ADR-1178

## Context

ADR-1127 routes crosswalk rows, inventory rows and defects to #230 and #237. Each is closed by the
increment that delivers it, or said here to stay open and why, as ADR-1162 did for #226 and #227.

## Decision

| ADR-1127 row | Was | Now | Proof |
|---|---|---|---|
| crosswalk: constrained view tree — the plugin half | partial: package JSON interpreted by string match in `kuang_views.rs` | **one tree**: `kuang_views::node` parses into `ono_render::Node`; `Layout::frame` draws it (ADR-1174) | `crates/ono-cli/tests/kuang_views.rs::should_render_the_example_lens_in_every_profile` |
| crosswalk: sanitiser — the plugin path | partial | **closed**: every package string becomes a cell, column or node text and passes `ono_render::sanitise`; `ono_kuang_protocol::sanitize` stores only (ADR-1178) | `crates/ono-cli/tests/kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised` |
| crosswalk: theme tokens — drawing the roles | partial | **closed for #230**: the rich projection paints through `ui.*` tokens and adds no emphasis of its own (ADR-1171 decision 5); annotated fields in their tokens are #235's | `crates/ono-render/tests/rich_golden.rs::should_emphasise_only_what_section_44_reserves_emphasis_for` |
| crosswalk: selection | complete (semantics) | **unchanged**, as routed: `view` and the picker are not touched | `crates/ono-cli/tests/view.rs`, case `524-selection-is-unchanged` |
| crosswalk: line editor — defects | routed in part | the resize defect below | — |
| part d A7: `kuang_views.rs` paints with `Presentation::Terminal`, fits painted text | defect | **closed**: the profile's presentation and colour depth; fitting happens before painting, in the renderer (ADR-1174) | `crates/ono-cli/tests/kuang_views.rs::should_render_the_example_lens_in_every_profile` |
| part d: full-screen frames by `kuang_views.rs` | open (#237's half) | **closed**: frames are `Layout::frame` output | as above |
| part d: plugin ids in load summaries (`plugins.rs`), install and consent dialogue (S9, S15) | #229 with #237 confirming | **confirmed**: those lines pass the boundary (ADR-1164); nothing in #237 adds a path | `xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser` |
| part e S6: table headers from plugin JSON keys | high | **closed**: headers are `Column::new`, sanitised before measuring | `crates/ono-cli/tests/kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised` |
| part f: `kuang_views` own `fit`/`pad`/`wrap`, Unicode-only glyphs | duplicate | **removed**: the renderer's width and marker; ASCII spellings where Unicode is not allowed | `crates/ono-cli/tests/kuang_views.rs::should_draw_a_timeline_spell_null_and_fall_back_to_ascii` |
| part f: null spelled `""` in the lens | duplicate spelling | **closed**: `null`, painted `ui.value.null` (ADR-1160) | as above |
| part f: invisible truncation in the spatial and temporal renderers (§15.3) | #230 | **closed by #229**: they cut through `ono_render::truncate` with `...` (ADR-1143); #230 adds the rich table's | `crates/ono-render/tests/rich_golden.rs::should_mark_every_truncated_value` |
| part g: `Renderer::at` (relative timestamps) has no production caller | #230 decides | **decided: kept, unused by the rich projection.** Committed scrollback must stay true as time passes (§9.6): "3 minutes ago" in yesterday's scrollback is false, an absolute time is not | — |
| part g: the line editor discards resize events (suspected) | #230 | **not reproduced at the shell's surface**: a burst of resizes leaves committed output and the next prompt intact, and the next result is laid out at the new width; the editor's own wrapping is `ono-editor`'s, worked on by #231/#232 in parallel, and not changed here | `crates/ono-cli/tests/presentation_pty.rs::should_keep_committed_output_and_the_prompt_across_a_resize` |
| part g: domain views never receive the theme or the presentation | #226, #230 | **open**: the spatial, change and temporal renderers still draw uncoloured lines through a `Text` node; colouring them is a change to each domain renderer's API and is left to the domain issues (#235 for the change and temporal state it emphasises) | — |
| part g: a `Timeline` component renders nothing | defect | **closed**: it draws its instants and events, a mark between them in the rich projection | `crates/ono-cli/tests/kuang_views.rs::should_draw_a_timeline_spell_null_and_fall_back_to_ascii` |

## Consequences

- ADR-1127's table is not edited (accepted ADRs are history); this record is where a reader finds
  the rows' state after #230 and #237.

## Alternatives considered

- **Edit ADR-1127's rows in place.** Rejected: AGENTS.md §8 never rewrites an accepted ADR.
