# ADR-1156: The descriptor is four tiers over the values, and a `select` is the user's projection

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §3.2, §5.3, §5.5, §5.7, §6.1, §6.2, §6.4, §6.5, §6.6, §6.7, §7.4, §48.2;
  v0.2 §13.1, §27.3, §53
- Issues: #226
- Decided by: agent (autonomous)
- Builds on: ADR-1131 (compiled at render time in `ono-render`), ADR-1157 (the schema keys it
  reads), ADR-1133 (roles are tokens)

## Context

ADR-1131 decides *that* `ono-render` compiles a `PresentationDescriptor` at render time from an
explicit user projection, a command hint, schema metadata and a shape fallback. It leaves open what
the descriptor is in code, how a renderer learns that the user projected, and what each tier
decides. v0.7 §6.2 gives a reference shape — source type, preferred view, identity, summary and
field order, per-field label, importance, alignment, width, truncation, unit style, a density hint —
and says it "is an implementation reference, not a new public schema format".

The renderer receives values and nothing else. `select` does not reach it as an argument: it
projects each value into a record of the anonymous schema `ono.selection/1`, whose fields and
default view are exactly the names the user wrote (`ono-pipeline/src/schemas.rs`,
`selection_schema`). `format <view> --columns` is the one place a user names columns to the
renderer directly.

## Decision

1. **`ono_render::PresentationDescriptor::compile(values, &Request)`** is the one resolution path.
   `Request` carries what the caller knows beyond the values: the user's requested view family and
   columns, the producing command's hint, the density. Nothing in the compilation reads a clock,
   an environment or a terminal, so the same inputs give an equal descriptor (§5.7; it derives
   `PartialEq`).
2. **Two questions, each with four tiers** (§5.5), recorded per question as `Tier` for #238's
   diagnostics:
   - *view family*: `Request::view` > `Request::hint` > the schema's `default_view.view` > `table`;
   - *shown fields*: `Request::columns` > a value of `ono.selection/1` (the user's `select`) > the
     schema's `default_view.columns` > the shape (every declared field, a map's shared keys,
     `VALUE`, or `TYPE` and `VALUE` for heterogeneous values — v0.2 §11.4's rule, unchanged).
3. **A value of `ono.selection/1` is a user projection.** The descriptor never adds a field to it —
   no default column, no annotation — so after `select` the omitted fields never reappear (§6.6).
   This is the one schema id the descriptor names, because it is the shape the language gives a
   user's projection, not a schema with presentation of its own.
4. **Annotated fields join the shown fields** of every family unless the user chose the fields
   (§5.5, §6.5): an `annotation:` field (ADR-1157) missing from the default view is appended after
   it, and its importance is at least `Secondary`. The descriptor maps each kind to its ADR-1133
   role: risk → `ui.risk`, protection → `ui.warning`, proposed → `ui.accent` (EMPHASIS), historical →
   `ui.dim` (PROVENANCE), uncertain → `ui.unknown`. Drawing them is #230's and #235's.
5. **Per field** the descriptor carries the header (`NAME`, as the table always spelled it),
   importance (identity → `Primary`, shown or annotated → `Secondary`, otherwise `Detail`),
   alignment (right for numeric types), width policy (`Natural`: ADR-0073's layout), truncation
   (`Marked`: never silent, §15.3; the marker itself is #229's), the declared unit, and the tokens
   of its `roles`. `Density` has one value, `Normal`, until #228's `render.density`.
6. **Identity is reported, never replaced** (§6.4): `identity_fields()` is the schema's identity
   whatever the shown fields are, and the descriptor holds field names only — no object, no
   `ObjectRef`, no `ValueRef`.
7. **Not serialised.** No cache or fixture stores a descriptor, so it has no format and no version
   (§6.7). A future serialisation gets a versioned format in the increment that needs it.
8. **The ordinary table is built from it**: `Renderer::table` compiles the descriptor and
   `Renderer::table_for` lays the columns, headers, alignment and role tokens out of it, so the
   `ono.action-result/1` status colours come from the contract (closing ADR-1127's third
   presentation table).

## Consequences

- One path: the table, the list, the hierarchy view and the sink's family dispatch read the same
  compiled answer, and #230's width budgeting reads importance from it rather than from widths.
- `format table --columns` keeps its own table for now (`ono-command/src/impls/convert.rs`): it
  renders a field the value lacks as the failure of reading it, which the descriptor path renders
  as `null`; aligning the two is a behaviour change outside this increment.
- Tests: `crates/ono-render/tests/descriptor.rs` (determinism, each tier over the ones below,
  `select` as the user's projection, identity kept, annotations in table, record and list).

## Alternatives considered

- **Pass `select`'s field list to the renderer beside the values.** Rejected: the projection is
  already in the values, and a second channel could disagree with it.
- **Let a family choose its own columns.** Rejected: the list and record families must show the
  same fields as the table, or an annotation could survive one family and not another.
