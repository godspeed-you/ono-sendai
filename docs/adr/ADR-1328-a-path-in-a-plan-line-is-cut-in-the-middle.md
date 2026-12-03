# ADR-1328: A path in a line of the plan view is cut in the middle

- Status: accepted — amended by ADR-1343 (verification lines are cut in the middle; coverage rows and exclusions name their target)
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 13, §15.3, §23.1; v0.6 §20.2, §20.3; v0.2 §13.3
- Issues: FINAL-SEC S4 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1246 (its middle cut now reaches the change renderer's lines)

## Context

ADR-1246 made the table renderer cut an identity or label column in the middle, because the end
of a path is what tells two apart. The change renderer's plan view lays out lines, not a table,
and cut each one from the right with `fit`. At 80 columns, four `remove file` steps of files in
one deep directory read identically — `1  - remove file  /home/…/work/...` — on the view a person
reads before `apply`, and so did their `proposed` effect lines, the `targets` block, the
`direct` impact row, the irreversible list and the `not covered` block.

## Decision

1. **A path or another identity in a line of the plan view is cut in the middle**
   (`ono_render::truncate_middle`), keeping its start and its end, to the room the words around
   it leave. The identities are: a target's label, an action's target (inside its summary or
   after it), an effect's object, an exclusion's subject, an irreversible subject and the first
   object of the `direct` impact row.
2. **The identity keeps at least 24 cells while it is wider than that**: the words after it — a
   proposed value, a confidence class, an exclusion's reason — are cut first, by `fit`, with the
   visible marker.

## Consequences

- Every line about one of four files in one directory names its file at 60, 80 and 100 columns:
  `should_keep_the_end_of_every_target_path_that_tells_two_targets_apart`
  (`crates/ono-change-render/tests/plan.rs`).
- A line still never exceeds the width it was given.

## Alternatives considered

- Wrapping the path onto a second row — rejected: the plan view's rows are one fact each, and
  the table renderer already settled on the middle cut for identity (ADR-1246).
