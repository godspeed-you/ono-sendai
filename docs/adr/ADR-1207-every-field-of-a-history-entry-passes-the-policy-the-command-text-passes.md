# ADR-1207: Every field of a history entry passes the policy the command text passes

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §32.5, §16.2, §16.5; v0.2 §17.5, §20.1; v0.3 §1.62
- Issues: #233 (review finding T-REV B1)
- Decided by: agent (autonomous)
- Amends: ADR-1193 decision 3, which considered the result summary and not the other fields

## Context

v0.7 §32.5: "Structured history MUST apply the same or stronger secret-handling rules as legacy
command history." `History::record` passed only the command text through `Policy::redact`. The
other fields of the entry were written as they came:

- `plans`, the argv each adapter ran — after variable expansion, so it holds values the command
  text never spelled out;
- `context` (the link and the place), `mutations[].operation` and the result summary's type and
  schema names.

The independent review reproduced it at a terminal: `ps -C --token=hunter5` stored
`"command":"ps -C --token=<redacted>"` beside `"plans":["ps -o … -C --token=hunter5"]`. A
secret held in a variable reached the plan with no spelling a pattern could match:
`ps -C $env.API_TOKEN` stored the token in the plan, where legacy history, which keeps only the
text, never held it.

## Decision

1. **Every free-text field of an entry passes the history `Policy`**, the same patterns the command
   text passes: each plan, the context's link and place, each mutation's operation, and the result
   summary's type and schema. There is one policy and no second list.
2. **A value the command text lost is lost everywhere.** The values the policy redacts in the
   command text are looked for in every other field and replaced wherever they stand as a value of
   their own — not inside a longer word. An adapter that reshapes `--token hunter5` into
   `-t hunter5` keeps the shape and loses the value.
3. **A secret-named variable's value is a secret wherever expansion put it.** The shell hands the
   history the variables a command's expansion could read — the environment and the session's text
   bindings — and nothing of them is kept. A variable whose value the policy would redact in an
   assignment of its name (`API_TOKEN=…`, `db_password=…`) has its value replaced in every field.
   The rule is the policy's own: a user-configured pattern widens it with no second mechanism.
4. **A value expanded from a variable whose name says nothing is kept as legacy history keeps the
   text**: `let t = "x"; ps -C $t` stores `x` in the plan, and the command text already holds it.

## Consequences

- Structured history now holds no secret that legacy history would not have held, and no value a
  secret-named variable carried, which is stronger than the legacy rule.
- A short secret value that also stands as a word of its own elsewhere in a plan is replaced there
  too. A plan is informational (`explain` of a past command), so an over-redacted word costs
  nothing a user relies on.
- Proofs: `crates/ono-history/tests/history.rs::should_redact_every_structured_field_with_the_policy_the_command_text_gets`,
  `::should_not_keep_a_value_the_command_redaction_removed_in_a_reshaped_plan`,
  `::should_not_keep_the_value_of_a_secret_named_variable_that_expansion_put_in_a_plan`, and the
  reviewer's reproduction at a pseudo-terminal,
  `crates/ono-cli/tests/history.rs::should_keep_no_secret_in_any_field_of_a_history_entry`.

## Alternatives considered

- **Drop `plans` whenever the command text was redacted.** Rejected: it misses the expansion case
  entirely (`$env.API_TOKEN` redacts nothing in the text) and loses `explain` of every adapted
  command that merely mentioned a password option.
- **Stop persisting plans.** Rejected: v0.3 §1.62 makes the adapter and its argv part of what
  history records, and redacting the value keeps the record.
- **Scrub every variable's value.** Rejected: `PATH` or a short binding would erase ordinary words of
  every plan; the policy already says which names hold secrets.
