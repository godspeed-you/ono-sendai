# ADR-1238: A plan's risk, protection, proposed effects and validated assets are words with the roles their contracts give

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §1.5, §5.4, §6.5, §14.6, §14.8, §23.1, §23.3–§23.5, §38.5, §44.2, §46.4; v0.6
  §3.4, §8.1, §8.2, §10.2, §11.4, §19.2, §20.1–§20.3
- Issues: #235
- Decided by: agent (autonomous)
- Builds on: ADR-1133 decision 4 (a v0.6 word maps to a role by (contract, id)), ADR-1157 (the
  `roles` and `annotation` schema keys), ADR-1160 (`unknown` is the one spelling of a semantic
  unknown), ADR-1237 (roles in a text line)

## Context

v0.7 §14.6 wants risk and protection "as semantic emphasis plus text labels", §23.5 that partial
protection says partial and a validated recovery asset is compactly visible, §14.8 that proposed
values are marked proposed with their v0.6 confidence class, and §23.1/§38.5 that every label
derives from the `ChangePlan` and the related models. The canonical earlier contracts are v0.6's
`ono.change-plan/1`, `ono.protection-coverage/1`, `ono.proposed-effect/1`, `ono.recovery-asset/1`
and the §20 plan view of `ono-change-render`.

Before this, the plan view printed the risk class and the level as words without a role; it printed
`UNKNOWN` for a plan that carried no `risk` at all and for one without a `protection_level` — a label
with no field behind it; it never showed a proposed effect's confidence; and a validated asset was
told from an unvalidated one only by the absence of a `?` line.

## Decision

1. **Roles live in the contracts**, as ADR-1157's `roles` key, keyed by (contract, field, value):
   `change-plan` and `recovery-plan` `risk` — `moderate`, `high`, `critical` `ui.risk`, `unknown`
   `ui.unknown` (`low` plays none); `change-plan` `protection_level` — `unprotected`,
   `compensatable`, `partially-protected` `ui.warning`, `unknown` `ui.unknown` (`protected` and
   `transactional` play none, §44.2); `protection-coverage` `protection` the same where its enum has
   the value; `proposed-effect` `confidence` — `guaranteed`, `expected`, `possible` `ui.accent` (the
   proposed role, ADR-1133's EMPHASIS) and `unknown` `ui.unknown`. `ono-change-render` reads them
   through `ono_value::presentation_of`, so a record carries its contract's roles wherever it came
   from, and an anonymous map plays none.
2. **The labels**, all read off fields and upper-cased as v0.6 spells them: the risk class
   (`  MODERATE`); the level word and its §20.3 mark (`  PARTIALLY_PROTECTED 1/2`); each row of the
   coverage matrix; the impact block's unknown row (`? 1 unknown boundary`), which plays the unknown
   role only where something is unknown; the irreversibility mark `!` (risk) and `? reversibility
   unknown` (unknown); `PLAN NOT EXECUTED` (the proposed/accent role).
3. **A field that is absent shows no label.** A plan without `risk` reads `no risk class was
   recorded`, one without `protection_level` `no protection level was recorded`, a coverage row
   without `protection` `not recorded`; the section still answers in words (v0.6 §10.5), and no
   `UNKNOWN` is drawn that no field says (§1.5). A present `unknown` is still `UNKNOWN`.
4. **Proposed effects under their action.** The plan view's `planned` section — v0.6 §20.1's "What
   does Ono expect to happen?" — lists each action's `proposed_effects` beneath it:
   `proposed  <mark> <kind> <object>  [<before> -> proposed <proposed>]  <CLASS>`. The word
   `proposed` marks the line; the values appear only where the effect knows them (`before_known`,
   `proposed_known`, else non-null); the class is the effect's `confidence` and is never defaulted.
5. **A validated asset says so.** An `ono.recovery-asset/1` whose `validation` record is present gets
   `validated     N of M checks passed`, counting the record's boolean checks; all passing plays the
   success role, any failing the warning role. No `validation` keeps the existing `? no validation
   has confirmed it`.
6. **The default plan view and a single recovery asset are drawn with their roles** by the sink
   (`plan_view_cells`, `recovery_asset_cells`); every other change view keeps its plain lines.

## Consequences

- `plan …` at a colour terminal colours the risk, partial protection and unknowns, and nothing
  routine; without colour it reads the same words.
- A table of plans (`get plan`) also paints its `risk` and `protection_level` cells through the
  descriptor, with the token's marker where a person reads without colour (ADR-0558).
- Tests: `crates/ono-change-render/tests/presentation.rs`; cases
  544-plan-risk-and-partial-protection and 545-proposed-values-carry-confidence (written with the
  sink increment that draws these roles).

## Alternatives considered

- **A role table in `ono-change-render`.** Rejected by ADR-1157 and §5.4: a second registry of
  schema values.
- **Effects only in `inspect plan --actions`.** Rejected: §20.1's third question is answered by the
  default view, and the proposed effects are that answer.
- **`UNKNOWN` for an absent field, as before.** Rejected: an absent field states nothing, and §1.5
  forbids fabricating the detail.
