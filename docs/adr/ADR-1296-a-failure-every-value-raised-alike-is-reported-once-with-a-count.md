# ADR-1296: A failure every value raised alike is reported once, with a count

- Status: accepted (decision 4 corrected 2026-12-02: a streaming serializer reports each failure as it arrives)
- Date: 2026-12-02
- Spec refs: v0.7 §26.5, §44.1; v0.2 §16.5
- Issues: dogfood finding DF-7 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-0028, ADR-0221, ADR-1236

## Context

`get process | where cpu > "x"` printed `type.mismatch cannot compare float and string` 539 times,
each with its `target:` line; `@-1 | where cpu > 1` on a selection printed `no field cpu` per value,
and `git log | where subject ~= "change"` one per commit. v0.2 §16.5 forbids collapsing what failed
into what succeeded, and that rule stays; it does not ask for the same sentence once per value.
v0.7 §26.5 asks for multiple diagnostics in a stable order and §44.1 for no information carnival.

## Decision

1. Two failures are *alike* when their code, message, help and cause chain agree; the object each
   is about (`target`) may differ.
2. A segment's collected failures are reported in the order each distinct failure first arrived;
   every later failure alike to an earlier one is folded into it, and the earlier one carries a
   `details` line `the same error for N more values` (the reporter's existing structure for
   listed lines, ADR-0211). The first value it was about stays its `target`.
3. Where nothing survived and the first failure is the answer (ADR-0221), it carries the count the
   same way; a script that catches it sees the `details` entry.
4. A streaming serializer that reports failures as they arrive (`… | to jsonl` over a followed
   file) still reports each one when it arrives: the stream may never end, so a count said at its
   end might never be said, and review C4 made "reported before the next line exists" the
   contract (`crates/ono-cli/tests/jsonl.rs::should_report_each_failure_as_it_arrives_while_the_stream_goes_on`).
   An earlier reading of this decision folded consecutive alike failures there; the gate's run of
   that proof showed it broke C4, and it was withdrawn the same day.
5. An up-front type check of the predicate is not added: whether a field holds a float is a fact
   of each value, and a schema's declaration does not decide every row.

## Consequences

- `crates/ono-cli/tests/diagnostics_golden.rs::should_report_an_error_every_value_raised_alike_once_with_its_count`.
- Failures that differ in their message — a process that exited, another that refused — are still
  each reported.

## Alternatives considered

- **A static type check of `where` against the declared schema.** Rejected for v0.7: it covers only
  the comparison case, not `no field` or an adapter's per-record failure, and would need the
  evaluator to know schemas it does not know today.
- **Report only the first and drop the rest.** Rejected: the count is what tells a reader whether
  one value or all of them failed.
