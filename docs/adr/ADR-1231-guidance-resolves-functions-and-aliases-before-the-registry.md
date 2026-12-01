# ADR-1231: Guidance resolves functions and aliases before the registry

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §13.1, §13.2, §23.2; v0.2 §6.1
- Issues: #232 (review finding T-REV S6)
- Decided by: agent (autonomous)
- Builds on: ADR-0011 (the resolution order), ADR-0951 and issue #223 (the session's definitions
  reach the completer), ADR-1209

## Context

Guidance looked the stage's head up in the native registry only. ADR-0011 resolves a head as a
user function, then an alias (expanded once and resolved again), then a native command. A session
with `alias get = stop` saw the native `get`'s facts — "mutation no" — for a line that stops
processes; a function shadowing a native command was shown as that command.

## Decision

1. Guidance resolves the head in ADR-0011's order, from the session's definitions the completer
   already holds (`SharedDefinitions`, kept current while the prompt runs):
   - **a function**: the facts are that it is the session's own, with its signature, and the route
     to `explain`. A function's body is not a contract, so no type, usage or risk is stated for it;
     nothing of a native command it shadows is either.
   - **an alias**: an `alias` fact (`get → stop`), then the facts of the line with the alias
     expanded once, resolved again from the top with aliases excluded — which is how a cycle ends.
2. Everything else resolves as before (ADR-1209): a native command, a verb, a builtin, a program.

## Consequences

- `crates/ono-cli/tests/guidance_pty.rs::should_state_the_facts_of_what_an_alias_or_a_function_resolves_to`:
  under `alias get = stop`, `get process` shows the alias and `stop process`'s `mutation yes`; under
  `fn stop() {…}`, `stop process` shows the function and no mutation fact.
- `guidance::facts` keeps its signature for a caller with no session; `facts_resolving` takes the
  definitions.

## Alternatives considered

- **Show the shadowed native command's facts with a warning.** Rejected: they describe a command
  the line will not run.
