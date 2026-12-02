# ADR-1309: A summary line and a section of a view are bounded and count the rest

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §44.1, §15.5
- Issues: dogfood finding DF-25, DF-26 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1159 (preview note), ADR-0212

## Context

`link host one --transport local` printed about sixty negotiated target names, with duplicates
(`job link host … job link host …`, `package package-source package package-source`). `enter
compute`, `enter processes`, `look` printed 149 lines, almost all "recently changed" or
"privileged" landmarks of kernel threads. §44.1: no information carnival.

## Decision

1. `link host` names each negotiated target once, in negotiation order, the first eight by name,
   and counts the rest: `linked one (local): 31 targets: job link host … and 23 more`.
2. A place view's landmarks and changes sections show at most twelve lines each and then
   `N more landmarks not shown` / `N more changes not shown`. The value (`look | to json`) keeps
   every one.

## Consequences

- `crates/ono-cli/tests/remote.rs::should_say_what_a_link_negotiated_in_one_bounded_line_without_repeats`,
  `crates/ono-spatial-render/tests/place_view.rs::should_bound_a_dense_place_and_count_what_it_left_out`.

## Alternatives considered

- **Bound by the terminal height.** Rejected: committed output does not depend on the height
  (ADR-1171 decision 6).
