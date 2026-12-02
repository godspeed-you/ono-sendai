# ADR-1307: An instant reads as the one wall clock in errors, maps and lists

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §14.7, §25.1, §26.2
- Issues: dogfood finding DF-22 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1245

## Context

The prompt read `@05:13:47` (local) while the error of the same instant said `nothing recorded
2026-12-02T04:13:47.87…Z`; `inspect` showed the identity `started: 2026-11-29T07:56:43.25Z` while
`view tree` read `2026-11-29 08:56:43 +01:00`. ADR-1245 makes one formatter read every rendered
instant in a zone; an error message and a map in a cell bypassed it.

## Decision

1. A map or a list in a cell reads each of its items as the renderer reads it anywhere, so an
   instant inside one is the wall clock (`{pid: 1, started: 2026-11-29 07:56:43 +00:00}`).
2. The reporter reads every machine-form instant (`…T…Z`) in an error's message, help, target and causes
   as the wall clock in the session's zone (`2026-12-02 05:13:47 +01:00`). The error value — what a
   script catches — keeps its message.

## Consequences

- `crates/ono-render/tests/value_nested.rs::should_read_an_instant_inside_a_map_or_a_list_as_the_one_wall_clock`,
  `crates/ono-cli/tests/diagnostics_golden.rs::should_read_an_instant_in_an_error_as_the_prompt_reads_it`.

## Alternatives considered

- **Format the instant where each error is built.** Rejected: the temporal crates are pure and do
  not know the session's zone (v0.5 §39.2).
