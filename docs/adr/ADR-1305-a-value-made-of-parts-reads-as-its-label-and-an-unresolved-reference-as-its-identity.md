# ADR-1305: A value made of parts reads as its label, an unresolved reference as its named identity

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §14.1; v0.2 §13.2, §23.6
- Issues: dogfood finding DF-20 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1157 (labels), ADR-1245

## Context

`get socket` drew LOCAL as `{address: 127.0.0.1, port: 5434}`, and `get process` drew USER of an
unresolvable uid as `{uid: 1001}`. The endpoint contract already declares how a person writes one —
`label: ["{path}", "{host}:{port}", "{address}:{port}", ":{port}", …]` — and a record literal in a
table cell is the shell's syntax, not a reading.

## Decision

1. A nested record with no identity — a value made of parts, such as `ono.endpoint/1` — reads in a
   cell as the first of its contract's labels every named field of which is known:
   `127.0.0.1:5434`. With no such label it reads as before, every field of its default view
   (`{address: null, port: null}` stays: §10.5).
2. A reference whose target has no name reads as its identity fields, each by its name:
   `uid 1001`.

## Consequences

- `crates/ono-render/tests/value_nested.rs`: the nested-record cases read `127.0.0.1:631`, and the
  unresolved reference `uid 0` (the contract change this record makes).

## Alternatives considered

- **A socket-specific column renderer.** Rejected: the contract already says how an endpoint is
  written.
