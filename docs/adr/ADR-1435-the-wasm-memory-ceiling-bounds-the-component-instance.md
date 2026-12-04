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

## Amendment (2026-12-04, Phase B review)

The Decision bounded linear memory and the number of tables, not their size: 64 tables of up to
2^20 elements each held memory in the shell outside the ceiling.

- Table growth is counted against the same ceiling as linear memory. A table growing from
  `current` to `desired` elements is counted as 16 bytes per element (a `funcref` is a pointer to
  a function record the runtime keeps beside it; twice a pointer is the conservative measure), and
  is allowed only while memories and tables together stay within the ceiling. The cap of 2^20
  elements per table stays. The peak gauge still records linear memory alone, as it did.
- The claim in Consequences that a test cannot build a multi-memory component does not hold for a
  core module: the `compiler` feature (enabled by the gate's `--all-features` test step) compiles
  one, and `wasm-encoder` 0.254.2 — already in the lock through wasmtime — is a dev-dependency that
  builds it. The store's limiter is exercised by the real runtime: a module with two memories and a
  table grows each through its own instructions.
- Tests: `wasm::tests::should_count_the_elements_of_every_table_against_the_same_ceiling`;
  `wasm::limiter::should_refuse_a_second_memory_s_growth_past_the_ceiling_shared_with_the_first`
  and `wasm::limiter::should_refuse_a_table_s_growth_past_the_ceiling_its_memories_share`
  (`--all-features`).
