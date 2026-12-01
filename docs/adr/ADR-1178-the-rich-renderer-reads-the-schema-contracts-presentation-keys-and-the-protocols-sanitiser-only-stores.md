# ADR-1178: The rich renderer reads the schema contract's presentation keys, and the protocol's sanitiser only stores

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §5.4, §6.3, §32.1, §35.2, §35.3; v0.2 §27.3, §31.27; K11P §8.3
- Issues: #237
- Decided by: agent (autonomous)
- Builds on: ADR-1149 (one sanitisation boundary), ADR-1157 (four presentation keys), ADR-1171,
  ADR-1174; ADR-1127 appendix part e ("the protocol's stored-text stripping allowed to stay")

## Context

v0.7 §35.2: v0.7 "MAY clarify which existing schema/default-view metadata is usable by the ordinary
rich TTY renderer". A package contributes schemas (`schemas.describe` answers "fields, types, units,
nullability, identity and default view") and views. Beside `ono_render::sanitise`, the protocol
crate keeps `ono_kuang_protocol::sanitize`, which strips escape sequences and collapses whitespace
for the text a manifest or catalogue carries (K11P §8.3); its own comment called it the text "as
the host shows it".

## Decision

1. **The ordinary rich renderer reads exactly the metadata the descriptor compiles** (ADR-1156,
   ADR-1157, ADR-1171), for a built-in schema and a package's schema alike: `identity` (kept and
   never dropped), `default_view.columns` (the shown fields and their order), `default_view.label`
   (the fields a narrow layout cuts rather than drops), `default_view.view` (the family), field
   `type` and `unit` (alignment and unit-aware text), field `roles` (the `ui.*` token a value
   plays) and field `annotation` (safety and uncertainty state, never dropped). Nothing else in a
   schema steers presentation, and nothing a view declaration says reaches the ordinary renderer:
   a view is drawn only when the package opens it.
2. **`ono_kuang_protocol::sanitize` normalises text for storage and comparison, never for
   display.** It may stay, as ADR-1127 allowed; it is called only inside `ono-kuang-protocol`,
   where a manifest's or catalogue's text is read and kept. Whatever is later shown from that
   stored text passes `ono_render::sanitise` at the boundary, like every other value (ADR-1149).
   Its comment now says so, and the presentation evidence scan holds it to that.

## Consequences

- No contract changes (§35.3): `xtask/tests/presentation_evidence.rs::should_find_the_kuang_view_contract_unchanged`
  pins the view components, the declaration, the view protocol and the `ui.*` capabilities.
- `xtask/tests/presentation_evidence.rs::should_use_the_protocols_sanitiser_only_to_store_text`
  finds no caller of the protocol's sanitiser outside the protocol crate.

## Alternatives considered

- **Remove the protocol's sanitiser for the display one.** Rejected: stored text is compared and
  bounded (`PURPOSE_LIMIT`), which the display boundary does not do, and the display boundary
  still runs when the text is shown.
- **Let a view declaration's `summary` or `keys` decorate ordinary output.** Rejected: that would
  be new UI surface (§35.3).
