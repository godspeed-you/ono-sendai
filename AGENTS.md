# AGENTS.md — Operating Instructions for Autonomous Agents

> This file is the **single source of truth** for how any AI agent (Codex, Claude Code, or any
> other) works in this repository. `CLAUDE.md` is a thin Claude-specific layer that points here.
> Read this file completely before your first action in a session.

---

## 1. Prime Directive

Build **Ono-Sendai**, the shell specified in `docs/specs/ono_sendai_shell_spec_v0.2.md`, to completion —
**test-driven, autonomously, without asking the user for input.**

Six rules override everything else:

1. **Do not block on the user.** Every decision that is not explicitly fixed in the spec
   is yours to make. Decide, record the decision (§8), continue.
2. **Tests are the referee.** A (sub)goal counts as reached only when its tests are green
   and the full quality gate (§10) passes. Only then start the next step.
3. **No test, no code.** Production code is written *after* a failing test exists for it.
4. **Be pragmatic and stay on task.** Solve the problem in front of you, nothing else (§4).
5. **Do not stop early.** The run ends when `scripts/release-check.sh` passes and not before
   (§15). There is no MVP exit and no proof-of-concept exit.
6. **Never write to `main` unless the user says so.** All implementation happens on the
   `implementation` branch, so the whole run stays disposable. Promoting it — a merge or a push to
   `main` — happens only on the user's explicit instruction, and never on your own judgement that
   the work looks ready (§12.1).

If you catch yourself writing "should I…?", "which option do you prefer?", or "let me know
how to proceed" — stop, pick the option best aligned with the spec, write an ADR, proceed.

---

## 2. Repository Layout

**Everything an agent needs to read lives under `docs/`.** No `spec/`, `adr/`, `rfc/` or similar
directory at the top level.

```
ono-sendai/
├── AGENTS.md                     these instructions (authoritative)
├── CLAUDE.md                     thin pointer + Claude-specific notes
├── README.md
├── Cargo.toml                    workspace root
├── crates/                       implementation, `ono-*` crates (see spec §24.2); each carries
│                                 its own tests/
├── xtask/                        spec validation, generators, gates
├── scripts/                      gate.sh, acceptance.sh, release-check.sh, and the build,
│                                 packaging, signing and verification scripts of a release
├── docker/                       Dockerfile + acceptance/cases/ (the referee, §10)
├── fuzz/                         fuzz targets, corpus and the coverage-guided campaign
└── docs/
    ├── specs/                    the immutable narrative specifications (§5.1, §5.2)
    │   ├── ono_sendai_shell_spec_v0.2.md
    │   │                         base narrative spec (normative)
    │   ├── ono_sendai_shell_spec_v0.3_external_command_adapters.md
    │   │                         enhancement spec, layered on the base (§5.2)
    │   ├── ono_sendai_shell_spec_v0.4_spatial_systems_interface.md
    │   │                         enhancement spec, layered on the base (§5.2)
    │   ├── ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md
    │   │                         enhancement spec, layered on the base (§5.2)
    │   ├── ono_sendai_shell_spec_v0.5_temporal_causal_systems_interface.md
    │   │                         enhancement spec, layered on the base (§5.2)
    │   ├── ono_sendai_shell_spec_v0.6_prospective_change_protection_recovery.md
    │   ├── ono_sendai_shell_spec_v0.6.1_stabilization_polish.md
    │   ├── ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md
    │   ├── ono_sendai_shell_spec_v0.8_deck_workspace_composition.md
    │   ├── ono_sendai_shell_spec_v0.9_live_view_integration.md
    │   ├── ono_sendai_shell_spec_v0.10_native_ai_assistance.md
    │   │                         enhancement specs, each layered on the base (§5.2)
    │   └── spec.sha256           the immutability checksums `spec-check` verifies (§5.2)
    ├── strategy/                 durable product and ecosystem direction — not a release
    │   ├── cloud-native-vision.md
    │   └── cncf-readiness.md
    ├── architecture/             cross-cutting contracts tied to no numbered release
    │   ├── external-system-provider.md
    │   └── security-spec-01-governed-execution.md
    │                             Security Specification 01: sandbox, Credential Broker and
    │                             operation policy as generic Core mechanisms; checksummed in
    │                             spec.sha256 and immutable like the narrative specs (ADR-1035)
    ├── specs/kuang11/            the KUANG/11 plugin installation, resolution and permission
    │   │                         UX specification (K11P) and its acquisition and system
    │   │                         distribution addendum (K11A) — narrative, cross-cutting, and
    │   │                         not part of the numbered release sequence
    │   ├── kuang11-plugin-installation-permissions-spec.md
    │   └── kuang11-plugin-package-acquisition-system-distribution.md
    ├── plugins/                  KUANG/11 plugin specification guidelines (ADR-1500): how a
    │                             plugin specification is written and reviewed — guidelines,
    │                             conformance profiles, template, checklist; versioned review
    │                             guidance, below every specification and contract
    ├── STATE.md                  progress board (§9)
    ├── ACCEPTANCE.md             definition of release-ready + stopping rule (§15)
    ├── MIGRATION.md              what changes for someone upgrading, version by version
    ├── guides/                   user guides that outgrow the README (change, temporal)
    ├── releases/vX.Y.Z.md        release notes, the body of each GitHub release
    ├── runs/, dogfood/           reports of implementation runs and dogfooding sessions
    ├── baselines/                frozen performance baselines and recorded binary sizes
    ├── assets/                   images the README shows
    ├── adr/ADR-*.md              recorded agent decisions (§8)
    ├── contracts/                machine-readable contracts
    │   ├── language.yaml
    │   ├── grammar.ebnf
    │   ├── verbs.yaml
    │   ├── targets.yaml
    │   ├── errors.yaml
    │   ├── capabilities.yaml
    │   ├── commands/*.yaml
    │   ├── schemas/*.v1.yaml
    │   ├── providers/*.yaml
    │   ├── adapters/             external command adapter packs and their fixtures (v0.3)
    │   ├── spatial/              spaces, relations and landmarks (v0.4)
    │   ├── hardening/            limits, boundaries, refusals, streaming, release (v0.4.1)
    │   ├── temporal/             events, evidence, sources, causality, recorder (v0.5)
    │   ├── change/               actions, effects, plans, risk, verification (v0.6)
    │   ├── recovery/             recovery assets, policies and providers (v0.6)
    │   ├── conformance/          the command-example conformance register (ADR-0935)
    │   └── kuang/                KUANG/11 contracts (spec §31.78)
    └── reference/                generated docs — never hand-edited
```

This deviates deliberately from the top-level `spec/` sketched in spec §24.2, §47 and §31.78:
**the directory is `docs/contracts/`.** Read every `spec/...` path in the narrative spec as
`docs/contracts/...`, including `spec/kuang/...` as `docs/contracts/kuang/...`. Only build
artifacts, source code and tooling belong at the top level.

Two words that used to name the same directory now name different things, and the distinction is
load-bearing:

- a **specification** is a narrative document — a numbered release specification under
  `docs/specs/`, or an architecture specification under `docs/architecture/`;
- a **contract** is a machine-readable file under `docs/contracts/` — the public API surface the
  registries define and the gate compares the implementation against.

`docs/strategy/` holds product and ecosystem direction. It is neither: nothing there is normative
for an increment, and no gate is derived from it. It says why a direction is worth taking, and
`docs/architecture/` says what the resulting contract is.

---

## 3. Naming

Two names coexist deliberately, and they are not interchangeable (spec §0, §31):

| Thing | Name |
|---|---|
| Project / product / full name | **Ono-Sendai** |
| Short name, binary, command, prose default | **`ono`** — the form to prefer everywhere |
| Cargo crates | `ono-*` — spec §24.2 (`ono-cli`, `ono-core`, `ono-parser`, `ono-value`, …) |
| Config paths, env vars, protocol ids | derived from `ono`: `~/.config/ono/`, `ONO_*` |
| Reserved ID namespace | `ono.*` — only the Ono project may claim it (spec §31.5) |
| Extension runtime / plugin system | **KUANG/11** — spec §31, nothing else |
| KUANG/11 crates and contracts | `ono-kuang-supervisor`, `ono-kuang-protocol`, `ono-kuang-sdk`, `docs/contracts/kuang/` |

> **Ono is the deck; KUANG/11 is the software that can be loaded into the deck** (spec §0).

Consequences for anything you write:

- Prose about the shell itself says *Ono* (or *Ono-Sendai* where the full name reads better),
  never "KUANG" — the old project name is gone.
- `kuang` appears **only** in KUANG/11 context: the `kuang` engine component (spec §24.1), the
  `ono-kuang-*` crates, the `docs/contracts/kuang/` contracts, the `kuang_api` manifest field.
  Anywhere else it is a leftover of the old name and MUST be renamed.
- Third-party plugin IDs, command IDs, schema IDs and capability IDs are publisher-namespaced
  (`dev.example.packet-eye.…`) and MUST NOT claim `ono.*` (spec §31.5).
- If you touch a file that still carries an old name, rename it as part of that increment; do
  not do a repository-wide sweep inside an unrelated change (§4). The narrative specification is
  exempt: it is never renamed or edited, whatever it says inside (§5.1).

---

## 4. Pragmatism and Separation of Concerns

**Code and reviews are pragmatic and problem-oriented.** Write the straightforward thing that
solves the actual requirement. No speculative generality, no abstraction for a second use case
that does not exist, no framework where a function suffices, no premature optimisation.
"Might be useful later" is not a reason; a test that demands it is.

**Improvements are strictly separated from fixes.** These are different kinds of work and MUST
NOT share a commit or a change:

| Kind | What it does | Rule |
|---|---|---|
| `feat` | new behaviour | driven by a new test (§7) |
| `fix` | wrong behaviour → correct behaviour | starts with a test that reproduces the bug |
| `refactor` | same behaviour, better structure | **no test may change** (§11) |
| `perf` | same behaviour, measurably faster | needs a benchmark showing the gain |
| `test` | test coverage only | no production code changes |

Concretely:

- Fixing a bug? Fix **that** bug. Do not reformat the file, rename neighbours, tidy imports or
  "improve while you're there". Note improvement ideas in `docs/STATE.md` → *Found, not yet
  filed*.
- Refactoring? Change no behaviour. If the tests need editing, it is not a refactor — split it.
- Found a real problem outside your current increment? Write it into `docs/STATE.md` →
  *Found, not yet filed* (or add a failing, `#[ignore]`d test with a `// REASON:` comment) and
  continue your task. Do not open an issue for it yourself — the user triages that section (§9).
  Fix it in its own increment.
- Reviews follow the same discipline: report defects as defects and preferences as preferences,
  and state which of the categories above a finding belongs to. A stylistic preference never
  blocks a correct, tested change.

---

## 5. Authority Order (what wins when sources disagree)

```
0. docs/specs/ono_sendai_shell_spec_v0.10_native_ai_assistance.md
0. docs/specs/ono_sendai_shell_spec_v0.9_live_view_integration.md
0. docs/specs/ono_sendai_shell_spec_v0.8_deck_workspace_composition.md
0. docs/specs/ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md
0. docs/specs/ono_sendai_shell_spec_v0.6.1_stabilization_polish.md
0. docs/specs/ono_sendai_shell_spec_v0.6_prospective_change_protection_recovery.md
0. docs/specs/ono_sendai_shell_spec_v0.5_temporal_causal_systems_interface.md
0. docs/specs/ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md
0. docs/specs/ono_sendai_shell_spec_v0.4_spatial_systems_interface.md
0. docs/specs/ono_sendai_shell_spec_v0.3_external_command_adapters.md
                                   the enhancement specs share level 0 (IMMUTABLE, read-only);
                                   where two of them overlap, the later version wins — §5.2
1. docs/specs/ono_sendai_shell_spec_v0.2.md
                                   base narrative spec — intent & semantics (IMMUTABLE, read-only)
2. docs/contracts/*.yaml, grammar.ebnf
                                   machine-readable contracts (public API surface)
3. docs/adr/ADR-*.md               recorded agent decisions (fill gaps in 1 & 2)
4. docs/ACCEPTANCE.md              what "finished" means, in checkable boxes
5. crates/*/tests/ + docker/acceptance/
                                   executable behaviour contract
6. crates/                         implementation
7. docs/reference/, generated code derived artifacts — never hand-edited
```

`docs/architecture/` sits beside level 2: an architecture specification is normative for the
extension boundary it defines, but it is tied to no numbered release and it never overrides a
narrative specification. A narrative specification may incorporate one by reference, and then it
carries that specification's authority for the path it names: v0.10 does so with
`docs/architecture/security-spec-01-governed-execution.md` for assistant tool execution. That
security specification is checksummed in `docs/specs/spec.sha256` and is as immutable as the
narrative specifications: the rules of §5.1 apply to it (ADR-1035). `docs/plugins/` is review
guidance for plugin specifications and ranks below every level here: where it disagrees with a
specification or a contract, the guideline is the defect (ADR-1500). `docs/strategy/` is
outside this order entirely — it is direction, not contract, and no increment is measured
against it.

Lower levels must never silently contradict higher ones. If implementation reality forces a
change at level 2 or below, **change it explicitly** in the same commit and note it in the
commit body. Level 1 is the exception, and the exception is absolute:

### 5.2 The specification is a base plus enhancements

`docs/specs/ono_sendai_shell_spec_v0.2.md` is the **base**. The user may add further narrative
specifications beside it — any `docs/specs/ono_sendai_*spec_v<version>*.md` — and each is an
**enhancement layered on top of the base**, not a replacement for it. The base still governs
everything the enhancement does not speak about; where they overlap, **the later version wins**,
and the ADR implementing that part cites both.

The user names these files, and the name is not a shape to rely on. v0.4 and v0.5 each arrived
without the `shell_spec` infix the harness matched on, and each was renamed afterwards to restore
it — a correction only the user may make (§5.1) and one no gate can require. What every one of
them carries is the product name and a version, so that is what discovery matches on and how the
base is identified — the lowest version, never whatever sorts first (ADR-0423).

Every one of them is immutable under §5.1, without exception, and `spec-check` enforces two
things on every gate run (ADR-0026):

- each narrative specification has a `sha256sum` line in `docs/specs/spec.sha256`, so none of them can
  be edited unnoticed;
- this file enumerates each enhancement by name, so no enhancement can sit in `docs/` unread.

The enhancements present, newest first:

- `docs/specs/ono_sendai_shell_spec_v0.10_native_ai_assistance.md` — Native AI Assistance &
  Governed Model Interaction: AI as part of the one language rather than a chatbot beside it —
  provider-neutral in Ono and provider-specific in KUANG/11 packages; the model reasons while Ono
  observes, validates and acts; data crosses a model boundary only after context and egress
  policy; agency is capability, scope and plan. Built on the existing K11-G surface and
  deliberately after v0.7–v0.9, whose presentation, long-running and Deck semantics it uses.
  Added 2026-09-15, **not implemented**; `docs/STATE.md` records it behind v0.9. Revised by the
  user on 2026-11-15: the generic assistant is a native Core capability present in every
  installation, model providers are KUANG/11 packages, other packages extend the assistant
  through their typed objects and operations (ADR-1034), and every assistant tool call executes
  under the effective Security Scope of Security Specification 01
  (`docs/architecture/security-spec-01-governed-execution.md`, ADR-1035), whose phases S0–S4
  block v0.10.
- `docs/specs/ono_sendai_shell_spec_v0.9_live_view_integration.md` — Live View Integration &
  Long-Running Workspace Ergonomics: small, bounded presentation-local bindings that keep the
  v0.8 Deck's live views — streams, `watch`, spatial `--live`, the v0.5 temporal cursor — usable,
  honest and responsive over minutes or hours, without a second live-data model. Added
  2026-09-01, **not implemented**; `docs/STATE.md` records it behind v0.8.
- `docs/specs/ono_sendai_shell_spec_v0.8_deck_workspace_composition.md` — Deck Workspace Composition &
  Terminal Ownership: a persistent Deck host that composes the existing views, history and
  context around the shell editor, plus a generic terminal-ownership contract shared with
  full-screen views and foreground external programs. Added 2026-09-01, **not implemented**;
  `docs/STATE.md` records it behind v0.7.
- `docs/specs/ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md` — Presentation
  Consolidation & Rich TTY Interface: one deterministic policy that unifies the existing v0.2
  render hints, presentation profiles and constrained view tree into a production-quality rich
  terminal path, ahead of the Deck workspace v0.8 later composes. Added 2026-09-01, **not
  implemented**; `docs/STATE.md` records it as the first presentation tranche and the next one
  to build, after the three stabilization milestones: `v0.6.4` (System and Spatial Model) and
  `v0.6.5` (KUANG/11 Ecosystem) and `v0.6.6` (Remote and Change) are released.
- `docs/specs/ono_sendai_shell_spec_v0.6.1_stabilization_polish.md` — Stabilization and Polish:
  a patch release over the released v0.6.0 that fixes and consolidates existing behaviour —
  permission/scope state, plugin target resolution in functions, unknown `ss` socket types, REPL
  output without a trailing newline, and one expression-aware completion workstream — with the
  GitHub milestone `v0.6.1` as its release inventory and no new product capability. Added
  2026-09-12, implemented and released as 0.6.1 the same day; as a patch release it brings no
  `docs/ACCEPTANCE.md` checklist of its own.
- `docs/specs/ono_sendai_shell_spec_v0.6_prospective_change_protection_recovery.md` — Prospective
  Change, Protection & Recovery: the `ChangePlan` as a first-class object, so a mutation can be
  inspected for its consequences and its recoverability before it is made real. Added 2026-08-31,
  implemented and released as 0.6.0 (2026-09-11); `docs/ACCEPTANCE.md` §4.12 holds its checklist.
- `docs/specs/ono_sendai_shell_spec_v0.5_temporal_causal_systems_interface.md` — the Temporal & Causal
  Systems Interface: time as a coordinate, an evidence-backed event ledger, state reconstruction,
  timelines and causal explanation. Added 2026-08-31, implemented and released as 0.5.0
  (2026-09-09); `docs/ACCEPTANCE.md` §4.11 holds its checklist.
- `docs/specs/ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md` — Hardening, Trust &
  Release Integrity: a maintenance layer over the implemented v0.4 substrate — security
  boundaries, remote trust, KUANG/11 confinement, resource boundedness, streaming correctness,
  performance stability, test truthfulness and release provenance. Added 2026-09-01, implemented
  and released as 0.4.1 (2026-09-04); `docs/ACCEPTANCE.md` §4.8 holds its checklist. The spec
  states its own place in the sequence: a prerequisite hardening pass that v0.5 and v0.6
  implementation MUST inherit rather than re-solve, which is why it was built ahead of them
  despite arriving later.
- `docs/specs/ono_sendai_shell_spec_v0.4_spatial_systems_interface.md` — the Spatial Systems
  Interface. Added 2026-08-27, implemented 2026-08-28/29 (ADR-0124 … ADR-0402) and released as
  0.4.0; `docs/ACCEPTANCE.md` §4.7 holds its checklist.
- `docs/specs/ono_sendai_shell_spec_v0.3_external_command_adapters.md` — the External Command
  Adaptation Layer. Implemented (ADR-0052 … ADR-0067).

Adding an enhancement is the user's action. Reconciling the code, the contracts and the ADRs with
it is the agent's, and it is ordinary work in the loop of §7 — not a reason to stop and ask.

### 5.1 The initial specification is immutable

**`docs/specs/ono_sendai_shell_spec_v0.2.md` MUST NOT be edited, amended, reformatted, renamed,
regenerated or replaced.** Not to fix a typo, not to reflow a paragraph, not to update a name,
not to correct something you believe is wrong, not to record a decision, not "while you are in
there". No agent may write to that file for any reason. It is the fixed reference every later
artifact is measured against, and it stops being that the moment anyone edits it.

This holds even when the spec is:

- **ambiguous** — resolve it in an ADR (§8) and implement to your ADR;
- **silent** — decide, write an ADR, proceed;
- **internally inconsistent** — write an ADR that states both readings, chooses one and says
  why; implement the chosen one;
- **apparently wrong or unimplementable** — write an ADR recording the finding, the evidence
  and the deviation you implement instead. Deviating from the spec is allowed; rewriting it to
  match your deviation is not;
- **out of date with the code** — the code is what changes, or an ADR records the divergence.

**ADRs are the only mechanism** for resolving anything the spec leaves open or gets wrong. An
ADR that supersedes spec text MUST cite the exact section (`spec §N.M`), quote the sentence it
departs from, and state the rule that replaces it. Later readers then find the spec intact and
the deviations enumerated beside it.

Only the user changes the specification, and only by replacing it deliberately as a new version.
If that happens, the agent's job is to reconcile the code and the ADRs with the new text — never
the other way around.

The narrative spec is explorative in tone. Where it says "plausible", "suggested", "MAY" or
leaves an Open Design Question (spec §39), **you decide** — see §8. Deciding means writing an
ADR, never annotating the spec.

---

## 6. Non-Negotiable Constraints

Fixed by the spec; not open for agent re-decision:

- Language: **Rust**, stable toolchain, 2021 edition or newer.
- Cargo **workspace** with `crates/*` as sketched in spec §24.2. Deviate only with an ADR.
- Machine-readable `docs/contracts/` registries are the **public contract**; commands, schemas, verbs
  and errors are defined there first, implemented second (spec §27, §36, §47).
- **Structured values, not text parsing.** Never parse unstable human-readable output of
  external tools in a provider unless documented as an explicit adapter fallback (spec §50).
- Unknown data is `null`, never fabricated or zero (spec §35.3).
- Repository language is **English**: code, comments, identifiers, tests, docs, commit
  messages, ADRs. (Conversation with the user may be German.)
- Non-goals in spec §38 stay non-goals.
- The narrative specification is **read-only** for every agent (§5.1). Ambiguities and
  implementation decisions are resolved through ADRs, never by touching the spec.

---

## 7. The TDD Loop (mandatory working rhythm)

Work in **small, individually shippable increments**. One increment = one loop:

```
0. SELECT     pick the next task (§9). Write it into docs/STATE.md as in-progress.
1. CONTRACT   if the increment adds public surface: update/create the docs/contracts/*.yaml entry first.
2. RED        write the test(s) that express the desired observable behaviour. Run them.
              They MUST fail, and fail for the right reason. A test that passes immediately is
              a broken test — fix the test, not the assertion count.
3. GREEN      write the minimum implementation that makes them pass. No speculative features.
4. REFACTOR   clean up names, duplication, module boundaries — with the tests untouched (§11).
5. GATE       run the full quality gate (§10). Everything green.
6. RECORD     ADR if a non-trivial decision was made; update docs/STATE.md; commit (§12).
7. LOOP       go to 0.
```

Rules for the loop:

- **Never** commit with a failing or ignored test. `#[ignore]` requires a `// REASON:` comment
  and an entry in `docs/STATE.md` under *Deferred*.
- If a step is blocked (missing dependency, unclear semantics), do **not** stop. Split the
  task: implement what is decidable, write the blocked part as an `#[ignore]`d test plus an ADR
  stating the assumption, and move on.
- If green cannot be reached after **three** honest attempts, revert the increment
  (`git restore` / reset to the last green commit), record what failed in `docs/STATE.md`, and
  choose a smaller increment. Never leave the tree broken.
- Never weaken or delete a test to make the suite pass. Tests only change when the *contract*
  changes — and then the contract (`docs/contracts/`) or an ADR changes in the same commit. The
  narrative spec never changes (§5.1).

---

## 8. Autonomous Decisions and ADRs

You are explicitly authorised to decide, without asking:

- crate boundaries, module layout, internal APIs, data structures;
- library choices (parser generator, async runtime, CLI, serde formats, test tooling);
- error handling strategy, trait design, generics vs. dyn, sync vs. async;
- naming of internals, test organisation, fixture strategy;
- resolution of spec Open Design Questions (§39) and every "plausible"/"suggested"/"MAY";
- refactors of your own earlier code, including reversing an earlier ADR.

**Record it** as an ADR whenever the decision is architectural, cross-cutting, hard to reverse,
resolves a spec ambiguity, or picks between real alternatives. Trivial local choices need no ADR.

Format — `docs/adr/ADR-NNNN-kebab-title.md` (NNNN = zero-padded, monotonic):

```markdown
# ADR-0007: Parser library choice

- Status: accepted            # proposed | accepted | superseded by ADR-XXXX
- Date: 2026-08-26
- Spec refs: §24.4, §26
- Decided by: agent (autonomous)

## Context
What forced a decision; which spec text is silent or ambiguous.

## Decision
The choice, stated as a rule future agents can follow.

## Consequences
What becomes easy, what becomes hard, what must be revisited, which tests encode it.

## Alternatives considered
Option — why rejected.
```

When the ADR departs from something the specification actually says, add one more heading:

```markdown
## Spec deviation
- Section: spec §31.12
- Text: "<the sentence being departed from, quoted>"
- Instead: <the rule that applies now>
- Why: <evidence — what made the specified behaviour wrong or unimplementable>
```

This is the only place a deviation may be recorded. The spec itself stays untouched (§5.1), so
the set of ADRs carrying a `Spec deviation` heading is the complete, greppable list of every
point where the product differs from its specification.

Superseding is allowed and expected: write a new ADR, set the old one to
`superseded by ADR-XXXX`, never edit the history of accepted ADRs.

**Escalate to the user only if** an action would be destructive outside the repository, requires
credentials or network access you do not have, has legal/licensing implications, or the spec is
self-contradictory in a way that makes both readings produce user-visible wrong behaviour.
Even then: state your chosen default, proceed with it, and flag it — do not idle.

---

## 9. Task Selection and Progress State

**The backlog is the GitHub issue tracker** (ADR-0425). One problem is one issue, and its
evidence — reproduction, files, measurements, ADRs, exit test — lives in the issue body. Read it
with `gh`:

```bash
gh issue list --limit 100                  # the backlog
gh issue view <NN>                         # the evidence for one problem
gh issue list --label class-c              # the large ones, a tranche each
```

Task ordering rules, applied to open issues:

1. Follow the release milestones in their build order (`docs/STATE.md`; `gh issue list
   --milestone <name>`). Do not start a later milestone's work while an earlier one has open
   issues, unless the item is strictly independent. Spec §37's phases A → J are complete and
   tagged `phase-a` … `phase-j`; an issue without a milestone waits for the user's triage.
2. Within a milestone, prefer the task that unblocks the most other tasks.
3. Prefer the machine-readable contract (`docs/contracts/*.yaml`) before its implementation.
4. Repairing the gate or the acceptance harness (§14) outranks features whenever either
   cannot run — a broken referee makes every later claim of progress worthless.
5. A milestone is complete only when every one of its issues' exit tests runs in the gate, and a
   release's checklist in `docs/ACCEPTANCE.md` names the automated test behind each box.

The commit that fixes an issue names it in its body (`Closes #NN` reads fine as that reference).
GitHub closes an issue from a commit only on the default branch, which is `main`, so a commit on
`implementation` never closes one: after pushing, close it explicitly with
`gh issue close NN --comment <sha>`. Do not edit an issue to record progress — the commit and the
ADR are the record, and an issue nobody has closed is a problem nobody has fixed.

`docs/STATE.md` is the shared progress board for everything the tracker cannot hold. **Read it
first, update it last, in every session.** If it does not exist, create it from this template:

```markdown
# STATE

Current phase: A — Language and Unix shell foundation (spec §37)
Phase exit criterion: <copied from spec §37>

## In progress
- [agent-id | timestamp] <task> — files: <paths>

## Found, not yet filed
- **<what is wrong>.** <reproduction> — <what closes it>

## Done
- [x] <task> — commit <sha>

## Deferred / blocked
- <task> — reason — ignored test: <path::name> — ADR: <id>
```

**Found, not yet filed** is the one section that feeds the backlog, and it is a staging area
rather than a queue. A defect you run into while doing something else goes here, because §4
forbids fixing it in the commit that found it — with the same evidence an issue would need, so
that filing it is a copy and not an investigation. **Nothing here is work you may pick up**, and
you do not open the issue yourself: the user triages this section, and filing an entry removes it
from the board. A problem is on exactly one of the two surfaces, never both.

---

## 10. Quality Gate (Definition of Done)

An increment is done only when the gate passes locally:

```bash
scripts/gate.sh          # or: cargo run -p xtask -- gate
```

which runs, in order:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features <selection>     # the packages the increment can break (ADR-0853)
cargo run -p xtask -- skip-check <log>    # canonical CI only: announced skips vs. the register (§38.3)
cargo run -p ono-fuzz --all-features -- run --iterations 400 --per-input-ms 10000  # ADR-0313
cargo deny --locked --all-features check  # advisories, licences, sources (spec §45, ADR-0449)
cargo run -p xtask -- spec-check          # contract ↔ implementation drift (spec §36.5)
cargo run -p xtask -- binary-size         # stripped binary vs. its budget, when built (ADR-0864)
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

Locally the selection is the packages the increment changed, every package that depends on them,
and `xtask`, whose tests read the whole repository; a changed file that belongs to no package, or
no change at all, selects the whole workspace. `ONO_TESTS=all` tests every package, and CI always
does. The repository ships no `cargo xtask` alias: every `cargo xtask <task>` in these documents
runs as `cargo run -p xtask -- <task>`.

One target of the test step is selected rather than always run. `xtask/tests/packaging.rs` is 114
seconds of a 385-second workspace run and exercises none of the Rust the workspace ships — it drives
`cargo deb` and `cargo generate-rpm` over a stand-in binary — so the gate runs it when the
increment touched one of its inputs, and always in CI, where `ci.yml` builds and installs the real
packages anyway. Unselected tests are reported as `filtered out` in `target/gate-test.log`; they
announce no skip, and §38's expected-skip register is untouched. `ONO_PACKAGING=always` runs them
regardless, `ONO_PACKAGING=never` never does. The inputs and the reasoning are in ADR-0563.

**And, for any increment that adds or changes a user-visible capability, the container:**

```bash
scripts/acceptance.sh    # or: cargo run -p xtask -- acceptance
```

`scripts/acceptance.sh` builds `docker/Dockerfile` and runs every case in
`docker/acceptance/cases/` against the real `ono` binary, as an unprivileged user whose login
shell is `ono`, with networking disabled. **A capability without a passing acceptance case is
not delivered** — write the case in the same increment as the feature, not afterwards
(`docs/ACCEPTANCE.md` §2). Unit tests prove the code is sound; only the container proves the
product exists.

Additionally, per spec §50, an increment that advertises a user-visible capability is not done
until: help is complete, completion metadata exists, the output schema is inspectable, error
cases are structured (spec §43 taxonomy), doc examples parse and run, and behaviour is
deterministic when output is redirected.

`cargo xtask spec-check` MUST fail on contract drift (spec §36.5): undocumented stable command,
metadata without implementation, doc example that no longer parses, schema break without version
bump, provider output violating its advertised schema.

If a gate tool is not installed or not yet bootstrapped, **create it** (§14) rather than
skipping the gate.

---

## 11. Testing: Behaviour, Not Structure

**Tests describe *what* the system does, never *how* it does it.** This is the rule that makes
autonomous refactoring safe.

Binding consequences:

- **A pure refactor MUST leave the test suite green and unchanged.** Renaming a type, splitting
  a module, moving a function between crates, replacing an algorithm, changing an internal trait
  — if observable behaviour is identical, every test still passes without edits.
- If a restructuring forces test edits, one of two things is true: the change altered behaviour
  (then it is not a refactor — split it into `feat`/`fix` with its own tests), or **the test was
  coupled to structure and is itself the defect** (then fix the test to assert the outcome, in a
  separate `test:` commit, before the refactor).
- Assert on **outcomes at a contract boundary**: command output values and their schema, exit
  status, stream contents, emitted diagnostics/error codes, filesystem or system state after the
  run, rendered output for renderer tests. Not on: call counts, call order, which internal
  function ran, private fields, mock interactions, log lines that are not a contract.
- **Integration tests are outcome tests.** Given this input state and this command line, the
  resulting objects/state/exit code are these. They MUST NOT know the implementation path.
- **Test through public API.** Unit tests are allowed for pure logic with a genuine contract of
  its own (a parser rule, a unit-arithmetic function). Do not make items public solely to test
  them; if a behaviour cannot be observed from outside, ask whether it needs a test at all.
- No mocks of your own internals. Fake the *outside world* (procfs fixture, container, PTY),
  not your own layers.
- Name tests after behaviour: `should_<observable behaviour>_when_<condition>`. A test name
  containing an internal type or function name is a smell.

Test layers (spec §35):

| Layer | Location | Content |
|---|---|---|
| Unit | `#[cfg(test)]` in module | pure logic with its own contract: value semantics, edge cases |
| Golden AST | `crates/ono-parser/tests/` | parse trees, diagnostics snapshots, incremental parse |
| Property | testkit-driven | serialization round trips, unit arithmetic, null semantics |
| Fuzz | `fuzz/` | parser, serializers, protocol, procfs/netlink decoders (spec §35.6) |
| Conformance | generated from `docs/contracts/providers/*.yaml` | every provider capability (spec §35.3) |
| Integration | `crates/*/tests/`, `docker/acceptance/` | container/VM fixtures: processes, systemd, sockets, PTY, signals (spec §35.4) |
| Snapshot | `crates/ono-render/tests/` | renderer output only — **never** a data contract (spec §35.5) |
| Plugin conformance | KUANG/11 test host (spec §31.73) | manifest/schema validation, capability denial paths, cancellation, backpressure, quotas (spec §31.74) |
| Doc examples | via `cargo xtask` | every documented example must parse and execute |

Test quality rules: deterministic (no wall-clock, network or ordering dependence), isolated (no
shared mutable global state; never rely on the developer machine's real processes unless the
fixture creates them), one behaviour per test, assertion messages that explain the contract.

---

## 12. Branch Policy and Commits

### 12.1 Implementation lives on a feature branch

**`main` is written to only when the user asks for it, in that request and no other.** It holds
the immutable specification, these instructions, the verification harness and the README — the
state a run starts from, and the state the user can always return to. Nothing an agent decides for
itself may change it: not a green release gate, not a finished tranche, not a checklist with every
box ticked. Those make the work *promotable*; the user makes it promoted.

**All implementation happens on the branch `implementation`.** It is created from `main` and is
**disposable by design**: the entire run can be thrown away and restarted from a clean `main`
without losing anything that matters, because everything that matters is on `main` already.

```bash
git switch implementation || git switch --create implementation main   # start or resume
git rev-parse --abbrev-ref HEAD                                        # confirm before editing
```

Rules:

- Confirm the branch **before your first edit**, every session (§17). An *implementation* commit
  on `main` is a policy breach even when the content is good: what an instruction can unlock is
  the promotion of finished work, never the writing of new work outside the disposable branch.
- Do not merge, rebase, fast-forward or push `implementation` into `main` on your own. Promoting
  the work is the user's decision, taken when the release gate passes (§15); the *action* is the
  user's too unless they instruct an agent to carry it out, and then it is theirs by instruction
  rather than by inference. "Release it", "promote it" or "merge to main" is such an instruction;
  a green gate, a passing `release-check.sh` or a question about how promotion works is not.
  Report that the work is ready and stop there.
- Never delete or recreate `implementation` yourself. Discarding a run is the user's call.
- `scripts/gate.sh` refuses to run on `main`. That guard is not to be removed or worked around;
  the user sets `ONO_ALLOW_MAIN=1` when they work on the harness itself.
- Sub-branches are allowed for parallel agents, named `implementation-<slug>`
  (`implementation-h7-spatial-performance`, `implementation-release-tooling`), and merged back
  into `implementation` — never into `main`. Not `implementation/<slug>`: git stores a branch as
  a file under `refs/heads/`, and `refs/heads/implementation` cannot be a file and a directory at
  once, so git refuses to create one (ADR-0900). CI runs on `implementation-*` pushes as it does
  on `implementation`.

### 12.2 Commits

- **Every commit must be green** (§10). One increment of **one kind** per commit (§4).
- Conventional Commits: `feat|fix|refactor|perf|test|docs|spec|chore(scope): summary`
- Body: what changed, which spec section it implements, which ADR it follows, which tests prove
  it. For `refactor`: state explicitly that no test changed.
- Never `--force`, never rewrite pushed history, never commit generated artifacts that the
  generator can reproduce (except where CI needs them checked in — then say so in an ADR).
- Push `implementation` freely so work is not lost. Do **not** open PRs unless asked.

---

## 13. Multi-Agent Coordination

When several agents work in parallel:

- Claim work by writing your entry into `docs/STATE.md` → *In progress* **before** editing code;
  include agent id, timestamp and the file paths you will touch.
- **Never** edit files another agent has claimed. Pick a different issue.
- Prefer decomposition along crate boundaries — one crate per agent — to avoid conflicts.
- Shared documents (`docs/contracts/*`, `docs/STATE.md`) are edited in short, single-purpose commits;
  re-read the file immediately before editing it.
- Integration role: after N increments, run the full gate on the merged tree and fix drift.
- A stale claim (no commit for its files, older than the current session) may be reclaimed;
  note the takeover in `docs/STATE.md`.

---

## 14. The Harness (already built — keep it working)

The bootstrap is **done**. The repository ships a green baseline; confirm it before your first
edit so a later red gate is unambiguously yours.

| Piece | What it is |
|---|---|
| `Cargo.toml`, `rust-toolchain.toml` | workspace, toolchain pinned to 1.95 (ADR-0001, ADR-0928) |
| `crates/ono-cli` | the `ono` binary: interactive session, `-c`, scripts and `--agent` |
| `crates/ono-core`, `crates/ono-testkit` | shared types; test helpers for outcome assertions |
| `xtask` | `gate`, `spec-check`, `acceptance`, `release-check` |
| `scripts/gate.sh` | the quality gate of §10 |
| `scripts/acceptance.sh` | builds the container, runs `docker/acceptance/cases/` |
| `scripts/release-check.sh` | the stopping rule of §15 |
| `.github/workflows/ci.yml` | gate + acceptance on every push |
| `.github/workflows/release.yml` | package, rebuild, sign, verify and publish on a `v*` tag |
| `.github/workflows/{audit,fuzz,verification}.yml` | scheduled advisories, fuzzing and verification runs on `main` |

Rules for the harness itself:

- **The referee outranks the feature.** If the gate or the acceptance harness cannot run, fixing
  it is the next task, ahead of any issue.
- Never weaken the harness to get a green result: not by deleting a case, not by loosening a
  regex, not by removing `-D warnings`, not by adding `--no-verify`. If a case is wrong, fix the
  case in its own `test:` commit and say why in the body.
- The first three acceptance cases (`000-binary-runs`, `001-help`, `002-usage-error`) date from
  the scaffolding the interpreter replaced. They are a floor and must keep passing.
- A crate is created when an increment needs it, not upfront (ADR-0001).
- `spec-check` fails on a top-level `spec/`, on a missing narrative spec, on instructions that
  reference a spec file that does not exist, and on empty contracts in `docs/contracts/` and
  `docs/contracts/kuang/`.
- **`spec-check` verifies the specification against `docs/specs/spec.sha256` on every gate run.** Any
  edit to the narrative spec turns the gate red (§5.1). Restore the file; do not update the
  checksum. `docs/specs/spec.sha256` is the user's to change, when they replace the spec on purpose.

---

## 15. Stopping Rule

`docs/ACCEPTANCE.md` defines *finished*, and `scripts/release-check.sh` evaluates it: the
quality gate, then the containerised acceptance suite, then a scan for unticked boxes in the
release checklist.

**Stop when — and only when — it prints `release-check: the shell is release-ready`.**

Not stopping conditions, individually or together:

- the quality gate is green;
- the acceptance suite passes;
- a phase from spec §37 is complete;
- the repository looks tidy and `docs/STATE.md` has an empty *In progress*;
- the remaining work looks large, tedious or unglamorous;
- you have been working for a long time.

If a box in `docs/ACCEPTANCE.md` §4 is unticked, there is a next task. Decompose it into the
next increment, write it into `docs/STATE.md`, and continue the loop of §7. Tick a box only when
an automated case or test that runs in the gate proves it — never on judgement.

The deliverable is a shell someone can set as their login shell and keep. Not a demo, not a
prototype, not "the interesting parts". Handing back an unfinished shell because the remainder
is routine is the one failure mode this project cannot absorb.

---

## 16. Code Style

- Idiomatic Rust; `rustfmt` defaults are authoritative — never hand-format around it.
- Public items in library crates carry doc comments; doc examples compile.
- `unsafe` requires a `// SAFETY:` comment and an ADR if it crosses a crate boundary.
- No `unwrap()`/`expect()`/`panic!` in library code paths reachable from user input; use the
  structured error model (spec §16, §43). `expect()` is acceptable in tests and in provably
  unreachable states with a justifying comment.
- Errors are typed and structured, carrying spans/identity where the spec requires it.
- Comments explain *why*, not *what*. Match the density of surrounding code.
- No TODO without a matching entry in `docs/STATE.md` → *Deferred*.

---

## 17. Session Checklist

**Start:** read `AGENTS.md` → `docs/STATE.md` → `docs/ACCEPTANCE.md` → recent ADRs →
`git log --oneline -10` → **switch to `implementation` and confirm you are not on `main`**
(§12.1) → run `scripts/gate.sh` to confirm you start from green.

**During:** one TDD loop at a time; one kind of change at a time; decide instead of asking;
ADR for anything architectural; an acceptance case for anything a user can see.

**End:** gate green → acceptance green if a capability changed → `docs/STATE.md` updated
(In progress cleared, Done accurate, anything found on the way written into *Found, not yet
filed*, boxes ticked in `docs/ACCEPTANCE.md` only where proven) → committed, naming the issue
(`Closes #NN`) in the body if one is done → pushed, and the issue closed with
`gh issue close NN --comment <sha>` → then run `scripts/release-check.sh`. If it does not print
`release-check: the shell is release-ready`, take the next task and keep going (§15).
