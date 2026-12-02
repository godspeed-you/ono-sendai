# ADR-1293: Guidance names a bulk confirmation only for a mutating command that declares one

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §13.3, §23.2–§23.4, §2 invariant 1
- Issues: dogfood finding DF-3 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1137, ADR-1201, ADR-1209

## Context

`get process ` + Tab Tab showed `mutation  no · risk read · --confirm above the bulk threshold`.
`crates/ono-cli/src/guidance.rs` appended the phrase whenever `command.confirmation()` was
`Confirmation::Bulk` — the default policy of every command contract — so read-only commands
without any `--confirm` option were said to need one. v0.7 §13.3 bounds guidance to what the
registries establish, and §23.4 forbids inventing confirmations.

## Decision

The mutation fact carries ` · --confirm above the bulk threshold` only when all three hold: the
command's confirmation policy is `bulk`, its risk changes the world (`mutate` or `destructive`,
ADR-1209), and its contract declares an option named `confirm`. `always` keeps its `missing`
fact, unchanged.

## Consequences

- `crates/ono-cli/tests/guidance.rs::should_name_a_bulk_confirmation_only_where_the_command_declares_one`:
  `get process`, `get file`, `get service` name no `--confirm`; `stop process` and `remove file`
  still do.

## Alternatives considered

- **Drop the phrase altogether.** Rejected: for `stop process` and `remove file` it is a true and
  useful fact of the contract.
- **Default the policy to `none`.** Rejected: a contract change for every command to fix one
  sentence of presentation.
