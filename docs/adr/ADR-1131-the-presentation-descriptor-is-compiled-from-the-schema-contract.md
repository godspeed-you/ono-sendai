# ADR-1131: The `PresentationDescriptor` is compiled at render time from the schema contract

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §3.2, §5.3–§5.5, §6.1–§6.7, §46.1, §49 item 3; v0.2 §10.4, §13.1, §27.3; v0.9 §6.3
- Issues: #225 (Phase A decision D4, collision C4); implemented by #226
- Decided by: agent (autonomous)
- Amends: ADR-0226 (the wording "the short form its schema declares")

## Context

v0.7 §3.2 makes the `PresentationDescriptor` "a normalized, renderer-facing compilation of
presentation information that already exists", reproducible from authoritative inputs and never "a
second schema registry"; §5.4 forbids "a second hand-maintained presentation registry containing
copies of schema fields or command semantics"; §6.3 says CI SHOULD detect presentation metadata
that references nonexistent fields.

The schema contract declares little: `identity`, `identity_fallback`, `default_view.columns` (the
only key under `default_view`) and field `unit`. Three presentation tables live in code beside it
(ADR-1127): the per-schema short-label table `ono_provider_api::label::declared_label`
(`crates/ono-provider-api/src/label.rs:41`) — which ADR-0226 calls "the short form its schema
declares" although no schema declares it — the schema-id switch that picks a specialised renderer in
`crates/ono-cli/src/sink.rs:123-314` (a de facto preferred view), and the `ono.action-result/1`
status → token map (`crates/ono-render/src/value.rs:571-581`, ADR-0558). A KUANG/11 schema can only
reach presentation through the schema (`schema.same_schema_as`), so whatever lives in Rust tables is
out of a package's reach.

## Decision

1. **The descriptor is compiled at render time, in `ono-render`,** from these inputs in this
   precedence (§5.5): an explicit user projection (`select`, `view <family>`, `format` options) >
   a command or result hint where the execution contract has one > schema metadata (`identity`,
   `default_view.columns`, field `unit`, and the additive optional keys below) > a generic fallback
   from the `Value`'s shape. The descriptor records which tier won each decision, for #238.
2. **Presentation metadata a schema needs lives in the schema contract.** This release adds
   optional schema keys only where a v0.7 increment needs one — for example `default_view.view` for
   a view family, and `default_view` labels or priority — as backward-compatible additions
   (v0.2 §10.4), and `spec-check` refuses one that names a field the schema does not have (§6.3).
3. **The hand-maintained tables migrate into it.** The schema-id switch in `sink.rs` and
   `declared_label` are migrated to schema metadata and descriptor resolution; the status → token
   map becomes a semantic annotation rule keyed by (contract, id) (ADR-1133). ADR-0226's rule stands
   — one label, the schema's own short form — and its wording "the short form its schema declares"
   becomes true once the label is in the schema; until then this record is where that sentence is
   corrected.
4. **v0.4–v0.6 annotations survive every view family** (§5.5): risk, protection, proposed, historical
   and uncertainty state are not overridden by a family choice.
5. **What stays in code:** pure layout constants (ADR-0073's readable column width, the column gap,
   the truncation marker of #229). They are policy about terminals, not about any schema.
6. **The descriptor is not a contract.** If it is ever serialised (caches, fixtures), the format is
   versioned and never a plugin ABI (§6.7).

## Consequences

- #226 owns the compiler, the spec-check rule and the migration of ADR-1127's appendix part c
  layout sites; a provider no longer carries its own table-layout policy (§48.2's exit criterion).
- A KUANG/11 package's schema gets the same labels and view family as a native one, because they
  come from the same contract keys.
- `select` keeps winning: omitted fields never reappear (§6.6).

## Alternatives considered

- **Keep the tables in code and compile them into the descriptor.** Rejected: they would stay a
  second registry (§5.4), out of a package's reach, and invisible to `spec-check`.
- **A separate presentation registry file under `docs/contracts/`.** Rejected: a copy of schema
  field names is exactly what §6.3 forbids.
