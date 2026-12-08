# STATE

The shared work board. **Read it first, update it last, every session** (AGENTS.md section 9).

**The backlog is not here — it is the GitHub issue tracker** (ADR-0425). One problem is one
issue, and its evidence lives in the issue body: `gh issue list`. This file holds what a tracker
cannot — the claims in flight, the problems found and not yet filed, the accepted risks, and what
is deferred and why. The history it used to carry is one command away (*History*, at the end).
The stopping rule lives in `docs/ACCEPTANCE.md`: the run ends when `scripts/release-check.sh`
passes, not when this file looks tidy.

Working branch: **`implementation`** — never write to `main` unless the user asks for it in
that request (AGENTS.md section 12.1)

**Commit every increment, and tag every completed phase.** A phase is done when its box in
`docs/ACCEPTANCE.md` section 4.1 is ticked; the commit that ticks it gets an annotated tag
`phase-<letter>` whose message names the exit criterion and the case that proves it. The tags are
how the state after each phase stays findable in a run of hundreds of commits:

```bash
git tag -n99 phase-a          # what Phase A delivered, and what proves it
git switch --detach phase-a   # the tree exactly as that phase left it
```

Tags so far: `phase-a` … `phase-j` (H, I and J share `63a23ece`); the releases after them are tagged
by version, `v0.2.0` … `v0.6.6`.

**Push after every commit.** AGENTS.md §12.1 leaves `main` alone until the user asks for it, and
§12.2 asks that `implementation` be pushed freely so work is not lost; the branch and its phase
tags live on `origin`. Push `main` or open a pull request only when the user asks for it in that
request.

```bash
git push origin implementation && git push origin --tags
```

**The workspace declares `0.9.1`**: `v0.9.1`, a security patch release that restores three KUANG/11 capability boundaries (ADR-1483 … ADR-1486, `docs/releases/v0.9.1.md`), is **tagged and released** (2026-12-08, tag `v0.9.1` = `main` = `16037606`; release run 48130380815; advisories GHSA-2hpr-3qh9-p844, GHSA-vcxr-mq7q-27rv, GHSA-gfcf-v53h-4gf3; record `docs/runs/v0.9.1-2026-12-08.md`). Before it, it declared `0.9.0` (released 2026-12-07). `v0.7.1`, Security Fixes, is **tagged and released** (2026-12-05, tag `v0.7.1` = `main` = `5359dfbe`). Before it, it declared `0.7.0`. `v0.7.0`, Presentation Consolidation & Rich TTY, is **tagged,
published (2026-12-04) and on `main`** (`b5c9180b`; release run 47303615265), promoted on the
owner's instruction (AGENTS.md §12.1): `scripts/release-check.sh` printed `the shell is
release-ready` on `44d21988`, and the milestone is closed with all 15 issues met. Its note is
`docs/releases/v0.7.0.md`, its run record `docs/runs/v0.7.0-2026-11-30.md`. `v0.6.6`, Remote and Change Stabilization over `v0.6.5`, is
**tagged, published (2026-11-30) and on `main`**, every one of its 22 milestone issues met. Four are met in a
form an ADR records: #181 with the handshake deadline ADR-1057 states as a spec deviation (a peer
that has not completed TLS is closed without an Ono code), #291 as `set package <name> --latest`
(ADR-1084, a spec deviation), its contract example running in the conformance suite against a fake
package database (ADR-1126), #309 without the real two-host fixture the issue names (ADR-1098), and #219 (c), which
ADR-0942 had already delivered and this release pins with a test. Its note, with the traceability
of all 22 issues, is `docs/releases/v0.6.6.md`, and its run record
`docs/runs/v0.6.6-2026-11-24.md`. All 22 issues are closed in the tracker with their evidence — by the user, from
comments the run prepared, because the run's token cannot write issues — and the milestone is
closed. `scripts/release-check.sh` printed `the shell is
release-ready` on `94591452` (2026-11-30 03:13 UTC: the gate with 8,197 tests passed and none
failed, all 332 acceptance cases, the packages installed in Debian bookworm, Debian trixie and
Fedora, two byte-for-byte identical builds, the checksum manifest), and CI is green on that commit
(run 46345721141, 23 jobs). `v0.6.6` is **tagged, published (2026-11-30) and on `main`**
(`9f1ec7cc`; release run 46358544442), promoted on the user's instruction (AGENTS.md §12.1).

`v0.6.5`, KUANG/11 Ecosystem Stabilization, is **tagged, published (2026-11-11) and on `main`**
(`4bfbd890`; release run 43067684227), its milestone closed with all 13 issues met. `v0.6.4`, System
and Spatial Model Stabilization (`42a9875e`, 2026-11-10), keeps **#187** (selector-miss latency,
not met) open outside its milestone as debt. Every earlier release has its note beside it in
`docs/releases/`, and `gh release list` shows what is published.

**`implementation` past v0.6.3.** Thirty-one commits up to `cd125fd7` (2026-10-16), then the
documentation pass that brings the repository's documents to v0.6.3:

- `80499901` moves wasmtime to 48.0.6 and rustls to 0.23.46 for **sixteen RUSTSEC advisories**
  published after the tag (RUSTSEC-2026-0346 … -0349, -0352 … -0359, -0361 … -0364). v0.6.3 ships the
  affected 48.0.5 and 0.23.45, and `SECURITY.md` promises fixes in the latest 0.6 patch release only,
  so **a v0.6.4 release is urgent** for the advisories alone. The wasmtime step changes the compiled
  artifact key again (ADR-0916): every compiled KUANG/11 component needs `kuang-compile` once more after
  upgrading, as it did from v0.6.2 to v0.6.3.
- `5b920caf` moves wasmtime on to 48.0.8, tokio to 1.54.1, rustls-webpki to 0.103.16 and webpki-roots
  to 1.0.11 for **nine more advisories** (RUSTSEC-2026-0378, -0379, -0381, -0382, -0386, -0420,
  -0422 … -0424) that kept the scheduled audit on `main` red from 2026-10-20; the compiled artifact
  key moves with it, still one `kuang-compile` from v0.6.3.
- `6a9a163b` enables serde_json's `float_roundtrip` (ADR-0961): the scheduled fuzz campaign of
  2026-11-07 found a provider message whose number drifted by one ulp across a re-encode.
- The maintenance prelude #301–#303 (native background jobs and `fg`, a job's relative paths, a job's
  child ignoring `SIGTERM`), closed 2026-10-16 without a milestone, with ADR-0957 (a job's relative
  paths mean its start directory; a plan freezes absolute paths), ADR-0958 (every backgrounded line is
  an evaluator job; `fg` changes the attachment, not the result) and ADR-0959 (a leaving shell ends
  its jobs within one bounded grace). `docs/MIGRATION.md` §14 states what they change for v0.6.4.
- The milestone `v0.6.4` itself, from `41cc0f31` on the sub-branch `implementation-v064`
  (2026-11-09 … 2026-11-10), merged back into `implementation`: ADR-0962 … ADR-0987, acceptance
  cases 130–139, 141–144 and 395.

---

## The specification set

`docs/specs/ono_sendai_shell_spec_v0.2.md` is the **base**, and ten enhancements are layered on it —
v0.3, v0.4, v0.4.1, v0.5, v0.6, v0.6.1, v0.7, v0.8, v0.9 and v0.10, enumerated in AGENTS.md §5.2. All
eleven are immutable (AGENTS.md §5.2, ADR-0026). `spec-check` fails if one is missing its checksum
line in `docs/specs/spec.sha256` or if `AGENTS.md` does not enumerate an enhancement by name. Beside
them, the cross-release architecture specification
`docs/architecture/security-spec-01-governed-execution.md` is checksummed in the same file and just
as immutable (ADR-1035).

**Build order for what remains: v0.7, v0.8, v0.9 and v0.10.**
v0.4.1, v0.5, v0.6, v0.6.1, v0.6.2, v0.6.3, v0.6.4, v0.6.5 and v0.6.6 are implemented and released
(`v0.4.1` … `v0.6.6`). The three
stabilization tranches are complete, each a GitHub milestone that is its authoritative inventory,
as v0.6.2's and v0.6.3's were (ADR-0862, ADR-0929): `v0.6.4` — System and Spatial Model
Stabilization (providers, adapters and process execution; spatial navigation and the map),
`v0.6.5` — KUANG/11 Ecosystem Stabilization (plugins, contributed providers, plugin and provider
conformance), and `v0.6.6` — Remote and Change Stabilization (remote links and trust; the temporal
ledger and change planning). The
presentation releases follow them: each of v0.7 … v0.10's own §0.1 progression diagram names the
one before it as its prerequisite, so for those four arrival order and build order coincide.

**v0.7 arrived on `main` on 2026-09-01** as
`docs/specs/ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md` — Presentation
Consolidation & Rich TTY Interface, 2 616 lines. It is a consolidation release, not a new
surface: one deterministic policy for resolving the existing v0.2 render hints, presentation
profiles and constrained view tree into a production-quality rich terminal path, with
`HistoryEntry`/`ResultRef` and the v0.4–v0.6 context surfaced consistently near the prompt. Its
own §0.5 states it exists so a later Deck workspace has something solid to compose, and must
stay valuable even if that workspace is never built. Merged into `implementation`, checksummed
(`docs/specs/spec.sha256`) and enumerated (AGENTS.md §5/§5.2), and **the active tranche** since
2026-11-30: the first presentation release, now that the v0.6.4–v0.6.6 stabilization milestones are
done. Its definition of done is `docs/ACCEPTANCE.md` §4.13 (198 boxes, acceptance cases 500–559),
held to the tree by `xtask/tests/presentation_evidence.rs`; ADR-1127 is its canonical-owner
crosswalk and inventory, and ADR-1128 … ADR-1138 are the Phase A decisions the later issues build
on. It is released as `v0.7.0` (2026-12-04).

**A process deviation in the tranche (review R-REV item 13, recorded 2026-12-01).** Commit
`ea8c0342` (#236) changed what Ctrl-C does in `view` — from ignored to leaving with nothing picked
and status 130 (`crates/ono-cli/src/view.rs`, `eval/native/result.rs`, `docs/contracts/commands/data.yaml`)
— without an ADR in that commit, although AGENTS.md §7 and §8 put the decision beside the change;
ADR-1216 (its part g row) recorded it only afterwards. The behaviour is the intended one and
`crates/ono-cli/tests/view.rs::should_leave_the_view_on_ctrl_c_with_the_interrupt_status_and_no_pick`
holds it. `docs/ACCEPTANCE.md` §4.13.11's "Ctrl-C, Ctrl-D and Ctrl-Z are unchanged" is about the
line editor's keys at the prompt, which case 551 exercises; it makes no claim about `view`, the
progress line or a live region.

**v0.8 arrived on `main` the same day** as
`docs/specs/ono_sendai_shell_spec_v0.8_deck_workspace_composition.md` — Deck Workspace Composition &
Terminal Ownership, 2 897 lines. It adds a persistent Deck host that composes the views,
history, context and safety state v0.2–v0.7 already define around the shell editor, plus one
generic terminal-ownership contract shared by the Deck, existing full-screen Ono views and
foreground external programs; its own §0.1 places it directly on v0.7, and §0.6 bounds it
explicitly against becoming a second type system, history store, context model or window
manager. Merged, checksummed and enumerated, **not implemented**, and **behind v0.7**.

**v0.9 arrived on `main` the same day** as
`docs/specs/ono_sendai_shell_spec_v0.9_live_view_integration.md` — Live View Integration &
Long-Running Workspace Ergonomics, 3 538 lines. Its own §0.2 explicitly rejects an earlier,
abandoned design direction for v0.9 (`Live<T>`, `StateObservation<T>`, a new watermark/
backpressure model) in favour of small, bounded, presentation-local bindings that keep
`Stream<T>`, `watch`, spatial `--live` and the v0.5 temporal cursor usable, honest and
responsive inside the v0.8 Deck over minutes or hours, without a second live-data model. Merged,
checksummed and enumerated, **not implemented**, and **behind v0.8** — the last tranche in the
current build order.


**v0.10 arrived on `main` on 2026-09-15** as
`docs/specs/ono_sendai_shell_spec_v0.10_native_ai_assistance.md` — Native AI Assistance &
Governed Model Interaction, 4 028 lines. It makes AI part of the one language: provider-neutral in
Ono and provider-specific in KUANG/11 packages, with the model reasoning and Ono observing,
validating and acting, data crossing a model boundary only under context and egress policy, and
agency expressed as capability, scope and plan. Its own §0.6 places it after v0.7–v0.9. Merged,
checksummed and enumerated, **not implemented**, and **behind v0.9**; its tracker milestone is
`v0.10.0`.

**v0.10 was revised by the user on 2026-11-15** (4 202 lines, in place, checksum renewed) together
with a new **Security Specification 01 — Governed Execution, Sandboxes & Credential Mediation**,
`docs/architecture/security-spec-01-governed-execution.md` (1 091 lines). The revision makes the
generic assistant a native Core capability present in every installation; model providers are
KUANG/11 packages, and other packages extend the assistant through the typed objects and operations
they already register — no assistant package is needed (ADR-1034 settles the collision with v0.2
§7 and §31.41–§31.43). Security Specification 01 defines three generic Core mechanisms — a Linux
sandbox, a Credential Broker over the existing `secret.use` references and an operation policy with
trusted executors and one-shot grants — for shells, subshells, plugins, automation and the
assistant alike; every assistant tool call executes under its effective Security Scope (v0.10
§23.6, Gates AS–AW). ADR-1035 places it beside the existing confinement registry, secret contract
(ADR-1016 stays until the broker lands) and K11P permissions. Its phases S0–S4 block v0.10 and are
tracked in `v0.10.0`: S0 in #266, S1 #312, S2 #313, S3 #314, S4 in #273/#277. Phase S5 (governed
subshells, external agents) is #315, without a milestone, and blocks v0.10 only if v0.10 advertises
protected external-agent execution. **Nothing of either specification is implemented.**
---

## Product direction from the user (2026-08-26)

**"Es muss immer cool sein und Spaß machen, es zu benutzen. Es soll aufregend sein."** The shell
is the Ono-Sendai deck: correctness is the floor, not the ceiling. Where a decision is
otherwise free, prefer the option that feels alive — the prompt as a HUD, tables that update in
place, colour that means something, latency you never notice (spec §34's budgets are product
quality), and answers that invite the next question (`@2 | inspect`). Phase F's `watch` is the
showcase: a live view of the machine should feel like instrumentation, not like polling.

## In progress

## What is left, and why

**v0.7 — Presentation Consolidation & Rich TTY — is released** as `v0.7.0` (2026-12-04, tag
`v0.7.0` = `main` = `b5c9180b`). Its milestone `v0.7.0` (#225–#239) is closed with every issue met,
all 198 boxes of `docs/ACCEPTANCE.md` §4.13 are ticked on named automated proofs, and every blocking
finding of every review is fixed (the ledger in `docs/runs/v0.7.0-2026-11-30.md`). The next milestone
is `v0.7.1 — Security Fixes` (#316–#337, the findings of the security audit of 2026-12-04 against
ono 0.7.0; fixes only, no new capability). **v0.7.1 is released** (2026-12-05): tag `v0.7.1` =
`main` = `5359dfbe`, CI run 47512042403 green in all 25 jobs on that commit, release run
47514436541 green, the published assets verified as a reader verifies them, the nine advisories of
#316–#324 published, the 22 issues and the milestone closed, the Wiki updated. The performance gate
passed on its recording host (12 held, 0 regressed, 0 not adjudicated). The ledger is
`docs/runs/v0.7.1-2026-12-04.md`; follow-ups are #338–#345.

**v0.8 — Deck Workspace Composition & Terminal Ownership — is released** (2026-12-06): tag `v0.8.0`
(object `daf2711d`) = `main` = `f31bd7a9`, CI green in all 26 jobs on that commit, release run
47644351651 green, the published assets verified as a reader verifies them; the milestone `v0.8.0`
(#240–#252) is closed. All 137 boxes of `docs/ACCEPTANCE.md` §4.14
are ticked; §45.25 is partly met and partly deferred by the owner (ADR-1467): the sustained-use
dogfooding §44.10 asks for happens in the owner's rollout after v0.10.0, and #253 stays open
outside the milestone. The full binary's budget grew by ADR-1466. The ledger is
`docs/runs/v0.8.0-2026-12-05.md`; what the run found and left is under *Found during the v0.8
run*. Next is v0.9, Live View Integration, then v0.10.

**v0.9 — Live View Integration — is released** (2026-12-07): tag `v0.9.0` (object `179220b6`) =
`main` = `bd50cfd7`, CI green in all 27 jobs on that commit (on `main`, `implementation` and the run's
branch), release run 47915532913 green — started on the tag by hand after the tag push's run never
left GitHub's queue — the published assets verified as a reader verifies them, exact tag identity
included; the milestone `v0.9.0` (#254–#265) is closed, #343 with it, and the Wiki updated. All 125 boxes of `docs/ACCEPTANCE.md` §4.15 are ticked on tests,
container cases and the recorded runs — the full gate, every acceptance group in both profiles, CI,
the release workflow's non-publishing run on both architectures, the relative performance gate on
the reference host (12 held), two eight-hour soaks on `9c161116` and 90-minute soaks of both scenarios
on the released code. The reassessment's human part is deferred by the owner (ADR-1482, #346), and
the core binary's budget is raised by the owner to 8,040,000 bytes (ADR-1481): serde_json 1.0.157,
the fix of RUSTSEC-2026-0649 and RUSTSEC-2026-0650, carried the static core build to 8,002,144
bytes in CI (8,010,336 in the size record's local build, which is not CI's byte for byte and crosses
two more pages after the pseudoterminal fix b35f13c3). The ledger is
`docs/runs/v0.9.0-2026-12-06.md`; what the run found and left is under *Found during the v0.9 run*.

**v0.9.1 — a KUANG/11 security patch release — is released** (2026-12-08, `16037606`): a
permission whose scope is `runtime-derived` is decided for the exact value at its use (ADR-1483), a
scoped connection or signal grant names its hosts, ports and signals (ADR-1484), the broker decides
the address a connection goes to (ADR-1485), and grants an earlier release stored for no value are
retired when the store is read (ADR-1486). `docs/MIGRATION.md` §21 says what changes for an upgrade.
Its gates and their two owner-decided substitutes (the reference-host performance gate and the
Proxmox provider's suite ran on `aabfda43`, not on the release commit) are in
`docs/runs/v0.9.1-2026-12-08.md`. Next is v0.10, Native AI Assistance.

`v0.6.6` — Remote and Change Stabilization — is implemented, every one of its 22 issues
met, and released. The known problems are in the tracker,
and most of them by release milestone (`v0.7.0` … `v0.10.0`). What v0.6.6 found outside its issues
is under *Found, not yet filed* → *Found during the v0.6.6 run*, and what it states as limits —
#309 without a two-host proof, §32.3's whole-process budgets missed on the run's host, the
whole-file check's reach, `--protection require` refusing every package plan — is in
`docs/releases/v0.6.6.md` → *Deferred and not met*. What v0.6.5 found is under *Found during the
v0.6.5 run*. What v0.6.4 left: **#187** (a selector miss at Profile M is 577 ms p95 against
250 ms; the sweep still enumerates every process's descriptors to find socket owners) has no
milestone and waits for triage; so do **#306** ("unusually high traffic" needs a provider-stated
rate) and **#307** (`high_memory` against a cgroup's memory limit), split out of #209;
**#308–#310**, split out of #213, are delivered in `v0.6.6`. `enter container` as an execution
context is rejected for good by ADR-0114 and ADR-0968 (#221). `v0.6.2` — the test suite, the
harness, CI, packaging, release tooling and binary size — `v0.6.3` — command contracts, errors and
diagnostics, the shell language, pipelines and completion — `v0.6.4` — providers, adapters,
process execution, spatial navigation and the map — and `v0.6.5` — plugins, contributed providers
and their conformance — are implemented and released.

**PTY reliability hardening (2026-11-15), on `implementation` after v0.6.5, part of v0.6.6.**
**#311** is fixed: the prompt dropped the current place, and `cd` left the place behind, whenever
the read behind the prompt (ADR-0984) or a late horizon answer (ADR-0982) held the spatial state.
That was the PTY flake that kept `scripts/release-check.sh` from completing for v0.6.5. Every
holder now publishes where the session stands when it lets the state go, and the prompt and `cd`
read that publication (ADR-1032). Two more defects blocked the gate on the way and are fixed: a fuzzy
match ended `enter`'s sweep before the service manager was asked (`7d8c1b0a`), and the bulk-restart
fixture of `change_gates.rs` planned transient units (`71b1f2fb`); and the tests that signal their shell
inherited the runner's ignored signals (`3c238222`); and the gate's tests ran while the build was still
being flushed (`576ebc24`, ADR-1033); and acceptance case 249 named an event by a short ref that
could become ambiguous (`298cec9b`). `scripts/release-check.sh` printed `the shell is release-ready`
ten consecutive times on `8c916c03` (2026-11-16, 09:47–15:37, no failure, no retry), and CI on
`8c916c03` is green. The run record, `docs/runs/pty-reliability-hardening-2026-11-15.md`, holds the
reproduction, the evidence and the release-check qualification.

**v0.7's performance baseline is relative** (ADR-1386, ADR-1387): the absolute baseline's
reference machine was not available, so v0.7 is held to v0.6.6 sampled alternately on the run's
host (`i7-6600u-4t-ubuntu-2404`), and its keystroke rows to the figure recorded there; another
host records its own file before `scripts/perf-gate.sh` can adjudicate them.

**The performance baseline was measured again for v0.6.4** (ADR-0989): every §33.2 target holds,
and every moved row says why. Two rows are worth a look at the next re-measurement:
`temporal.retention_sweep`'s p95 is one slow iteration of twenty, and
`spatial.selector_hit_by_sweep` M (188 → 236 ms) is not attributed.

**Unassigned until the user triages them** (AGENTS.md §9): fourteen open issues carry no milestone —
#282–#289, #293, #294, #297–#299 and #305, the v0.6.3 run's findings filed on 2026-10-08 — and the
closed prelude issues #301–#303 carry none either. Promoting `implementation` to `main` is the user's
decision; an agent carries it out only when told to, in that request (AGENTS.md §12.1).

## Done

The tracker and `git log` are the record of finished work (*History*, below); this section names
only what finished since the last release and has no issue of its own.

- [x] The repository's documents brought to the released v0.6.3 (documentation audit of 2026-10-16):
  this board, README, HISTORY, AGENTS, CLAUDE, CONTRIBUTING, SECURITY, ACCEPTANCE, the runbook,
  MIGRATION (with a §14 draft for the next release), the temporal guide, the fuzz and demo READMEs,
  five ADR status lines, the contract sources of the generated reference, and the generator itself
  (`docs/reference/language.md`, ADR-0960) — branch `implementation-docs-063`.
- [x] `enter <name>` finds the place a name means even when a cheaper target holds something that
  only resembles it — systemd's `/run/credentials/<unit>.service` mount beside the unit — commit
  `7d8c1b0a`.
- [x] The PTY suites wait for the prompt they read rather than reading what arrived within a fixed
  time (`8bb2f748`), and `change_gates.rs` plans units with a unit file, which outlast the test
  (`71b1f2fb`).
- [x] The tests that signal their shell start it with default signal dispositions, so a
  release-check under `nohup` or in a script's background no longer hands them a shell that
  rightly keeps an ignored `SIGHUP` or `SIGINT` (`3c238222`, `ono_testkit::ono_command`).
- [x] The gate builds its tests, flushes the build's writes and then tests, so the first suites no
  longer queue behind gigabytes of write-back (`576ebc24`, ADR-1033).
- [x] Acceptance case 249 names its events by identity once the answer gave it, rather than by a
  short reference later shells can make ambiguous (`298cec9b`).
- [x] wasmtime 48.0.10 and url 2.5.9 for ten advisories published after v0.6.5 (`d1b631d4`), and
  curve25519-dalek 5.1.0 for RUSTSEC-2026-0620, published while the v0.6.6 run was paused
  (`f49050e5`).
- [x] Two tests that read the v0.6.6 run's host: `identity.rs` announces a skip when `trace user root`
  meets its node limit (`2f1c4380`, `ca5885da`), and the denied search anchor of
  `spatial_identity.rs` is the test's own directory, not `/root` (`3430ff06`).
- [x] A stream opened while its link fails is refused or told, never left waiting on a dead link — a
  race older than v0.6.6 that the re-run of #161's exit test exposed (`18d86e0b`, ADR-1099 amended).
- [x] The `ono-cli` suites' scratch homes get scratch data, state and cache homes too (`92f0f02b`).

---

## Found, not yet filed

Problems found while working, before they are issues. **The backlog is the GitHub issue tracker**
(ADR-0425): one problem is one issue, and its evidence — reproduction, files, measurements, ADRs,
exit test — lives in the issue body. This section is the staging area in front of it. A defect you
run into while doing something else goes here, because AGENTS.md §4 forbids fixing it in the
commit that found it, and it goes here with the same evidence an issue would need, so that filing
it is a copy rather than a fresh investigation.

**Nothing here is work anybody may pick up**, and no agent opens the issue itself: the user
triages this section, and filing an entry removes it from the board. A problem is on exactly one
of the two surfaces, never both.

```bash
gh issue list --limit 100        # the backlog
gh issue view <NN>               # the evidence for one problem
gh issue list --label class-c    # the large ones, a tranche each
```

**Found during the v0.9.1 run (2026-12-08, `implementation-v091`).**

- **A consent-prompt width test depends on the git branch the checkout is on.**
  `crates/ono-cli/tests/permissions.rs::should_keep_a_padded_argument_of_the_consent_prompt_on_one_row_at_every_width`
  runs the shell with a scratch home under the worktree, so the prompt shows the checkout's git
  branch, and the row it measures moves with the branch name's length: it passes on
  `implementation-v091` and fails deterministically on a branch named `v091-wip2`. Closed by a
  scratch home outside any git checkout (or a prompt fixed by the test), so the test measures only
  the consent prompt.

**Found during the v0.9 run (2026-12-06, `implementation-v090`).**

- **The interactive `map --live` re-projects in its own loop instead of following `watch_events`.**
  `crates/ono-cli/src/spatial/interactive.rs` re-projects the scene every second (`LIVE_INTERVAL`)
  in the view's key loop, while piped `map --live` uses the watch runtime (`spatial/live.rs`): two
  cadences and two paths for one live topology (ADR-1469 F1). v0.9 §9.2 keeps v0.4/v0.5 authoritative,
  so v0.9 hosts it unchanged. Closes by moving the interactive map onto `watch_events` with its
  temporal cursor, in a release that may change the map's cadence.
- **KUANG/11 `object.subscribe` ignores the overflow policy a package asks for.**
  `crates/ono-cli/src/kuang_services.rs` binds the parameter as `_overflow`; `object.watch` takes
  whole seconds only (ADR-1469 F6). Host policy has final authority (v0.2 §31.15), so no v0.9
  guarantee breaks; closes by honouring the request within host policy, or refusing it in words.
- **A background job's per-item failures are kept without a bound.** `drive.rs` pushes every
  per-item failure of a folded live stream into the job's `failures` (ADR-1469 F3). Not observed on
  the run's host — 5,338 events of `watch process --every 100ms` produced none — but a provider
  failing an item on every poll would grow it for as long as the job runs. Closes with a bound and a
  count of what was not kept.
- **An editor's recall list grows with every line submitted.** `ono_editor::Editor::push_history`
  appends without the history policy's 20,000-entry bound; a session submitting lines for days keeps
  every one in memory. Closes by bounding it to the policy's `max_entries`.
- **The Deck's ` · ` separator is not ASCII where the terminal draws no Unicode.** Under `LANG=C`
  frames, rules and markers are ASCII (ADR-1457 decision 6), but the header, the source line, the
  status line and the side views still join their parts with U+00B7, which an ASCII terminal shows
  as a replacement glyph; the words stay legible, so §36.16 holds (case 700 says so). Closes by
  joining with ` - ` (or `|`) where `render.unicode` is off, as ADR-1303 does for the place view.
- **An interactive, following `tail file` prints nothing at the plain prompt.** `tail file app.log`
  (it follows by default) shows neither the file's last lines nor what is appended, until Ctrl-C;
  `ono 0.6.0` behaves the same, so it predates v0.9 (found by the run's UX review). In a pipe and in
  the Deck the records arrive. Closes by drawing an unbounded stream of strings as it arrives.
- **Reviews of the v0.9 tranche, minor, left as follow-ups (ADR-1480).** Severity minor unless said:
  an appended record is redacted while the display buffer's lock is held, before its size is
  checked (`deck/feed.rs` `appended`); the Deck's 16 ms input poll costs about 5 %
  of a core while idle, with or without a live view (v0.8 host loop; §29.4's wording); an event is
  parsed twice on its way to a view; a view shows a value before the job's capture ceiling refuses
  it (§23.4); `EventSink::fail` on a cloned sink, and an agent that does not forward a subscription's
  failure over a second hop (no provider affected today); a polled table's `+N updates` counts every
  changed row (+2,595 in ten seconds with nothing visibly new); the gone-row note shows the raw
  identity record (UTC time, no name); the browse keys are named in no help page and `F6 Focus` drops
  off the status line at 80×24; reopening a job while a foreground live command runs drops that
  command's view (note); a job started on the same line as another, which no view shows, keeps a
  display buffer from its start (re-review). The core build's page-granular size: a small
  addition can cost a whole 4 KiB page, and two builds of the same tree that differ slightly (the local
one embeds longer absolute source paths) can land on different pages; ADR-1481's budget leaves 37,856 bytes at CI's 8,002,144 and 29,664 at
the local record's 8,010,336.
- **`ono_testkit::ono_binary` ignores `CARGO_TARGET_DIR`.** `crates/ono-testkit/src/lib.rs` derives
  `target/` from the manifest directory, so a test run with a separate target directory finds no
  binary ("not built") — every PTY test of a reviewer's own build failed until a symlink stood in
  (the re-review of the v0.9 run). Closes by honouring `CARGO_TARGET_DIR` as cargo does.

**Found while adopting the KUANG/11 plugin specification guidelines (2026-12-06,
`implementation-plugin-guidelines`, ADR-1500).**

- **`docs/plugins/` is outside `xtask::affected::HARNESS`.** A change confined to the guidelines
  selects every package in the local gate (ADR-0853's fourth rule), although only xtask reads
  them. Closes by adding the directory to `HARNESS` in `xtask/src/affected.rs`, with
  `xtask/tests/affected.rs` proving nothing outside xtask reads it.
- **No gate checks the guidelines.** Their consistency (unique PSG/profile IDs, every PSG ID in the
  template and the checklist, resolving links and contract paths) and the v0.4.1 §19.1
  terminology rule were checked at adoption by a script outside the repository; `docs/plugins/`
  is not among `xtask::terminology`'s user-facing documents. Closes with an xtask check of both.
- **The Wiki's Plugins-KUANG-11 page does not point to the guidelines.** Closes once the branch is
  on `implementation`, with a link pinned to that commit.
- **The Kubernetes provider's baseline gaps** (`docs/plugins/reviews/ono-sendai-kubernetes-v0.2.3-baseline.md`
  §3) belong to that repository's tracker, not this one. The high ones: credential material held
  in the plugin process while its SECURITY.md and manifest describe brokered handles (`secret.use`
  and `state.persist` requested, never used); README scopes presented as boundaries without the
  native-tier statement; `set`/`remove` without `--context` reuse the last named endpoint
  (`query.rs` `remember_endpoint`); no plugin threat model. Medium: the manifest declares
  `linux-arm64` while `scripts/package.sh` packs one host-built binary.
- **Guidelines 0.3.0 candidates** from the same review (§4 F1, F2, F4 rest, F5, F6, F8–F10): a
  status for pre-guideline obligations, as-built vs. baseline-Core evaluation, unused
  capabilities, overlapping VIS/ANA triggers, a "not evaluable" outcome, evidence forms, per-clause
  status and a severity scale.

**Found during the v0.8 run (2026-12-05, `implementation-v080`).**

- **`multiplexer_pty`'s picker test sees fixture processes of another run.**
  `should_keep_each_picker_redraw_out_of_tmux_history_when_the_picker_opens_on_the_first_row`
  spawns three `pickfixture` processes and expects the picker to name three; under the full gate
  it named six (PIDs of an earlier spawn still alive), and passed three times in isolation
  (`~/.cache/ono-sendai-v080/logs/gate1-lease.log` in the run's records). The fixture's name is not
  unique per test run, so a leaked or concurrent `Namesakes` from another test makes the count
  wrong. Closes with a per-run unique fixture name, or by reaping the namesakes before the picker
  opens.
- **`xtask/tests/perf_relative.rs` can race `ETXTBSY`.**
  `should_not_adjudicate_a_row_the_reference_answered_nothing_to` failed once with "Text file
  busy" while spawning a stand-in binary another test thread had just written (gate of `cafde08e`),
  and passed twice on rerun. The classic write-then-exec race of parallel tests that write
  executables: a forked child of another thread can hold the write descriptor open. Closes by
  writing the stand-in to a temporary name and renaming it, or by serialising the spawns.
- **The interactive shell passes two descriptors of its own to every program it starts.** A
  program started from the normal prompt (v0.7.1 as well as now) inherits, besides 0–2, a pipe and
  a second descriptor on the terminal (`ls -l /proc/$$/fd` in a script: e.g. `3 pipe:[…]`,
  `11 /dev/pts/2`). Neither is the Deck's (fixed in `0dfc08eb`); the sources are not in Ono's own
  `dup`/`pipe` calls, which are close-on-exec — likely a dependency's (the terminal event source or
  a signal pipe). A program can read from or hold open what they point at. Exit: a test that a
  program started from the prompt inherits only 0–2, and close-on-exec on the two.
- **`docs/baselines/binary-size.yaml`'s aarch64 figures are stale.** `ono` there reads 19,418,112
  bytes (ADR-0866's cross build, September); v0.7.1's published arm64 binary is 21,324,648 and
  v0.8.0's 21,521,384. `cargo xtask metrics --write` keeps a figure no local build refreshes, and no
  machine of the runs builds aarch64, so the README's metrics block and the release input manifest
  carry the old figure, and ADR-1466 misjudged aarch64's headroom from it (ADR-1468). Exit: the
  record refreshed from the release workflow's aarch64 build, or the figure marked with the tree it
  was measured on so a stale one is visible.
- **The Deck's `i` inserts `@N`, a row of the current result only.** After one more command the
  inserted `@3` names a row of the new result or fails (`no item 3 in the current result`); the
  usability review (U8) found it confusing, and `@-1` (a result) and `@3` (a row) look alike.
  The language has no reference to a row of a numbered result that stays stable; ADR-1455's form
  for an older result (`@-K | skip i | take 1`) shifts as well. Exit: a stable spelling for a row
  of result N (language work), or `i` inserting the row's values.
- **Error texts carry specification references** (`(spec §6.4)`, `ADR-1192`, `at 5..7`), in the
  Deck as at the prompt (usability review U9); older than v0.8.
- **Under `LANG=C` the Deck still writes `·` and `›`** in its own lines (usability review U13):
  borders and rules turn to ASCII, these separators do not. Exit: the host's own separators from
  the ASCII set when Unicode is off, with a deck_security assertion.
- **Smaller findings of the v0.8 performance and failure review, not fixed in the run.**
  (a) The text view's 5,000-line trim never says how many earlier lines it dropped
  (`Primary::Text.dropped` is never counted). (b) Handing the terminal to a program asks the
  terminal for its cursor two or three times; on a slow link that is latency, and keys typed while
  crossterm waits for the answer reach the Deck after the program. (c) The history side view has
  no viewport, and its cursor counts from the newest entry, so a snapshot that arrives between a
  move and Enter can open a neighbouring result. (d) Captured text still waiting when the Deck
  ends is lost (`echo bye; exit`); a resize storm re-renders the result once per step; the picker
  redraws every 200 ms; the idle host wakes about 60 times a second. Exits: one test each.
- **A late chunk of a background job's output is shown under the next command.** The capture
  carries no command generation (ADR-1455 decision 7 asks for one), so text a job writes after
  the next command started is shown as that command's output. Its header and values are not
  affected (`53ac5232`). Exit: output attributed by job, or shown apart from the command's text.

**Found while fixing the delta review of the final-review remediation (2026-12-03,
`implementation-v070-delta`).**

- **The plan view's `unknown` impact row names no target.** A plan removing five files in one
  directory draws ``unknown  ? its `openers`, its `openers`, its `openers`, +2 more`` — five
  boundaries alike in every word (`get file <dir>/* | plan remove file` at 80 columns). The same
  class as DELTA-REV SF6 (ADR-1343), in a row it did not name. Exit: each boundary of the row names
  the object it bounds, cut in the middle, with a `crates/ono-change-render/tests/impact.rs` case.
- **A paste and its Enter written in one write stay held (ADR-1344's limit).** `tmux paste-buffer
  -p \; send-keys Enter` in one command, or an editor that sends `ESC[200~…ESC[201~\r` as one
  string, leaves the statement waiting for a second Enter, because crossterm discards the real
  paste end that would tell it from a forged one. Exit: the terminal reader reports a paste-end
  sequence outside a paste instead of dropping it, and a CR after a real end is a key.

**Found by the v0.7 dogfooding session (2026-12-02, `docs/dogfood/v0.7-2026-12-02.md`).** The
session's other findings are fixed on `implementation-v070-dogfood` (ADR-1291 … ADR-1310); these
three are left, each for the reason given.

- **Completion offers file paths for a service selector (DF-8).** `stop service ` + Tab Tab shows
  `usage stop service [name]`, `mutation yes`, above the working directory's files as candidates;
  `get service cr` + Tab offers nothing. v0.6.6 lists the same paths. Not fixed in v0.7: v0.7 §12.1
  forbids changing what candidates are generated ("Completion semantics are inherited"), and which
  source answers a `service` selector is that semantics (v0.2 §12.2, §12.4, §13.1). Exit: the
  systemd provider's unit names offered for a service selector, or nothing — never paths — with a
  `--complete` test for `stop service `.
- **The git-log adapter prefixes every hash but the first with a newline (DF-11).** In a repository
  with four commits, `git log | select hash | to json` →
  `[{"hash":"ac0d…"},{"hash":"\n097b…"},{"hash":"\nf68a…"},{"hash":"\nc733…"}]`, shown as
  `{hash: \u{a}097b…}` in diagnostics, so `where hash == "<full hash>"` never matches. The record
  splitting of `org.ono.compat.git.git-log` leaves the separator newline on the next record (v0.3
  adapter semantics, outside v0.7's presentation scope). Exit: the adapter's fixture with several
  commits decodes every hash without a leading newline.
- **Committed command lines carry the editor's hard breaks (DF-24).** At 40 columns the committed
  line is written `… sort mem\r\nory desc …`; copying it from scrollback yields two lines (v0.6.6
  breaks at a word boundary, also hard). Declined for v0.7 by ADR-1310: removing the breaks changes
  how the editor positions its cursor over a wrapped frame, which the v0.7 redraw and scrollback
  proofs rest on. Exit: the committed line written unbroken and wrapped by the terminal, with PTY
  proofs at 40, 80 and 120 columns and under tmux.

**Found by #234 and #235 (2026-12-01, `implementation-v070-semantic`).**

- **A census key named `help` or `target` would read as the reporter's own label.** The reporter
  writes a refusal's census metadata as `key: value` lines and an error's `help`/`target` fields
  with the same shape (ADR-1236); no census key uses either name today. Exit: `spec-check` refuses
  those two names in `refusals.yaml` `explains`.

**Found by #238 (2026-12-01, `implementation-v070-introspect`).**

- **The core build warns about an unused macro.** `cargo build -p ono-cli --no-default-features`
  warns `unused macro definition: say` and `unused import: say` (`crates/ono-cli/src/report.rs`,
  lines 182 and 188) — present before #238, which does not touch the file; clippy runs with
  `--all-features` and does not see it. Exit: the macro is `cfg`'d to the features that use it.

**Found by the `plugin_concurrency` hang investigation (2026-12-01, `implementation-v070-rich`).**

- **Every `get plugin` hashes every installed package's whole artifact.** `plugin_record`
  (`crates/ono-cli/src/kuang_host.rs`) fills `integrity` with `integrity_of` →
  `content_digest`, so one `get plugin` over the 19 MB debug example plugin costs about two
  CPU-seconds in a debug build (unoptimised `sha2`), and a script polling `get plugin` samples
  once per hash. That made the test fixed in 55f70cd7 hang; the cost in a release build, and with
  many or large packages, is unmeasured. Exit: a measurement of `get plugin` over a large package
  in a release build, and the digest kept per artifact (or `sha2` optimised in the dev profile, as
  ADR-0927 does for Cranelift) if it shows.

**Left open by the review remediation of #230, #236 and #237 (2026-12-01, `implementation-v070-rfix`).**
The findings fixed there are in the commits and ADR-1244 … ADR-1254; these R-REV notes were not
taken up, each for the reason given:

- **The progress ticker holds its lock while it writes, and its owner waits for it.** `ProgressLine`
  (`crates/ono-cli/src/progress.rs`) writes to standard error inside the state lock, so a terminal
  stopped with XOFF stalls `report()`; `Drop` joins a ticker that sleeps up to 100 ms; and
  `std::thread::spawn` panics where the thread cannot be made. Not reproduced as a user-visible
  defect. Exit: the line drawn outside the lock, the ticker woken on close, `thread::Builder`.
- **The progress line's width is the width at its start**, and a resize mid-apply leaves residue at
  a narrower terminal. Exit: the width read per redraw, with a PTY resize during an apply.
- **The rich overflow loop recomputes every column's natural width per dropped column**
  (`Layout::kept_columns`), O(columns² × rows). Not measured. Exit: a benchmark, then the widths
  computed once.
- **A package lens's Esc, Ctrl-C and crash exits and its `--plain` mounting are untested** (cases 553
  and 554 leave with `q`). Exit: PTY tests of the two host exits and a crashing package.
- **`selected_table` guesses the cursor line from the line count** (`crates/ono-render/src/table.rs`).
  Exit: the selected row's line returned by the layout.
- **`Region` derives `Default`**, so ADR-1188's "only the profile hands it out" holds by convention.
  Exit: a private constructor.
- **A job ended by `kill %1` (143) counts as "failed" in the prompt** (`repl.rs`). Kept: a job a
  signal ended did not succeed, and the prompt says so in the words ADR-1187 chose. Exit, if
  wanted: a third word, `killed`, with an ADR.
- **`cursor_control` is written three times with different meanings** in `progress_pty.rs`,
  `live_render.rs` and `presentation_pty.rs`. Exit: one helper in `ono-testkit`, in its own `test:`
  commit.
- **`restore_after_child` resets DECCKM and DECKPAM even when the user set them before starting
  `ono`.** ADR-1189 chose idempotent resets over tracking; documented there. Exit, if wanted: the
  modes read at start-up kept and restored instead.
- **Two PTY tests fail under this host's load and pass alone**: `files.rs::should_follow_appended_lines_when_tailing`
  (a deadline in `ono_testkit::run`) and, before `deb4c2ef`, the dumb-terminal Ctrl-C test. Exit:
  the tail test's deadline taken from `under_load`.

**Left open by the review remediation of #226–#229 (2026-12-01, `implementation-v070-fix1`).**
The F1-ARC and F1-SEC findings fixed there are in the commits and ADR-1163 … ADR-1170; what they
did not close:

- **`set env`'s contract promises a value the builtin never gives.** `docs/contracts/commands/identity.yaml`
  declares `ono.env.set` with `output: ono.action-result/1`; the builtin answers no value and
  refuses to be a pipeline stage (`set env X 1 | to json` → `type.mismatch … cannot be a pipeline
  stage`). Found by #236 while registering `set terminal sane` (`output: "null"`, ADR-1190). Exit:
  the contract says `"null"`, or the builtin answers the action result, with a contract test.
- **The sanitiser's shown form is not injective** (F1-SEC N1): a literal `\u{1b}` reads like an
  escaped ESC. Escaping `\` waits until a cell is sanitised once (F1-ARC N1, three to four passes
  today, each allocating); ADR-1169 says why. Exit: sanitise once at `Cell`, then escape the
  backslash before `u{`.

**Left open by the review remediation of #231–#233 (2026-12-01, `implementation-v070-tfix`).**
T-REV's blocking and should-fix findings are fixed in the commits and ADR-1207 … ADR-1210,
ADR-1226 … ADR-1235; what they did not close:

- **Process: tests deleted before their ADR existed** (T-REV S17). `44e19cd5` removed three
  history tests citing ADR-1197, which only `01068de3` added; AGENTS.md §7 asks for the ADR in the
  same commit. The behaviour they held is covered by `history_pty.rs` and case 540, so nothing is
  reverted; recorded so the deviation is on the board. Likewise (T-REV N12) `e9fd7139`
  (`spatial_interactive.rs`) changed assertions under ADR-1200 from `3a7ca22e`, `7468710e` under
  ADR-1192 from `bde2cc51`, and `c7e74b4f` changed cases 510/517 citing ADRs of `abd2fe47` and
  `144bfdcd`; `c2bab2f9` also made `support/terminal.rs` `leave()` stop waiting for the shell to
  exit, which loses a little coverage. Exit: none needed beyond this record.
- **Completion inside a link frame asks no remote provider** (ADR-1230 decision 3). It offers no
  value of this machine and says so; asking the far side needs a completion query in the link
  protocol and a cache keyed by link, bounded and asynchronous (v0.7 §30.3). Exit: an issue for the
  remote tranche.
- **Concurrent history writers** (T-REV N8): an entry is appended in two writes
  (`store.rs` `write_entry`), so two shells can interleave inside one line; trim rewrites share
  `history.jsonl.new`; `rename` replaces a symlinked history file; an existing 0644 file is not
  tightened. Exit: one `write_all` per line, a per-process temporary, and a mode check on open.
- **The retained-result footer goes into a pipe under `--color=always`** (T-REV N10, interactive
  session with stdout piped; `ono-render/src/terminal.rs` footer decision). Absent under `-c`.
  Exit: the footer asks whether stdout is a terminal, not whether colour is forced.
- **A history rewrite drops a known key a later format reshaped** (T-REV N11, `entry.rs` lenient
  fields) against ADR-1194's "never strips"; and under strict durability the help text implies the
  failing command did not run, though it already had (`repl.rs` `history_failure`). Exit: keep the
  raw value of a known key that does not parse; reword the help.
- **Guidance finds stage boundaries with `rfind(['|', ';', '&'])`** (T-REV N7,
  `ono-cli/src/guidance.rs`), ignoring quotes: `echo 'a|b' | wh` reads the wrong stage. Exit: the
  lexer's stage boundary, as completion's `StageContext` uses.
- **`prompt.path` reads an unknown word as `smart`** with no diagnostic, and the prompt is not
  refitted on a resize until the next prompt (T-REV N4). Exit: the settings catalogue's enum, and the
  prompt refitted at the first frame after a resize (ADR-1290: a resize redraws a frame of more
  than one row at once, a bare prompt at the next key).
- **Guidance facts are computed on every Tab even with guidance off** (T-REV N6, `repl.rs`
  `Completer::complete`), and the provider-value cache is keyed by target, not by command. Bounded
  and correct; a cost only. Exit: compute facts only when the region is drawn.
- **A poisoned temporal publish lock is never cleared** (T-REV N1): after one panic the prompt shows
  `[PAST?]` for the session, even in the present (fail-safe); the spatial `standing()` recovers a
  poisoned lock silently. Exit: clear the poison on the next committed transition.
- **The prompt's VCS segment is read on every prompt, uncached** (ADR-1226 decision 3): bounded and
  non-blocking now; a per-directory cache needs an invalidation rule. Exit: only if `xtask perf`
  shows it.

**Found by the v0.7 orchestrator in gates and merges (2026-11-30 … 2026-12-03).** Outside every
v0.7 issue; each seen in a full gate under load (two worktrees building on the run's 2-core host)
and passing alone, or found while merging, and checked against the tracker (no existing issue).

- `crates/ono-testkit/tests/harness.rs::should_kill_what_the_program_started_when_a_run_exceeds_its_budget`
  reported a survivor after its 5 s window once (baseline gate on `9e754878`, before any v0.7 code);
  passes alone. Possibly a zombie counted as alive. Severity low (test). Exit: a reaped or zombie
  child counts as gone, with the window unchanged.
- `crates/ono-provider-systemd/tests/service.rs::should_agree_with_the_running_service_manager_when_one_is_present`
  timed out reading the host's real unit list ("must not hang: Elapsed") while another worktree
  built; passes alone in 2.6–4.2 s. Host-dependent, provider untouched by v0.7. Severity low (test).
  Exit: a deadline that scales with the host's unit count, or the test in the expected-skip register
  as host-dependent.
- `crates/ono-cli/tests/change_recovery_apply.rs::should_verify_a_copy_by_the_bytes_of_its_source`
  failed once with `change.verification_failed` from `apply` (gate on the hang-fix branch,
  2026-12-01); passed 30/30 alone and in about 18 other gates. Could be a real race between the copy
  and its verification. Severity low–medium until understood. Exit: reproduced under load, root
  cause named, fixed or recorded.
- `crates/ono-cli/tests/spatial_interactive.rs`'s map-search test flaked once under load (reported by
  the #232 agent); passes alone. Severity low (test). Exit: the test waits for the frame it reads.
- Completion's common-prefix extension of a partial candidate set inserts text derived from an
  incomplete answer (reported by the #232 agent; pre-existing). Severity low. Exit: no extension
  while the answer is partial, with a test.
- The `PATH` command list used for completion is read once at REPL start, so a program installed
  during the session is not offered (pre-existing). Severity cosmetic. Exit: re-read on a `PATH`
  change or after a bounded age.

**Found during the v0.7.1 run (2026-12-04 …).** Outside the milestone's issues, found while
fixing them, so not fixed in it (AGENTS.md §4). Line numbers are those of `implementation-v071`
at the end of Phase A.

- **The file provider's restore loses setuid and setgid.** `apply_metadata` in
  `crates/ono-recovery-files/src/restore.rs` sets the mode before the owner, and `chown` clears
  `S_ISUID`/`S_ISGID` even for root, so a restored `04755` file comes back `0755`. The Btrfs
  provider's `write_regular` orders owner, then mode. Severity medium (a restore that silently
  changes a file's privilege). Exit: a restored setuid file keeps its mode.
- **Planning-time reads of the recovery providers do not yet use ADR-1400's descriptor walk.**
  Only a digest or a class results from them; no bytes are stored or restored. Severity low. Exit:
  the descriptor walk of ADR-1400 for them too.
- **`FileRecoveryStore::read_blob` opens blobs blocking and following links.** The store is
  `0700`, so a FIFO there needs the user; it would block a restore for ever (ADR-1401's tests use
  exactly that as their rendezvous). Severity low.
- **Capture reads a file to its end.** A file that grows between its statement and its read holds
  more than the per-object limit in memory before the limit is checked. Pre-existing. Severity low.
- **The adapter version probe has no time bound at execution** (`probe_version`,
  `crates/ono-cli/src/session.rs`): v0.3 §1.46 says probes are "declared and bounded". Since
  ADR-1420 only a command the user runs probes, so a hanging probe hangs that command. Severity low.
- **`/proc/<pid>/cgroup` is read as UTF-8** (`claimed_by` and `cgroup` in
  `crates/ono-provider-linux/src/process.rs`): a control group whose path is not UTF-8 reports a
  read error in the process's `cgroup`, `service` and `container` fields; the process stays
  listed (ADR-1427). Severity low.
- **`process.exec` drops the package's environment.** `kuang_services::process_exec` sets
  `envs(environment)`, then `sandbox::apply` clears the environment and sets only `PATH`, `HOME`,
  `LC_ALL` and `TZ`: the `environment` parameter of `protocol.v1.yaml` never reaches the program.
  Severity low (a contract the host does not keep).
- **The SDK example plugin passes `"deadline": 2000` meaning milliseconds**
  (`connect`, `listen` in `kuang-example-plugin.rs`); the wire unit is seconds. Since ADR-1412 it
  is capped at the call deadline. Severity cosmetic.
- **`kuang_host.rs` waits for an unbounded shutdown** (~line 2333) of a package loaded only to read
  its contributions; `LoadedPlugin::shutdown_within` (ADR-1412) is the bound to use. Severity low.
- **`capabilities.check` answers `ask`** for a just-in-time family even when the value carries a
  pattern character, which a real call now refuses without asking (ADR-1411). Severity cosmetic.
- **The ancestors of a package's `work` directory** (`kuang/<id>/`) are created with the default
  mode; ADR-1410 leaves them, as the user's own home. Severity low.
- **A test writes KUANG/11 state into the real home** rather than its scratch home; related to the
  test-isolation entry about `audit.jsonl` below. Severity low (test isolation).
- **E1203's help still says "the action capability"** (`errors.yaml`, `refusal_guidance`) where a
  read grant is now refused with it too; the metadata (`denied_because=read_not_granted`) tells them
  apart. Severity cosmetic.
- **`tail file`'s command contract names `file.watch`** although it delivers content; remotely it
  needs `file.read` since ADR-1416. Severity cosmetic.
- **The listening agent's start-up summary** does not print the per-source pending bound and the
  first-byte deadline (ADR-1415). Severity cosmetic.
- **Environment redaction is by name** (ADR-1416): a secret under another name — a URL holding a
  password — reaches a client granted `env.read`. Severity low; inherent to redaction by name.
- **The file provider reads content on the verb alone**, for `dir` as for `file`: `read dir --path
  <file>` returns the file's bytes locally. The remote rule covers it (`feb61e2b`); the local
  surface accepting `read` and `tail` on `dir` is a contract oddity. Severity cosmetic.

**Found during the v0.7.1 run's Phase B (2026-12-04 … 2026-12-05).** Filed after the release, and so off the
board: the narrowed grant and the remove-and-add race (#338), observe exposure (#339), rootless
attribution (#340), the two load-sensitive tests (#341), multi-host performance baselines (#342),
the core binary's size headroom (#343), the `temporal-events` fuzz memory and the stale fuzz lock
(#344), core and full builds sharing one binary (#345).

- **The trails of unloaded instances grow without bound in a session** (`retained_audit`,
  `crates/ono-cli/src/kuang_host.rs`): up to 10,001 records per unloaded instance (ADR-1437 bounds a
  live instance). Severity low.
- **No per-agent budget for remote file reads**: each `read file` over a link holds at most one frame
  (ADR-1425 amended), but streams × connections of them can be in flight at once. Severity low.
- **A local `tail file --follow` of a FIFO idles after its writer closes** instead of reopening it.
  Severity cosmetic.
- **Inside a link frame, `resolve.target_not_found` for a target the agent no longer serves**
  (ADR-1416 amended: the agent's session state) could say that the far side does not serve it.
  Severity cosmetic.

**Found during the v0.7 Phase A audit (2026-11-30).** Pre-existing defects outside every v0.7
issue's scope, found by the three Phase A audits of `9e754878` (the value-to-terminal path, the
interaction surfaces, the inherited contracts) and re-read there. Defects inside a v0.7 issue's
scope are not here: ADR-1127's inventory (appendix, part g) routes each to its issue.

- **ADR-0008 claims a per-stage status vector that no history record carries.** ADR-0008 says "The
  full vector of stage statuses is retained on the history entry"; `ono_history::Entry`
  (`crates/ono-history/src/entry.rs:18`) has one `status: Option<u8>`, and v0.7's `HistoryEntry`
  work (ADR-1132) adds only v0.2 §20.1's fields. Severity low (a decision record that describes
  nothing). Exit: an ADR amending ADR-0008's sentence, or the vector on the record with a test that
  reads it back for a pipeline whose middle stage failed.
- **`prompt.identity` is promised and refused.** ADR-0010 says the startup identity line "is
  suppressed by `prompt.identity = false`"; the key is not in `ono_cli::settings::CATALOGUE`
  (`crates/ono-cli/src/settings.rs:195`), so `set config prompt.identity = false` is
  `type.unknown_field`. Severity low. Exit: the key exists and suppresses the line (a PTY test), or
  an ADR retires the promise.
- **`prompt.path` is a setting with no effect.** Declared "Recorded; no prompt style reads it yet"
  (`crates/ono-cli/src/settings.rs:197-202`); the prompt's short cwd uses a hard-coded 32-character
  budget (`crates/ono-cli/src/repl.rs:646-695`). Severity low. Exit: the prompt reads it, or it is
  retired by ADR-0933's pattern.
- **Every pipeline stage clones every retained result.** Command-argument binding copies the
  retained results into each stage's scope up to `DEEPEST_REFERENCE = 4096`
  (`crates/ono-cli/src/eval/native/bind.rs:70-79`, `crates/ono-cli/src/session.rs:195-201`), so with
  the default `limits.history_bytes_total` of 64 MiB a stage can clone up to 64 MiB of `Value`s
  whether or not it mentions `@-N`. Severity medium (performance, by reading; not measured).
  Exit: a benchmark of a five-stage pipeline with full retention, and binding that clones only the
  references the stage names.
- **Spatial completion answers nothing while the spatial state is held.** `places_here` and
  `relations_here` use `try_spatial_session()` and return empty when the read behind the prompt
  holds the state (`crates/ono-cli/src/spatial/complete.rs:58-60`); #311's fix (ADR-1032) moved the
  prompt and `cd` to the published standing, not completion. Severity low–medium (silent empty
  candidates). Exit: completion reads the published standing; a test completes `enter <TAB>` while
  the state is held.
- **Completion inside a link frame answers from local providers** (by reading): provider-value
  completion uses the local registry built once from the session environment
  (`crates/ono-cli/src/complete.rs:286-292`) and has no link path. Severity low (candidates for the
  wrong host). Exit: a test completing a provider value inside a link frame gets the far host's
  values or none.
- **The presentation crate owns a semantic type.** `ono_render::Confidence`
  (`crates/ono-render/src/tree.rs:16`) is what `ono-graph` and `ono-spatial-core` depend on
  `ono-render` for (`crates/ono-spatial-core/src/relation.rs:74-79`, both `Cargo.toml`s), a layering
  inversion v0.7 §40.2 warns against. Severity low. Exit: the type moves to a semantic crate and
  `docs/contracts/hardening/module_architecture.yaml` forbids the edge.
- **A fatal signal leaves a full-screen view's alternate screen behind.** `on_termination`
  restores the termios captured at startup (`crates/ono-cli/src/shutdown.rs:144-171`), but not the
  alternate screen or the cursor a map, timeline or KUANG/11 view had taken. Severity low. Exit: a
  PTY test sends SIGTERM while `map` is open and finds the main screen and a visible cursor.

**Found during the v0.6.6 run (2026-11-24 … 2026-11-30).** Outside the milestone's issues, or the
part of one that was left; each checked against the tracker (no existing issue) and against the
tree at `1b590095`. Most come from the five independent reviews of `a96442bf`, the second
reviews of the temporal and change (R2C) and of the remote (R2R) remediation, the bounded third
review (R3), and the third and fourth remote remediations' own reports; the findings those reviews raised against the
milestone's own work are fixed and listed in `docs/releases/v0.6.6.md`. Entries of earlier runs
that this run added evidence to are extended where they stand.

*Security, pre-existing:*

- The authorization and trust stores are read without checking their mode or owner (SEC-8):
  `AuthorizedClients::open` (`authorization.rs`) and the trust store's reader honour a group- or
  world-writable file, so any local account that can write `authorized_clients` authorizes itself;
  `PeerIdentity` refuses an exposed key, the stores do not, and the directory's mode is never
  checked (ADR-1041's amendment leaves it). Severity medium. Exit: a store that is group/other
  writable or owned by another uid is refused, with a migration note for `0755` directories.
- The revocation sweep fails open while the authorization store is unreadable (SEC-9, deliberate
  in ADR-0466): `let Ok(store) = authorization() else { continue; }` keeps every session. Severity
  low. Exit: at least an audit event per failed sweep, or an ADR revisiting ADR-0466.
- `ono_protocol::trust::decide(TrustPolicy::Unauthenticated, Some(key))` calls `store.verify`,
  which records an unknown key on first use: an "unauthenticated" policy over a transport that
  reports a key pins silently. Unreachable from the CLI today (subprocess transports report no
  key; `agent_links.rs` and `context.rs` use `Pinned`). Found by the remote-trust workstream and
  SEC-11. Severity low. Exit: the arm refuses.
- A hostile agent exceeding its credit can make a cut stream read as complete at the client
  (SEC-12a; its second half, far-controlled refusal text, is fixed): `LinkInner::fail`'s
  `try_send` into a full channel (`crates/ono-protocol/src/link.rs`,
  around line 313) drops the failure. Severity low–medium. Exit: the failure is delivered or the
  stream's end is withheld, with a test against an agent that overruns credit.
- The temporal store accepts planted schema objects (SEC2-1, reproduced): `open_with` sets no
  `trusted_schema=OFF` and no `DBCONFIG_DEFENSIVE` and compares nothing with the known schema. An
  `AFTER INSERT ON events … DELETE FROM events` trigger leaves `start recorder` `running`,
  `healthy`, with nothing kept; a recursive-CTE trigger hangs `start recorder`. Owner-only (`0600`
  / `0700`). Severity low. Exit: a store holding a trigger, view or table outside the known schema
  is `temporal.store_corrupt`; trusted schema off; a deadline on recorder writes.
- An event row whose body does not decode disappears without trace (SEC2-2, reproduced): seven
  rows in the store, `find event` lists six, `get recorder` healthy; `note_corrupt` records a
  zero-width gap. Severity low–medium (an honest-history gap). Exit: the gap has the row's extent
  and `get recorder`'s health reads degraded.
- `read_action` and `read_coverage` in `crates/ono-temporal-ledger/src/store.rs` drop an
  undecodable row without `note_corrupt` (SEC-C-3, by reading): history can read as complete, and a
  lost `unavailable` coverage row can let an overlapping `complete` one win. Severity low–medium.
  Exit: both call `note_corrupt`; a `corruption.rs` case damaging one coverage row.
- Store roots follow symbolic links and never check their owner (SEC2-3, reproduced): with
  `~/.local/share/ono/change/recovery` a link to a `0755` directory, Ono chmods the target to `0700`
  and uses it; the ledger path likewise (`ono-recovery-files` `create_private_directory`,
  `ono-temporal-ledger` `path.rs`). The fail-closed cases (root-owned target, a regular file, a
  FIFO) are correct. Severity low. Exit: `O_NOFOLLOW`/`lstat` and an owner check.
- A plan is labelled `protected` by `zfs-dataset` for a user who cannot snapshot (SEC2): the ZFS
  provider's availability asks only `zfs version`, and `recovery.zfs.enabled` is on by default. On
  the run's ZFS-root host `plan copy file <scratch>/a <scratch>/b --overwrite` as an unprivileged
  user was sealed `protected` by "zfs-dataset covers rpool/ROOT/…", and `apply` would attempt a
  snapshot of the root dataset (it fails without `zfs allow`, and `apply` then refuses). No
  snapshot was ever made (`zfs list -t snapshot` empty; `zfs allow` shows no delegation). Severity
  medium (a false protection claim). Exit: availability includes the permission to snapshot the
  covering dataset, or the plan says the protection is unverified.
- `belongs_to` (`crates/ono-graph/src/kernel/service.rs`, around line 148) matches
  `…/user@1000.service/app.slice/nginx.service`, so a user's `nginx.service` user unit makes that
  user's processes members of the system `nginx.service` (SEC2). Over-reports risk. Severity low.
  Exit: a unit's cgroup is matched as the system manager's or the user manager's, not by its last
  component.

*Remote and distributed:*

- `crates/ono-protocol/src/trust.rs` `io_error` maps every I/O error other than `WouldBlock`,
  `NotFound` and `PermissionDenied` — `InvalidData` from a store that is not UTF-8, among them — to
  `io.not_found`. Still a refusal, with a misleading code. Severity low. Exit: such a store is
  refused with a code that says it could not be read as a store (`parse.syntax`), naming it.
- `ono.host/1`'s `transport` enum is `[ssh, local]` (`docs/contracts/schemas/host.v1.yaml`), but a
  held link can be `tcp`, so a tcp host record carries a value the schema does not declare (ADR-1096,
  *Consequences*). Severity low. Exit: `tcp` in the enum, with a conformance case over a tcp link.
- A refusal can still be lost to a reset after an oversized opening (review COR-R7, not
  reproduced): `refuse_within` drains frames and stops at the first framing error, so unread bytes
  behind an oversized length can turn the close into a reset. A real-TCP test written in the
  remediation did not go red, and the second review (R2R) could not reproduce it over TLS loopback
  either — the `Reject` always arrived, with 0 to 32 MiB of trailing bytes. Severity low. Exit:
  the drain reads raw bytes, bounded by the same deadline.
- Up to `MAX_LINGERING_REFUSALS` (64) refused sockets are read out after their refusal for at most
  the handshake timeout each, outside every ceiling (`crates/ono-remote/src/listener.rs`,
  ADR-1057's R2R-5 amendment): past the count a refused socket is closed as soon as its refusal is
  written. Severity low (64 descriptors). Exit: a decision whether these count against a ceiling.
- The write deadline bounds only what the transport accepts (ADR-1115's R2R-6 amendment): over TLS
  a flush is bounded from the last bytes TLS took into its record buffer, so the deadline cannot
  see a record the socket has not taken. Severity low. Exit: a deadline on the socket's own
  writes, or an ADR stating the figure.
- The write deadline has no overall bound, and the queue bound is in frames, not bytes (review
  R3-4; ADR-1115's R3-1 amendment states both): a peer that accepts one byte every 29 s holds the
  writer for as long as it keeps doing so, and the 17,920 frames a connection may queue at the
  default limits are each up to the 1 MiB frame limit. Severity low. Exit: an overall bound on a
  slow peer, or a byte bound on the queue, or an ADR accepting both.
- The stdio agent process does not exit after its session ends while its peer neither reads its
  standard output nor closes it (found in the fourth remediation, the same before and after it):
  `ono --agent` stays alive. It matters only for `ssh … ono --agent`, where
  the peer is a process that has stopped reading. Severity low. Exit: the stdio agent exits within
  the write deadline after its session ends, with a test against a peer that holds stdout open
  unread.
- With two links whose far agents both run this machine's boot, a loopback connection fits both,
  and `follow host --resolve` from it is refused `spatial.ambiguous_selector` (E1002) naming both
  (review R3-8; by design, nothing tells the two apart). Severity cosmetic. Exit: none needed
  unless the two agents can be told apart by evidence; then a decision in ADR-1098.
- A far agent supplies the boot id that makes a loopback mirror count as evidence (review R2R-10):
  one that knows this machine's boot id and connection table can claim loopback mirrors and earn a
  `strong` correlation. It adds loopback to the existing model, in which every far side's evidence
  is its own claim; the edge keeps its provenance, and `crates/ono-cli/tests/support/far_side.rs`
  is test-only. Severity low. Exit: a decision recorded in ADR-1098 whether same-machine proof
  needs evidence the far side cannot copy.
- Two remote tests the remediation did not write (ARC-2, ARC-8): none holds that a `look`
  completes while `map links` waits on a frozen peer — the far reads do run outside the spatial
  session lock (R2R verified it), but no deterministic harness was found within the third
  iteration's hour for it; none holds that `--depth 2`'s cycle check compares against the
  session's own link identity, because no embedder API lets the session's identity and the
  process's differ. Severity low. Exit: each as a test, the second once such an API exists.
- A federation entry's `reason` can quote a far agent's error message, bounded by the 1 MiB frame
  limit and sanitised only when rendered (`crates/ono-cli/src/spatial/federation.rs`); `0d58f203`
  bounds a `Reject`'s sentence at 1 KiB, not a stream failure's. Severity low. Exit: the reason
  bounded where it is read, as a refusal's sentence is.
- A store update on the handshake's path can hold a tokio worker for up to the 3 s lock bound
  (ADR-1041's amendment; PRF-10's remainder), and correlation lets a far side whose tables could
  not be read at all leave a unique verdict standing (deliberate in ADR-1098, which says so).
  Severity low. Exit: the update moved to a blocking task; for the second, a decision whether an
  unreadable far side contests.
- Agent-held links are invisible to the local operator except on standard error (review ARC-12
  (c)): `ono --agent --link` writes `held link … connected to` / `went down` lines and no audit
  event. Severity low. Exit: an audit kind for a held link's state, or an ADR declining it.
- `spatial::links` keeps `MEASURED` (the latest probe per link name), `PASS` and `PENDING` as
  process-wide state that is never pruned, bounded only by the number of link names (ARC-18).
  Severity cosmetic. Exit: entries of links the session no longer holds dropped.
- `crates/ono-cli/tests/federated_map.rs` and case 457 synchronise on the wording of agent standard
  error (`held link … connected to`) as barriers (TST-20). Severity low. Exit: a structured
  readiness signal, such as the far agent's `get link`.
- #309's address basis has no end-to-end proof (ADR-1098): the run's host has no unprivileged user
  namespaces, so no test has a second network stack, and the non-loopback `two_sided` and the
  `address` bases are proven by the grading's unit contract and by far sides the test writes.
  Severity low (proof, not behaviour). Exit: a fixture with a second network namespace, or the
  remote acceptance profile, correlating a real connection between two stacks.
- The historical `follow` refusal's help carries a run of 14 literal spaces ("corresponds to a
  relation supported then;              `now` returns to the present"): a string continuation lost
  in `crates/ono-cli/src/spatial/commands.rs` (around line 2047, the `SpatialNoRelation` arm of the
  historical follow), since `faa5eb2e` (2026-09-09); found in the fourth remediation, outside its
  messages. Severity cosmetic. Exit: the continuation restored, and a test that no `follow`
  refusal's text holds two consecutive spaces.

*Temporal:*

- A temporal store written only by short-lived shells is never given its whole-file check
  (ADR-1125): the check begins at the first maintenance turn at least 30 s after a recorder
  start, so a `-c` shell or a script that ends sooner pays nothing and checks nothing, where v0.6.5
  checked at every open. No command runs the check on request (no verb–target pair fits; none was
  invented), no CLI-level test drives the detection (`Recorder::wait_for_whole_file_check` is a
  public test seam), and `get recorder` shows no check state (R2C-7). If recording
  `integrity_failed` itself fails, the next open does not refuse (R2C-6). A store a v0.6.6 shell
  checked, then v0.6.5 wrote, then v0.6.6 opens within seven days is not re-checked for v0.6.5's
  writes (R2C-10). Severity low–medium. Exit: an explicit check reachable from the shell, or a
  decision recorded in an ADR, and the failure mark retried.
- Historical reconstruction reads to *now* (review PRF-6; ADR-1067 corrected in `958432ed`):
  `Reconstructor::reconstruct` reads from the nearest trusted checkpoint with `until: None`, so
  `at -23h; look` reads 23 hours of events, and with no trusted checkpoint (`historical.rs` and
  `providers.rs` never set `since`) the scope's whole history; `find place` at a past coordinate
  reads up to retention (24 h / 512 MiB by default). The read past the coordinate feeds v0.5 §9.2's
  "next observed", so a cut at a count or a time changes answers. Severity medium (cost grows with
  the store). Exit: a bounded look-ahead for "next observed" and a checkpoint lookup after the
  coordinate, with a benchmark over a 24 h store.
- §32.3's whole-process budgets are missed on the run's host (ADR-1068): `changes --since 1h` is
  175 ms at 7,000 events in the window and 384 ms at 20,000 against 150 ms, and
  `timeline --since 15m` 192 ms at 100,000 events against 100 ms (release build, i7-6600U under
  load 3–7). The budget holds up to windows of about 5,000 events. Severity low–medium. Exit: a
  measurement on the reference machine; if it misses there, a query that costs less than its
  window.
- `look`'s change section and the full-screen timeline's return-to-now summary receive `limit + 1`
  changes and do not say when the 500-change limit cut them, as `changes` now does (ADR-1067,
  *Consequences*). Severity low. Exit: both say so.
- `Ledger::retention()` reads its count and bounds with `.ok()`, so a store that fails the query
  reports zero events, and it counts the whole table: `get recorder` and `start recorder` still pay
  O(store) for the figures they print (ADR-1065, ADR-1068). `LedgerRead::retention` is infallible
  by signature (27 call sites). Severity low. Exit: a fallible `retention`, and figures read
  without a full count.
- A refused write leaves no coverage gap (ADR-1065): `record_action`'s `let _ = record_into(…)`,
  the observation `append`, `record_coverage` and `maintain`'s `let _ = maintenance(…)` drop the
  refusal deliberately (§16.5), and nothing records the lost stretch, so a later timeline can read
  it as quiet. Severity low–medium. Exit: a refused write opens a gap with the refusal as its
  reason.
- The retention sweep runs three full-scan `DELETE`s after every recorded action, even when nothing
  is due (PRF-11, `store.rs` around lines 657–765), and the subject filter's subquery has no time
  range, so `look --changes` materialises its subjects' whole history (PRF-12). By reading.
  Severity low. Exit: the sweep asks first whether anything is due; the subject filter bounded by
  the window.

*Change and packages:*

- Package mutations resolve no persistence domain, so v0.6 §30.2's root-filesystem protection is
  never proposed and `--protection require` refuses every package plan with E1807 (ADR-1084).
  Severity medium (a feature gap the release states). Exit: a package's files mapped to the root
  domain, and a package plan sealed `protected` where a provider covers it.
- `crates/ono-change-actions/src/intent.rs` still treats `to`, `from`, `into`, `onto`, `with`,
  `as` and `at` as connectives in the plan statements it parses, and its own tests use `copy file ./a to /etc/b`
  (ARC-11, SEC-C-4): a second plan grammar against ADR-1083, unreachable from the product (only
  `ProviderChangeProvider` uses it, and `ono-cli` never constructs one). It would also drop a
  package called `at` or `as`. Severity low. Exit: the connectives removed, or the dormant parser.
- ADR-0820's body (line 43) and `docs/releases/v0.6.0.md` (line 97) still show `copy file … to …`.
  ADR-0813's status line names ADR-1083; ADR-0820's does not. Severity cosmetic. Exit: ADR-0820's
  status line names ADR-1083 for that spelling.
- The systemd provider reads a unit twice when queried by name: `LoadUnit` and two `GetAll`, then
  again, because `load_unit`'s properties are discarded. Found by the change workstream with the
  fixture's request counters. Severity low (cost). Exit: one read per named unit, held by the
  fixture's counters.
- A table-rendered failed action row hides its error: `set package dpkg --latest --version 1.0`
  prints only `failed`; `| to json` shows why. Severity low. Exit: the table shows the error's code
  and sentence.
- The recovery store's open failure is `change.plan_store_unavailable` with the headline "the plan
  store cannot be read" (`ono_change_core::error::store_unavailable`, used by
  `ono-recovery-files`' `create_private_directory`), although the store that failed is the recovery
  store; the help names the right path. Severity low. Exit: a recovery-store code or headline.
- `change_gates.rs`'s acknowledged bulk apply is asserted up to the privilege gate
  (`change.privilege_required`, no fixture job), because the fifty recorded restarts would need
  root; run as root, the fifty jobs reach the fixture and the test's expectation no longer holds
  (COR-C6, R2C-9). Severity low. Exit: a privileged run asserts the fifty recorded jobs.
- #140's benchmark counts D-Bus requests at the fixture's boundary; the process-table half of "one
  observation per plan" — `/proc` enumeration and the cgroup memo in `ono-graph`'s
  `SharedSnapshots` — is held by `391c39a5` only in part (PRF-3, R2C). Severity low. Exit: a count
  of `/proc` reads the test controls.
- `crates/ono-cli/tests/*` suites apply copy-file plans in scratch homes under `/tmp` with
  `recovery.zfs.enabled` at its default (`change_gates.rs::should_apply_an_ordinary_plan_without_any_acknowledgement`
  and others); on the run's host `/tmp` is on the ZFS root dataset, so such an apply asks for a
  snapshot of it (the ZFS entry above). Severity medium on a ZFS-root developer machine. Exit: the
  suites confine recovery to the scratch home explicitly.

*Harness and host:*

- The local gate lints only `--all-features` (`scripts/gate.sh`), and CI's core build
  (`cargo clippy -p ono-cli --no-default-features --features core`) caught dead code under the
  core feature set twice in this run: an unused import in `identity.rs` (`2f1c4380`, fixed in
  `ca5885da`) and the remote-only `streams_of` and `Reachability` in `session_provider.rs`
  (`a96442bf`, fixed in `b66087f4`). Severity low (a red CI after a green gate). Exit: the gate
  lints the core feature set too.
- The 30 s liveness watchdog of `ono-testkit` is too tight on a 2-core host:
  `acquisition.rs::should_install_a_signed_system_payload_unattended_and_state_its_trust_as_unknown`
  takes 24 s alone (the debug Cranelift compiling the component) and the watchdog fires with four
  test threads; the scaling reads the load at start only. The run used `RUST_TEST_THREADS=2`
  throughout. Severity low. Exit: the bound scales with the host's cores and the load during the
  test, or the component is compiled once per suite.
- `find place --near <path>` answers `spatial.ambiguous_selector` for a denied path that is also a
  mount point, where `enter <path>` answers `spatial.permission_denied`: on the run's host `/root`
  is its own ZFS dataset, and `find place --near /root secret` named three places (Mount,
  Filesystem, Directory). v0.4 §27.1 (one selector grammar), §35.1. The test that met it now uses a
  denied directory of its own (`3430ff06`). Severity low. Exit: a path selector resolves the same
  way for `--near` as for `enter`.
- `options_and_selectors.rs::should_trace_the_connection_that_does_have_the_requested_remote`
  failed once in a full run (2026-11-24, load ~5): the graph of `trace connection --remote
  127.0.0.1` held a socket with remote `140.82.121.3:443` (inode 8337858, process null) while a
  concurrent `git push` ran; it passed three of three alone. Hypothesis: the socket table is read
  more than once and joined by inode, and the inode was reused between the reads. Severity low.
  Exit: one snapshot per trace, or the join re-checks the peer.

**Found during the PTY reliability hardening (2026-11-15).** Outside #311; each checked against the
tracker (no existing issue):

- The spatial and the temporal state are taken in opposite orders. `timeline --view`
  (`crates/ono-cli/src/temporal/views.rs`, around lines 116 and 139) holds the temporal state and then
  takes the spatial one. The map (`spatial/map.rs:111`, then `spatial/interactive.rs:719`) holds the
  spatial state and then takes the temporal one. A background job running one beside a foreground
  command running the other can deadlock both. Found by the #311 review; not reproduced. Severity
  medium (a hang, needs a job). Exit: one order everywhere, or the inner borrow taken after the outer
  one is released, with a test that runs both at once. v0.6.6's `why` no longer nests them
  (ADR-1066); the review of the v0.6.6 tree found the inversion unchanged elsewhere, a configured
  recorder start (`apply_pending`) now run under the temporal guard, and `try_temporal_session`
  in `providers.rs` still turning a busy state into an empty `available` (ARC-17).
- `temporal_view.rs`'s terminal does not answer the cursor-position report the shell asks for
  before the prompt after a command (ADR-0861), so the first such prompt of every test waits out
  the two-second bound. `spatial_interactive.rs` answers it. Severity low (two seconds per test).
  Exit: the temporal harness answers it as the spatial one does.

**Found during the v0.6.5 run (2026-11-10 …).** Outside the milestone's issues; each checked
against the tracker (no existing issue):

- A plugin instance that crashes with a view open never closes that view through `close_view`:
  `fail_instance` → `close_everything` (`crates/ono-kuang-supervisor/src/supervisor.rs`) answers the
  pending invocations directly, and `open_views` is dropped without an unmount, so whether the
  terminal is restored depends on the mounted view's `Drop` in ono-cli. Pre-existing (before
  ADR-0991). Reproduce: the example plugin's `browse` at a terminal, then `--misbehave=die`.
  Severity low–medium. Exit: `close_everything` closes every open view, with a conformance case
  that kills an instance while a view is open.
- The `working_directory` row of a confinement report can read `applied` for a directory the child
  never entered: the parent records it after `create_dir_all`, the `chdir` happens in the child and
  can fail (case 145 makes it fail). v0.4.1 §2.6 honesty. Severity low. Exit: in the spawn-error
  path the row is not `applied` when the error is the `chdir`'s, or the child records the row.
- The Kubernetes provider's own tests and examples refuse since ADR-1001 (cross-repository, review
  finding F8): `ono-sendai-kubernetes` at 604ee08 runs `remove k8s-resource … --dry_run false`
  without `--confirm` in `crates/ono-kubernetes-plugin/tests/live_cluster.rs:782` and `:918`, and
  declares the example `remove k8s-resource --context prod --kind ConfigMap --name stale` in
  `package/contributions/commands.yaml:206-207` and `contributions.rs:3038-3039`. Each is now
  `safety.confirmation_required`. Severity medium for the provider repository. Exit: the provider's
  examples and tests write `--confirm`; an issue in that repository.
- Every spatial read resolves every edge every package pushed (`relations.contribute`, ADR-1014),
  wanted or not and resolvable or not: `contributions::merge` runs `edge_between` → `place_of` twice
  per pushed edge on each `look`/`map`/`follow`, and `kuang_services::relations_query` takes a
  registry snapshot per pushed edge. An edge whose end never resolves stays until unload. Measured
  by the v0.6.5 re-review (F2): after `echo:relate --from $F --to 200000 --repeat 1000`,
  `enter process $F; look --json` took 4.3 s instead of 0.2 s. Severity minor (cost; the answers
  are right, ADR-1031 bounds the memory). Exit: pushed edges filtered by the relations wanted
  (ADR-1020) and an end that the provider answered "no such object" for dropped or indexed, so a
  default `look` with 1024 unresolvable pushed edges stays within the §33.2 budget.
- No command a user types routes a contributed object to `ProviderRegistry::act`: `set echo-place …`
  is dispatched straight to `command.invoke`, `ProviderMutation` is bound only for core command
  contracts, and the change planner plans only the core's operations (ADR-1012, *Consequences*).
  The provider path is implemented and tested at the registry (`plugin_provider.rs`), and nothing
  observes it from the shell. Severity low (a feature gap). Exit: a contributed action command
  routed through `ProviderMutation`, with an acceptance case.
- A job's pipelines empty the process-wide link table: `pipeline_context` calls
  `crate::spatial::links::publish(&rows)` in every session, a job's included (since a37b08a3), so
  a job running a pipeline replaces the table with `[]` until the foreground's next pipeline, and
  a disconnected link's `last_seen` is lost (v0.4 §35.2). Severity low–medium; needs `remote` links
  and a job. Exit: no global publish when `execution.background_job` is set; a test holding a link
  in the foreground while a job runs a pipeline, then `get link` still shows it with `last_seen`.
  Since v0.6.6 the probe pass (`look` at a root, `map links`, `get host`, `watch host`) and
  `map links --depth 2` read the same table, so inside a job they inherit it (review ARC-18).
- A contributed *command's* answer is still collected whole before the rest of the line runs: a
  foreground `echo:count-forever | count` grows the shell's memory until interrupted (it can be
  interrupted since ADR-0998). Targets stream since ADR-0588 and ADR-1011; a command's answer
  streaming is a contribution-contract change. Severity low–medium. Exit: a command's stream
  consumed as a core producer's, with a bounded-memory test.
- `spatial/contributions.rs` asks a package for its edges (`asserted`) with no interrupt watch, so
  Ctrl-C during a `look` that waits on a slow relation command is not passed to the invocation.
  Severity low. Exit: the edge invocation is cancelled on interrupt, with a test against a slow
  relation fixture.
- Non-destructive capability families stay package-wide (ADR-1022, *Consequences*): a command that
  declares nothing (`echo:sneaky-clock`) reads the clock under a grant another command of the
  package needed. Only `destructive` families are bound to the declaring command. Severity low
  (K11P §6 reads both ways). Exit: a decision whether `mutate` families follow, as an ADR.
- `ono-kuang-testhost` does not check relation-shape attributes: it strips `; name=…; cost=…`, so a
  bad attribute passes the test host and fails at load. Severity low. Exit: the test host calls
  `relation::shape_attributes` and refuses what the shell refuses.
- A named contributed relation's far end is still `<id>.inverse`: §31.26 gives one name, and the
  shape syntax has no `inverse=`. Severity low (a feature gap). Exit: an `inverse=` attribute or an
  ADR declining it.
- `crates/ono-cli/tests/plugins.rs`'s `ono()` (and possibly other `Shell::new()` users) does not
  isolate `XDG_STATE_HOME`, so every run appends to the developer's real
  `~/.local/state/ono/kuang/audit.jsonl` (about 2,860 lines on 2026-11-10). Reproduce:
  `cargo test -p ono-cli --test plugins`, then `grep credential-plugin
  ~/.local/state/ono/kuang/audit.jsonl`. Severity low (test isolation, AGENTS.md §11). Exit: every
  plugin suite runs under a scratch state home. The v0.6.6 run met the same family:
  `ono_testkit::ono()` (`Shell::new()`) sets no XDG home, and a `watch host` test saw an unrelated
  host of the developer's own host sources first; the remote suites moved to scratch homes, and
  `92f0f02b` gives `ono-cli`'s `support::ono_at_home` and the peers fixture scratch data, state
  and cache homes (review TST-11), but `ono()` itself is unchanged.
- ADR-0162 says adding a field "is a schema version bump, which spec-check enforces"; spec-check
  only requires that refs and outputs resolve (ADR-0996 recorded the bump mechanics by hand).
  Severity low (a false claim in an ADR). Exit: spec-check enforces it, or an ADR corrects the
  sentence.
- Wall-clock tests flake under load from parallel builds (load 14–29 on 8 cores):
  `jobs_shutdown::should_end_several_stubborn_jobs_within_one_grace_period_rather_than_one_each`,
  `jobs_shutdown::should_leave_promptly_when_its_jobs_end_on_the_signal`; each passed alone. Severity
  low (gate noise). Exit: each waits on what it asserts rather than on time. (The PTY half of this
  entry — `spatial_interactive` and `temporal_view` losing the place after `enter` — is #311.)
- The doc comment of `crates/ono-cli/src/plugins.rs::delivered` says the host learns of a handler's
  failure "from the invocation's result rather than from a stream event"; since ADR-0992 the stream
  carries it. Severity cosmetic.

**Found during the v0.6.4 run (2026-11-09 … 2026-11-10).** Outside the milestone's issues, or the
part of one that was left; each checked against the tracker (no existing issue). The release review
of 2026-11-10 classified every entry as safely deferred — an honest `unsupported`, a lower bound,
display text, a feature gap or developer tooling, none a wrong answer. It found one release-blocking
defect besides, fixed before the release: a journal `PRIORITY` written `03`, `+2` or `-1` was read
as a number and the priority handover made the answer differ (20444562, ADR-0988); the entry
"a journal `PRIORITY` outside 0–7 is accepted" was the same defect and is gone with it.

- A cgroup place's `processes` and `services` exits and a namespace place's `members` exit answer
  `unsupported`: `enter cgroup/<path>; look` — no provider joins them from that end (ADR-0971 names
  the forward direction only).
- The netlink targets (`address`, `route`, `neighbor`, `interface`) state no population, so an
  orientation read bounded below the collection counts what was read: `enter network; look` on a
  host with more routes than the orientation bound.
- A file whose owner uid has no account keeps `owner — available on request` after
  `follow owner --resolve`: nothing records that the account database was asked and named nobody
  (ADR-0973, *Consequences*).
- A user place's `files` exit reads `unsupported`, while the relation summary would call an
  expensive empty relation `available on request`; no provider enumerates a user's files.
- The journal adapter treats a legal journald entry without `PRIORITY` as an adapter defect
  (`Ono-Sendai-E0908`, exit 1), while `ono.log-record/1` documents `level` as "Null when the journal
  reported no priority". Found with #281; with a priority ceiling handed over the entry is left out
  instead (ADR-0980).
- `get journal` has no `--level` option; only `get log` has one.
- The shipped `ono --agent` announces no clock identity: `crates/ono-cli/src/main.rs` builds its
  `AgentConfig` without `with_clock(ono_remote::clock_identity(..))`, so `ono.link/1`'s `clock_id`,
  `clock_offset` and `clock_uncertainty` are null on every link (`link host x --transport local;
  get link | select clock_id`), although v0.5 §24.2 has the peer state it and the library tests
  cover it.
- `ono.log-record/1` contradicts itself: `level` is documented as "Null when the journal reported
  no priority" while `priority` is `required: true`, and an entry without `PRIORITY` is an E0908
  (the entry above). One of the two sentences is wrong.
- The command contract of `enter container` (`docs/contracts/commands/container.yaml`,
  `ono.container.enter`) names `provider_capability: container.exec`, although the command is a
  narrowing frame that executes nothing (ADR-0114, ADR-0968; #221 rejected the execution context).
  A listening agent therefore authorizes `enter container` as the execute action `container.exec`
  (`crates/ono-cli/src/main.rs`, `with_action_capability`) — the stricter direction, so no safety
  problem, but `help enter container` and `docs/reference/commands.md` name a capability the
  command does not use.
- The perf harness runs `ono` in the caller's real `XDG_*` environment
  (`xtask/src/perf.rs`, `sample`): a measurement reads the developer's configuration and may leave
  history there.
- A terminal that reports a size of 0×0 is taken at its word by the full-screen map: under
  `script --command ono out < fifo` the map draws about twenty columns by four rows and a search
  result is cut off, although `COLUMNS` and `LINES` are set; `stty rows 30 cols 100` typed into the
  session repairs it (cases 107 and 141 do that). `crates/ono-cli/src/spatial/interactive.rs:216`
  falls back to 80×24 only when the size cannot be read at all.

**Found during the maintenance prelude #301–#303 (2026-10-08 … 2026-10-16).** Outside those three
issues, so not fixed in them; each re-checked against the tracker (no existing issue):

- `bg %N` on a native job answers `resolve.target_not_found … there is no job %1`, although the job is listed. Found by the implementation agent.
- `tail file x --lines 5 | take 5` hangs on a two-line file: `follow` defaults to `true` (`docs/contracts/commands/file.yaml`), so the stream never ends — the hang is #283's case, the surprising default is not.
- `ono-process`'s `finish_unheard` (crates/ono-process/src/executor.rs) records a child the kernel no longer knows (ECHILD) as exit 0 — a status that is not known reads as success.
- Ctrl-Z does nothing to a native job under `fg`; Ctrl-C ends it. Job control for native jobs has no stop.
- A sealed opaque plan records no working directory: `plan --opaque rm a.o` in A, `cd B`, `apply` runs the program in B (foreground; a job runs it in the job's directory since ADR-0957).
- In the foreground, `remove file link/ --recursive` on a symlink to a directory empties the link's target and then reports "failed"; without `--recursive` on a symlink to a file it is refused (ENOTDIR).
- In the foreground, `install plugin ./pkg` records its source as the relative `path:./pkg` (a job records it absolute since ADR-0957), so a later reinstall from elsewhere resolves differently.
- `crates/ono-cli/tests/identity.rs::should_trace_a_user_to_its_processes_and_groups` needs fewer than ~255 root processes: `trace user root` fills its 256-node limit with processes before any group node. Reproduced 2026-10-08 while another project's 17-container stack ran (263 root processes), and again on 2026-11-24 on the v0.6.6 run's host (287 root processes); since `2f1c4380` the test announces a declared skip when the graph met its node limit, so on such a host it proves nothing. Same family as the `trace interface` entry below.
- `crates/ono-cli/tests/spatial_interactive.rs::should_repaint_a_focus_move_far_inside_the_frame_budget_when_the_map_is_open` failed once at load ~9 (other project's containers running); a wall-clock budget test, passed on a quiet host.
- A signal exit (SIGHUP, SIGTERM, non-interactive SIGINT) now ends the shell's jobs and recorded children (ADR-0959) but still skips the history flush, the audit write and the link hang-up, and a link's transport process (`--transport local` agent, `ssh`) is not ended by it. Before ADR-0959 the signal killed the shell outright, so nothing regressed; the cleanup is what is missing.

**Found during the v0.6.3 documentation pass (2026-10-16).** Checked with the release binary 0.6.3
and a build of `implementation` in a scratch `XDG_*` environment; neither is in the tracker:

- `to json` writes a record's extensions before its declared fields: `get process --tree | take 1 |
  to json` begins every record with `children`, then `pid`, `ppid`, … (0.6.3 and `cd125fd7` alike).
  The contract of `to` (`docs/contracts/commands/data.yaml`, its `note`) promises "a plain object of
  its fields (declared fields first, then the extensions a provider attached)". Either the serializer
  or the sentence is wrong; a script reading the first key sees an extension.
- A bare `cd /etc &` is no job: it runs in the foreground, moves the shell (`pwd` then prints `/etc`)
  and `jobs` lists nothing. ADR-0955's refusal fires only for a `cd` inside a backgrounded function
  or block; a backgrounded line whose only stage is `cd` (or `enter <dir>`) never reaches a job's
  evaluator. Reproduce: a script `cd /etc &` / `pwd` / `jobs`. Same on 0.6.3 and `cd125fd7`
  (ADR-0957–0959 do not touch it). Found by the Wiki agent in a PTY session, re-run here as a script.
- After `fn f() { sleep 2 }; f &`, a bare `fg` answers `Ono-Sendai-E0102 resolve.target_not_found
  there are no jobs` while `jobs` lists `[%1] running f`; `fg %1` works. Reproduce: a script
  `fn f() { sleep 2 }` / `f &` / `fg` / `jobs`. Same on 0.6.3 and `cd125fd7`. The current-job
  default of a bare `fg` finds no job here; the `bg %N` entry above may share the cause.
  Found by the Wiki agent, re-run here.
- The refusal of objects reaching a program, `Ono-Sendai-E0201 … produces objects, and the next stage
  is a program that reads bytes`, still says ``choose the representation: `… | to json | …` ``, also
  for a live stream (`watch process | cat`, `tail file x --follow | cat`), where `to json` never
  writes anything; ADR-0954 made `to jsonl` the answer there. The help is code, in four places:
  `crates/ono-cli/src/eval/native/{mod.rs:449,external.rs:189,foreground.rs:126}` and
  `crates/ono-command/src/impls/mutate.rs:550`. Same on 0.6.3 and `cd125fd7`.
- Two entries of the 2026-10-05 audit below are unchanged in the released 0.6.3 and are the ones the
  documentation now works around rather than repeats: `changes --since 3d` with the recorder off
  still prints nothing and exits 0 while `at -3d` refuses with E1302 (`docs/guides/temporal.md` now
  says so and points here), and the bootstrap catalog still pins the Kubernetes provider at `v0.2.0`
  (`docs/contracts/kuang/bootstrap-catalog.yaml:31`), which is why the README's `install plugin
  kubernetes` transcript still shows 0.2.0; the transcript changes with the pin.

**Filed on 2026-10-08.** The thirty problems the v0.6.3 run recorded here (2026-10-07) were
triaged against the tracker at `v0.6.3` = `b55ff186`, each re-checked: twenty-six went in as the
twenty-four issues #282–#305 (#293 and #297 carry two entries each), one was already #182, and three
needed no issue of their own — one was fixed in v0.6.3, one is contract behaviour whose consequence
is #283, and one was not a defect as recorded (its residue is evidence on #228). #282 also carries the
v0.6.2 run's `help | head -3` entry, which left the section below with it. Nothing of the v0.6.3 run is
on this board any more; the record of where each went:

- Remote refusal metadata lost on the wire → #182 (existing, evidence added) · unary minus on `null` → #284 ·
  `collapse` dropping a word value → #285 · `--print-peer-key` exiting 101 on a closed stdout → fixed in v0.6.3
  by 613b9054, no issue · per-crate `explains` check → #286 · collecting serializers and `from` on unbounded
  input → #283 (follow-up to #68) · native background jobs and `fg` → #301 · the editor's 2 s wait → not a
  defect as recorded: one bounded cursor-position query, paid once per session and only on terminals that
  never answer; evidence on #228 · `explain` `streaming no` beside `execution streaming` → #287 ·
  `from jsonl` → #288 · `help` producing no value → #289 · seven `enter <target>` commands → #290 (v0.6.4) ·
  `plan update package` → #291 (v0.6.6) · ADR-0813's `copy file … to …` → #292 (v0.6.6) · `join (get socket)`
  illustrations and the "Sixty-five" count → #293 · unused `materialize` helpers → #294 · conformance skipping
  `conditional` commands → #295 (v0.6.4) · global builds in `trace` and the spatial queries → #296 (v0.6.4) ·
  completion tests on shared cache and host packages (two entries) → #297 · stdout `println!` exits 101 → #282 ·
  `explain` passes after `&&`/`||` → #298 · 52 `may_be_empty` examples → #299 · a job's relative paths and a
  later `cd` → #302 · live-view failures held unbounded → #305 · `tail file` following by default → contract
  behaviour (`follow: default true`); its hang is #283's case, no issue · a job child ignoring SIGTERM on exit →
  #303 · `change_gates.rs` and docker units → #300 (v0.6.6) · a job's own plugin instance → #304 (v0.6.5).

**Found during the v0.6.2 run (2026-09-24).** Outside the milestone, so not fixed in it (v0.6.1 §24):

- `cargo test -p ono-cli --test plugins` fails 19/26 unless `kuang-example-plugin` and `kuang-compile` are already in target/debug (`cargo build -p ono-kuang-sdk`); the gate builds `--workspace --bins` first, a narrow run does not know it. Found 2026-09-24.
- Possible ETXTBSY in the product: `crates/ono-cli/src/kuang_host.rs:2630` copies plugin files with `std::fs::copy` inside a multi-threaded ono that may later exec them (ADR-0891's mechanism). Not reproduced. Found 2026-09-24.
- Journal follower may survive Ctrl-C under load: one `/bin/sh …/journalctl --output=json --no-pager --follow` shim outlived an adapters.rs run at load ~40; not reproduced in 55 runs with the new death assertion (#162). Hypothesis: the stream is not always dropped before the session ends. Found 2026-09-24.
- Stale processes in a session's maps: within one `ono` run, later maps keep an ended and reaped process with its old state and freshness `polled`. Reproduce: child `sleep 2` of the caller; `enter <caller pid>`; `map --json --all --type Process`; `sleep 4`; `map --json --all`; `sleep 3`; `map --json --all` — the dead pid in all three. Found by the determinism agent 2026-09-24.
- `get socket | take 1` does not stream its first row: it costs what `get socket | count` costs (35–38 ms of case 152's 50 ms budget in the container). Found 2026-09-24.
- Profile L live map spends most of its 5.7 s CPU projecting every socket (`Projection::project_as`, `ProviderBridge::absorb`) — v0.4 §34.4 incremental-neighbourhood work. Found 2026-09-24.
- `xtask perf --compare` can never report a row as held: it compares with `Tolerance::Absolute`, which ADR-0489 reads as "the baseline figure itself", so the same binary measured again minutes after `--write-baseline`, on the same quiet machine (load 2.2), read `perf: 0 held, 8 regressed` on noise of 0.2–2 % (`spatial.look` cold first 20.99 → 21.45 ms, `completion.first_candidate` 8.61 → 8.64 ms, peak RSS +0.2 %). v0.4.1 §32.4's "stable absolute targets" plausibly means the §34 budgets, not the baseline's figures. What closes it: an ADR that gives release qualification a tolerance the reference machine's own run-to-run spread fits in (measured, per metric), or that compares against the §34 targets. The baseline itself was re-measured for 0.6.2 (ADR-0926). Found 2026-09-24.
- `trace interface` orders an interface's bound sockets by inode ascending (`crates/ono-graph/src/kernel/network.rs` ~269), so on a busy host the newest sockets — usually the ones a user just opened — are the ones the 256-node limit leaves out, and the truncation record names only counts. `network.rs::should_include_the_listening_socket_when_tracing_its_interface` therefore skips on such hosts (declared, reported by `skip-check` since ADR-0885). Ranking listeners or recency first, or listing the unexpanded objects, would close it. Found 2026-09-24.
- The PTY completion tests with a 150 ms budget (`completion.rs::should_offer_this_machines_users_when_completing_a_user_selector`) fail when the whole core suite runs in parallel at load ~35 on 8 cores and pass alone — beyond the load the gate is trusted at (ADR-0881/0883), recorded so the next failure there is recognised. Found 2026-09-24.
- Case 077 (`077-adapters-systemd-streams.case`) missed `streamed=early` once in CI (run 36048615701, first attempt, group `core`, 2026-09-24): `journalctl -n 2 | take 1` returned after the shim's 5 s sleep (`elapsed=5`) instead of at the first record, although the product in that image was identical to the run before, where it passed. The case had passed in the 20 CI runs before; the re-run passed; locally 15/15 quiet and 15/15 at load 16. `run_streamed_segment` (`crates/ono-cli/src/eval/native/external.rs`) tells the child's group to stop when the reader is still running after the consumer ended; which of "the first record arrived late" and "the stop did not end the child" happened is not known. What closes it: capture the case's timing of first record and child exit when it recurs (the case prints only the total). Found 2026-09-24.

**Found during the documentation audit (2026-10-05).** Product behaviour the README, `docs/` and
the Wiki were checked against with the release binary of `57de4ff6`:

- `changes --since 3d` with the recorder off (store `none — session only`) prints nothing and exits 0, so an interval nobody recorded reads as "nothing changed" (unchanged at v0.6.6: ADR-1065 reports refusals, and `changes` has no coverage-based `not_recorded` refusal). `docs/guides/temporal.md` ("The answer is bounded by retention") promises `temporal.not_recorded` there, and `at -3d` in the same session does refuse with E1302; with the recorder started, `changes --since 3d` refuses too. Case 244 covers only `at`. Found 2026-10-05.
- `sort < file` and `exec:sort < file` both fail `E0001 a stage whose arguments are expressions cannot be redirected (line 1, column 11)`, while `cat < file`, `exec:cat < file`, `exec:sort file` and `cat file | sort` work: a redirect after `sort` is parsed in expression mode, with or without the `exec:` prefix. The Wiki's Running-Unix-Programs page showed the form as working. Found 2026-10-05.
- `link host loop --transport local; get link | to json` lists `job`, `link`, `host`, `host-key`, `client-key`, `package` and `package-source` twice in `targets`. Found 2026-10-05.
- `explain leave` resolves `leave` as "not a native command" with `input bytes` and the note "`leave` has no target ``", although `leave` runs as the native `ono.context.leave`. Found 2026-10-05.
- `ono --help` does not list `--agent`, which the README's quick start and `docs/reference/remote-trust.md` use. Found 2026-10-05.
- `scripts/package.sh` builds packages in `rust:1.94-slim-bookworm` (`BUILD_IMAGE`, and the comment calling it the acceptance image's base) while `rust-toolchain.toml` and `docker/Dockerfile` are on 1.95 since ADR-0928. Found 2026-10-05.
- `docs/contracts/kuang/bootstrap-catalog.yaml` pins the Kubernetes provider at `v0.2.0`; the provider has released up to `v0.2.3` (2026-09-08), whose packages the README's system-package example installs. Found 2026-10-05.

**Found while bringing the Wiki to 0.6.2 (2026-10-05).** Reproduced by the agents that rewrote the pages, with the release binary of `57de4ff6` in a scratch `XDG_*` environment; each is named on the Wiki's What-Is-Not-Built-Yet page:

- Recovering a `remove file` plan on scratch files (`plan remove file <f>`, `apply`, `recover`) asks for `--accept-newer-state-loss` and lists the removed file itself as state that would be discarded (E1809). Found 2026-10-05.
- `resume plan <id> --confirm` on a sealed revision that was never applied executed it, as `apply` would. Whether `resume` is meant to start an unapplied plan is undecided. Found 2026-10-05.
- `why event @e…` answered once, and later refused the same reference on the same store with E1302 ("no source was asked"). Found 2026-10-05.
- `timeline --since 5m` draws one gap two or three times, shows `evidence: ono, ono`, and `timeline service <name>` does not filter by subject. A second `start recorder` returns no E1314. `get recorder` truncates the store path (`…/ledge`). Found 2026-10-05.
- `get config --profile` ignores a `change.profile` set in the session. A configuration parse error prints `Ono-Sendai-E0001 expected …` without the error name. Found 2026-10-05.
- `resolve command raw` and `resolve command adapt` answer E0101, though both are commands. Found 2026-10-05.
- `find plugin --source local` finds nothing in `ONO_PLUGIN_SOURCES`, and `path:~/…` is not expanded. Found 2026-10-05.
- Adapters: `ip -4 route` / `ip -4 address` are rewritten to `ip -j route show -4`, which `ip` refuses (`raw ip -4 route` works); the `git log` adapter starts every hash after the first with `\u{a}`; E0911's help after `raw df -h | take 3` suggests `raw raw df -h` and `get command <tool>`, which returns no rows. Found 2026-10-05.
- `trace connection --remote <ip>` with no matching connection refuses with "no connection answers to ``", an empty name. Found 2026-10-05.

**Filed on 2026-09-15.** Every problem this section held went to the tracker as #137–#224, in nine
milestones cut by subsystem — the subsystem whose code a fix changes: *Shell language, pipelines
and completion*, *Command contracts, errors and diagnostics*, *Providers, adapters and process
execution*, *Spatial navigation and the map*, *Temporal ledger and change planning*, *Remote links
and trust*, *KUANG/11 plugins and contributed providers*, *Test suite and acceptance harness* and
*CI, packaging and release tooling*. The two notes below are not problems and were not filed.

**`Interest::wants` scans the relation table once per provider per observation (2026-09-02).**
Thirty-odd rows, once per `look` — negligible today, indexable if the table grows. ADR-0495.
**Exit test:** none needed until the table does grow; recorded so the next reader knows it was seen.

**The gate now needs `cargo-deny@0.20.2` installed (2026-09-02).** `scripts/gate.sh` runs
`cargo deny --locked --all-features check` and exits 127 with the install command when the tool is
absent, the same shape `cargo-deb` already uses (ADR-0121). Any machine that runs the gate needs
`cargo install --locked cargo-deny@0.20.2`. This is a note rather than a defect; it is here so the
next person to meet exit code 127 finds the reason.

---

## Accepted risks (security review, 2026-08-26, ADR-0015 checklist)

The defects the adversarial and security reviews of 2026-08-26 found — R1–R8 and F1–F13 — are
fixed, F12 by `8ed200b2` (issue #18); the record is in *History*. What the security review
accepted rather than fixed stays here, with the reason, so the decision is not re-made by
accident:

- **F14** — bidirectional and other format characters pass the sanitiser, because
  `char::is_control()` covers only the `Cc` category. Trojan-Source display spoofing of a
  filename. Proposed as an extension of T1.
- **F15** — an empty `PATH` element resolves to the working directory. Deliberate, matches every
  other shell, and `explain` prints the absolute path it reached.
- **F16** — the history rewrite (`history.jsonl.new`, `crates/ono-history/src/store.rs`) is
  predictable and opened without `O_EXCL`. F7 is fixed and the history directory is created
  `0700`. **Closed for the trust store** by ADR-1041 (#195, v0.6.6): its temporary is created
  `O_EXCL` with mode `0600` under the store directory's lock, and a link planted at its name is
  unlinked rather than followed. What no writer can close stays accepted: an account that can
  write the configuration directory can replace a store itself.
- **F17** — a residual TOCTOU window remains between confirming a process's identity and
  signalling it. `pidfd_open`/`pidfd_send_signal` would close it; T13 claims only "re-read before
  signalling", which the code does.
- **F18** — `O_NOFOLLOW` does not stop `openat` descending into a bind mount;
  `openat2(RESOLVE_NO_XDEV)` would. T14 claims only that the walk cannot leave the tree *by name*,
  which holds.
- **F19** — `is_executable_file` tests `mode & 0o111` rather than `access(X_OK)`.
- **F20** — `FdPlan::normalise` opens `/dev/null` in a loop up to the target descriptor, so
  `9999>file` costs ten thousand opens. Self-inflicted.
- **YAML bidi** (F1-SEC S2, 2026-11-30) — `to yaml` writes a bidi override or another format
  character as it is: YAML's escapes exist only in double-quoted scalars and the emitter chooses
  the style. C1 and DEL are escaped by the emitter; `to json` escapes all of them (ADR-1168).

### What the security review attacked and could not defeat (as of 2026-08-26)

Worth keeping, because a mitigation that survived a real attempt is the most useful line in a
security review — and because re-testing these later costs nothing if they are written down:

- **T1/T9 at the render boundary.** `Theme::paint` sanitises *before* choosing colour, so a pipe
  and a file are covered as well as a terminal; `View::Raw` re-sanitises; every cell, tree node
  and key goes through it; no setting disables it. `\n` (F4) was the only hole found.
- **T4, poisoned completion.** Candidates are filenames, never executed, and painted before
  display.
- **T7, decoder bombs.** JSON and YAML nesting refused past their depth limits at 200 and beyond;
  a 3^N YAML alias fan-out refused at N=8; the netlink decoders check every length against the
  remaining slice and advance by at least one aligned header per step. No overflow, no unbounded
  allocation, no non-terminating input found.
- **T13, identity completeness.** No path reaches a signal with a bare pid: every target carries
  `(pid, started)` from a record or from `providers.resolve()`, and a mismatch refuses.
- **T14, symlink swap.** Each directory is opened once relative to its parent's held descriptor
  with `O_NOFOLLOW`, and no path is ever re-resolved. Could not escape the tree by name.
- **T5/T6, refusal semantics.** A changed key is `remote.host_key_changed` carrying both
  fingerprints, with no continue-anyway; re-trusting is a separate deliberate act.
- **ADR-0019, no word splitting.** `has_pattern` is computed from the *source* characters, so a
  `*` arriving inside a variable's value cannot glob.
- **Environment propagation.** A child gets the session environment and nothing internal.
- **ADR-0007's `unsafe` audit.** Seven blocks, all in `ono-process`. The `pre_exec` path calls only
  `dup2`, `setsid`, `ioctl(TIOCSCTTY)` and `signal`; the one non-libc call,
  `io::Error::last_os_error()`, builds a non-allocating representation. No `format!`, no lock, no
  Rust I/O, no panicking index. No signal-mask inheritance across `exec` and no descriptor leak.

---

## Deferred / blocked

Work blocked on something outside this repository, and every `#[ignore]`d test: `cargo xtask
spec-check`'s unfinished-work scan refuses an `#[ignore]`d test that no entry here names, and
`cargo xtask state-check` refuses an entry that names no ADR. Work that is merely unfinished is an
issue.

- **The local rebuild comparison packages one binary twice.** ADR-0527. A second release *compile*
  needs a second target directory this machine cannot afford, so `rebuild-check.sh` locally proves
  the packaging layer is deterministic and not the compiler. In the release workflow the two builds
  are **two runners** per architecture, so there the binary is compiled twice and the comparison
  covers the whole chain — same script, both places. **Exit test:** a machine with the disk runs
  `rebuild-check.sh` over two independent compiles.
- **The Deck's sustained-use dogfooding (v0.8 §44.10, §45.25).** ADR-1467: deferred by the owner
  to the infrastructure rollout after v0.10.0. v0.8.0 rests on the agents' record and the owner's
  short evaluation (`docs/dogfood/v0.8-2026-12-05.md`). **Exit test:** a dated record of sustained
  real use answering every §44.10 question (#253).
- **v0.9's reassessment, the part only people can answer (v0.9 §46.2).** The technical
  reassessment is `docs/dogfood/v0.9-2026-12-06.md`: every §46.2 question answered as far as the
  run's evidence goes, each marked measured, observed by agents, or waiting for people. ADR-1482:
  the owner deferred the human part to the rollout after v0.10.0, with v0.8's (ADR-1467); no further
  Deck-oriented release is approved before it. **Exit test** (#346): a dated record of sustained use
  answering the questions marked waiting for people.

---

## History

The session records, the phase checklists of spec §37, the done log, the 2026-08-29 triage and the
2026-08-26 reviews left this board on 2026-09-13. Every item they still presented as open was
checked against the tree and the tracker first, and either found closed or carried into *Found,
not yet filed*, and from there filed as issues on 2026-09-15. They remain readable in full:

```bash
git show 6485904d:docs/STATE.md    # the board as it stood before the cleanup
```

What they recorded lives on in the commits and ADRs they cite, in `docs/releases/` and
`docs/runs/`, in the milestones and closed issues, in `docs/ACCEPTANCE.md`, and, for the order the
shell was built in, in [`HISTORY.md`](../HISTORY.md).
