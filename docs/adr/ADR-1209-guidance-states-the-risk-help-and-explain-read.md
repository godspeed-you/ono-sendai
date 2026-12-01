# ADR-1209: Guidance states the risk `help` and `explain` read, never a verb's flag

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §13.2, §13.3, §23.1–§23.3; v0.2 §17.1
- Issues: #232 (review finding T-REV B3)
- Decided by: agent (autonomous)
- Amends: ADR-1202 decision 2 (`mutation` "from `verbs.yaml`")
- Builds on: ADR-0587 (a contribution declares its own risk), `docs/contracts/verbs.yaml`

## Context

ADR-1202 took the guidance `mutation` fact from the verb registry's `mutating` flag. `verbs.yaml`
itself says per-command risk lives in the privilege and the provider capability, and `help` and
`explain` read the capability's risk. The two sources disagree on real commands: `enter container`
needs `container.exec` and `detach link` needs `link.manage`, both of risk `mutate`, and guidance
showed "mutation no" for both; a capability of risk `destructive` (`remove file`) was never shown
as such. §13.3: "The renderer MUST NOT invent it from the verb name alone"; §23.1: "Risk,
protection and recovery status come from v0.6 data models"; §23.3 asks that potentially
destructive operations be visibly marked in text.

## Decision

1. **The `mutation` fact is the command's risk**, read exactly where `help` and `explain` read it:
   its provider capability's risk in `capabilities.yaml`, or, for a contribution that has no
   provider capability, the risk its package declares (ADR-0587). It reads
   `yes · risk mutate`, `yes · risk destructive` or `no · risk read`/`observe`, and a risk that
   changes the world is a safety fact painted with the warning role. The word `destructive` is the
   text-level warning §23.3 asks for, and nothing beyond what the metadata says is added.
2. **A command whose metadata states no risk gets no `mutation` fact.** §23.2 distinguishes
   mutating commands "where command metadata knows the distinction"; where it does not, guidance
   says nothing rather than guess from the verb.
3. **A verb written without its target** shows the risks its commands declare: one risk when they
   agree (`stop` → `yes · risk mutate`), otherwise `by target · risk read to mutate`, emphasised when
   the highest changes the world. The verb's `mutating` flag is no longer read by guidance at all.
4. v0.6's plan-time risk descriptor (§17.1 of v0.2, the `ChangePlan`) needs the targets and the
   context, which a line being typed does not have; guidance shows the static risk the metadata
   establishes, and `explain`/`plan` remain the route to the computed one (§13.5).

## Consequences

- `crates/ono-cli/tests/guidance.rs::should_state_the_risk_explain_states_for_the_command_being_written`
  holds guidance and `explain` to the same answer for `enter container`, `detach link`,
  `remove file`, `stop process` and `get process`; case `535-guidance-shows-mutation-from-metadata`
  shows `enter container` mutating and `remove file` destructive at a real terminal.

## Alternatives considered

- **Keep the verb flag and add the capability risk beside it.** Rejected: two answers to one
  question, and the verb flag is wrong for `enter` and `detach`.
- **Fall back to the verb flag when no risk is declared.** Rejected: that is the inference §13.3
  forbids.
