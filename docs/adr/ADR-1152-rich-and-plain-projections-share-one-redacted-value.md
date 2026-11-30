# ADR-1152: Rich and plain projections draw from one redacted value

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §32.4, §32.5, §17.4
- Issues: #229
- Canonical earlier contracts: ADR-0262 (retention applies history's policy to what it keeps),
  ADR-0624 (redaction is a property of the argument type)
- Follows: PHASE-A D7 (ADR-1127 crosswalk)
- Decided by: agent (autonomous)

## Context

v0.7 §32.4: "Rich summaries MUST NOT accidentally surface fields that plain views correctly
redact. Security filtering occurs before or during view-description construction according to the
existing secrecy contract." Ono has no render-time redaction: secrets are removed from a value
when it is retained (ADR-0262) and from a command when it is recorded (ADR-0624).

## Decision

v0.7 invents no secrecy model (D7). Parity holds by construction: there is one value, redacted
before any projection exists, and every projection — plain or rich, table, list, tree or raw —
is drawn from it through the same cell text (`Renderer::cell`) and the same column choice
(schema `default_view`). A rich renderer has no second path to the unredacted value. A test pins
that property at the product boundary rather than trusting it.

## Consequences

- Test: `crates/ono-cli/tests/presentation_security.rs::should_redact_in_rich_what_plain_redacts` (a retained value with `password=…` shows
  `<redacted>` and never the secret in the plain projection and in the coloured projection at a
  real terminal, in table, list, tree and raw form).
- The descriptor work of #226 must keep this: a descriptor compiled for rich output draws from the
  same value the plain one does.

## Alternatives considered

- A render-time redaction pass — a second secrecy model, which D7 rules out.
