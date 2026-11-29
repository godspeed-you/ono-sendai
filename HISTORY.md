# Ono-Sendai Project History

How the shell was built, in the order the dependencies allowed. This document is about the
*construction* of Ono-Sendai; the product itself is described in [`README.md`](README.md), its
reasoning in [`PHILOSOPHY.md`](PHILOSOPHY.md), and what it currently guarantees in `docs/`.

Release-by-release changes live in `docs/releases/`. The live work board — what is in progress,
what is deferred, what is known broken — is [`docs/STATE.md`](docs/STATE.md). Neither is
duplicated here.

## The original specification

The project started from one document: `docs/specs/ono_sendai_shell_spec_v0.2.md`, a narrative
specification detailed enough that command metadata, object schemas, the error taxonomy, the
grammar and the test matrices are all derivable from it. It is immutable and checksummed — where
it turned out to be ambiguous, silent or wrong, the deviation was recorded in an ADR and the
document was left exactly as written. The complete list of divergences is therefore one `grep`
away, in `docs/adr/`.

The specification's §37 laid out ten phases, A to J, in dependency order. Each finished phase is
tagged in git with the acceptance case that proves it:

```bash
git tag -n99 phase-a          # what Phase A delivered, and what proves it
git switch --detach phase-a   # the tree exactly as that phase left it
```

## The phases

| Phase | Delivered |
|---|---|
| **A** | **Language and Unix shell foundation** — the parser, the execution model, quoting, jobs and signals. The point at which `ono` was already usable as a login shell, before it was interesting. |
| **B** | **Value system and native pipelines** — the typed stream engine. Values with types, units and null-ness travelling between stages instead of characters. |
| **C** | **Linux core providers** — process, file, user, mount, interface, socket and service, read from the system's own interfaces rather than from another tool's output. |
| **D** | **Consistency and discoverability** — the registries in `docs/contracts/` as the single source for dispatch, `help`, semantic completion, `explain` and the generated reference. The phase that made the language learnable. |
| **E** | **Contextual systems interface** — the context stack: `enter`/`leave`, `@`-reuse, and a prompt that says which context you are in. |
| **F** | **Live system semantics** — `watch`, event streams, tables that update in place, and native stages that can be backgrounded as jobs. |
| **G** | **Relationship graph** — `trace`, graph values, and the provenance and confidence that keep an observed edge distinguishable from a guessed one. |
| **H** | **Remote links** — the protocol, the agent (`ono --agent`), capability negotiation, and remote hosts that behave like local contexts. |
| **I** | **KUANG/11 extension runtime** — the capability broker, the audit trail, the SDK, and a deterministic test host every package must pass. |
| **J** | **Advanced TUI views** — `view`, and a cursor that sets `@`, added only where the semantics justified a full-screen view. |

## v0.3 — External command adaptation

The first enhancement layered on the base specification
(`docs/specs/ono_sendai_shell_spec_v0.3_external_command_adapters.md`).

`ps`, `ip`, `ss`, `lsblk`, `findmnt`, `lsns`, `stat`, `df`, `find`, `git`, `lsof`, `curl`,
`systemctl` and `journalctl` became typed *when a typed consumer follows* — the adapter rewrites
the invocation to the tool's own machine-readable form and decodes it into the same schemas the
native providers use — and stayed raw bytes otherwise. `raw` bypasses the layer unconditionally;
`adapt` demands structure and fails visibly rather than guessing.

This is the release that made "Unix remains underneath" a technical property rather than a
promise.

## v0.4 — The spatial systems interface

The second enhancement (`docs/specs/ono_sendai_shell_spec_v0.4_spatial_systems_interface.md`), and the
one that gave the machine a geography.

Fourteen commands carry the model — `look`, `near`, `find place`, `enter`, `follow`, `jump`,
`back`, `up`, `home`, `trail`, `map`, `map links`, `pin`, `unpin` — and the tranche's house rule
was that every acceptance scenario must discover its object *cold*, by place and property alone,
before anyone types its name. Places got an identity that survives pid reuse, a denied
neighbourhood became a reported state rather than an absence, and a linked host became a place
with its own root.

## v0.4.1 — Hardening, trust and release integrity

The third enhancement (`docs/specs/ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md`)
added no new surface. It made the boundaries v0.4 described into boundaries the code enforces: a
remote link authenticates both ends with mutual TLS before a single frame crosses, a plugin tier
that calls itself confined fails closed when a control cannot be installed, and resource limits
bound what an orientation may read and say how much they left out. It was also the first release
signed keylessly by its own workflow, with provenance binding every artifact to the inputs that
built it.

## v0.4.2 to v0.4.4 — KUANG/11 grows up

Three patch releases finished the extension runtime. v0.4.2 let a loaded package act as a
provider — typed targets, relations, places and bounded actions, on the same contract the native
providers answer. v0.4.3 implemented the plugin installation and permission specification
(`docs/specs/kuang11/`): `install plugin <name>` as one transaction ending ready, and permissions a
person grants as intentions the broker turns into capabilities. v0.4.4 let a plugin be signed
keylessly, as the shell itself is, with publisher identities enrolled in `trust.yaml`.

## v0.5 — The temporal and causal systems interface

The fourth enhancement (`docs/specs/ono_sendai_shell_spec_v0.5_temporal_causal_systems_interface.md`)
gave the session an instant beside its place. `at -10m` moves the temporal coordinate, `now` comes
back, and between them sit an evidence ledger, a reconstruction engine, a timeline, `changes` and
`why`. The rule that governs all of it is that Ono reconstructs only what its evidence supports,
and a nearby event is never promoted to a cause. The recorder that collects the evidence is off
until a person starts it.

## v0.6 — Prospective change, protection and recovery

The fifth enhancement (`docs/specs/ono_sendai_shell_spec_v0.6_prospective_change_protection_recovery.md`)
made a mutation an object before it is an event. `plan` produces a `ChangePlan` that says what it
would touch, what would protect it and what would stay irreversible; `apply` executes exactly the
reviewed plan; `verify` checks the outcome; `recover` plans its way back from a recovery point —
ZFS, Btrfs or a file copy — preferring the method that loses the least. Planning changes nothing,
and a protection claim names what it does not cover.

v0.6.1 (`docs/specs/ono_sendai_shell_spec_v0.6.1_stabilization_polish.md`) added no capability. It
made things the shell already did in two ways behave as one design — completion inside a
predicate first among them. v0.6.2 changed what the shell is built from and how it is proven: a
binary half the size held to a budget, KUANG/11 components compiled once at install, a static core
build, and a test suite and release tooling that give the same answer on a loaded machine as on a
quiet one. v0.6.3 stabilized the language and the contracts: a function is a pipeline stage wherever
it stands, a block streams inside a function and runs as a background job, `to jsonl` writes a live
stream as it arrives, `explain`'s plan is data, completion answers outside a terminal, and every
command example runs against the schema its command declares. v0.6.4 stabilized the system and
spatial model: cgroups, namespaces and addresses became provider targets, a place behind a container
or a namespace boundary says so, the map searches beyond what it drew, and a selective `where` or a
`trace` of one object asks the provider for that much. v0.6.5 stabilized the KUANG/11 ecosystem: a
background job runs a package in the session's own instance, a destructive plugin command meets
the confirmation a core one meets, a package's declared risk is held to its capabilities, and
contributed places and relations reach as far as core ones — pins that outlive the session, scopes,
named relations with a cost, and edges into another package's kind of place. v0.6.6 stabilized
remote links and change: a listening agent enforces the ceilings its configuration names, a
refused peer is told why within a bound, a link is probed when a view shows its latency and the
map draws a second hop as a report, the ledger says what happened and bounds its work, and a plan
observes the machine once and holds a package name to one package.

The three stabilization releases are done. Four further enhancements come next — v0.7 to v0.10,
from rich terminal presentation to native AI assistance — specified and not yet built.

## How it was built

Strictly test-driven and largely agent-driven, under the contract in
[`AGENTS.md`](AGENTS.md): no production code without a failing test first, the specification
immutable, every decision the specification left open made autonomously and recorded as an ADR,
and a containerised acceptance suite — the real binary, installed as an unprivileged user's login
shell, with the network cut — as the referee for whether a capability exists at all.

`scripts/release-check.sh` prints `release-check: the shell is release-ready`, and that line,
not anyone's judgement, is the project's definition of done.
