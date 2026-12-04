# ADR-1429: A process tree nests at most 256 levels; a deeper chain continues as its own tree

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §10.4; ADR-0091 §3
- Decided by: agent (autonomous)

## Context

`get process --tree` nests each process under its parent (`nest`,
`crates/ono-provider-linux/src/process.rs`). The tree was built iteratively, but the value it
produced nested as deep as the longest chain of parents, and dropping, serialising and rendering
a nested value recurse once per level: a user who chains tens of thousands of processes, within
their process limit, could make the shell — or the worker thread holding the value, with a smaller
stack — abort on stack overflow (#337). Computing each process's depth also walked its whole
chain, so a chain of n processes cost time quadratic in n before anything was built.

## Decision

- Depths are computed once per process, each walk stopping at the first process whose depth is
  known: linear time in the size of the table.
- A tree nests at most `MAX_TREE_DEPTH` = 256 levels. A process at every 256th level of a longer
  chain is not nested under its parent; it is a root of its own, carrying the extension key
  `cut_at_depth` with the depth it really has. Its `ppid` still names its parent. Every process is
  in the answer exactly once.

An iterative `Drop` for `ono_value::Value` was the other fix direction. It would make every
by-value `match` on a `Value` in the workspace a move out of a type with a destructor, which the
compiler refuses, and it would bound dropping only, not serialising or rendering.

## Consequences

- A real process tree (a few dozen levels) is unchanged. A pathological chain is shown as several
  trees, the later ones marked, rather than as one value no consumer can walk.
- 256 levels stay far below what the render suite already proves safe (`chain(2_000)` in
  `crates/ono-render/tests/value_hierarchy.rs`) and what a 2 MiB worker stack holds.
- Test: `process.rs` unit `tree::should_bound_the_depth_of_a_very_deep_process_chain_and_keep_every_process`
  — 50,000 chained processes nest at most 256 levels, all 50,000 are present, 196 roots, the second
  marked `cut_at_depth = 256`; the forest is serialised and dropped.
