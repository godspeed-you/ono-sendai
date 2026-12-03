# ADR-1367: Guidance is proved against `help` at the terminal, and its candidates under a definition stay open

- Status: accepted — its open part closed: the completer resolves an alias to its expansion and offers no option for a session function, and a set with nothing in it but facts gets the region on the second Tab
- Date: 2026-12-03
- Spec refs: v0.7 §12.3, §13.1–§13.5, §22.2, §23.2, §23.3
- Issues: #232, #239 (FINAL-TST NOTE 17; ADR-1356's open box "Guidance is registry metadata,
  never invented")
- Decided by: agent (autonomous)
- Follows: ADR-1209, ADR-1231, ADR-1232, ADR-1316, ADR-1356

## Context

FINAL-TST NOTE 17 found four gaps in the proofs of `docs/ACCEPTANCE.md` §4.13.7 "Guidance is
registry metadata, never invented": the types beside each candidate were read from
`ono --complete`, not from the region; no test showed the routes to `explain` and `inspect`; the
`mutation` assertion accepted any row containing "no" (so "none" and "unknown" too); and the
row-pressure test never showed that the rows ran short.

## Decision

Each gap is closed by a proof read where a person reads guidance — the region at a terminal — and
compared with what the registry states through `help` and the contracts:

| Gap | Proof (`crates/ono-cli/tests/guidance.rs` unless named) | Shown to fail by |
|---|---|---|
| types read from `--complete` | `should_show_the_type_the_registry_declares_beside_each_candidate_in_the_region`: each target row's type is `help get <target>`'s output, each field row's the schema contract's type, unit and nullability | the region dropping everything after `<` in a type |
| no route to `explain`/`inspect` | `should_state_in_the_region_what_help_states_for_the_command_being_written`: for a read, a mutation, a destructive command, one that requires `--confirm` every run and one that needs piped input, the region's facts are exactly `help`'s synopsis, `input → output`, risk, the missing requirement and `help · explain · inspect` — and nothing else | the route without `explain` and `inspect`; a read's mutation spelled `none` |
| `mutation` accepting "no" anywhere | `should_show_mutation_only_from_command_metadata` now demands `mutation no · risk read` word for word | a read's mutation spelled `none` |
| rows never shown to run short | `crates/ono-editor/tests/guidance.rs::should_keep_the_safety_facts_when_rows_run_short`: at seven heights beside twenty candidates fewer facts are drawn than there are, a fact that is not about safety appears only once both safety facts do, and where two fit they are `mutation` and `missing` | facts kept in their order without the safety priority |

`should_state_the_registrys_facts_of_what_an_alias_resolves_to_and_none_for_a_function` holds the
facts of an alias to `help`'s for what it expands to, and a function to "defined in this session"
and the route to `explain` alone; it fails when the alias is not resolved.

The box stays **open**. Read off the same region, the candidates beneath the facts describe the
command a definition shadows: under `alias get = stop`, `get process --` lists `get process`'s
`--tree`, `--sample`, `--user` … with their types and docs beneath facts that say the line is
`stop process`; under `fn stop()`, `stop process --` lists the native `--confirm` and `--timeout`
beneath "defined in this session". ADR-1231 resolves the facts in ADR-0011's order and rejected
showing a shadowed command's metadata "because they describe a command the line will not run"; the
option candidates are still completed for the native command. The completer is
`crates/ono-cli/src/repl.rs`'s, which the product branch owns, so the proof is staged as an ignored
red test, `should_describe_under_an_alias_or_a_function_no_option_of_what_it_shadows`, with an
entry under *Deferred* in `docs/STATE.md`.

## Consequences

- §4.13.7's guidance box names the new proofs and stays unticked until the ignored test passes.
- Found on the way, not a defect of this box: beside twenty candidates a terminal under eight rows
  shows no fact at all (ADR-1206 gives the facts a quarter of the region, which rounds to none).
- The mutations that showed each proof fail are `boxes2-guidance-mutations.patch` in the run's logs.

## Alternatives considered

- **Tick on the facts alone.** Rejected: the box is about what guidance shows, and a candidate row
  with a type and a doc from the shadowed command is shown by guidance.
