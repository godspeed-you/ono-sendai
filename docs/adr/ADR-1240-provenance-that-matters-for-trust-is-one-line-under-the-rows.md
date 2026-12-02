# ADR-1240: Provenance that matters for trust is one line under the rows, at a terminal only

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §6.6, §14.5, §24.2, §24.4, §27, §44.2; v0.2 §25.2; v0.3 (adapter provenance);
  v0.4 §19
- Issues: #235
- Decided by: agent (autonomous)
- Builds on: ADR-1159 (a pipe and a file get every value and no presentation note), ADR-1196 (a
  status line is never a column)

## Context

§14.5: provenance "MAY be collapsed in normal table views but MUST be available through normal
inspection. Where provenance affects trust materially, the renderer SHOULD expose a compact
indicator." §24.4: "Spatial identity MUST preserve host/link scope in presentation when ambiguity
exists." Provenance (`ono_value::Provenance`: link, adapter trace, source) is inspectable through
`inspect`; a table showed nothing of it, so two `nginx` rows from two hosts were identical, and
values an adapter parsed from a program's text looked like native ones.

## Decision

1. **`ono_render::provenance_note(values)`** answers one line, `provenance: …; see \`inspect\``,
   when the values' own provenance carries one of two facts, and nothing otherwise: the rows come
   from **more than one link** (`from 2 links (local, web01)`) — the ambiguity §24.4 names; or an
   **adapter decoded them** (`adapted from /usr/bin/ss by ono.adapter.ss (lines,
   version-constrained)`), once per distinct adapter. Rows from one link, local or remote, say
   nothing: the prompt already names the link.
2. **Drawn only where a person reads** — a terminal, with or without colour — as a status line in
   the provenance role (`ui.dim`) under the rows; a pipe and a file get the rows alone. It is never
   a column (§6.6).
3. **Relationship results stay as they are drawn**: a tree only where the value has a hierarchy
   and a graph as the trees it holds (ADR-1158; `view_tree.rs`), which is §24.2's "only when such a
   projection is semantically valid".

## Consequences

- Tests: `crates/ono-render/tests/rich_golden.rs::should_keep_provenance_inspectable`.

## Alternatives considered

- **A `LINK` column for mixed links.** Rejected: a presentation column masquerading as a field
  (§6.6).
- **A provenance line for every result.** Rejected: §44.2 keeps routine output quiet.
