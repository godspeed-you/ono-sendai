# ADR-1435: The WASM memory ceiling bounds the component instance, not each memory

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §31.74 (quotas); v0.4.1 §12 (resource boundedness)
- Decided by: agent (autonomous)

## Context

A WASM plugin runs inside the shell process under a per-plugin memory ceiling (`memory_max`, the
manifest's limit). The limiter (`crates/ono-kuang-supervisor/src/wasm.rs`) compared the size each
single linear memory asked for with the ceiling. A component instantiates several core modules,
each of which may own a memory, so a component with N memories could commit N ceilings inside the
shell (#326). The counts of core instances, memories and tables were wasmtime's defaults, ten
thousand each.

## Decision

- The ceiling bounds the total committed across every linear memory of the component instance
  (`MemoryBudget`): a growth from `current` to `desired` bytes is allowed only if the total with it
  stays within the ceiling, and is then counted; a refused growth counts nothing. The peak gauge
  records that total.
- An instance may create at most 256 core instances, 16 memories and 64 tables.

## Consequences

- A plugin's advertised memory budget is what the shell can lose to it, whatever its structure.
  A component that worked before keeps working unless its memories together exceeded its own
  ceiling, which was always its declared budget.
- A growth that wasmtime then fails to perform stays counted; that errs on the side of refusing
  later growth.
- The test is a unit test of `MemoryBudget`, pure accounting with a contract of its own: this
  workspace's wasmtime has neither a compiler nor `wat`, so a test cannot build a multi-memory
  component; the limiter only delegates to it. Tests:
  `wasm::tests::should_refuse_growth_past_the_ceiling_counted_across_every_memory`,
  `wasm::tests::should_count_a_memory_s_growth_once_not_its_whole_size_again`.
