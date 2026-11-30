# ADR-1157: Presentation metadata is four optional keys of the schema contract

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §3.2, §5.4, §5.5, §6.2, §6.3, §6.5, §7.4, §48.2; v0.2 §10.4, §13.1, §22.4, §27.3,
  §44; v0.6 §8.1, §19.2
- Issues: #226
- Decided by: agent (autonomous)
- Builds on: ADR-1131 (the descriptor is compiled from the schema contract), ADR-1133 (a semantic
  role is a theme token), ADR-0226 (one label per object)

## Context

ADR-1131 moves the three presentation tables that live in code — the schema-id switch of
`crates/ono-cli/src/sink.rs`, the label table `ono_provider_api::label::declared_label`, and the
`ono.action-result/1` status → token map of `crates/ono-render/src/value.rs` — into the schema
contract, adding "optional schema keys only where a v0.7 increment needs one". v0.7 §5.5 adds that
v0.4–v0.6 safety and uncertainty markers "MUST survive whatever view family is selected", which a
renderer can honour only if it can tell which fields carry them without a list of field names of
its own (§5.4 forbids "a second hand-maintained presentation registry containing copies of schema
fields"). §6.3 asks CI to catch presentation metadata naming a nonexistent field.

The canonical earlier contract is v0.2 §27.3's schema document as `docs/contracts/schemas/*.yaml`
writes it, read by `ono_value::builtin` into `ono_value::Schema`; v0.2 §10.4 makes an added optional
key a backward-compatible change.

## Decision

1. **Four optional keys, and no others:**

   | Key | Where | Replaces | Read by |
   |---|---|---|---|
   | `default_view.view: <family>` | schema | the schema-id switch in `sink.rs` | `Schema::preferred_view` |
   | `default_view.label: [<template>, …]` | schema | `declared_label`'s per-schema arms | `Schema::labels` |
   | `roles: {<value>: <ui.* token>}` | field | `outcome_token` in `value.rs` | `FieldDef::role_of` |
   | `annotation: risk \| protection \| proposed \| historical \| uncertain` | field | nothing — new | `FieldDef::annotation` |

2. **A view family is a name from `ono_render::ViewFamily`** — the five built-in views of v0.2
   §13.6 (`table`, `list`, `tree`, `raw`, `hex`), `record`, and the domain families of the tiers:
   `execution-plan`, `graph`, `place`, `map`, `change-plan`, `recovery-plan`, `impact`,
   `recovery-asset`, `changes`, `timeline`, `causal-explanation`, `recorder-status`,
   `temporal-hud`, `gap`. The fourteen schemas the sink used to switch on each name theirs.
3. **A label template** is text with `{field}` placeholders, tried in order; the first whose every
   placeholder is known wins. A placeholder is unknown when the field is absent, null or an error,
   and a nested record stands for its own label. One presentation rule stays in the code that
   interpolates, because it is about a kind of value rather than a schema: an unspecified IP address
   reads as nothing, which is how v0.2 §22.4 draws `tcp/:443` (ADR-0226). `ono.connection` and
   `ono.dir` had arms in the table and have no contract; their arms go with the table.
4. **A role is a `ui.*` token name** (ADR-1133: no parallel role enum), keyed by the value as the
   contract spells it — `ono.action-result/1`'s `status` gives `success` `ui.success`, `skipped`
   `ui.warning`, `failed` `ui.danger`, exactly what `outcome_token` painted. It is keyed by
   (contract, field, value), never by the bare word (ADR-1133 decision 4).
5. **An annotation marks a field whose value is a v0.4–v0.6 safety or uncertainty state.** The state
   itself stays the field's value, from the earlier contract (§6.5); the key only says that the
   field is such a state, so the descriptor keeps it in every view family (ADR-1156). This release
   annotates `ono.change-plan/1`'s `risk` and `protection_level`, `ono.recovery-plan/1`'s `risk`,
   `ono.protection-coverage/1`'s `protection`, `ono.proposed-effect/1`'s `confidence`,
   `ono.temporal-change/1`'s `from_time` and `ono.graph-edge/1`'s `confidence`.
6. **Refused where the schema is built and where the contract is checked.** `SchemaBuilder::build`
   refuses a label naming an undeclared field and a role for a value an enum cannot hold
   (`type.unknown_field`); `spec-check` (`xtask::contracts`) refuses those two, a role that is not a
   theme token, an annotation outside the five, and a view family `ViewFamily` does not name — each
   problem naming the schema and the offending key.
7. **Presentation keys are not identity.** `Schema`'s equality and `classify_change` ignore them:
   changing a label or a family is a presentation change, never a schema version (v0.2 §10.4).

## Consequences

- A KUANG/11 package's schema reaches the same labels, roles and families through the same keys,
  because the renderer reads only the schema.
- The generated reference does not yet print the new keys; it prints `default_view.columns` as
  before.
- Tests: `crates/ono-value/tests/schema_presentation.rs` (the keys are read and refused at build),
  `xtask/tests/contracts.rs::should_refuse_presentation_metadata_naming_a_missing_field` and its
  four siblings (the gate refuses them).

## Alternatives considered

- **A `presentation:` block beside `default_view`.** Rejected: `default_view` is already v0.2's
  name for "how this is shown by default", and a second block would be a second place to look.
- **Annotations derived from field names (`risk`, `confidence`).** Rejected: a list of names is the
  copied field catalogue §5.4 forbids, and `confidence` means a v0.6 class on an effect and an
  exact/inferred flag on a graph edge.
- **Role names (`SUCCESS`, `RISK`) in the contract, mapped to tokens in code.** Rejected by ADR-1133:
  two names per meaning.
