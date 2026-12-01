# ADR-1172: The key a pipeline last sorted by is the user's focus

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §5.5, §6.1, §6.3, §38.1, §38.2, §44.2; v0.2 §13.1
- Issues: #230
- Decided by: agent (autonomous)
- Builds on: ADR-1156 (the descriptor's tiers), ADR-1171 (rank and focus)

## Context

ADR-1171 ranks the user's focus right after identity and safety state, so that §38.2's `get
process | sort memory desc | take 3` keeps `memory` and drops `cpu` at 58 columns. The descriptor
is compiled from the values and a `Request`; the values do not say what they were sorted by, and
§44.2 lists "user-requested focus" among the few things that may claim attention. The only place
that knows the pipeline the user typed is the evaluator that hands its result to the sink.

## Decision

1. **The focus is the key of the pipeline's last reordering, read from the bound stages.** When the
   last segment's stages end in `sort <field>` followed only by stages that keep the order and the
   fields — `where`, `take`, `skip` — the field is the focus. A sort by anything other than a bare
   field (an expression, a nested path) gives no focus, and so does any other stage after the
   sort: `select`, `each`, a serialiser, `group`. Nothing is guessed from the values.
2. **The focus is presentation only.** It reaches the sink through `Sink::with_focus` and the
   descriptor through `Request::focus`; it changes which column a narrow rich layout keeps, never
   which values exist, their order or their fields (§2 invariants 2, 4). A pipe, a file and the
   plain projection draw exactly what they drew before.

## Consequences

- At 58 columns `get process | sort memory desc | take 3` shows `PID NAME MEMORY`, and `get
  process | take 3` shows `PID NAME CPU` (§38.2).
- Test: `crates/ono-cli/tests/presentation.rs::should_keep_the_sort_key_when_a_narrow_terminal_drops_columns`.

## Alternatives considered

- **Infer the sort key from the values' order.** Rejected: with three rows two fields are often
  both monotonic, and the answer would depend on the data (§5.7).
- **Publish the key process-wide from `sort`.** Rejected: a command would then speak to the
  renderer (§2 invariant 4), and a slot outlives the pipeline that filled it.
