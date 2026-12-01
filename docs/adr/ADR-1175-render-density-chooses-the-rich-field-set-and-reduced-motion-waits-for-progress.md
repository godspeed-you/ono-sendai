# ADR-1175: `render.density` chooses the rich field set, and `render.reduced_motion` waits for progress

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §6.2 (`density_hint`), §9.4, §28.2, §29.3, §46.6
- Issues: #230
- Decided by: agent (autonomous)
- Builds on: ADR-1129, ADR-1141 decision 6 (`WidthTier`), ADR-1170 (reserved settings), ADR-1171

## Context

ADR-1170 kept four settings reserved until the issue that reads each wires it. Two were routed in
part to #230: `render.density` ("normal" or "compact", §28.2) and `render.reduced_motion` (§29.3:
"Spinners MAY be used for progress but MUST have a reduced-motion or static alternative").

## Decision

1. **`render.density = compact` is read by the rich projection.** It never offers the full width
   tier (`WidthTier::of`), so a rich table at any width shows at most the compact field set of
   ADR-1171 — identity, safety state and the best-ranked fields up to four — and the descriptor
   records the density (`Request::density`). `normal` is the default and changes nothing. The plain
   projection, a pipe and a file are not affected: density is a rich-terminal preference.
2. **`render.reduced_motion` has no reader in #230.** The rich renderer animates nothing: committed
   output is written once, a full-screen view repaints only when its content changes, and no
   spinner exists. The setting already reaches the profile (`TerminalProfile::reduced_motion`,
   `Progress::Static`); its reader is the progress display of #236, and its description keeps
   "Reserved" naming #236 alone.

## Consequences

- The `render.density` description states its effect; the `render.reduced_motion` one names #236.
- Proof: `crates/ono-cli/tests/presentation.rs::should_show_the_compact_field_set_when_density_is_compact`.

## Alternatives considered

- **Let compact density also tighten the plain projection.** Rejected: plain is the canonical,
  stable surface of §8.1, and a setting that changed a file's bytes would make redirected output
  depend on a person's preference.
