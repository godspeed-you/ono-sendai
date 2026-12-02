# ADR-1150: No render path from a value to the terminal bypasses the sanitisation boundary

- Status: accepted — amended by ADR-1168 (S16: JSON writes DEL, C1 and format characters as escapes)
- Date: 2026-11-30
- Spec refs: v0.7 §32.1, §32.2, §46.6; v0.2 §49; v0.4.1 §6
- Issues: #229
- Canonical earlier contracts: ADR-1149 (the boundary), ADR-0015 T1, ADR-0211; review SEC-6
  (`docs/STATE.md`, audit-trail injection)
- Decided by: agent (autonomous)

## Context

The render-path audit (`render-path.md` §6.3) listed the paths on which untrusted text reached the
terminal without `ono_render::sanitise`: S1 map inspect overlay, S2 search-beyond overlay, S3
place picker, S4 timeline event detail overlay, S5 `plan … --resolution`, S6 KUANG/11 table
header keys, S7 `format table` map keys through the unpainted layout, S8 the unstyled tree
renderer, S9 plugin load summaries, S10 a remote agent's target names, S11 the change gate's
question, S12 top-level and agent/listener diagnostics, S13 the remote audit line, S14 help pages,
S15 package install/permission dialogue, S16 serialised output.

## Decision

The boundary is applied where text becomes a presentation structure, so a renderer cannot forget
it, and every remaining direct print of untrusted text goes through it:

- **S6, S7, S8 — by construction in `ono-render`.** `Column::new` and `Cell::new` sanitise their
  text before anything measures it, the unpainted layout sanitises what it draws, and the unstyled
  tree sanitises every line. A plugin's column name and a map key are data like any cell.
- **S1, S2 — by construction in `ono-spatial-render`.** Every line a caller hands the map view
  (`show_detail`, `say`, `set_place`, `set_temporal`, `set_gap`) is sanitised as it is accepted.
- **S3** — the picker's frame is composed by one function that sanitises the selector and each row.
- **S4** — the timeline overlay reads an event's text fields through a sanitising accessor.
- **S5** — the resolution block sanitises every field it reads from the plan's extension.
- **S9, S10, S11, S12, S14, S15** — the line is passed through `sanitise` before it is printed
  (plugin and command identifiers, linked target names, the gate's intent and reasons, error
  messages of `main`, the agent and the listener, help text, package names, versions and
  descriptions). Where an upstream validator already refuses control characters this changes no
  observable output and is recorded as defence in depth, not as a fix.
- **S13 — not a terminal render.** The remote audit line is a log record written to the agent's
  standard error for an operator's log collector; forging a record by a newline is the existing
  SEC-6 finding in `docs/STATE.md`, which needs validation at decode and escaping inside
  `AuditEvent::render`. It stays there; v0.7's presentation boundary does not own log formats.
- **S16 — by design.** Serialisers (`to json`, `to yaml`, `to text`, `to jsonl`, `format …`
  written as bytes) and an adapter's raw fallback are an explicit byte boundary (v0.7 §19.1,
  §27): they keep the original bytes, and a user who writes control bytes to their own terminal
  with `to text` asked for exactly that. The test of ADR-1149 decision 5 holds them to it.

## Consequences

- Tests: `crates/ono-render/tests/untrusted_text.rs` (S6–S8),
  `crates/ono-spatial-render/tests/view.rs` (S1/S2), unit tests in
  `crates/ono-cli/src/spatial/interactive.rs` (S3), `crates/ono-cli/src/temporal/timeline_view.rs`
  (S4), `crates/ono-cli/src/change/render.rs` (S5), and the acceptance cases 508–513.
- SEC-6 remains open on the board, unchanged.

## Alternatives considered

- Sanitising in `ono_editor::paint` — it also carries renderer-generated SGR, which must pass.
- Sanitising in providers at ingest — a value must keep its bytes (ADR-1149 decision 5).
