# ADR-1161: No provider lays out text; the layout sites that remain are renderers', and routed

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §5.2, §5.4, §6.3, §7.3, §48.2, §50; v0.2 §5 ("providers MUST not format human
  tables themselves"), §13.1; v0.6 §13.4, §13.8, §40.2
- Issues: #226 (closes ADR-1127 appendix part c for the provider class)
- Decided by: agent (autonomous)
- Builds on: ADR-1127 (the inventory), ADR-1131, ADR-1158

## Context

§48.2's exit criterion for Phase B: "providers no longer need ad hoc table-layout policy for native
values". ADR-1127 appendix part c lists fourteen ad hoc layout sites in five classes. Two are in a
provider or library crate (class P): `ono-recovery-zfs/src/render.rs`, a human text renderer inside
the ZFS recovery provider (§13.4's `NOT PROTECTED BY` block and §13.8's `RECOVERY ASSET` block, with
`{:<14}` columns), and `ono-spatial-query/src/resolve.rs`, whose `Candidate::row()` pads §27.2's
picker row to fixed columns. The others are domain renderers (D), CLI orchestration (O), command
help (C) and the value model; the box of `docs/ACCEPTANCE.md` §4.13.2 lets each be "migrated onto the
descriptor and the host view tree, or legitimised by the ADR of the increment that keeps it".

## Decision

1. **The ZFS provider renders nothing.** `render_asset` and `BoundaryReport::render` are removed;
   `BoundaryReport` stays as the value it always was (target, dataset, snapshot, the snapshots that do
   not protect it), in a module renamed `boundary`. The two blocks are drawn where every recovery
   asset and coverage row is drawn: by `ono-change-render` from the `ono.recovery-asset/1` and
   `ono.protection-coverage/1` records (`recovery_asset_block`, the coverage matrix's
   `NOT PROTECTED BY`), which case `292-file-recovery` proves at the binary. The provider's tests now
   assert the same facts on the values instead of on text.
2. **The picker row carries no column widths.** `Candidate::row()` joins the name, the kind and the
   place with two spaces and pads nothing: it is the text of §27.2's disambiguating row and of a
   refusal's `details`, and a fixed width is a terminal's business. Aligning the rows of an open
   picker is the picker's, which #236 rebuilds on the host tree.
3. **The remaining sites are legitimate, each for a stated reason and with an owner**, and
   `xtask/tests/presentation_evidence.rs::should_find_no_ad_hoc_column_layout_outside_the_renderer`
   holds the list closed — a new padded format string anywhere else fails the gate:

   | Site | Why it stays | Owner of what is left |
   |---|---|---|
   | `ono-render` | the renderer: it *is* the layout policy | — |
   | `ono-change-render`, `ono-spatial-render`, `ono-temporal-render` | renderers of the domain view families the descriptor selects (ADR-1157); their blocks are drawn as `Text` nodes of the host tree (ADR-1158) | #230 (width budgeting, visible truncation), #235 (annotations), #229 (one width helper) |
   | `ono-cli/src/spatial/interactive.rs`, `ono-cli/src/spatial/complete.rs`, `ono-cli/src/temporal/timeline_view.rs`, `ono-cli/src/kuang_views.rs` | full-screen and transient surfaces outside ordinary output | #236, #232, #237 |
   | `ono-command/src/help.rs`, `ono-command/src/explain.rs` | help pages and the explain block, text by contract (spec §15, §42.1) | #232 (help as guidance), #234 |
   | `ono-value/src/provenance.rs` | the provenance block of `inspect` | #235 |

## Consequences

- No crate whose job is to observe or change the system formats a column (§48.2).
- Whoever adds a padded column outside the list either moves it into a renderer or extends this
  record with the reason.

## Alternatives considered

- **Move the ZFS blocks into `ono-change-render`.** Rejected: they would duplicate what that crate
  already draws from records, and would need a dependency on a provider.
- **Lay the picker rows out with `ono_render::Layout` inside `ono-spatial-query`.** Rejected: the
  alignment of a list of rows belongs to whoever draws the list, and a query crate does not.
