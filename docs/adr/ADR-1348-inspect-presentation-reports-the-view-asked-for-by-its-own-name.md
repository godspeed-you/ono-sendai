# ADR-1348: `inspect presentation` reports the view asked for by its own name

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §5.5, §6.2, §38.2
- Issues: FINAL-ARC N2 (the final architecture review of v0.7 at `9025ffe7`), #238
- Decided by: agent (autonomous)

## Context

`inspect presentation --view <family>` answers what the presentation policy decided, and its
`requested_view` field says which view the person asked for. The stage turned the word into the
built-in `View` that draws it and read the request back from the sink, and `View` has no record:
`record` is drawn as the list form of its one value. So `--view record` reported
`requested_view: list` — the introspection command of #238 answering a question about the person's
own words wrongly.

## Decision

The stage keeps the `ViewFamily` the person named, draws with the built-in view that family maps
to, and reports `requested_view` as the family it was asked for. A family no built-in view draws
is refused as before. The drawn family is still `view`, so `--view record` reads
`requested_view: record` beside `view: list`, which is what happened.

## Consequences

- `should_report_the_view_that_was_asked_for_by_its_own_name`
  (`crates/ono-cli/tests/presentation_introspection.rs`) asks for each of the six views and finds
  each named as asked.
- The static core binary stays at 7,998,016 bytes.
