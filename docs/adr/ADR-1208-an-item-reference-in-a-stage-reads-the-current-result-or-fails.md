# ADR-1208: An item reference in a stage reads the current result or fails

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §17.3, §45.7; v0.2 §6.4, §20.2
- Issues: #233 (review finding T-REV B2)
- Decided by: agent (autonomous)
- Completes: ADR-1199, whose consequences named this path as a separate defect
- Builds on: ADR-1192 (decision 6), ADR-0033

## Context

`docs/contracts/language.yaml` says `@N` is "Item N of the current result", and that an item of an
expired current result fails `result.expired` (ADR-1199). That held at the head of a pipeline
only. Inside a stage's expression the evaluator built the stage's scope without the current
result's items, and `ono-command` answered a missing item with `null`:

- `$s | where @1 == 1` returned `[]` with "condition could not be decided";
- with `limits.history_result_age_ms = 0`, `$s | where @1 == null` returned every row — the
  expired item read as `null`, which `== null` matched.

Neither `result.expired` nor `resolve.target_not_found` was ever raised in a stage, against §17.3:
"Expired references MUST fail explicitly."

## Decision

1. **A stage resolves each `@N` it names before it runs**, exactly as it already resolves each
   `@-N` (ADR-1192): to item N of the current result, to that result's expiry error when it has
   expired, or to `resolve.target_not_found` when it has no item N or no result is retained. One
   function answers both positions, so the head of a pipeline and a predicate cannot disagree.
2. **An `@N` the scope holds no answer for fails `resolve.target_not_found`, never `null`** —
   the same rule `@-N` follows in `ono-command`. A caller that evaluates an expression without
   resolving its items gets an explicit error rather than a silent unknown.
3. Nothing runs again and no provider is asked (§17.3): the answer comes from the result history.

## Consequences

- `crates/ono-cli/tests/results.rs::should_read_item_n_of_the_current_result_inside_a_stage_expression`,
  `::should_fail_an_item_of_an_expired_current_result_inside_a_stage_as_expired` and
  `::should_fail_an_item_past_the_end_inside_a_stage_as_not_found` hold the three answers;
  case `537-expired-reference-fails-explicitly` proves the expired one in the container.
- `Scope::with_items` stays for a caller that has the items at hand; `Scope::with_item_result`
  records an answer that may be an error.

## Alternatives considered

- **Hand the whole current result to every stage scope.** Rejected: it clones a retained result
  into every native stage whether or not it names `@N`, and still needs the expiry error per item.
