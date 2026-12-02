# ADR-1302: The result footer is for objects, not for answers about the session

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §44.2, §3.10, §17.5
- Issues: dogfood finding DF-15 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Amends: ADR-1196 decision 3 (the "records of a schema" condition)
- Builds on: ADR-1196 decision 3

## Context

`now` printed only `1 TemporalContext value  result 21 (@-1)` (v0.6.6 printed nothing); `at -2m`,
`look`, `explain …`, `get recorder` and `inspect presentation` each ended with a footer. ADR-1196
shows it for "records of a schema — the results a user reuses". A temporal context, a presentation
profile, an execution plan and a view generated of a place are records of a schema, and nothing a
user reuses by reference.

## Decision

ADR-1196's third condition reads: the values are records of a schema that declares an identity —
objects a later command can act on by reference — and that identity is not the moment the record
was generated (`generated_at`, which identifies a view of a place or a neighbourhood rather than an
object). Everything else in ADR-1196 stands.

## Consequences

- `crates/ono-cli/tests/results.rs::should_show_no_footer_on_an_answer_about_the_session`: `now`,
  `inspect presentation`, `explain get process`, `look` have none; `get user 0` keeps it.
- The result is still retained and `@-1` still reaches it; only the line is not drawn.

## Alternatives considered

- **A list of command ids without a footer.** Rejected: a contract property decides it, so a
  package's commands follow the same rule.
