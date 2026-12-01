# ADR-1210: Every surface near the prompt writes the temporal context's marker

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §11.3; v0.5 §4.6, §8.6, §18.2, §45.2
- Issues: #231 (review finding T-REV B4)
- Decided by: agent (autonomous)
- Completes: ADR-1136 decision 1, which held the HUD fallbacks "to the same rule by #231"

## Context

v0.7 §11.3: "`[PAST?]` MUST NOT be collapsed into `[PAST]`." The prompt takes its marker from
`TemporalContext::prompt_marker()`, which writes `[PAST]` only where every capability composed to
complete coverage. Two other surfaces did not:

- `ono-temporal-render`'s `temporal_hud` wrote `[PAST]` when the `ono.temporal-context/1` record
  stated no marker — unknown coverage read as complete;
- `past_marker` always wrote `[PAST]`, and the spatial map's header used it through
  `TemporalCursor::marker`, never consulting coverage. A session standing at `at -3s` — partial
  coverage, `[PAST?]` on its prompt — opened `map` and read `@09:34:31 [PAST]` in the header.

## Decision

1. **The marker is the temporal context's, written as stated and never recomputed.**
   `past_marker` takes the marker it writes; `temporal_hud` writes the record's `marker` field.
2. **A marker nobody stated is `[PAST?]`.** A context record without one, or a view cursor that
   has no context's marker for its instant, has not established complete coverage, and the honest
   word for that is the uncertain one. No surface falls back to `[PAST]`.
3. **The map's cursor carries the marker of the context it opened from**: the published
   coordinate's `prompt_marker()` (a poisoned publication is `[PAST?]`, ADR-1136 decision 5). At
   that instant the header says what the prompt says. At any other instant the cursor reaches by
   stepping, nudging or pausing — one the context never resolved, so whose coverage was never
   composed — the header says `[PAST?]`. Composing the coverage of every instant the cursor visits
   would put a ledger query on every key; the view keeps §18.6's gap frame for an instant inside a
   known gap, and `at <instant>` is the route to a resolved context for any instant.

## Consequences

- Proofs: `crates/ono-temporal-render/tests/hud.rs::should_never_claim_complete_coverage_when_the_context_states_no_marker`
  and `::should_write_the_marker_it_is_given_beside_a_past_coordinate` (both words, and none);
  `crates/ono-cli/tests/spatial_temporal_view.rs::should_carry_the_temporal_contexts_marker_in_the_view_header_and_never_upgrade_it`
  (`[PAST]`, `[PAST?]`, unstated, moved, present); at a real terminal
  `crates/ono-cli/tests/temporal_view.rs::should_carry_the_prompts_uncertain_marker_in_the_map_header`;
  in the container case `527-prompt-past-and-past-uncertain`, whose map header now carries the
  prompt's `[PAST?]`.
- `temporal_view.rs`'s `cursor_instant` reads the HUD's coordinate beside either word, and tells
  the HUD from the prompt by the prompt's trailing ` > `.
- A real session's own ledger is always partial (v0.5 §10.7), so a PTY test cannot reach `[PAST]`;
  the complete-coverage word is proved where a context can state it, in the cursor and HUD tests.

## Alternatives considered

- **Recompute coverage for the cursor's instant in the view.** Rejected: a ledger query per key on
  the view's path, and a second place deciding the marker, which is what §11.3 and ADR-1136 rule out.
