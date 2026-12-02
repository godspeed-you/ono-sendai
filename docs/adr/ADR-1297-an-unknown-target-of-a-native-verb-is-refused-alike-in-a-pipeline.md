# ADR-1297: An unknown target of a native verb is refused alike alone and in a pipeline

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §26.2, §26.4; v0.2 §15.4; v0.3 §1.18
- Issues: dogfood finding DF-9 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0217, ADR-0376

## Context

`get history` alone answers `resolve.target_not_found` (`` `get` has no target `history` ``), the
registry's refusal that ADR-0217 put ahead of the `PATH` search. In a pipeline — `get history |
take 3`, `get frobnicate | take 1` — the stage was taken for an external program and refused with
`adapter.required_for_structured_pipeline … no adapter can give `get history` structured output`,
help `raw get history runs the program as typed`. There is no program `get`.

## Decision

Before an external segment of a pipeline is negotiated, adapted or refused for want of structure,
each of its stages whose head is a native verb with a target the registry has no command for, and
which no function, alias, builtin or program on `PATH` answers to, fails with the registry's own
`resolve.target_not_found` — the same error, near misses included, it gets alone. A program named
like a verb on `PATH` still runs as before.

## Consequences

- `crates/ono-cli/tests/external.rs::should_refuse_an_unknown_target_of_a_native_verb_alike_alone_and_in_a_pipeline`.

## Alternatives considered

- **Refuse at parse time.** Rejected: resolution depends on the session's functions, aliases and
  `PATH`, which the parser does not know.
