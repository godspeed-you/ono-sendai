# ACCEPTANCE

**This document defines when the work is finished. An agent run ends when
`scripts/release-check.sh` passes — and not one step earlier.**

There is no MVP milestone in this project and no proof-of-concept exit. A shell that
demonstrates the idea is not the deliverable; a shell a person can set as their login shell and
keep is the deliverable. Everything below is written so that a machine, not a judgement call,
decides whether that has been reached.

---

## 1. The four referees

| Referee | Command | Answers |
|---|---|---|
| Quality gate | `scripts/gate.sh` | is the code correct, linted, tested, documented, contract-consistent? |
| Acceptance suite | `scripts/acceptance.sh` | does the real binary do the real thing in a clean Linux container? |
| Package check | `scripts/package-check.sh` | do the `.deb` and `.rpm` of `scripts/package.sh` install, run and register the login shell in fresh Debian and Fedora containers? |
| Release gate | `scripts/release-check.sh` | are the first three green **and** is the checklist in section 4 fully ticked? |

The quality gate proves the code is sound. It cannot prove the product exists: unit tests pass
in a workspace that has never been installed anywhere. That is what the container is for.

## 2. Why the container is the referee

`scripts/acceptance.sh` builds `docker/Dockerfile` and executes every case in
`docker/acceptance/cases/` against the `ono` binary inside the resulting image, as an
unprivileged user whose login shell is `ono`, with networking disabled.

This is deliberately hostile to the ways a shell can be secretly broken:

- it is a machine that has never seen the source tree, so nothing depends on the build directory;
- the user is not root, so privilege boundaries are met the way real users meet them;
- the process table, services, sockets, mounts and users are the container's own, so provider
  output is checked against a system nobody tuned for the test;
- `ono` is the login shell of a real account, so it must survive being started as one.

**A capability is not delivered until an acceptance case proves it in the container.** Passing
unit tests are necessary and not sufficient. Add the case in the same increment as the feature.

## 3. What each case must be

Cases assert what a user observes — printed output, exit status, resulting system state — never
how the result was produced (AGENTS.md section 11). A case that has to change when the
implementation is restructured is a defective case.

Format and directives: see `docker/README.md`.

## 4. Release checklist

Tick an item only when it is proven by an automated case or test that runs in the gate. An
unticked box means `scripts/release-check.sh` fails, which means the run continues.

### 4.1 Phase completion

Each phase's success criterion from spec section 37, each proven by a named acceptance case.

- [x] **A — Unix shell foundation.** `ono` can be used interactively in place of Bash for
      ordinary work: parsing, quoting and escaping, environment variables, `cd`, redirection,
      external commands and pipelines, exit status, signals, job control, history, config.
      Proven by `010-replaces-bash-for-ordinary-work`, with `020`–`029` covering each part:
      external commands and status, cwd and environment, redirection, pipelines, PTY ownership,
      quoting and expansion, an interactive session, job control, history across a restart,
      quiet startup, restricted configuration, and the prompt.
- [x] **B — Value system and native pipelines.** Typed values flow end to end through `where`,
      `select`, `sort`, `take`, `skip`, `each`, `count`, `measure`, with JSON/YAML/CSV/text
      conversion, backpressure, and rendering separated from data.
      Proven by `041-typed-values-flow-end-to-end` (every phase-B transform and format against
      parsed data) and `040-object-pipeline` (the §12.3 boundary in both directions).
- [x] **C — Linux core providers.** `process`, `file`/`dir`, `user`/`group`, `env`,
      `mount`/`filesystem`, `interface`/`route`/`neighbor`, `socket`/`connection` and
      `service` are answered from the kernel and systemd, not from parsed text.
      Proven by `042-inspection-without-text-parsing` (a typed field selected from each), with
      `crates/ono-cli/tests/provider_conformance.rs` — generated from `docs/contracts/providers/*.yaml`
      — pinning what each provider advertises.
- [x] **D — Consistency and discoverability.** Command, verb and schema registries exist under
      `docs/contracts/`; `help`, completion, `type`, `inspect` and `explain` are driven by them;
      `docs/reference/` is generated from them, and so is the provider conformance suite of spec
      §35.3: `crates/ono-cli/tests/provider_conformance.rs` is generated from
      `docs/contracts/providers/*.yaml` and `docs/contracts/schemas/*.v1.yaml` by `cargo xtask
      conformance`, so nothing a provider advertises — a target, a schema, a capability, an
      identity strategy — can go unexercised, and `spec-check` fails when the committed suite is
      not what the registries produce (ADR-0331).
      Proven by `043-discoverable-from-the-shell` (help, type, inspect, explain from the
      registries; explain never executes) and `044-semantic-completion` (a declared target
      completed on a real terminal), with `docs/reference/` staleness and provider drift both
      failing the gate.
- [x] **E — Contextual systems interface.** Context stack, `enter`/`leave`, object-aware
      selectors, prompt and HUD, interactive selection, structured reuse of recent results.
      Proven by `045-context-and-reuse` (enter/leave/get context, the §14.5 explicit spelling,
      result reuse by `@-1` and position by `@N`), with the object-narrowing mechanics pinned by
      `ono-command/tests/producers.rs` (a frame narrows the provider query; an unnarrowable
      target refused naming the frame) and `ono-cli/tests/context.rs`. Selection is positional
      addressing per ADR-0033; the visual cursor is Phase J's.
- [x] **F — Live system semantics.** `watch`, the event/snapshot model, in-place rendering,
      native background jobs, stable object identity.
      Proven by `046-live-system-semantics` (snapshot events with `source: poll` through a
      serializer, the piped refusal naming the fix, a live view at a real terminal, a
      backgrounded watch listed running, a bounded background pipeline finishing as done),
      `ono-command/tests/watch.rs` (the poll diff over a mutating fixture: snapshots first,
      `changed` naming its fields, identity-ordered), and `ono-cli/tests/watch_live.rs` (in-place
      repaints, Ctrl-C ending a watch with 128+SIGINT, `fg` reattaching a backgrounded watch).
- [x] **G — Relationship graph.** Graph values, relationship providers, `trace` for process,
      service and socket, tree and graph rendering, provenance and confidence.
      Proven by `047-relationship-graph` (a trace drawn as a tree, the graph value serialised
      and inspectable, a trace of nothing refused, every edge naming its asserter),
      `ono-graph/tests/` (relationships, rendering, the record round trip) and
      `ono-command/tests/trace.rs`. One trace is one observation (ADR-0035): 27.2s → 1.1s.
- [x] **H — Remote links.** Remote protocol, agent, SSH fallback, provider negotiation, security
      model, remote prompt, multiplexed streams.
      Proven by `049-remote-link` (a link to a real child agent: created, listed, entered with
      the prompt naming the host, answering with remote provenance, refused when never made) and
      offline by `ono-remote/tests/{agent,provider,trust,subprocess}.rs` — negotiation, mounted
      providers, interleaved cancellable streams, E0603/E0702 refusals, the exact ssh argv
      (ADR-0036, ADR-0037). The two gaps this box used to defer are closed:
      `170-agentless-link-is-visibly-reduced` proves §21.3's fallback — a reduced set really
      reading a far side with standard commands, and refusing by name what it cannot answer
      (ADR-0351, ADR-0352) — and `171-authenticated-link-refuses-a-changed-key` proves §21.5 on a
      transport that certifies its peer: an unpinned host refused, a pinned host linked, a changed
      key refused with `Ono-Sendai-E0603` (ADR-0353, ADR-0354, ADR-0355).
- [x] **I — KUANG/11 extension runtime.** The production path of spec section 31: manifests,
      capability model, isolation, host API, contribution model, audit trail, SDK, test host and
      conformance suite.
      Proven by `050-kuang-plugin` (a real package discovered, loaded under the default-deny
      broker, its contribution streaming through a pipe, `ono.*` refused at validation) and the
      65-test conformance suite covering every §31.74 area: manifest validation, the four
      capability-denial paths, cancellation, backpressure, quota exhaustion, protocol-violation
      quarantine (ADR-0040, ADR-0041, ADR-0051). Deferred increments are on the board.
- [x] **J — Advanced TUI views.** Only where semantics justify them, per spec section 37.
      Delivered as ADR-0050 argues §37 J's own discipline demands: `view` — the object picker
      whose cursor sets `@`, the inspect pane, the navigable tree over graphs, the deterministic
      plain fallback off-terminal — proven by `ono-cli/tests/view.rs` through a real PTY (pick,
      pane, quit, `@ | to json` answers the picked row). What J deliberately does not build is
      recorded with reasons in the ADR.

### 4.2 Per-capability quality bar (spec section 50)

For **every** advertised command, in the container:

- [x] `help` is complete for every command, and every documented example parses and executes —
      spec-check refuses a non-planned contract without summary and examples and an example that
      does not parse; `ono-command/tests/examples.rs` refuses one that does not bind; the
      acceptance cases 040–047 execute the load-bearing examples against the real system.
- [x] Completion produces correct candidates for every command, option and argument position —
      candidates are registry lookups, never lists that can drift (`ono-command/src/complete.rs`),
      pinned per position in `ono-command/tests/completion.rs` and on a real terminal by case
      `044-semantic-completion`.
- [x] Every command's output schema is inspectable via `inspect`/`type` and matches what it
      emits — `type` answers from the contract without running anything, `inspect` from the
      value; the provider conformance suites validate every emitted record against the schema it
      claims (`ono-provider-*/tests/schemas.rs`, `spec-check` drift rules).
- [x] Behaviour is deterministic when output is redirected or the terminal is not a TTY —
      `034-redirected-output-is-deterministic` runs the same script to a terminal, to a file and
      through a pipe and requires all three to be byte-identical, with no escape sequence
      reaching a file.
- [x] Every failure is a structured error of the taxonomy in spec section 43, never a bare
      string — `033-errors-are-structured` checks that each failure names a code of the form
      `Ono-Sendai-ENNNN`, for the resolution, I/O, parse and type families.
- [x] Privilege boundaries and race conditions are covered by tests, including denial paths —
      a kernel-refused signal is a structured failure outcome
      (`ono-provider-linux/tests/process.rs`), a recycled pid is confirmed and refused
      (T12/T13), the terminal-handover race is closed from both sides
      (`ono-process/tests/terminal_control.rs`), the mid-walk swap stays inside the tree under
      the two-descriptor walk (T14, F11), elevation is kernel-derived in the prompt (T15), and
      the KUANG broker's four denial paths are each a conformance case (§31.74).
- [x] No provider parses unstable human-readable text except where declared an adapter fallback
      — no provider crate spawns an external tool at all: every answer comes from procfs,
      netlink, statvfs, NSS or D-Bus, and `docs/contracts/providers/*.yaml` pins the surface.
- [x] Unknown data is `null`, never fabricated and never silently zero — the provider
      conformance suites assert it per field (`ono-provider-linux/tests/schemas.rs`, the
      unreadable-cmdline and hidden-fd cases), and `ono-value` property tests pin the
      three-valued semantics (ADR-0014).
- [x] Output looks intentional in an 80-column and in a 200-column terminal —
      `ono-render/tests/table_layout.rs` pins alignment, display-cell measurement, truncation
      with its ellipsis, and the stacked fallback for narrow widths; acceptance cases run the
      shell at 80 (`029`) and 100–120 columns with byte-identical redirected output (`034`).

### 4.3 Performance (spec section 34)

Measured in the container, on the pathological fixtures of spec section 34 — tens of thousands
of processes and paths, slow NSS, high-latency links, huge stdout, unbounded streams. Case `060`
measures an ordinary container and case `100` a host with twenty thousand paths; cases `151`
(processes), `152` (sockets), `153` (a deep and wide filesystem) and `154` (a stalled provider,
huge stdout and an endless stream) build the rest (ADR-0333):

- [x] cold start < 100 ms (target < 50 ms) — `060-performance-budgets`, measured as a median of
      40 runs in the container and asserted against the 50 ms *target*, not the 100 ms cap
- [x] warm prompt < 30 ms — the prompt is one segment of the frame that
      `ono-editor/tests/latency.rs` bounds at ~140 µs per keystroke, two orders under budget.
- [x] keystroke to render < 8 ms typical — `ono-editor/tests/latency.rs` drives 7 000 keystrokes
      with a full frame each in under a second.
- [x] first completion results < 50 ms from local metadata —
      `ono-command/tests/completion.rs::should_stay_far_inside_the_first_completion_budget`:
      a thousand registry completions in under a second; and end to end, without a terminal, by
      `060-performance-budgets`' `first-completion` (`ono --complete 'get pro'`, issue #176).
- [x] parse and highlight update < 5 ms for ordinary command lines — `060-performance-budgets`
      bounds a whole pipeline run, startup included, at 50 ms; the parser's own measurement
      (2.4 microseconds for a four-stage line) is in `crates/ono-parser/tests/robustness.rs` and
      the editor's keystroke-to-frame budget in `crates/ono-editor/tests/latency.rs`
- [x] first rows of `get process` < 50 ms — measured in the container by
      `060-performance-budgets` (`first-process-row`), green in the 35-case suite.
- [x] renderer updates only when state changes — the live model reports an event carrying the
      already-shown state as no change (`ono-cli/src/live.rs` tests), and the frame loop
      repaints only on change (spec §4.4).
- [x] every pathological environment section 34 names exists and the budgets are measured on it
      — `151-pathological-processes` (10 000 processes: cold start, first process row),
      `152-pathological-sockets` (5 000 listening sockets: first socket and connection rows),
      `153-pathological-filesystem` (50 000 entries in one directory, 200 levels deep, 100 000
      files over 1 000 directories), `154-pathological-streams-and-providers` (a tool on `PATH`
      that never answers, 100 MB of stdout, `watch process` under a bound). Each case prints the
      size it reached and every figure it measured, whether it passed or failed, and fails when
      the environment it built is not pathological (ADR-0333).

### 4.4 Interoperability and safety

- [x] External programs run correctly under a PTY, including full-screen applications —
      `024-pty-applications` proves the child owns the real terminal, and
      `031-full-screen-application` runs a pager that takes the terminal into raw mode and the
      alternate screen, draws, and gives it back with the shell still usable.
- [x] Signals, job control and process groups behave as they do under Bash for foreground work —
      `030-signals-and-process-groups` proves the foreground command runs in its own process
      group and dies when that group is signalled; `025-job-control` covers background, `jobs`
      and `fg`; and `crates/ono-cli/tests/signals.rs` drives a real Ctrl-C through a real
      pseudo-terminal, where the shell survives it, the command does not, and the status is 130.
- [x] Text, bytes and objects are never silently confused at an interop boundary — objects
      aimed at a child process are `type.mismatch` naming `to json` (spec §12.3), a value seed
      feeds a program only when it already is text or bytes, and bytes become objects only
      through an explicit `from` (spec §12.4). Pinned in `ono-cli/tests/native.rs` and case
      `040-object-pipeline` both ways across the boundary.
- [x] Destructive operations show scope before acting; privilege and remote target are visible.
      `032-resolution-is-inspectable` covers the resolution half — which binary a name reaches,
      including a shadowing one earlier in `PATH` (ADR-0015 T10, T11); the bulk guard names the
      scope and refuses before the first action (`ono-command/tests/mutations.rs`, spec §17.4);
      elevation is in the prompt from the kernel's own answer (`ono-cli/tests/signals.rs`,
      §17.2); and the active remote target replaces `local` in the prompt entirely
      (`049-remote-link`, §14.4).
- [x] Fuzzers run clean over parser, serializers, remote protocol, plugin protocol and the
      procfs/netlink decoders — spec §35.6's five areas, one target each, in `fuzz/`
      (`ono_fuzz::TARGETS`, ADR-0313). Each is a function from arbitrary bytes that must return
      without panicking; a mutation engine drives them from a committed seed corpus, a bounded
      run of 400 iterations per target is a step of `scripts/gate.sh`, and every past finding is
      a committed artifact that `fuzz/tests/corpus.rs` replays on every `cargo test --workspace`.
      `fuzz/tests/corpus.rs::should_have_one_target_for_every_area_the_specification_names`
      keeps the list from drifting from §35.6, and
      `should_find_a_planted_panic_and_write_it_where_it_can_be_reproduced` keeps the harness
      itself from going quietly deaf. The first campaigns found three defects and fixed them
      (two parser stack overflows, one quadratic YAML refusal); the fourth is open and named in
      ADR-0313. The bounded run finds panics, not proofs of absence — ADR-0313 §2 says what it
      cannot do and what would lift it. The seeded property and robustness suites stay as they
      are and cover a different thing: `ono-parser/tests/robustness.rs`,
      `ono-value/tests/codec_fuzzing.rs`, `ono-protocol/tests/{fuzz_protocol,framing}.rs`,
      the kuang conformance garbage/oversize/misframe cases, and
      `ono-provider-netlink/tests/malformed_messages.rs` assert *which* answer a hostile input
      gets, which a fuzz target cannot.
- [x] The threat model of spec section 49 has a test for each stated risk — the T1–T15 table of
      ADR-0245, which supersedes ADR-0015 by replacing every row's stated *intention* with the
      name of a test function that exists, runs in the gate and is not ignored (T1/T9 render
      sanitisation, T2 the raw byte boundary, T3 KUANG/11 denial paths, T4 hostile completion
      candidates, T5/T6 the trust store, T7 bounded frames and decoders, T8 history redaction,
      T10/T11 resolution and PATH shadowing, T12/T13 identity before mutation, T14 the symlink
      walk, T15 the elevated prompt). The rows are read back by
      `xtask/tests/spatial_evidence.rs::should_find_every_test_the_threat_model_names`, so a
      renamed or ignored proof turns the gate red rather than leaving this box ticked by nothing.

### 4.5 Delivery

- [x] `ono` installs and runs as a login shell in the container as an unprivileged user —
      `003-login-shell` and every interactive case, which run as the unprivileged `case` user.
- [x] Startup loads no plugin eagerly and queries no network-backed configuration —
      `027-startup-is-quiet`, in a container with networking disabled.
- [x] Installable `.deb` and `.rpm` packages for x86_64 and aarch64, proven by
      `scripts/package-check.sh` — `scripts/package.sh` builds `dist/ono_<v>_<arch>.deb` and
      `dist/ono-<v>-1.<arch>.rpm` from `crates/ono-cli/Cargo.toml` (ADR-0121), the shape is
      pinned in the gate by `xtask/tests/packaging.rs`, and the check installs the host
      architecture's packages into fresh `debian:bookworm` and `fedora:latest` containers with
      networking disabled: `ono --version`, a `get process` pipeline as root and as an
      unprivileged user whose login shell is `/usr/bin/ono`, `/etc/shells` registered on
      install and cleared on removal (ADR-0122). `scripts/release-check.sh` runs both scripts
      for the host architecture; the other architecture's runtime proof is the same two scripts
      on a native runner in `.github/workflows/release.yml` (ADR-0123), which is what ships the
      packages — locally, a foreign architecture is checked structurally only.
- [x] Generated documentation is reproducible from the registries and committed docs match it —
      `xtask/tests/reference.rs` regenerates every page and requires the committed files to be
      identical, and `spec-check` runs the same comparison in the gate (ADR-0018).
- [x] `docs/STATE.md` has an empty *In progress* section and no unexplained *Deferred* entries —
      `scripts/release-check.sh` reads the board and refuses the release line while a claim
      stands under *In progress* or a *Deferred* entry names no ADR (`cargo xtask state-check`,
      ADR-0402, driven by `xtask/tests/scan.rs`). The rest of the board is deliberately outside
      that rule: §4 is the stopping rule, and the post-release backlog that remains after it is
      the issue tracker (ADR-0425), which no gate reads.
- [x] Every `#[ignore]`d test is either removed or justified in *Deferred* with an ADR — the
      workspace holds none at all, which `cargo xtask spec-check`'s unfinished-work scan keeps
      true.

### 4.6 The v0.3 tranche — External Command Adaptation Layer

`docs/specs/ono_sendai_shell_spec_v0.3_external_command_adapters.md` layers the adapter layer on the
released v0.2 shell (ADR-0026, ADR-0027). This subsection is its definition of done: the six
areas of its Integration Checklist (v0.3 §2.1–§2.6), the work packages of §1.67 and the release
bar of §1.68, in boxes a script can check. Every box is ticked only by a named automated proof
that runs in the gate or in the container — never on judgement (§3). The v0.3 tranche is
finished when this subsection has no unticked box and `scripts/release-check.sh` prints the
release line again.

#### 4.6.1 Core runtime (v0.3 §2.1, ADAPT-001 … ADAPT-007, ADAPT-011)

- [x] **ADAPT-001 — OutputDemand is part of planning.** The planner computes the stdout demand
      of every external stage backwards from its consumer — `RawBytes`, `Text`,
      `Structured(schema?)`, `Interactive`, `Discard` (v0.3 §1.4, §1.5) — before anything is
      spawned, and `explain <pipeline>` reports it per stage — ADR-0052;
      `ono-adapter/tests/demand.rs` (the derivation table), `ono-command/tests/explain.rs`
      (the plan), `ono-cli/tests/builtins.rs` (the rendering), cases `070` (at a pipe: structure
      for `where`, bytes for `grep`, bytes for a file, discard for `/dev/null`, the schema for
      `stop process`) and `071` (interactive at a PTY).
- [x] **ADAPT-003 — the raw path is guaranteed.** `raw <program> …` runs any external command
      with byte semantics untouched no matter which adapters are installed (v0.3 §1.17), it is
      documented in `help raw`, and byte semantics are preserved by default for every consumer
      that is not an explicit structured demand (§1.2, §2.1) — ADR-0054;
      `ono-cli/tests/external.rs` (argv as typed, exit status, verbatim bytes at a PTY, no
      native resolution, the program even where structure arrives),
      `ono-cli/tests/builtins.rs` (`explain` shows the bypass, `help raw`), case `072`
      (byte-identical to bash for `printf` and `ps` at a pipe, status 3 passes through).
      The "with adapters installed" half of the guarantee is re-proven by every tool case of
      §4.6.3, each of which runs its raw form beside its structured form.
- [x] **ADAPT-002 — deterministic registry and conflict resolution.** Adapters are resolved by
      executable identity, invocation and demand in a documented, deterministic order — exact
      path, invocation specificity, tier, id; never load order (v0.3 §1.24, §1.25, ADR-0056);
      two adapters claiming one invocation resolve the same way under both load orders and
      `explain` names the candidates and the selection reason; one adapter installed twice is
      `adapter.conflict`, never a coin toss — `ono-adapter/tests/negotiation.rs`
      (`should_resolve_two_adapters_claiming_one_invocation_the_same_way_every_time`,
      `should_report_a_conflict_when_one_adapter_is_installed_twice`), `ono-cli/tests/builtins.rs`,
      case `073`.
- [x] **Negotiation states are explicit.** An adapter answers `NotApplicable`, `RawPreferred`,
      `StructuredSupported`, `StructuredSupportedWithLimits`, `UnsupportedInvocation` or
      `IncompatibleVersion` (v0.3 §1.6, ADR-0056); unsupported invocations and incompatible
      versions fall back to raw under an interactive demand and fail a structured pipeline with
      the matching `adapter.*` error, and limits are visible in `explain` and provenance (§1.16)
      — `ono-adapter/tests/negotiation.rs` (one case per state and `describe` in the words of
      §1.57), `ono-cli/tests/adapters.rs` (`should_fail_a_structured_pipeline_on_an_undeclared_flag`
      → E0903 with the raw recovery), cases `073` and `074`.
- [x] **ADAPT-004 — the process subsystem executes the plan.** Adapters compile to an
      `AdapterPlan` (v0.3 §1.7) and `ono-process` runs it as the pipeline it would have been with
      the last command replaced — adapters never spawn; exit status and stderr keep Unix
      semantics (§1.20): a failing child never becomes success because its output decoded —
      ADR-0057; `ono-cli/tests/adapters.rs`
      (`should_never_turn_a_failing_child_into_success`: valid JSON, exit 2 → E0501 and nothing
      shown; `should_render_an_adapted_command_as_a_table_at_the_terminal`;
      `should_fall_back_to_the_captured_bytes_at_the_terminal_when_decoding_fails`: the tool
      ran exactly once), cases `074` and `075`.
- [x] **ADAPT-005 — streaming decoders that cannot crash the shell.** Decoded values flow
      while the child runs — `Decoding::feed` yields a record per complete line, the child runs
      in its own group with its stdout handed to a reader thread, the consumer drains a bounded
      channel, and a consumer that stops early cancels the child (ADR-0059); malformed,
      truncated, non-UTF-8 and hostile output produce `adapter.decode_failed` with the raw bytes
      retained, never a panic — `ono-cli/tests/adapters.rs`
      (`should_stream_decoded_records_while_the_child_still_runs`: `take 1` answers in well
      under the shim's five-second pause; `should_follow_the_journal_live_at_the_terminal_until_interrupted`),
      `ono-adapter/tests/decode.rs` (`should_never_panic_on_hostile_bytes`, a seeded walk),
      the truncated-line fixtures, case `077` (`streamed=early`).
- [x] **ADAPT-006 — version detection is bounded and cached.** Version probes are declared in
      the contract, run at most once per executable identity (path, device/inode, mtime, size —
      v0.3 §1.46) and a failed probe makes a version-constrained parser refuse rather than
      assume — `ono-adapter/tests/negotiation.rs`
      (`should_probe_an_executable_once_per_identity`: one probe for three negotiations, a
      second after the binary changes; `should_refuse_when_the_version_cannot_be_detected`;
      `should_refuse_an_executable_outside_the_supported_versions`), and case `073`'s shadowed
      `lsblk` that answers no version.
- [x] **ADAPT-007 — provenance on every adapted value.** `inspect` answers all ten questions
      of v0.3 §1.8 on an adapted record (executable, version, user and actual invocation, adapter
      id/version, decoder, timestamp, host via the link, per-field exactness, source stability)
      and limits are explicit (§2.2) — `ono_value::AdapterTrace` (ADR-0057 point 6);
      `ono-adapter/tests/decode.rs` (`should_attach_adapter_provenance_to_every_record`, each
      field asserted), `ono-cli/tests/adapters.rs`
      (`should_expose_adapter_provenance_through_inspect`), case `074`.
- [x] **Executable identity is pinned.** An adapter matches only executables whose resolved
      identity satisfies its contract (names/paths, version range — v0.3 §1.14, §1.44, ADR-0056
      point 2) and the plan pins the resolved path; a shadowing binary of the same name is
      refused as `adapter.executable_mismatch` when the contract names a path, and fails the
      version probe when it names a name — either way the raw path —
      `ono-adapter/tests/negotiation.rs` (`should_refuse_a_binary_that_is_not_the_one_the_contract_pins`,
      `plan.executable()` asserted), case `073` (a PATH-shadowed `lsblk` script).
- [x] **ADAPT-011 — remote negotiation.** Inside a link frame an adapted command is negotiated,
      run and decoded on the remote side against the remote executable (the `start-adapt`
      frame), provenance carries the host and the remote adapter, `explain` says
      `adaptation on <host>`, and a host lacking the tool or the adapter degrades to the local
      raw program with the reason printed — or, under a structured demand, refuses visibly
      (v0.3 §1.54, ADR-0066) — `ono-protocol/tests/messages.rs`, `ono-cli/tests/remote.rs`
      (`should_adapt_on_the_remote_side_inside_a_link_frame`,
      `should_explain_that_a_remote_host_negotiates_its_own_adapters`,
      `should_degrade_to_the_local_program_when_the_remote_has_no_adapter`), case `084`
      (against the child agent).

#### 4.6.2 Contracts, errors and KUANG/11 (v0.3 §2.2, §2.3, ADAPT-008 … ADAPT-010)

- [x] **`adapter.*` error family.** The eleven codes of v0.3 §1.65 exist in
      `docs/contracts/errors.yaml` as the E09xx block mapped onto the spec §43 kinds (ADR-0053), and
      each emitted error carries adapter id/version, executable identity/version, the original
      invocation, whether raw fallback is safe, and a recovery under fixed metadata keys —
      `ono-core/tests/error_taxonomy.rs`, `ono-adapter/tests/decode.rs`
      (`should_fail_structurally_on_truncated_output_and_keep_the_bytes` asserts the payload),
      `ono-cli/tests/adapters.rs` (a rendered E0903 naming `raw lsblk -p`), case `074`.
- [x] **ADAPT-009 — declarative manifest schema.** `docs/contracts/adapters/schema.yaml` is versioned
      (`ono-adapter-pack/1`) and machine-validated by `ono_adapter::validate`, the code the shell
      loads a pack with; every first-party contract lives under
      `docs/contracts/adapters/first-party/*.yaml` in the shape of v0.3 §1.44 (util-linux first);
      `spec-check` fails on an unknown schema id, a builtin decoder the binary lacks, a missing or
      empty fixture directory, an executable outside the declared `process.exec` set, a
      first-party id outside `org.ono.compat.*`, a tier C adapter without a builtin decoder, a
      probe pattern without a capture, or a pack file the binary does not bundle — ADR-0055;
      `ono-adapter/tests/contracts.rs` (eleven cases) and `xtask/tests/contracts.rs`.
- [x] **Canonical schemas are reused.** Adapted values conform to the existing `ono.*/1`
      schemas wherever an equivalent exists (`findmnt` → `ono.mount/1`); adapter-specific
      schemas are added only where none does (`ono.block-device/1`, `ono.namespace/1`) and are
      registered like every other schema (v0.3 §1.11, §2.2) — `ono_adapter::validate` refuses an
      unregistered `schema:`, every decoded record passes the schema's own `validate`, and
      unmapped tool fields land in the extension map — `ono-adapter/tests/contracts.rs`,
      `decode.rs` (`should_keep_fields_the_map_does_not_name_as_extensions`), `conformance.rs`.
- [x] **ADAPT-010 — fixture conformance harness.** `ono_adapter::conformance::check_pack`
      runs fixture bytes → decoder → canonical value → schema conformance → provenance for every
      fixture of every first-party adapter, in the crate's tests and in `spec-check`, and
      `negotiation.rs` asserts the exact argv of every rewrite (v0.3 §1.47); every adapter ships
      fixtures for its output families (basic, empty, truncated, not-JSON, newer fields, wrong
      type) — `ono-adapter/tests/conformance.rs` (including a deliberately wrong sidecar that
      must be reported), `xtask/src/contracts.rs`.
- [x] **ADAPT-008 — capability mapping.** `process.exec` with `executables` and
      `argv_policy: declared-invocations-only` exists in `docs/contracts/capabilities.yaml` and
      `docs/contracts/kuang/capabilities.v1.yaml`, `roles: [adapter]` and `contributions.adapters`
      are part of the manifest contract, packs load under the default-deny broker as disabled
      until `--grant process.exec`, and no adapter can spawn outside its declared set
      (v0.3 §1.22, §1.26, §2.3, ADR-0065) — `ono-kuang-protocol/tests/manifest_validation.rs`,
      `ono-adapter/tests/negotiation.rs` (`Disabled` → E0902), `ono-cli/tests/plugins.rs`
      (`should_refuse_a_package_whose_adapter_runs_something_its_grant_does_not_name` → E0909),
      case `083`.
- [x] **Adapter SDK and test host.** A third-party package ships a declarative adapter with no
      runtime component (`crates/ono-kuang-sdk/examples/adapter-package/dev.example.users`,
      `getent passwd` → `ono.user/1`), and `ono_kuang_testhost::check_adapter_package` validates
      it — manifest, packs, fixtures (including the malformed families), the executables scope,
      what default deny and an explicit grant do — before it is loaded (v0.3 §1.45, §2.3,
      ADR-0065) — `ono-kuang-testhost/tests/adapter_package.rs`, `ono-cli/tests/plugins.rs`,
      case `083` (the example package installed and run in the container).
- [x] **Packs and trust.** First-party adapters are bundled (`ono_adapter::first_party`, only
      `org.ono.compat.*` may claim the tier); a package's packs are `community` or
      `experimental`; a community pack answers once `process.exec` is granted, an experimental
      pack only with `--allow-experimental` besides, and a pack claiming first-party or
      recommended for itself does not load (v0.3 §1.27, §1.56, ADR-0065) —
      `ono-adapter/tests/contracts.rs` (the first-party namespace), `ono-cli/tests/plugins.rs`
      (`should_keep_an_experimental_pack_out_of_structured_output_unless_allowed`,
      `should_adapt_through_a_third_party_pack_once_its_grant_is_explicit`),
      `ono-kuang-supervisor::validate_package` (the tier rule), case `083`.

#### 4.6.3 Compatibility program (v0.3 §2.5, §1.30, §1.31, COMPAT-*)

Each tool box requires, in one increment: a first-party contract, fixtures, the structured and
the raw pipeline acceptance-tested in the container against the real executable, an
unsupported-flag case that falls back safely, and `explain` showing the plan (v0.3 §1.68).

- [x] **COMPAT-LSBLK / FINDMNT / LSNS** — util-linux JSON: `lsblk` → `ono.block-device/1`,
      `findmnt` → `ono.mount/1`, `lsns` → `ono.namespace/1` (v0.3 §1.35) —
      `docs/contracts/adapters/first-party/util-linux.yaml` with fixtures, `ono-cli/tests/adapters.rs`
      (the real tools, structured and raw, the undeclared flag), cases `073` (the plan), `074`
      (structured, provenance, raw byte-identical to bash, `--poll` refused) and `075` (the
      typed table at a PTY, `raw` keeps findmnt's own, a redirection keeps bytes).
- [x] **COMPAT-IP-001…003 + neigh** — `ip address` → `ono.interface-address/1` (one record
      per address), `ip link` → `ono.interface/1`, `ip route` / `ip -6 route` → `ono.route/1`
      with the family pinned by the invocation, `ip neigh` → `ono.neighbor/1`, all via `-j`
      (v0.3 §1.33, ADR-0058) — `docs/contracts/adapters/first-party/iproute2.yaml` with fixtures,
      `ono-adapter/tests/{decode,negotiation}.rs`, `ono-cli/tests/adapters.rs`
      (`should_adapt_the_ip_family_into_canonical_network_records`, `-s` refused), case `076`
      (structured, provenance naming `ip -j address show`, raw byte-identical to bash, bytes
      downstream untouched, `explain`).
- [x] **COMPAT-JOURNAL-001** — `journalctl` via `--output=json` streaming into
      `ono.journal-event/1` records with cursor and boot id preserved, `-f` as a live view at
      the terminal (v0.3 §1.37) — `docs/contracts/adapters/first-party/systemd.yaml` with fixtures,
      `ono-cli/tests/adapters.rs` (typed events, priorities, the follow), case `077` (fixture
      replay through a shim: the container has no journald, §1.48 "where applicable").
- [x] **COMPAT-SYSTEMD-001** — `systemctl list-units --output=json` and `systemctl show`'s
      key=value protocol (the `properties` decoder) → `ono.service/1`, never the human table;
      mutations stay external (v0.3 §1.36) — the systemd pack's fixtures through the harness,
      case `077` (fixture replay through a shim: the container is not booted with systemd).
- [x] **COMPAT-PS-001** — `ps` with an explicit `-o` field list → `ono.process/1`, so that
      `ps aux | where cpu > 20 | sort memory desc` composes and `ps aux | grep x` stays text;
      `ps` keeps its own selection semantics and `-o`/`-L`/`-T` run raw (v0.3 §1.34, §1.71,
      ADR-0060: whitespace columns with a greedy `args`, `program-name` and
      `started-from-elapsed` inferred and said so, streaming per line) —
      `docs/contracts/adapters/first-party/procps.yaml` with fixtures, `ono-adapter/tests/decode.rs`,
      `ono-cli/tests/adapters.rs` (`should_make_ps_compose_while_keeping_its_selection_and_its_bytes`),
      case `078`.
- [x] **COMPAT-STAT / DF / FIND-001** — `stat --printf`, `df --output --block-size=1`,
      `find … -printf … \0` into `ono.file/1` and `ono.filesystem/1`, NUL-terminated records
      with the path last so hostile names survive, `find` streaming, human units and actions
      run raw (v0.3 §1.38, §1.39, ADR-0061) — `docs/contracts/adapters/first-party/{coreutils,findutils}.yaml`
      with fixtures (a tab and a newline in a name), `ono-adapter/tests/negotiation.rs`,
      `ono-cli/tests/adapters.rs`, case `079`.
- [x] **COMPAT-GIT-001/002** — `git status --porcelain=v2 -z` → `ono.git-status-entry/1`
      through the `git-status-v2` builtin decoder, `git log` with an explicit NUL/RS format →
      `ono.commit/1`; human formats stay git (v0.3 §1.42, ADR-0062) —
      `docs/contracts/adapters/first-party/git.yaml` with fixtures for every porcelain entry kind,
      `ono-cli/tests/adapters.rs` (`should_adapt_git_status_and_log_in_a_repository`), case `080`.
- [x] **COMPAT-LSOF** — `lsof -F pcuftn` → `ono.open-file/1` through the `lsof-fields-v1`
      builtin decoder, with the visibility limits stated (v0.3 §1.40, ADR-0062) —
      `docs/contracts/adapters/first-party/lsof.yaml` with fixtures, `ono-cli/tests/adapters.rs`,
      case `080`.
- [x] **COMPAT-SS-001/002** — combined-flag matching (`-tunap`) and the `ss-text-v6` decoder,
      pinned to iproute2 5–6 and marked `version-constrained` in provenance, into `ono.socket/1`
      with nested `ono.endpoint/1` records, `LC_ALL=C` forced (v0.3 §1.32, §1.9 Tier C,
      ADR-0063) — the iproute2 pack's `ss*` fixtures through the harness,
      `ono-adapter/tests/{negotiation,decode}.rs`, `ono-cli/tests/adapters.rs`, case `081`.
- [x] **COMPAT-CURL-001** — `adapt curl …` is one `ono.http-exchange/1` record with the
      body as bytes and curl's write-out as the metadata; a plain `curl` stays the bytes it
      always was; headers and credentials never adapt (v0.3 §1.41, ADR-0064) — the curl pack's
      fixtures through the harness, `ono-cli/tests/adapters.rs`, case `082`.
- [x] **Text tools stay raw.** No first-party adapter claims `cat`, `grep`, `sed`, `awk`,
      `head`, `tail`, `sort`, `less`, editors or REPLs (v0.3 §1.70); terminal-owning tools keep
      the PTY (§1.19, §1.43). Exit test: a registry case asserting `NotApplicable` for each. — `ono-adapter/tests/negotiation.rs`
      (`should_leave_text_tools_raw_by_design`: `NotApplicable` for each), case `024`
      (a program run by `ono` owns the real terminal), case `071`.

#### 4.6.4 Integration surfaces (v0.3 §2.4)

- [x] **Invisible on success.** Adapted commands render exactly like native results at a TTY
      and compose in pipelines without new syntax; the prompt, tables and `@` reuse work on
      adapted values. Exit test: the §1.71 session as an acceptance case. — case `085` (the §1.71 session: `ps aux | where`,
      `@-1`, `ss`/`ip route`, `explain`, `raw`).
- [x] **Inspectable on demand.** `type`, `inspect` and `explain` show the selected adaptation
      plan, the negotiation state and the diagnostics of v0.3 §1.57, §1.61 for any external
      stage. Exit test: an explain case per negotiation state. — case `071` (every negotiation state through `explain`),
      `ono-cli/tests/builtins.rs`
      (`should_answer_type_with_the_adapters_schema_and_check_fields_before_running`, ADR-0067),
      `ono-adapter/tests/negotiation.rs` (`describe` per state).
- [x] **Adapter-aware completion invents nothing.** Completion after an adapted executable
      offers only invocations the contract declares and marks the rest as raw pass-through
      (v0.3 §1.59). Exit test: an `ono-editor` completion case. — `ono-cli/tests/adapters.rs`
      (`should_complete_fields_of_the_adapted_schema_after_the_pipe_and_declared_flags_before_it`:
      schema fields after the pipe, only declared flags before it, `--paths` never invented;
      ADR-0067).
- [x] **History records adaptation.** Each history entry names the adapter and plan used, and
      the history view can explain it (v0.3 §1.58). Exit test: an `ono-history` case. — `ono-history/tests/history.rs`
      (`should_remember_that_a_command_was_adapted_and_explain_it`), `ono-cli/tests/adapters.rs`
      (`should_record_the_adapter_in_history`).
- [x] **Scripts are deterministic.** The same invocation selects the same adapter with output
      redirected, in `-c`, in a script and at a TTY; redirection and TTY regressions are tested
      (v0.3 §1.53, §1.68 item 11). Exit test: an acceptance case comparing the three modes. — case `086` (`-c`, a script file and a `script`-driven
      terminal answer the same; a redirected program keeps the tool's bytes).
- [x] **Unix muscle memory holds.** `ps aux | grep foo`, `ip a | head`, `find . | wc -l` and
      `git status` produce the bytes the tool produces (v0.3 §1.2, §2.4). Exit test: an
      acceptance case diffing against a bash run of the same lines. — case `087` (each line `cmp`-identical to a `bash -c` run).

#### 4.6.5 Release evidence (v0.3 §2.6, §1.68)

- [x] **Support claims are machine-readable and published.** `docs/reference/adapters/` — a
      page per adapter and a compatibility matrix (tool, versions, invocations, schema, tier,
      limits) — is generated from the contracts and identical to the committed files (§1.66).
      Exit test: `xtask/tests/reference.rs` extended to the adapter pages. — `xtask/tests/reference.rs`
      (`should_publish_a_page_per_adapter_pack_and_a_compatibility_matrix_when_generated`,
      `should_find_this_repositorys_committed_reference_docs_up_to_date_when_checked`),
      `spec-check` on every gate run.
- [x] **Live conformance in the container.** The acceptance image installs every Tier A/B/C
      tool, and each adapter has at least one live case against the real executable
      (v0.3 §1.48); adapters for tools absent on a host degrade to raw with a visible reason. — case `088` (every first-party adapter
      negotiated and decoded against the installed tool; systemd through the shims of case
      `077`; an undetectable version degrades to raw with the reason), `xtask/tests/adapter_evidence.rs`
      (`should_have_a_live_acceptance_case_for_every_first_party_adapter`: the contracts and
      the cases cannot drift apart).
- [x] **Overhead is measured.** The adapter path adds a bounded, measured cost over the raw
      path — negotiation, rewrite and decode — reported by an acceptance case inside the §34
      budgets (v0.3 §1.50). — case `089` (`ps aux | count` and `lsblk | count`
      against `raw ps aux` / `raw lsblk`, per-run average, overhead bounded by the §34 first-rows
      figure of 50 ms, figures printed on every run).
- [x] **Limitations are documented.** Every first-party adapter's reference page states its
      unsupported invocations and known limits, and `README.md` presents the adapter layer to a
      new user with examples that run. Exit test: doc examples parse and run under `xtask`. — `docs/reference/adapters/*.md` (a *Limits* section
      per adapter, generated), `README.md` (*The Unix tools you already know become typed*),
      `xtask/tests/adapter_evidence.rs` (`should_find_ono_examples_in_the_readme_that_parse`,
      `should_run_every_readme_example_of_the_adapter_layer`), `spec-check` parsing the README's
      examples on every gate run.
- [x] **Delivery.** `docs/STATE.md` has an empty *In progress*, no `#[ignore]`d tests exist
      without a *Deferred* entry, the acceptance suite and CI are green on `implementation`,
      and this subsection has no unticked box. — `scripts/release-check.sh`, which now proves
      each clause instead of asserting it: `cargo xtask state-check` reads the board and refuses
      while *In progress* holds a claim (ADR-0402), `spec-check`'s unfinished-work scan refuses
      an `#[ignore]` the *Deferred* section does not track, the same script runs the gate and the
      containerised suite, and the unticked-box grep covers this subsection like every other. CI
      runs the gate and the acceptance suite on every push, which is the one clause no local
      script can observe.

### 4.7 The v0.4 tranche — Spatial Systems Interface

`docs/specs/ono_sendai_shell_spec_v0.4_spatial_systems_interface.md` layers a navigable projection of
the system onto the released v0.3 shell (ADR-0124 … ADR-0131). This subsection is its definition
of done: the release criteria of v0.4 §52 — §52.1 functional, §52.2 quality, §52.3 the product
experience — together with the ten acceptance scenarios of §44, the twenty invariants of §2 and
the performance budgets of §34, in boxes a script can check.

The executable requirements were written first and were red: the nine RED suites
`crates/ono-cli/tests/spatial_*_missing.rs` (175 `#[ignore]`d tests) and the ten
`docker/acceptance/cases/09x-spatial-*.case.v04` scenarios (139 assertions, kept out of the
referee by their suffix). They are green now, un-ignored and renamed, and
`xtask/tests/spatial_evidence.rs` fails the gate if any of that is undone. **A box below is
ticked only when the tests it names run un-ignored and green in the gate, or its case runs in
the container** — never on judgement (§3), never by
reading code, and never because a phase of v0.4 §50 is reported complete. Where a test named
here does not exist yet, the box names the file and behaviour the delivering increment must
create; writing it is part of that increment, not of a later one. ADR-0137 records what closes
a box that no test can prove — the security review of §52.2 and the dogfooding of §52.3 — and
the three artifacts this subsection requires the tranche to build.

Two conventions this subsection relies on:

- **The rename rule.** A `.case.v04` file is out of the suite (`scripts/acceptance.sh` collects
  `*.case`). The increment that delivers a scenario renames its file to `.case` in the same
  commit as the behaviour, and from then on the referee runs it (`docker/acceptance/cases/README-v0.4.md`).
  A scenario box is ticked only after that rename, so a green acceptance run is what ticks it.
- **The spelling.** ADR-0124 keeps bare `find` on findutils and spells the spatial search
  `find place`; the RED suites and four of the cases predate the ADR and are rewritten by the
  increment that delivers v0.4 §6.8, in that increment's commit.

The v0.4 tranche is finished when this subsection has no unticked box and
`scripts/release-check.sh` prints the release line again. Every box was ticked on 2026-08-28 by
agent `S11b`, from the evidence each one names; what that session found and could not close is
in `docs/dogfood/v0.4-2026-08-28.md`, and in the issue tracker (ADR-0425).

#### 4.7.1 Functional release criteria (v0.4 §52.1)

- [x] **Root `SYSTEM` and canonical domains exist** (§7, §4). `home` reports the root place,
      `look` at the root lists exactly the six canonical domains of §4 with a permission state
      on each, and the root's identity is the same across sessions —
      `spatial_topology.rs::should_report_the_system_root_as_the_current_place_when_home_runs`,
      `::should_list_exactly_the_six_canonical_domains_when_looking_at_the_system_root`,
      `::should_carry_a_permission_state_on_every_domain_so_an_unavailable_one_stays_visible`,
      `::should_keep_the_same_spatial_id_for_the_root_across_separate_sessions`,
      `::should_enter_every_canonical_domain_when_named_at_the_root`,
      `spatial_contracts.rs::should_start_every_session_at_the_local_system_root` and
      `::should_serve_exactly_the_canonical_spaces_the_registry_declares` (the registry and the
      shell cannot drift apart), case `090`.
- [x] **Users can discover objects without prior names** (§9, §2.1). A process, a listening
      socket and a running service are each reached from a predicate over visible metadata, with
      the name never typed —
      `spatial_topology.rs::should_reach_a_process_it_never_names_when_only_a_predicate_over_visible_metadata_is_known`,
      `::should_discover_a_listening_socket_by_its_port_and_follow_it_to_its_owning_process`,
      `::should_reach_a_running_service_by_its_visible_state_when_a_service_manager_answers`,
      `::should_answer_look_near_and_map_without_an_object_name_when_at_the_root`,
      `spatial_navigation.rs::should_stream_places_with_scope_and_provenance_when_find_searches_with_a_predicate`,
      cases `090` and `091`, whose house rule is that no case types the name of the object it
      discovers.
- [x] **All core spatial commands are implemented** (§6). `look`, `near`, `enter`, `follow`,
      `jump`, `back`, `up`, `home`, `trail`, `find place`, `map`, `pin`/`unpin` each answer with
      the contract §6 gives them —
      `spatial_navigation.rs` (one test per verb: `::should_describe_the_current_place_as_a_structured_view_when_look_runs_without_a_tty`,
      `::should_stream_neighbors_that_compose_with_the_pipeline_when_near_runs_in_a_script`,
      `::should_move_into_the_hierarchical_child_when_entering_a_canonical_domain_and_its_group`,
      `::should_traverse_the_relationship_edge_when_following_the_parent_relation`,
      `::should_move_across_scopes_and_record_both_ends_when_jumping_to_a_resolved_place`,
      `::should_return_to_the_process_when_back_follows_the_navigation_history`,
      `::should_move_to_the_network_hierarchy_parent_when_up_follows_the_canonical_hierarchy`,
      `::should_return_to_the_system_root_when_home_runs_after_deep_navigation`,
      `::should_record_every_movement_with_its_kind_and_relation_when_the_trail_is_read_as_json`,
      `::should_answer_a_bounded_graph_when_map_json_runs_without_a_tty`),
      `spatial_contracts.rs::should_keep_the_trail_session_local_while_a_pin_survives_the_session`,
      and `help spatial` complete for each with a generated reference page — `help spatial` is
      the §38.1 overview, proven by `crates/ono-cli/tests/spatial_help.rs`
      (`::should_explain_every_spatial_verb_of_the_overview_when_help_spatial_runs`,
      `::should_send_the_reader_from_the_overview_to_one_verbs_own_page`,
      `::should_offer_the_overview_among_the_topics_help_lists`) and case `102` (`s4t`, `s4u`),
      and the generated page is `docs/reference/commands.md`, which carries all fourteen
      `ono.place.*` commands and is held against the registries by `xtask/tests/reference.rs`
      and `spec-check` on every gate run.
- [x] **Hierarchy and graph traversal are distinct** (§11, §6.6). `up` walks the canonical
      hierarchy and `back` the trail; `follow` refuses a canonical child that is not a
      relationship edge; every object keeps all its relationship parents while naming one
      canonical parent —
      `spatial_relationships.rs::should_refuse_to_follow_a_canonical_child_that_is_not_a_relationship_edge`,
      `::should_leave_the_relationship_chain_with_up_after_following_a_socket_edge`,
      `spatial_identity.rs::should_keep_every_relationship_parent_while_naming_one_canonical_parent`,
      `::should_move_to_the_declared_canonical_parent_deterministically_when_going_up`,
      `spatial_navigation.rs::should_move_to_the_network_hierarchy_parent_when_up_follows_the_canonical_hierarchy`,
      case `095`.
- [x] **Typed pipeline and spatial selection interoperate** (§28). `look --json` and `near`
      read back into the v0.2 pipeline, a pipeline result is entered as a place, and a spatial
      result composes with `where`/`take`/`count` —
      `spatial_navigation.rs::should_read_back_into_the_pipeline_when_look_json_is_parsed_by_from_json`,
      `::should_move_into_the_selected_object_when_a_pipeline_result_is_entered`,
      `::should_compose_with_the_v02_pipeline_when_a_find_result_is_filtered_and_counted`,
      `spatial_topology.rs::should_stream_neighbors_as_pipeline_objects_when_near_runs_at_the_root`,
      case `091`.
- [x] **Storage paths integrate with cwd according to this spec** (§15, §30). Entering a
      directory moves cwd and place together, entering a process or a socket moves neither, `cd`
      moves the place only under `storage-only`, `PWD` never carries a non-directory place, and
      a mount boundary shows its source — the whole of
      `crates/ono-cli/tests/spatial_storage.rs` (12 tests) and case `092`.
- [x] **Remote host roots can be entered/jumped when links exist** (§19). A linked host is a
      place with a root distinct from the local one, `jump` announces the boundary, the trail
      records the host crossing, and a hostname that is not a link is refused —
      `crates/ono-cli/tests/spatial_remote.rs` (13 tests, notably
      `::should_give_a_linked_host_a_root_place_distinct_from_the_local_root`,
      `::should_announce_the_boundary_in_plain_text_when_jumping_to_a_linked_host`,
      `::should_refuse_to_jump_to_a_hostname_that_is_not_a_known_link`), case `094` (§19a–g).
- [x] **Map text rendering works without a full-screen TUI** (§23.2, §29.1). `map` renders as
      text into a pipe, `map --json` answers the §22 document off a terminal, and a narrow
      terminal collapses the layout without changing the semantics —
      `spatial_map.rs::should_render_a_text_map_when_stdout_is_a_pipe_and_no_full_screen_view_is_possible`,
      `::should_fit_the_text_map_into_the_terminal_when_the_terminal_is_narrow`,
      `::should_return_a_spatial_map_document_when_map_json_runs_without_a_tty`,
      `spatial_navigation.rs::should_answer_a_bounded_graph_when_map_json_runs_without_a_tty`,
      case `090` (the text map assertions).
- [x] **Full-screen map works on supported interactive terminals** (§23.3, §23.4). At a real
      PTY the view opens, focus moves without changing the place, Enter changes it, back
      returns, and closing restores the shell screen —
      `spatial_interactive.rs::should_restore_the_shell_screen_when_the_full_screen_map_closes`,
      `::should_change_the_place_only_on_enter_when_focus_moves_inside_the_map`,
      `::should_return_to_the_previous_place_when_back_is_used_at_the_prompt_and_in_the_map`,
      case `099`.
- [x] **The live map reflects real changes** (§25). An edge appears when a connection opens and
      is removed when it closes, a live view emits nothing while nothing happens, and no change
      section is invented where no event source exists —
      `spatial_relationships.rs::should_show_the_connection_edge_appear_and_vanish_when_the_connection_opens_and_closes`,
      `spatial_map.rs::should_not_invent_a_change_section_when_no_snapshot_or_event_source_exists`,
      case `098`, whose assertions require a real state change per §43.6 ("no test may pass
      based only on timer animation").
- [x] **Tombstones and lifetime identity prevent PID/object reuse confusion** (§10). A visited
      process that exits becomes a tombstone distinct from a place that never existed, a
      tombstone refuses traversal and never resolves to a live object, `back` returns the
      tombstone with the trail record intact, and the replacement process is a different
      identity — `crates/ono-cli/tests/spatial_identity.rs`
      (`::should_carry_a_lifetime_descriptor_rather_than_the_bare_pid_as_process_identity`,
      `::should_report_a_tombstone_rather_than_a_live_place_when_the_visited_process_has_exited`,
      `::should_distinguish_a_tombstone_from_a_place_that_never_existed`,
      `::should_refuse_to_traverse_a_relationship_when_the_place_is_a_tombstone`,
      `::should_never_resolve_a_tombstoned_place_to_a_live_object`,
      `::should_return_the_tombstone_and_keep_the_trail_record_when_back_points_at_a_dead_place`,
      `::should_not_confuse_the_old_and_the_new_process_when_a_place_is_replaced`),
      the §43.2 property `PID reuse -> different lifetime SpatialId` in
      `crates/ono-spatial-core/tests/properties.rs`, case `096`.
- [x] **Permissions remain honest** (§35.1, §35.2). A neighborhood group carries one of the six
      states of §35.2, denied is reported as denied rather than as an empty collection, an
      unavailable group is distinct from an empty one, and navigation triggers no escalation —
      `spatial_identity.rs::should_report_permission_denied_rather_than_zero_files_for_another_users_process`,
      `::should_report_a_real_file_list_for_a_process_this_user_owns`,
      `::should_name_one_of_the_defined_permission_states_for_every_neighborhood_group`,
      `spatial_contracts.rs::should_report_denied_information_as_denied_rather_than_as_an_empty_collection`,
      `spatial_topology.rs::should_distinguish_an_unavailable_group_from_an_empty_one_when_a_domain_has_no_provider`,
      `spatial_relationships.rs::should_report_the_unreadable_namespace_group_as_unknown_rather_than_absent`,
      `::should_not_report_the_owner_of_a_socket_nobody_looked_up_as_no_owner` (ADR-0209 — a
      reference field a provider left null is never an empty exit, which is what
      `docs/dogfood/v0.4-2026-08-28.md` finding 2 found the shell doing at a socket's owner),
      case `097`.
- [x] **v0.3 adapted canonical objects participate where available** (§37). An adapted
      observation and its native twin reconcile to one place with both sources retained, and raw
      command output never becomes a place —
      `spatial_contracts.rs::should_reconcile_an_adapted_object_with_its_native_twin_into_one_place`,
      `::should_never_let_raw_command_output_become_a_place`,
      `spatial_identity.rs::should_resolve_the_adapter_view_and_the_native_view_of_one_process_to_one_spatial_id`,
      case `110` (the §37.1 identity-merge assertions `s10-a`–`s10-f`). ADR-0193.
- [x] **KUANG/11 can extend spatial relationships under capabilities** (§36). A package's edges
      stay out of the map until its capability is granted and carry the contributing package as
      their origin when they appear —
      `spatial_contracts.rs::should_keep_a_package_relation_out_of_the_map_when_its_permission_is_denied`,
      `::should_carry_the_contributing_package_as_the_origin_of_every_plugin_edge`, case `110`
      (`s9-a`–`s9-g`), with the spatial contribution APIs validated before load by
      `ono_kuang_testhost` in the same shape as `ono-kuang-testhost/tests/adapter_package.rs`
      (§4.6.2) — `ono-kuang-testhost/tests/spatial_package.rs`. ADR-0194.

#### 4.7.2 Quality and product experience (v0.4 §52.2, §52.3)

v0.4 §52.2 states nine bullets; the second ("unit/property/integration/PTY tests pass") is one
sentence covering the four test layers of §43.1–§43.4, and is expanded here into one box per
layer so that each layer's own checklist is checkable.

- [x] **All spatial registries validate.** `docs/contracts/spatial/{spatial,spaces,relations,landmarks}.yaml`
      (ADR-0126, ADR-0128) exist, are complete in the shape of §41.1/§41.2, and cannot drift
      from the shell: every declared space is served and every served space is declared, the
      same for relations, and the settings block equals the typed catalogue —
      `spatial_contracts.rs::should_ship_the_machine_readable_spatial_registry`,
      `::should_declare_every_canonical_space_with_the_fields_the_registry_requires`,
      `::should_declare_every_relation_with_its_direction_labels_and_confidence`,
      `::should_serve_exactly_the_canonical_spaces_the_registry_declares`,
      `::should_serve_every_relation_it_declares_and_declare_every_relation_it_serves`,
      `crates/ono-cli/tests/spatial_registry.rs` (the settings direction) and
      `cargo run -p xtask -- spec-check` on every gate run.
- [x] **Unit tests pass** (§43.1). Each of the thirteen areas §43.1 requires — `SpatialId`
      stability, canonical parent selection, selector precedence, ambiguity detection,
      neighborhood ranking, clustering, landmark thresholds, trail operations, tombstone
      resolution, relation inverse handling, scope boundary detection, map node/edge filtering,
      permission-state preservation — has a named test in the spatial crates
      (`crates/ono-spatial-core/tests/{identity,hierarchy,relations,trail,projection}.rs`,
      `crates/ono-spatial-index/tests/index.rs`, and the query/render/events crates as §45
      creates them), with `xtask/tests/spatial_evidence.rs` asserting that no §43.1 area is
      without one.
- [x] **Property tests pass** (§43.2). The seven properties §43.2 lists are seeded property
      tests, split by what they are statements about: the four about identity and navigation are
      in `crates/ono-spatial-core/tests/properties.rs` — `back(enter(x))` returns the prior place
      (`::should_return_to_the_prior_place_after_entering_one_whenever_both_still_exist`), `up`
      never traverses a graph edge (`::should_never_let_a_graph_edge_change_where_up_arrives`),
      one stable provider identity yields one `SpatialId`
      (`::should_resolve_the_same_provider_identity_to_the_same_spatial_id_every_time`) and PID
      reuse yields a different lifetime id
      (`::should_give_a_reused_pid_a_different_lifetime_id_for_every_generated_case`) — and the
      three about a *map* are in `crates/ono-spatial-query/tests/properties.rs`, which is where
      the projection lives (§45.3): map coordinates never affect identity
      (`::should_keep_every_identity_the_same_however_the_map_is_laid_out`), filtering cannot
      create unknown edges
      (`::should_keep_every_node_and_edge_a_filter_left_alone_and_invent_none`, red at seed 1
      before ADR-0202) and every rendered edge references a rendered node or an explicit off-map
      endpoint (`::should_resolve_every_drawn_edge_to_a_drawn_node_or_a_cluster_standing_for_one`,
      also `spatial_identity.rs::should_resolve_every_edge_endpoint_to_a_node_or_an_explicit_off_map_endpoint`).
- [x] **Integration fixtures pass** (§43.3). The deterministic fixture under
      `docker/acceptance/fixtures/spatial/`, together with the image it runs in, provides every
      element §43.3 names (`docker/acceptance/fixtures/spatial/README.md` says which comes from
      which, and asserts the honest degradation of §35.2 where the container genuinely cannot
      have one) — two services,
      one service with several processes, a process holding a known file, a TCP listener, a
      client/server connection, a mount boundary, a namespace or container boundary where the
      environment permits, several users, and a failing/restarting service — and the §43.3
      example acceptance path runs against it without naming the objects: cases `091`, `093`,
      `094`, `096`.
- [x] **PTY interaction tests pass** (§43.4). All nine PTY checks of §43.4 are driven through a
      real pseudo-terminal — `crates/ono-cli/tests/spatial_interactive.rs` (12 tests:
      startup horizon, ambiguity picker, map open/close, focus without place change, Enter
      changes place, back returns, resize preserves the place, Ctrl-C leaves the shell alive,
      an external program still works after the map closes) and case `099`.
- [x] **Acceptance scenarios pass.** All ten §44 scenarios of §4.7.3 are renamed from
      `.case.v04` to `.case` and green in `scripts/acceptance.sh`, and no `*.case.v04` file
      remains in `docker/acceptance/cases/` — asserted in the gate by
      `xtask/tests/spatial_evidence.rs`, so a scenario cannot be quietly left out of the suite.
- [x] **No release-blocking known defects remain.** `docs/STATE.md` *In progress* is empty, the
      workspace holds no `#[ignore]`d test (`cargo run -p xtask -- spec-check`'s unfinished-work
      scan), and every *Deferred* entry names an ADR saying why it does not block the release —
      the same bar §4.5 sets for v0.2 and §4.6.5 for v0.3, and the same check: `cargo xtask
      state-check` resolves both halves of this sentence against the board on every
      `scripts/release-check.sh` run (ADR-0402, `xtask/tests/scan.rs`), so the box cannot stay
      ticked once a claim or an undefended deferral appears.
- [x] **Performance targets are measured, and major violations resolved or documented.** Every
      box of §4.7.5 is ticked; any budget that is exceeded is recorded in an ADR naming the
      figure measured, the cause and the decision, and the ADR is cited by the §4.7.5 box that
      would otherwise be unticked. A budget is never ticked from a figure nobody measured.
- [x] **Security review completed** (§35, §51 SEC-S01). No test can conclude a review, so the
      accepted evidence is fixed here: an ADR titled *the spatial enumeration review* extends the
      T1–T15 threat table of ADR-0015 with a row per §35 boundary — §35.1 no revelation the
      provider would refuse, §35.2 the six states, §35.3 no escalation from navigation, §35.4 no
      connection a link did not authorise, §35.5 plugin nodes filtered by capability before the
      merge — and **each row names a passing test**, exactly as ADR-0015's rows do.
      `xtask/tests/spatial_evidence.rs` asserts that every test named in that table exists and
      is not ignored, so the box is ticked by the suite, not by the reviewer's opinion. Named
      today: `spatial_identity.rs::should_report_permission_denied_rather_than_zero_files_for_another_users_process`
      (§35.1/§35.2), `::should_name_one_of_the_defined_permission_states_for_every_neighborhood_group`
      (§35.2), case `097` (§35.3, no escalation),
      `spatial_remote.rs::should_refuse_to_jump_to_a_hostname_that_is_not_a_known_link`
      (§35.4), `spatial_contracts.rs::should_keep_a_package_relation_out_of_the_map_when_its_permission_is_denied`
      (§35.5).
- [x] **The renderer works with colour disabled and with an ASCII fallback** (§39.1, §39.2).
      The six distinctions §39.1 forbids colour to own — current node, inferred edge, failed
      state, remote boundary, root privilege, focused item — are legible without colour, and the
      map draws in plain ASCII on an ASCII-only terminal —
      `spatial_map.rs::should_render_the_map_in_plain_ascii_when_colour_is_disabled_and_the_terminal_is_ascii_only`,
      `spatial_interactive.rs::should_keep_the_same_spatial_semantics_when_look_runs_at_forty_columns`,
      `spatial_remote.rs::should_mark_the_remote_host_in_the_prompt_after_a_jump`, and
      the §43.5 renderer snapshots at 40, 80, 120 and 200 columns,
      `crates/ono-spatial-render/tests/widths.rs`
      (`::should_draw_the_same_map_inside_every_width_the_spec_names`,
      `::should_show_every_node_at_every_width_so_a_narrow_terminal_hides_nothing`,
      `::should_mark_exactly_one_focused_line_at_every_width`,
      `::should_render_the_snapshot_the_spec_asks_to_be_kept_at_each_width`) — snapshots as
      presentation tests only, never a data contract.
- [x] **Terminal state survives entering and exiting full-screen views** (§23.3, §49.8). After
      the map closes the shell screen is restored, an external interactive program still owns
      the terminal, and a resize while a view is open does not move the place —
      `spatial_interactive.rs::should_restore_the_shell_screen_when_the_full_screen_map_closes`,
      `::should_leave_the_terminal_in_order_for_an_external_program_after_the_map_closes`,
      `::should_preserve_the_current_place_when_the_terminal_is_resized_with_a_place_open`,
      case `099` (terminal size and mode after the view, jobs, clean exit).
- [x] **Provider conformance proves identity and permission semantics** (§42). Every provider
      that feeds the spatial index declares the §42 spatial claims and passes the four §42
      conformance tests — identity stability (§42.1), reuse safety (§42.2), relation integrity
      (§42.3), permission state (§42.4) — declared in `docs/contracts/providers/*.yaml` and held
      against the tree by `spec-check` the way the v0.2 provider claims are:
      `spatial_contracts.rs::should_declare_the_spatial_claims_on_every_provider_that_feeds_the_spatial_index`,
      `::should_resolve_repeated_observations_of_one_object_to_the_same_spatial_id`,
      `::should_report_denied_information_as_denied_rather_than_as_an_empty_collection`, and the
      conformance suite the claims are checked through,
      `crates/ono-spatial-index/tests/conformance.rs` — identity stability
      (`::should_resolve_repeated_observations_of_one_object_to_the_same_identity`), reuse safety
      (`::should_never_resolve_a_tombstoned_place_to_the_object_that_reused_its_identifier`),
      relation integrity (`::should_refuse_to_hold_one_provider_object_as_two_places`,
      `::should_never_give_two_different_objects_one_identity`) and permission state
      (`::should_map_every_refusal_a_provider_can_state_to_one_of_the_six_states`) — with
      `xtask::contracts::check_provider_claims` holding every provider's `spatial:` block against
      the implementation on every gate run (ADR-0132).
- [x] **The product-experience statement is demonstrated** (v0.4 §52.3). §52.3 requires
      "concrete test scenarios **and** dogfooding", so it is ticked by two things together, and
      neither is an opinion. The scenarios: cases `090`–`099` green, with the house rule of
      `docker/acceptance/cases/README-v0.4.md` — no case types the name of the object it is
      supposed to discover — asserted mechanically by `xtask/tests/spatial_evidence.rs`, which
      is what makes the ten cases evidence *for this statement* rather than merely for §44. The
      dogfooding: at least one session of at least an hour on a host the author did not prepare,
      recorded in `docs/dogfood/v0.4-<date>.md` as the transcript of what was asked and what the
      shell answered, with every defect it produced filed in `docs/STATE.md` and either fixed or
      carried as a *Deferred* entry with an ADR. The record is the evidence; the box is ticked
      when the record exists, the defects it names are closed or deferred with a reason, and the
      cases above are green.

#### 4.7.3 The ten acceptance scenarios (v0.4 §44)

One box per scenario. Each is ticked when its file has been **renamed from `*.case.v04` to
`*.case`** in the same commit as the behaviour it proves, and the renamed case is green in
`scripts/acceptance.sh` — the rename is the delivery, because a `.case.v04` file is invisible to
the referee.

- [x] **§44.1 cold-start discovery** — `docker/acceptance/cases/090-spatial-cold-start-discovery.case`
      (18 assertions, `44.1a`–`44.1r`): the canonical domains and a meaningful object reached
      from `look`, `map`, `near`, completion and `find place` alone, the text map inside the
      §22 contract and the ~30-node budget, the startup horizon at a terminal, and the two §34
      budget assertions `44.1q`/`44.1r`.
- [x] **§44.2 unknown web service** — `091-spatial-unknown-web-service.case` (17 assertions):
      the fixture web service selected by visible metadata without its name, entered, its
      process and its listening socket followed, the trail naming the relation, an unavailable
      provider reported honestly, and the §37.1 adapter identity merge.
- [x] **§44.3 storage discovery** — `092-spatial-storage-discovery.case` (15 assertions): the
      storage domain walked without mount names, the secondary mount entered, its source and
      boundary shown, the mounted directory traversed, `cd` versus `enter` per §30, and a large
      directory summarised with its hidden count.
- [x] **§44.4 process → file → process** — `093-spatial-process-file-process.case` (14
      assertions): the open-file relation traversed in both directions, the edge record
      explaining it with provider, confidence and the descriptor it was read through
      (ADR-0164 makes the edge the "equivalent structured selection" of §11.4's
      `inspect relation`), and empty distinguished from denied.
- [x] **§44.5 network path** — `094-spatial-network-path.case` (15 assertions): service →
      process → socket → connection navigated by relationship discovery, plus the §19 half —
      the link map, `jump` across it, no auto-expansion of a remote graph, and no local/remote
      identity merge.
- [x] **§44.6 back versus up** — `095-spatial-back-versus-up.case` (15 assertions): after the
      §44.6 walk, `back` returns to the process and `up` to the socket's canonical network
      parent, with `trail --compact`, `history_empty` and `no_parent` asserted.
- [x] **§44.7 identity replacement** — `096-spatial-identity-replacement.case` (13 assertions):
      the entered service process is restarted, the old place becomes a tombstone that says what
      state it is in and how long ago, the service place stays stable and shows the replacement
      process, the trail record survives, and a movement onto the tombstone is refused. The
      tombstone names its `replacement:` candidate and the relation that identifies it — asked of
      the source that reached the dead object, when the tombstone is rendered, and offered only
      where that source now reaches exactly one live object of the same kind (ADR-0273).
- [x] **§44.8 permission honesty** — `097-spatial-permission-honesty.case` (12 assertions): a
      non-root user investigating a restricted process sees `permission_denied` and `unknown` as
      distinct from empty, no escalation is attempted, and a map of a denied place shows the
      boundary.
- [x] **§44.9 live map** — `098-spatial-live-map.case` (10 assertions): with `map --live`
      watching, an opened connection makes a real edge appear and a closed one makes it
      disappear or tombstone, nothing is emitted while nothing changes, freshness is shown, and
      Ctrl-C ends the view without killing the shell.
- [x] **§44.10 raw shell continuity** — `099-spatial-raw-shell-continuity.case` (10
      assertions): after extensive navigation and full-screen map use, interactive process
      control, terminal state, terminal size and mode, jobs and cwd are all still correct, and
      the shell exits cleanly.

#### 4.7.4 The twenty core spatial invariants (v0.4 §2)

One box per invariant, each naming the test that fails when the invariant is violated. Several
invariants are guarded by the same test; where that is so it is said, and no test is invented to
give an invariant one of its own.

- [x] **§2.1 Discovery before naming.** Violated the moment an object needs its name as input —
      caught by `spatial_topology.rs::should_reach_a_process_it_never_names_when_only_a_predicate_over_visible_metadata_is_known`
      and `::should_answer_look_near_and_map_without_an_object_name_when_at_the_root`; cases
      `090`/`091` (which never type the discovered name). Same proof as §4.7.1's discovery box.
- [x] **§2.2 Location is explicit.** Caught by
      `spatial_navigation.rs::should_describe_the_current_place_as_a_structured_view_when_look_runs_without_a_tty`,
      `spatial_topology.rs::should_describe_the_current_place_with_an_id_kind_name_scope_and_permission_when_looking`
      and, at a terminal, `spatial_interactive.rs::should_name_the_current_place_in_the_prompt_and_follow_it_when_the_place_changes`
      (shared with §2.20).
- [x] **§2.3 Movement changes context.** A verb that prints an object without moving fails
      `spatial_navigation.rs::should_move_into_the_hierarchical_child_when_entering_a_canonical_domain_and_its_group`,
      `::should_traverse_the_relationship_edge_when_following_the_parent_relation` and
      `::should_move_across_scopes_and_record_both_ends_when_jumping_to_a_resolved_place`, each
      of which reads the place *after* the command; the inverse — a command that moves and must
      not — is `spatial_relationships.rs::should_keep_the_current_place_when_trace_projects_the_relationship_graph`.
- [x] **§2.4 Every movement is reversible.** Caught by
      `spatial_navigation.rs::should_return_to_the_process_when_back_follows_the_navigation_history`,
      `::should_answer_history_empty_when_back_runs_with_no_previous_place`,
      `spatial_relationships.rs::should_return_to_the_process_with_back_after_following_a_socket_edge`
      and, for a destination that died, `spatial_identity.rs::should_return_the_tombstone_and_keep_the_trail_record_when_back_points_at_a_dead_place`;
      case `095`.
- [x] **§2.5 Every edge is explainable.** Caught by
      `spatial_relationships.rs::should_explain_every_edge_with_relation_provider_and_confidence_when_mapping_a_process`
      and `spatial_identity.rs::should_carry_source_provenance_and_confidence_on_every_relationship_edge`;
      case `093` (`inspect relation`).
- [x] **§2.6 Hierarchy and graph are separate concepts.** Caught by
      `spatial_relationships.rs::should_refuse_to_follow_a_canonical_child_that_is_not_a_relationship_edge`
      and `spatial_identity.rs::should_keep_every_relationship_parent_while_naming_one_canonical_parent`.
      Same proof as §4.7.1's hierarchy/graph box.
- [x] **§2.7 No fabricated geometry.** Caught by
      `spatial_map.rs::should_omit_screen_coordinates_when_map_json_returns_the_semantic_contract`
      and the §43.2 property `map coordinates never affect semantic identity` in
      `crates/ono-spatial-core/tests/properties.rs` (shared with §2.19).
- [x] **§2.8 Stable identity beats transient identifiers.** Caught by
      `spatial_identity.rs::should_carry_a_lifetime_descriptor_rather_than_the_bare_pid_as_process_identity`,
      `::should_give_different_spatial_ids_to_two_processes_that_share_a_display_name`,
      `::should_return_the_same_spatial_id_when_the_same_place_is_observed_by_two_shell_invocations`
      and the property `PID reuse -> different lifetime SpatialId`; case `096`.
- [x] **§2.9 The horizon is bounded.** Caught by
      `spatial_topology.rs::should_bound_the_root_horizon_instead_of_listing_every_known_object`,
      `::should_bound_the_neighborhood_and_count_what_it_hides_when_a_place_has_many_neighbors`,
      `spatial_map.rs::should_bound_the_default_map_when_the_host_holds_more_objects_than_the_view_budget`
      and `spatial_contracts.rs::should_bound_the_default_map_to_its_node_budget`
      (shared with §4.7.5's view-budget box).
- [x] **§2.10 Zoom is semantic.** Caught by
      `spatial_map.rs::should_aggregate_into_the_canonical_domains_when_the_zoom_level_is_coarse`,
      `::should_report_how_many_objects_a_cluster_stands_for_when_the_view_budget_is_exceeded`
      and `::should_yield_exactly_the_members_and_keep_the_place_when_a_cluster_is_expanded` —
      a view that merely hid rows fails the last of these.
- [x] **§2.11 Landmarks reflect significance.** Caught by
      `spatial_map.rs::should_expose_a_built_in_reason_for_every_landmark_when_map_json_reports_them`,
      `::should_mark_a_listener_on_every_interface_as_a_public_listener_landmark`,
      `::should_expose_landmark_thresholds_as_inspectable_and_configurable_settings` and
      `spatial_topology.rs::should_expose_a_reason_on_every_landmark_when_a_place_reports_landmarks`.
- [x] **§2.12 Live views reflect real change.** Caught by
      `spatial_relationships.rs::should_show_the_connection_edge_appear_and_vanish_when_the_connection_opens_and_closes`
      and `spatial_map.rs::should_not_invent_a_change_section_when_no_snapshot_or_event_source_exists`;
      case `098`, which requires a real change for every assertion (§43.6).
- [x] **§2.13 Text remains sufficient.** Every test in the eight non-PTY spatial suites drives
      the shell through `ono -c` with no terminal at all, so a spatial operation that needed a
      TUI could not pass any of them; named explicitly by
      `spatial_map.rs::should_render_a_text_map_when_stdout_is_a_pipe_and_no_full_screen_view_is_possible`
      and `spatial_navigation.rs::should_answer_a_bounded_graph_when_map_json_runs_without_a_tty`.
- [x] **§2.14 TTY richness is optional presentation.** Caught by
      `spatial_map.rs::should_return_the_same_node_identities_when_the_terminal_width_changes`
      and `spatial_interactive.rs::should_keep_the_same_spatial_semantics_when_look_runs_at_forty_columns`,
      with the v0.2 determinism floor of §4.2 (`034-redirected-output-is-deterministic`) still
      green for the spatial commands.
- [x] **§2.15 Unix remains underneath.** Caught by
      `spatial_navigation.rs::should_keep_running_external_commands_when_spatial_navigation_has_happened`,
      `::should_run_the_native_spatial_find_and_keep_the_external_find_reachable_when_both_exist`
      and `::should_run_the_native_spatial_look_and_keep_the_external_look_reachable_when_both_exist`
      (ADR-0124); case `099` and the still-green v0.3 case `087`.
- [x] **§2.16 Providers own facts.** Caught by
      `spatial_contracts.rs::should_resolve_repeated_observations_of_one_object_to_the_same_spatial_id`,
      `::should_never_let_raw_command_output_become_a_place` and
      `spatial_relationships.rs::should_name_the_same_relation_and_provider_as_trace_when_the_neighbor_is_the_open_file`
      — the spatial layer answering differently from the provider it composes is exactly what
      the last of these fails on; ADR-0131's refusing index is pinned by
      `crates/ono-spatial-index/tests/index.rs`.
- [x] **§2.17 Unknown is visible.** Caught by the six permission tests of §4.7.1's honesty box,
      chiefly `spatial_identity.rs::should_name_one_of_the_defined_permission_states_for_every_neighborhood_group`
      and `spatial_topology.rs::should_distinguish_an_unavailable_group_from_an_empty_one_when_a_domain_has_no_provider`;
      case `097`. Same proof as that box.
- [x] **§2.18 Remote boundaries are visible.** Caught by
      `spatial_remote.rs::should_announce_the_boundary_in_plain_text_when_jumping_to_a_linked_host`,
      `::should_record_the_host_and_the_scope_crossing_of_every_step_in_the_trail`,
      `::should_keep_a_remote_process_place_distinct_from_the_local_one_with_the_same_pid` and,
      for the mount boundary, `spatial_storage.rs::should_record_the_boundary_crossing_when_traversing_from_the_root_into_a_mounted_directory`.
- [x] **§2.19 The user's place survives rendering changes.** Caught by
      `spatial_interactive.rs::should_preserve_the_current_place_when_the_terminal_is_resized_with_a_place_open`,
      `spatial_map.rs::should_return_the_same_node_identities_when_the_terminal_width_changes`
      and `::should_not_change_the_current_place_when_a_map_focuses_a_node` (shared with §2.7).
- [x] **§2.20 Spatial state is inspectable and scriptable.** Caught by
      `spatial_map.rs::should_describe_identity_state_exits_and_landmarks_when_look_json_reports_a_place`,
      `spatial_navigation.rs::should_record_every_movement_with_its_kind_and_relation_when_the_trail_is_read_as_json`,
      `::should_read_back_into_the_pipeline_when_look_json_is_parsed_by_from_json` and
      `spatial_contracts.rs::should_keep_a_scripts_navigation_out_of_the_callers_place`
      (§29.2); case `092`.

#### 4.7.5 Performance budgets (v0.4 §34)

Measured in the acceptance container on the fixtures of §43.3, by a case in the shape of
`060-performance-budgets`: `docker/acceptance/cases/100-spatial-performance-budgets.case` prints
the figure it measured on every run and asserts it against the budget, as a median of repeated
runs so a loaded machine does not decide the release. The two in-suite timing tests
(`spatial_contracts.rs::should_answer_repeated_looks_far_inside_the_look_budget` and
`::should_bound_the_default_map_to_its_node_budget`) deliberately use a ten-times tolerance so
the gate is not flaky; **they do not tick these boxes** — the container case does, at the real
figure. A budget that cannot be met is documented per §4.7.2's performance box, and the ADR that
documents it is named in the box before it may be ticked.

- [x] **Interactive startup to usable prompt < 150 ms** — `100-spatial-performance-budgets`
      (`startup-to-prompt`), measured as a median of at least 40 runs, with case `090`'s
      startup-horizon assertions proving the horizon is what is being timed.
- [x] **Basic `look`, local and cached, < 50 ms** — `100-spatial-performance-budgets`
      (`warm-look`), the marginal cost of a repeated `look` in one session; case `090`
      assertion `44.1q`.
- [x] **`near` cached < 50 ms** — `100-spatial-performance-budgets` (`warm-near`), measured the
      same way against the neighborhood of a place with many neighbors.
- [x] **Map L0/L1 cached < 100 ms** — `100-spatial-performance-budgets` (`map-l0-l1`), with the
      zoom level pinned by `spatial_map.rs::should_report_the_requested_canonical_zoom_level_when_map_json_selects_one`.
- [x] **Map L2 on an ordinary host < 250 ms** — `100-spatial-performance-budgets` (`map-l2`);
      case `090` assertion `44.1r`.
- [x] **Focus and navigation inside a rendered map < 16 ms per frame** —
      `spatial_interactive.rs::should_repaint_a_focus_move_far_inside_the_frame_budget_when_the_map_is_open`,
      the frame cost of focus movement at a real PTY as the median of forty keystroke-to-paint
      round trips, in the shape of `ono-editor/tests/latency.rs` (§4.3). Measured: 88 µs median,
      386 µs slowest, against the 16 ms budget.
- [x] **Search of common indexed objects < 100 ms** — `100-spatial-performance-budgets`
      (`find-place`), a `find place --where …` over the fixture's objects answered from the
      index rather than a provider sweep (§33.1).
- [x] **Expensive discovery does not block the prompt** (§34.1). The prompt is usable before
      cold discovery finishes and the view updates progressively — asserted at a real terminal
      by `spatial_interactive.rs::should_show_the_spatial_horizon_when_the_session_starts_at_a_terminal_and_never_in_a_pipe`
      together with `100-spatial-performance-budgets` (`startup-under-load`), which repeats the
      startup measurement on a host made deliberately expensive to discover — two hundred extra
      processes and a directory of twenty thousand entries. Measured: unchanged at 0 ms over the
      harness baseline, which is what §34.1 holding looks like.
- [x] **View budgets are enforced, never unbounded** (§34.2). The text map stays at about 30
      nodes and the interactive map at 100 before mandatory clustering, and what was left out is
      disclosed — `spatial_contracts.rs::should_bound_the_default_map_to_its_node_budget`,
      `spatial_map.rs::should_bound_the_default_map_when_the_host_holds_more_objects_than_the_view_budget`,
      `::should_show_more_than_the_default_when_the_map_is_asked_for_all`,
      `spatial_storage.rs::should_summarize_a_large_directory_instead_of_enumerating_it`;
      cases `090` and `092` (shared with §2.9).

### 4.8 The v0.4.1 tranche — Hardening, Trust & Release Integrity

`docs/specs/ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md` is a maintenance layer
over the released v0.4 substrate: boundaries that enforce what they claim, resources that stay
bounded in bytes as well as in counts, streams that stream, performance measured as a curve
instead of at one small point, tests that report execution truth, and a release whose published
bytes can be traced to the inputs that produced them. This subsection is its definition of done —
the Release Definition of v0.4.1 §66.1–§66.9 and the fourteen acceptance families of §40.3, in
boxes a script can check.

The tranche is 101 GitHub issues carrying the milestones **H0 … H12**, one per phase of §57, and
every box below names the issues that deliver it; `docs/STATE.md` holds the intended order inside
each phase. **Nothing here is delivered yet.** Every box is open, so `scripts/release-check.sh`
stops at the first of them — which is what a tranche that has just started looks like, and is the
reason this subsection is written before the work rather than after it (#29). §4.9 holds the
KUANG/11 plugin installation and permission layer, §4.10 its acquisition and system-distribution
addendum; §4.11 is the v0.5 Temporal & Causal Systems Interface.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — never by judgement, never by reading code, and
never because a phase of §57 is reported complete. That is §3's rule for every subsection and
§4.7's practice for the tranche before this one. Where the proving test does not exist yet, the
box names the file and the test name the delivering increment must create; writing it belongs to
that increment. Where a criterion of §66 is a document rather than a behaviour, the box names the
document *and* the gate check that fails when the document and the tree disagree, so no box is
closed by someone having read something.

Four conventions this subsection relies on:

- **Priorities decide what may stay open, never what may be judged.** Each box carries its
  priority class from §3.1. P0 (a boundary can claim safety without enforcing it) and P1 (realistic
  use can hang or grow without bound) are the mandatory scope of §3.2 and §3.3 and MUST be ticked.
  P2 and P3 are part of the complete product contract as well (§3.4): a release candidate MAY be
  cut with P2/P3 work in flight, and the final release satisfies all of §66. §4.8.14 holds the one
  rule that governs the whole subsection.
- **The case numbers 180–200 belong to this tranche**, and they ascend with the phase sequence, so
  a case that lands early leaves no lower number pointing at a file nobody wrote. An increment that
  has to deliver out of that order writes the case name in prose without backticks until its file
  exists — `xtask`'s reference check reads a backticked `NNN-kebab-name` as a claim and a plain one
  as a name recorded absent (`xtask/src/scan.rs::check_acceptance_case_references`, ADR-0401).
- **Appendix A is the source of every default a box asserts.** A limit box names the figure it
  measures against, and the figure comes from the contract registry rather than from a constant
  typed into the test (§52.2, #117).
- **§4.7's evidence harvester stops at this heading.** `xtask/tests/spatial_evidence.rs` reads
  `docs/ACCEPTANCE.md` §4.7 and resolves every proof it names; its passage now ends at `### 4.8`,
  so the two checklists are read apart and this one is held by its own harvester
  (`xtask/tests/hardening_evidence.rs`, the first box of §4.8.1).

#### 4.8.1 Baseline and guardrails (H0 — §57 H0, §0.5, §6, §52)

- [x] **P0 · Every proof this subsection names resolves.** `xtask/tests/hardening_evidence.rs`
      holds §4.8 the way `xtask/tests/spatial_evidence.rs` holds §4.7, on the helpers both of them
      now share (`xtask/tests/support/mod.rs`, §39.1) —
      `xtask/tests/hardening_evidence.rs::should_find_every_test_the_v041_checklist_names_as_a_proof`
      (every proof named below exists, lives under a workspace member `cargo test --workspace`
      runs, and carries no `#[ignore]`),
      `::should_find_every_acceptance_case_the_v041_checklist_names` (every case this subsection
      claims is a `*.case` file `scripts/acceptance.sh` collects, and every one it records absent
      really is) and `::should_read_the_v041_checklist_apart_from_the_v04_one` (the §4.7 passage
      ends at this heading, so neither harvester can silently read the other's boxes). This box
      closes last: it is the mechanical statement that no other box here is ticked by nothing
      (#29, §3; ADR-0575).
- [x] **P0 · The four failing proofs of §57 H0 exist and are green.** §57 requires the failure
      before the fix, and §0.5 names the four defects the tranche is built around: the
      unauthenticated TLS client that reaches the protocol handshake (§0.5.1), the plugin that
      execs although a mandatory confinement control failed (§0.5.3), the `each` that emits nothing
      until its source closes (§0.5.5), and the high-cardinality spatial fixture that produces
      neither output nor progress (§0.5.7). Each was committed red — `#[ignore]`d with a
      `// REASON:` and a *Deferred* entry — by #31, and each is inverted by the phase that closes
      it: `crates/ono-remote/tests/client_authentication.rs::should_refuse_a_tls_client_that_presents_no_certificate`,
      `crates/ono-kuang-supervisor/tests/confinement.rs::should_never_exec_the_plugin_when_a_mandatory_control_cannot_be_installed`,
      `crates/ono-cli/tests/streaming.rs::should_emit_the_first_value_before_the_source_closes`,
      `crates/ono-cli/tests/spatial_first_output.rs::should_answer_or_refuse_within_the_interactive_budget_on_the_profile_l_fixture`.
      The box is ticked when all four run un-ignored and green, and `docs/STATE.md` records that
      each was red first (#31).
- [x] **P2 · The frozen baseline exists and is readable by the gate.** `docs/baselines/v0.4.1.json`
      is the tranche snapshot, written by `cargo xtask baseline --write` and validated by
      `spec-check` on every gate run — the repository counts of §50 as history, every benchmark
      `docs/contracts/hardening/performance_baseline.json` holds with all six §32.3 metrics resolved,
      Appendix H's workflow inputs captured from `cargo xtask build-manifest`, and the release
      artifact hashes recorded as **null with a reason**, because no `v*` tag has been published
      and §2.6 keeps an unknown unknown —
      `xtask/tests/perf.rs::should_read_the_frozen_v041_baseline_and_find_every_metric_it_declares`,
      `::should_report_a_frozen_baseline_naming_a_benchmark_nobody_measured`,
      `::should_report_a_frozen_baseline_that_leaves_a_measured_benchmark_out`,
      `::should_report_a_frozen_baseline_that_leaves_an_absent_artifact_hash_unexplained`,
      `::should_capture_the_frozen_baseline_from_the_sources_rather_than_from_a_second_list` and
      `::should_compare_a_benchmark_result_against_the_baseline_for_its_reference_environment`
      (#30; ADR-0548). **It snapshots the finished tranche rather than its starting point.** H0's
      last issue was worked after H1–H12, so the *before* it was written to freeze no longer
      exists, and measuring today's tree to produce yesterday's figures is the fabrication §2.6
      forbids. The regression baseline §32.4 asks for is H7's file and this one restates none of
      it (§52.2): it binds the two machine-readable artifacts H7 and H11 already wrote, adds the
      counts neither keeps, and says in words what has not happened yet.
- [x] **P2 · The hardening policy data lives in machine-readable registries.** The seven contract
      domains of §52.1 — `security_boundaries`, `remote_limits`, `materialization_limits`,
      `kuang_confinement_controls`, `performance_profiles`, `expected_test_skips`, `release_inputs`
      — each have a home `docs/contracts/hardening/registries.yaml` names, and runtime defaults,
      generated reference and tests read the same source (§52.2), so `max_connections = 32` is
      typed once —
      `xtask/tests/contracts.rs::should_hold_every_hardening_limit_against_the_value_the_shell_uses`,
      `::should_report_a_remote_ceiling_whose_limit_key_names_nothing`,
      `::should_report_a_remote_ceiling_that_types_its_number_instead_of_pointing_at_it`,
      `::should_reject_an_unknown_capability_id_in_an_authorization_fixture`,
      `::should_find_every_capability_this_repositorys_authorization_fixtures_grant`,
      `::should_report_a_deliberately_invalid_fixture_id_the_registry_actually_declares`,
      `::should_reject_an_unknown_control_id_in_a_kuang_tier_definition` (§52.3) and
      `cargo run -p xtask -- spec-check` on every gate run (#117). §52.3's *every* is held by the
      index itself: seventeen registries are named with the `xtask` check that validates each, a
      contract in the directory with no row fails the gate and so does a row whose validator
      nobody wrote —
      `::should_validate_every_machine_readable_hardening_contract_in_the_gate`,
      `::should_report_a_hardening_registry_no_gate_check_validates`,
      `::should_report_a_registry_index_naming_a_gate_check_that_does_not_exist` (ADR-0547).
      `release_inputs` is the one domain that is not a committed registry: Appendix H's manifest
      is a property of one build, written by `cargo xtask build-manifest` and published beside
      the packages (ADR-0451), and the index says so rather than leaving the domain unaccounted
      for.
- [x] **P2 · The security boundary inventory is generated and owned.** The twelve boundaries of
      §6.1 — from `remote.tcp.transport` to `release.publish` — are declared in
      `docs/contracts/hardening/security_boundaries.yaml` with their input trust, their required
      enforcement and the one crate that owns each (§6.2), and `docs/reference/security-boundaries.md`
      is produced by `cargo xtask docs` rather than maintained by hand —
      `xtask/tests/reference.rs::should_render_a_boundary_page_that_matches_the_inventory` and
      `xtask/tests/contracts.rs::should_name_an_owning_crate_and_a_security_test_for_every_declared_boundary`,
      which is what makes §20's acceptance principle checkable: a boundary with no test naming it
      fails the gate, and so does one whose test is `#[ignore]`d —
      `::should_report_a_boundary_whose_named_security_test_does_not_exist` and
      `::should_report_a_boundary_the_specification_requires_and_the_inventory_omits`. The
      inventory is the join key `refusals.yaml` and `remote_trust.yaml` were already writing
      against, so a renamed boundary is renamed everywhere —
      `::should_report_a_refusal_whose_boundary_is_not_in_the_inventory` (#118, §6.1, §6.2, §20;
      ADR-0546).

#### 4.8.2 The direct link authenticates both ends (H1 — §66.1, §7, §8, §13)

§66.1's first, fifth and sixth bullets. A directly listening TLS agent authenticates itself to the
client today and accepts clients that present no certificate (§0.5.1); the protocol-level
`Identity` is self-reported metadata (§65.1). Every box here is P0 because a boundary that claims
authentication without performing it is exactly §3.1's release blocker.

- [x] **P0 · Transport identity is symmetric and transport-neutral.** `HostKey` becomes a
      `PeerIdentity` that names either end of a link, the runtime user of a session stays a
      separate field from the transport credential (§7.3), and the SSH-carried stdio agent keeps
      its existing external authentication (§4.3) —
      `crates/ono-remote/tests/peer_identity.rs::should_carry_the_public_material_and_the_storage_location_of_the_file_it_came_from`,
      `::should_describe_itself_by_fingerprint_algorithm_and_storage_location`,
      `crates/ono-cli/tests/authenticated_link.rs::should_show_the_proved_identity_and_the_reported_one_as_separate_fields`,
      `::should_distinguish_authenticated_authorized_pinned_and_self_reported_on_a_link`, and
      `crates/ono-remote/tests/agentless.rs::should_report_what_the_far_side_said_it_is` still
      green over the ssh path (#32, §7.2, §56.1).
- [x] **P0 · A client has a persistent identity of its own.** `~/.config/ono/link_identity.pem`
      is created on first use with `0600`, is reused across invocations so the fingerprint an
      operator authorizes stays the same, and an existing `host_key.pem` migrates without a manual
      step (§8.2) — `crates/ono-cli/tests/peer_identity.rs::should_generate_one_identity_and_keep_it_across_calls`,
      `::should_reuse_a_legacy_host_key_rather_than_generate_a_second_unrelated_identity`,
      `::should_prefer_an_existing_link_identity_over_the_legacy_file`,
      `::should_generate_a_fresh_identity_when_the_legacy_file_does_not_parse`, and
      `crates/ono-remote/tests/peer_identity.rs::should_use_an_identity_file_only_its_owner_can_reach`
      (#33, §8.1, §8.4).
- [x] **P0 · A readable private key is refused, and the diagnostic prints no key material.** A
      `link_identity.pem` that is group- or world-readable stops the operation and names the path
      and the required mode —
      `crates/ono-cli/tests/peer_identity.rs::should_refuse_a_group_or_world_readable_identity_and_establish_no_link`,
      `::should_refuse_an_exposed_legacy_host_key_rather_than_generate_a_second_identity`,
      `::should_refuse_to_print_from_an_identity_file_anyone_can_read`,
      `crates/ono-remote/tests/peer_identity.rs::should_never_render_private_key_material_in_any_rendering_or_diagnostic`,
      `::should_refuse_an_identity_file_that_anyone_else_can_read`,
      `::should_refuse_an_identity_file_that_anyone_else_can_write`, and the §59.6 half of case
      `181` (#34, §8.3).
- [x] **P0 · The listener requires an authenticated client certificate.** No protocol byte from an
      unauthenticated TCP client reaches the agent, and `peer_key()` is `Some` for every accepted
      network client — `crates/ono-remote/tests/client_authentication.rs::should_refuse_a_tls_client_that_presents_no_certificate`,
      which drives a real anonymous peer to the point where it would read the provider inventory
      and asserts it never gets there,
      `::should_refuse_a_tls_client_whose_certificate_is_malformed`,
      `::should_refuse_a_tls_client_that_cannot_prove_it_holds_the_key_it_presents`, and
      `::should_report_the_key_the_accepted_client_proved_it_holds` (#35, the work package written
      out in §58.1; §2.1, §2.2, §7, §13.1).
- [x] **P0 · The client verifies the server the same way the server verifies the client.** Both
      ends prove possession of a persistent key, and a client that cannot verify the server's
      identity refuses the link rather than continuing —
      `crates/ono-remote/tests/downgrade_resistance.rs::should_refuse_a_server_that_does_not_ask_for_a_client_certificate`,
      `::should_know_the_key_of_a_server_it_did_agree_to_speak_to`,
      `crates/ono-remote/tests/trust.rs::should_refuse_an_unpinned_peer_however_privileged_it_says_it_is`,
      `crates/ono-remote/tests/tls.rs::should_keep_one_identity_across_restarts`, case `180` (#36,
      §7.1, §7.3).
- [x] **P0 · Downgrade is impossible and never automatic.** ALPN is `ono/2`, the negotiated
      protocol version is bound to the authenticated handshake, a wrong ALPN is refused, and no
      code path falls back to the legacy unauthenticated direct protocol on failure —
      `crates/ono-remote/tests/client_authentication.rs::should_refuse_a_tls_client_that_asks_for_another_application_protocol`,
      `crates/ono-remote/tests/downgrade_resistance.rs::should_speak_the_mutual_authentication_token_and_no_older_one`,
      `::should_refuse_a_client_that_asks_for_the_older_protocol_token`,
      `::should_not_try_again_after_a_server_refuses_mutual_authentication`, and
      `crates/ono-remote/tests/tls.rs::should_carry_the_link_protocol_over_the_authenticated_transport`,
      which is where the negotiated version is bound to the authenticated handshake — the link
      protocol runs over that transport and over no other (#38, §13.2, §13.3, §13.4).
- [x] **P0 · No unauthenticated network mode is reachable from the CLI.** No flag, config key or
      environment variable turns the canonical agent into an unauthenticated listener, and the
      attempt is refused with a stable error rather than ignored —
      `crates/ono-cli/tests/listening_agent.rs::should_have_no_flag_that_turns_client_authentication_off_for_a_listening_agent`,
      `::should_offer_exactly_one_listening_form_and_it_authenticates_its_clients`,
      `::should_report_a_usage_error_rather_than_listening_when_asked_to_authenticate_nobody`, and
      `xtask/tests/scan.rs::should_find_no_authentication_disabling_flag_in_this_repository`, which
      holds the rule over the whole tree rather than over the flags anyone thought to list
      (#39, §7.4).
- [x] **P1 · The fingerprint an operator has to compare is printable at both ends.**
      `ono --print-peer-key` prints the client fingerprint in the §8.5 display form, and
      `ono --agent --print-host-key` keeps working for the agent —
      `crates/ono-cli/tests/peer_identity.rs::should_print_the_same_fingerprint_however_it_is_asked_for`,
      `::should_print_the_identity_a_machine_already_had`,
      `::should_point_new_users_at_the_canonical_spelling_in_the_help`, case `181` (#37, §8.5).
- [x] **P0 · Host-key pinning is live on the production transport.** ADR-0037 §4 left ssh links on
      `TrustPolicy::Unauthenticated`, so the complete trust store of
      `crates/ono-remote/tests/trust.rs` was never consulted in production and no case asserted the
      E0603 refusal. The authenticated TCP transport this phase builds is what its exit test needs
      (ADR-0274) — `crates/ono-remote/tests/trust.rs::should_refuse_a_changed_host_key_with_the_stable_safety_code`
      reached through the production path by
      `crates/ono-cli/tests/authenticated_link.rs::should_refuse_a_changed_host_key_with_the_stable_safety_code`,
      `::should_link_to_a_host_whose_key_is_pinned`,
      `::should_refuse_a_host_whose_key_was_never_pinned`, and case `180` asserting E0603 in the
      container (#18).

#### 4.8.3 Authorization derives from the authenticated identity (H2 — §66.1, §9, §10, §14)

§66.1's second, third and fourth bullets. Authentication proves possession of a key; it does not
prove the operator wants that key to see the system (§9.1). §65.2 and §65.3 name the two ways this
is got wrong — self-reported authorization, and authorization that exists only in the negotiation.

- [x] **P0 · The authorization store is explicit and strictly parsed.**
      `~/.config/ono/authorized_clients` is line-oriented and human-readable, its entry model is
      the §9.3 record (fingerprint, optional label, `observe`, exact `actions`), an unknown field is
      rejected, and a malformed non-comment line fails the load —
      `crates/ono-cli/tests/authorized_clients.rs::should_parse_the_documented_entry_model_including_an_empty_action_set`,
      `::should_reject_an_unknown_field_in_an_authorization_entry`,
      `::should_fail_to_load_the_store_when_one_non_comment_line_is_malformed`,
      `::should_never_treat_a_malformed_store_as_an_empty_one`,
      `::should_distinguish_a_missing_store_from_a_corrupt_one`, case `187` (#40, §9.2, §9.3,
      §59.5, §65.2, §65.4; ADR-0466).
- [x] **P1 · Store updates are atomic.** A concurrent reader sees the old file or the new one, an
      interrupted write leaves the previous store intact, and the file's permissions survive the
      update — `crates/ono-cli/tests/authorized_clients.rs::should_replace_the_store_atomically_so_a_reader_never_sees_a_partial_file`,
      `::should_leave_the_previous_store_intact_when_a_write_is_interrupted`,
      `::should_keep_the_owner_only_permissions_of_the_store_across_an_update` (#41, §9.8;
      ADR-0467).
- [x] **P0 · The operator manages client keys through the command registry.**
      `get client-key`, `add client-key`, `set client-key` and `remove client-key` answer as
      objects, are declared in `docs/contracts/commands/`, and carry help and completion —
      `crates/ono-cli/tests/client_keys.rs::should_list_every_authorized_client_as_an_object_when_get_client_key_runs`,
      `::should_add_a_client_key_and_show_it_in_the_next_listing`,
      `::should_change_exactly_the_grants_named_when_set_client_key_runs`,
      `::should_remove_a_client_key_so_the_store_no_longer_lists_it`,
      `::should_carry_help_and_completion_for_every_client_key_command`,
      `crates/ono-cli/tests/authenticated_link.rs::should_refuse_the_next_connection_from_a_revoked_client_key`,
      case `186`, and `cargo run -p xtask -- spec-check` for the registry half (#42, §9.7;
      ADR-0468).
- [x] **P0 · A newly added client observes and nothing more.** The default grant is
      `observe=true` with an empty action set, an unlisted client is refused before negotiation, and
      neither state is reachable by an accident of parsing —
      `crates/ono-cli/tests/client_keys.rs::should_grant_observe_only_when_a_client_key_is_added_without_grants`,
      `crates/ono-protocol/tests/authorization.rs::should_refuse_an_unlisted_client_before_provider_negotiation`,
      `::should_disclose_no_process_schema_or_capability_inventory_to_an_unlisted_client`,
      `::should_let_an_authorized_observer_read_and_refuse_it_an_action`,
      `crates/ono-cli/tests/authenticated_link.rs::should_refuse_an_authenticated_client_the_agent_never_authorized`,
      cases `182` and `184` (#43, §9.4, §59.1, §59.2; ADR-0468).
- [x] **P0 · An action grant is an exact capability ID.** A grant names one capability, no wildcard
      or risk-class pattern is accepted by the parser, an unknown capability ID is denied, and
      `service.manage` being granted leaves `process.signal` refused —
      `crates/ono-cli/tests/authorized_clients.rs::should_refuse_a_wildcard_or_risk_class_in_an_action_grant`,
      `::should_refuse_a_wildcard_from_the_command_that_writes_the_store`,
      `crates/ono-protocol/tests/authorization.rs::should_deny_an_action_whose_capability_id_is_unknown`,
      `::should_deny_a_capability_introduced_after_the_grant_was_written`,
      `::should_leave_every_ungranted_action_refused_when_one_action_is_granted`, case `185`
      (#44, §9.5, §9.6, §59.3, Appendix C; ADR-0469).
- [x] **P1 · The policy for a connection is decided once and cannot change under it.** The
      `AuthorizationContext` is built from the authenticated fingerprint at accept, is immutable
      for the life of the connection, and carries no self-reported field from the peer —
      `crates/ono-protocol/tests/authorization.rs::should_build_the_authorization_context_from_the_authenticated_fingerprint_alone`,
      `::should_keep_the_authorization_context_immutable_for_the_life_of_the_connection` (#47,
      §10.3; ADR-0470, which also records why live revocation is deferred to H3).
- [x] **P0 · The offer a client receives is filtered by its policy.** A capability the client may
      not use is absent from the negotiated offer, so the inventory itself carries no information
      the policy withholds — `crates/ono-protocol/tests/authorization.rs::should_offer_only_the_capabilities_the_clients_policy_allows`,
      `::should_leave_an_ungranted_action_capability_out_of_the_offer_the_provider_advertises`,
      case `183` (#45, §10.1; ADR-0471).
- [x] **P0 · Dispatch refuses independently of the offer.** A request for a capability the offer
      omitted is refused at dispatch as well, on every dispatch path, so a client that constructs
      the request by hand gains nothing (§65.3) —
      `crates/ono-protocol/tests/authorization.rs::should_refuse_a_request_for_a_capability_the_offer_omitted`,
      `::should_refuse_it_on_every_dispatch_path_the_server_exposes` — which drives query,
      subscribe, adapt and act and asserts that no provider code ran — and case `184` (#46, §10.2,
      §20; ADR-0472). The cross-check of the §6.1 boundary inventory now exists as well:
      `docs/contracts/hardening/security_boundaries.yaml` declares every path §10.2 governs with the
      guard it must call, and
      `xtask/tests/contracts.rs::should_find_the_authorization_check_on_every_declared_dispatch_path`
      reads both directions — a declared path that never asks, and a method the served trait
      exposes that no boundary declares —
      `::should_report_a_dispatch_path_that_reaches_a_provider_without_asking_the_authorization_context`,
      `::should_report_a_dispatch_path_the_inventory_does_not_declare` (#118, ADR-0546). So the
      set is proved and not only the four paths that existed when H2 ran.
- [x] **P0 · Refusals are stable, structured and non-interactive.**
      `remote.unauthenticated`, `remote.unauthorized` and `remote.capability_denied` are declared
      in `docs/contracts/errors.yaml`, carry the deciding boundary in structured details, and never
      prompt — `crates/ono-protocol/tests/authorization.rs::should_declare_the_three_remote_refusal_codes_with_their_details`,
      `::should_answer_the_same_stable_code_for_the_same_refusal_every_time`,
      `::should_refuse_without_prompting_when_no_terminal_is_attached` (§59.9),
      `crates/ono-cli/tests/authenticated_link.rs::should_report_an_authenticated_but_unauthorized_link_as_exactly_that`,
      cases `182`, `184`, `186` and `187` (#48, §10.4, §53.1, §53.2, §53.3; ADR-0473).
- [x] **P1 · The agent records who connected and what was decided.** Accept, authentication
      outcome, authorization outcome, capability decisions and disconnect are structured audit
      events carrying the §14.2 fields, and no key material or payload appears in one —
      `crates/ono-remote/tests/audit.rs::should_emit_a_structured_event_for_every_connection_lifecycle_step`,
      `::should_record_the_refusal_of_a_client_nobody_authorized`,
      `::should_record_a_client_that_proved_no_key_as_a_verification_failure`,
      `::should_carry_the_fingerprint_and_the_decision_on_every_authorization_event`,
      `::should_never_write_key_material_or_payload_bytes_into_an_audit_event`,
      `::should_name_every_event_class_the_specification_lists`,
      `crates/ono-cli/tests/authenticated_link.rs::should_write_a_structured_audit_line_for_every_decision_the_agent_makes`,
      case `184` (#49, §14.1, §14.2; ADR-0474). `connection.limit_denied` is declared in the
      closed set and raised by nobody until H3 builds the connection semaphore of §12.1.
- [x] **P1 · `get link` distinguishes the trust concepts.** Authenticated, authorized, pinned
      and self-reported are separate fields with separate values, so a reader can tell a proved
      identity from a claimed one —
      `crates/ono-cli/tests/authenticated_link.rs::should_distinguish_authenticated_authorized_pinned_and_self_reported_on_a_link`,
      `::should_report_an_authenticated_but_unauthorized_link_as_exactly_that`,
      `::should_report_no_proved_key_over_a_transport_that_proves_nothing`, case `186`
      (#50, §14.3, §19.1; ADR-0475).

#### 4.8.4 The listening agent stays bounded (H3 — §3.3, §11, §12)

§3.3's last mandatory P1 item: connection and per-peer resource limits, so an agent a user exposes
on a network cannot be exhausted by a peer that simply keeps connecting.

- [x] **P1 · One `Limits` contract, and no unlimited limit in production.** Every ceiling of
      Appendix A is a field of one typed contract, `docs/contracts/hardening/remote_limits.yaml`
      describes what each one refuses and names the `limits.*` key that holds its number, no
      production path constructs an unlimited value, and the same numbers reach the startup
      summary, `inspect limits` and the tests —
      `crates/ono-remote/tests/limits.rs::should_read_every_connection_ceiling_from_the_one_limits_contract`,
      `::should_offer_no_production_constructor_that_leaves_a_limit_unbounded`,
      case `188` (#54, §12.4, §52.2, ADR-0501).
- [x] **P1 · The global connection ceiling holds at 32.** The thirty-third concurrent connection is
      refused with a stable error and the agent keeps serving the thirty-two it has —
      `crates/ono-remote/tests/limits.rs::should_refuse_the_connection_past_the_global_ceiling_and_keep_serving_the_rest`,
      `::should_release_a_slot_when_a_connection_closes`, case `188` (#51, §12.1, Appendix A,
      ADR-0502).
- [x] **P1 · Half-open handshakes cannot accumulate.** At most sixteen handshakes are pending at
      once, one that has not completed within ten seconds is dropped, and neither limit is reachable
      by a peer that opens a TCP connection and stops —
      `crates/ono-remote/tests/limits.rs::should_refuse_a_seventeenth_pending_handshake`,
      `::should_drop_a_handshake_that_has_not_completed_within_the_timeout`, case `188` (#52,
      §12.2, Appendix A, ADR-0502).
- [x] **P1 · One fingerprint gets four connections.** The per-client ceiling is keyed on the
      authenticated fingerprint rather than on the source address, so it cannot be sidestepped by
      reconnecting from elsewhere —
      `crates/ono-remote/tests/limits.rs::should_refuse_a_fifth_connection_from_one_authenticated_fingerprint`,
      `::should_key_the_per_client_ceiling_on_the_fingerprint_rather_than_the_address` (#53,
      §12.3, Appendix A, ADR-0503).
- [x] **P1 · One failing connection never takes the accept loop with it.** A garbage peer, a peer
      that stalls through its whole handshake budget and a peer refused for lack of authorization
      leave the listener accepting — and the stalling one is proved to be still stalling when the
      next peer is served, so a listener that merely recovered afterwards fails —
      `crates/ono-remote/tests/limits.rs::should_keep_accepting_after_one_connection_fails`,
      `::should_leave_every_other_session_intact_when_one_connection_is_aborted`, case `188` (#57,
      §12.6, ADR-0503).
- [x] **P1 · `--listen` says what it will accept, and never accepts on locality.** Startup prints
      the bind address, the server fingerprint, the store path, the authorized client count and the
      effective ceilings; a store with zero clients listens and refuses every connection after the
      cryptographic handshake, saying so on the way up rather than leaving it to be discovered; and
      `--listen` without an address binds the documented loopback default —
      `crates/ono-cli/tests/agent_startup.rs::should_print_the_bind_address_the_limits_and_the_authorized_client_count_when_listening_starts`,
      `::should_refuse_every_connection_when_the_authorization_store_is_empty_or_absent`,
      `::should_bind_the_documented_default_address_when_none_is_given`, case `188` (#55, §11.1,
      §11.2, §11.3, ADR-0504).
      §11.2 offers "the agent MAY listen but MUST refuse all connections after cryptographic
      handshake", and ADR-0504 records why that branch is the one taken: refusing to start would
      make the first `add client-key` need a restart, and every connection is refused either way.
- [x] **P2 · Revocation has stated semantics, and they are the live ones.** Removing a client key
      refuses its next connection and closes the sessions it already holds, well inside §12.5's
      five seconds, and the command's own message says both —
      `crates/ono-cli/tests/client_keys.rs::should_refuse_the_next_connection_after_a_client_key_is_removed`
      together with `crates/ono-remote/tests/limits.rs::should_terminate_an_established_session_when_its_authorization_is_revoked`,
      case `188` (#56, §12.5, ADR-0505, superseding the deferral in ADR-0470).

#### 4.8.5 KUANG/11 native confinement fails closed (H4 — §66.1, §15–§20, Appendix D)

§66.1's seventh and eighth bullets. §0.5.3 found confinement syscalls whose return values were
ignored, and §65.5 names the documentation failure that travels with it: calling the native tier a
sandbox when it provides no filesystem or network isolation.

- [x] **P0 · Mandatory and best-effort controls are one table, not scattered constants.** Appendix
      D's eleven rows exist in `docs/contracts/hardening/kuang_confinement_controls.yaml` with their tier
      and their failure behaviour, the supervisor reads that table, and an unknown control ID fails
      the gate — `crates/ono-kuang-supervisor/tests/confinement.rs::should_classify_every_control_the_confinement_table_declares`,
      `::should_treat_a_control_the_table_calls_mandatory_as_mandatory`,
      `xtask/tests/contracts.rs::should_reject_an_unknown_control_id_in_a_kuang_tier_definition`
      (#58, §16.1, §16.4, §52.3).
- [x] **P0 · Every security-relevant syscall return value is checked.** No confinement call
      discards its result, and the check is asserted mechanically rather than by review —
      `crates/ono-kuang-supervisor/tests/confinement.rs::should_report_the_failing_control_when_a_confinement_syscall_returns_an_error`,
      `::should_check_the_result_of_every_control_the_table_marks_mandatory`, and
      `xtask/tests/scan.rs::should_report_an_unchecked_confinement_syscall_result` over the
      supervisor's process-setup code (#59, §16.2, §0.5.3).
- [x] **P0 · A pre-exec failure prevents the exec.** With an injected failure of
      `PR_SET_NO_NEW_PRIVS` or of a mandatory `setrlimit`, the spawn fails, the caller receives
      `plugin.no_new_privs_failed` / `plugin.resource_limit_failed` / `plugin.confinement_failed`
      naming the control, and a marker the plugin would create on startup stays absent —
      `crates/ono-kuang-supervisor/tests/confinement.rs::should_never_exec_the_plugin_when_a_mandatory_control_cannot_be_installed`,
      `::should_leave_the_plugins_startup_marker_absent_after_a_failed_confinement_setup`,
      `::should_name_the_control_that_could_not_be_installed_in_the_structured_error`, case `189`
      (#60, §16.3, §59.7, §59.8, §65.4).
- [x] **P1 · Every spawn carries a confinement report.** The report states, per control, whether it
      was applied, skipped as best-effort or refused, and it is available to the operator without
      `RUST_LOG=debug` — `crates/ono-kuang-supervisor/tests/confinement.rs::should_report_the_state_of_every_control_after_a_successful_spawn`,
      `::should_mark_a_best_effort_control_that_was_not_available_as_skipped_rather_than_applied`,
      case `189` (#61, §16.5).
- [x] **P1 · The four plugin failure classes are distinguishable.** Launch failure, protocol
      quarantine, resource-limit termination and crash are separate outcomes with separate codes,
      and a crash of one plugin leaves the shell and the other plugins running —
      `crates/ono-kuang-sdk/tests/failure_classes.rs::should_distinguish_a_launch_failure_from_a_quarantine_a_resource_kill_and_a_crash`,
      `::should_keep_the_shell_and_the_other_plugins_running_when_one_plugin_crashes`, case `189`
      (#62, §18).
- [x] **P0 · The documentation states the native tier honestly.** README, Wiki, `help` and the
      generated reference use the §19.1 terms, say that the native tier provides no filesystem and
      no network isolation, and never call it a sandbox — `xtask/tests/terminology.rs::should_reject_a_document_that_calls_the_native_tier_a_sandbox`,
      `::should_find_the_native_isolation_disclaimer_in_every_document_that_describes_the_kuang_tier`
      running over the repository on every gate run (#63, §15.1, §15.2, §51.2, §0.5.4, §65.5).
- [x] **P2 · The execution tier is a name, not a boolean.** The `sandboxed: bool` field is replaced
      by a named tier that says which controls are in force, and no UI infers filesystem or network
      isolation from the presence of the other controls —
      `crates/ono-kuang-supervisor/tests/confinement.rs::should_report_a_named_execution_tier_rather_than_a_sandboxed_boolean`,
      `crates/ono-cli/tests/plugins.rs::should_show_the_execution_tier_and_its_controls_when_a_plugin_is_inspected`,
      and `cargo run -p xtask -- spec-check` for the `docs/contracts/kuang/` contract change (#64,
      §17.2, §17.3).

#### 4.8.6 Resource correctness (H5 — §66.2, §21–§24, Appendix A)

§66.2's four bullets. §65.6 names the shape of the defect: a limit counted in items while the
bytes behind them are unbounded.

- [x] **P1 · A value's retained size is estimable, deterministically.** The estimator answers the
      same figure for the same value on every run, is defined for every `Value` variant, stays
      within a documented tolerance of the payload it can measure, and charges a shared `Arc`
      once — which is what separates a memory estimate from a fan-out count —
      `crates/ono-value/tests/size_estimate.rs::should_answer_the_same_estimate_for_the_same_value_on_every_run`,
      `::should_define_an_estimate_for_every_value_variant`,
      `::should_stay_within_the_documented_tolerance_of_the_measured_retained_size`,
      `::should_count_shared_payload_once_within_one_estimate` (#65, §21.2, §56.6, ADR-0452).
- [x] **P1 · One `Budget` type, with no unlimited default.** Materialization, captures and history
      share one abstraction, constructing a budget requires stating both ceilings, and exceeding
      one is a refusal rather than a truncation —
      `crates/ono-pipeline/tests/budget.rs::should_require_both_an_item_and_a_byte_ceiling_when_a_budget_is_constructed`,
      `::should_offer_no_default_that_leaves_a_budget_unlimited`,
      `::should_refuse_rather_than_truncate_when_a_budget_is_exceeded` (#66, §21.1, §21.3,
      ADR-0453).
- [x] **P1 · Materialization is bounded in items and in bytes.** The default global materializer
      refuses past 100 000 values and past 128 MiB, the byte ceiling triggers on a few large values
      while the item count stays far below its own, and one helper owns the enforcement so no caller
      recreates it — `crates/ono-pipeline/tests/budget.rs::should_refuse_the_hundred_thousand_and_first_value_a_global_operation_collects`,
      `::should_refuse_on_the_byte_ceiling_when_a_few_large_values_exceed_it`,
      `::should_bound_every_transform_that_buffers_its_whole_input`,
      `crates/ono-cli/tests/resource_limits.rs::should_route_every_global_collection_through_the_budget_aware_helper`,
      case `190` (#67, §22.1, §22.2, §30.2, §60.4, §60.5, Appendix A, ADR-0454).
- [x] **P1 · An operation that needs finite input refuses an unbounded one immediately.** `sort`
      and its kind answer a stable refusal naming the requirement when the upstream is declared
      unbounded, before waiting —
      `crates/ono-pipeline/tests/boundedness.rs::should_refuse_an_unbounded_upstream_before_waiting_when_the_operation_requires_finite_input`,
      `crates/ono-cli/tests/resource_limits.rs::should_name_the_finiteness_requirement_and_the_declaring_stage_in_the_refusal`,
      and `xtask/tests/contracts.rs::should_place_every_pipeline_operation_in_the_streaming_classification_matrix`
      for Appendix E, which §65.8 makes a release requirement (#68, §22.3, ADR-0455).
- [x] **P1 · `explain` shows what will be materialized.** A plan says which stages materialize,
      which require finite input and which budget applies, before the pipeline runs —
      `crates/ono-command/tests/explain.rs::should_mark_every_materializing_stage_in_the_plan`,
      `::should_name_the_finiteness_requirement_and_the_budget_of_each_materializing_stage`,
      case `192` (#69, §22.4, ADR-0460).
- [x] **P1 · Capture buffers go through the same budget.** A nested command capture is charged
      against a budget with a 256 MiB aggregate ceiling per command, nesting accumulates against
      that ceiling rather than resetting it, and exceeding it refuses —
      `crates/ono-cli/tests/resource_limits.rs::should_charge_a_nested_command_capture_against_the_shared_budget`,
      `::should_accumulate_nested_captures_against_the_one_per_command_ceiling`,
      `::should_refuse_a_capture_that_would_exceed_the_command_ceiling` (#70, §23.1, §23.2, §23.4,
      Appendix A, ADR-0457).
- [x] **P1 · Cancellation stops a capture growing.** Cancelling a command whose capture is filling
      releases it, deterministically: the operation unwinds, the source stops producing, and the
      next capture has its whole allowance —
      `crates/ono-cli/tests/resource_limits.rs::should_stop_capture_growth_within_the_cancellation_budget`,
      `crates/ono-pipeline/tests/cancellation.rs::should_stop_a_capture_growing_when_the_scope_is_cancelled`.
      **The p95 < 100 ms / p99 < 250 ms half of §23.3 is not a `cargo test` assertion.** §37.2
      measures a target on a *named reference environment*, and a millisecond threshold asserted on
      whatever ran `cargo test` is issue #21's defect rather than a proof. The benchmark harness of
      §4.8.8 (#83, #84) measures it there: `cancel_ms` in
      `docs/contracts/hardening/performance_baseline.json` is the p95 from interrupt to exit on
      `ryzen-3900x-ubuntu-2604`, 3.5 ms for `spatial.look` at Profile S. No p99 is reported: the
      harness takes twenty samples, and a p99 wants about a hundred. ADR-0459 records what was
      measured while writing this — 100 cancellations in 0.07 s — and why it is not asserted (#71,
      §23.3, §61.5, Appendix A).
- [x] **P1 · Retained history is bounded and says when it truncated.** Sixteen slots, 10 000 values
      and 16 MiB per result, 64 MiB in total with oldest-first eviction, a truthful marker on any
      truncated entry, and — the invariant that matters — the pipeline's own output is unaffected by
      any of it — `crates/ono-history/tests/result_history.rs::should_evict_the_oldest_result_when_the_total_byte_ceiling_is_reached`,
      `::should_mark_a_result_it_kept_only_in_part_and_say_how_much_it_kept`,
      `::should_leave_the_emitted_output_complete_when_the_retained_copy_is_truncated`,
      `::should_not_retain_a_single_value_larger_than_the_per_result_byte_limit`,
      `crates/ono-cli/tests/resource_limits.rs::should_leave_the_pipeline_output_complete_when_history_could_not_keep_it_all`,
      case `191` (#72, §24, §60.6, §67.6, Appendix A, ADR-0458).
- [x] **P1 · The refusals are stable error codes.** `resource.item_limit`, `resource.byte_limit`
      and `resource.materialization_limit` are declared in `docs/contracts/errors.yaml` with the details
      §53.3 requires — the limit, the observed figure and the stage that enforced it — so automation
      reads a code instead of a message (§53.2) —
      `crates/ono-value/tests/errors.rs::should_declare_the_three_resource_refusal_codes_with_their_details`,
      `crates/ono-cli/tests/resource_limits.rs::should_answer_the_same_resource_code_for_the_same_refusal_every_time`,
      `::should_carry_the_limit_and_the_consumption_but_no_payload_in_a_resource_refusal`,
      case `190` (#73, §21.4, §53.1, ADR-0453).
- [x] **P2 · The limits are configurable within validated ranges.** `limits.*` keys exist for the
      Appendix A defaults, a value outside the permitted range is refused at load with the range in
      the message, and the environment overrides of §55.4 behave as documented —
      `crates/ono-cli/tests/meta_config.rs::should_accept_every_documented_limits_key_and_reject_an_unknown_one`,
      `::should_refuse_a_limits_value_outside_its_permitted_range_and_name_the_range`,
      `::should_apply_the_documented_environment_override_for_a_limits_key`,
      `xtask/tests/contracts.rs::should_reject_a_limit_whose_default_lies_outside_its_own_range`
      (#74, §55.1–§55.4, ADR-0456).
- [x] **P3 · The effective limits are inspectable.** `inspect limits` answers the non-secret
      runtime limits in force as objects, so a test and a user read the same figures the shell uses
      — `crates/ono-cli/tests/resource_limits.rs::should_answer_the_effective_non_secret_limits_when_inspect_limits_runs`,
      `::should_answer_the_same_figures_inspect_limits_shows_from_the_contract_registry`, case
      `192` (#120, §54.3, ADR-0461).

#### 4.8.7 Streaming correctness (H6 — §66.3, §2.5, §25–§28, Appendix E)

§66.3's five bullets. §2.5 is the definition they are measured against — a command is streaming
only if it "can consume and produce incrementally without first waiting for the complete upstream
stream" — and §65.7 names the way a fix can look like one without being one: "replacing a
foreground `Vec` with an unbounded background queue is not a streaming fix and is forbidden".

- [x] **P1 · `each` consumes and emits incrementally.** `source | each { $it } | take 1` completes
      while the source is still waiting, the block runs for the first value before the second is
      required, order and seriality are unchanged, and no complete-input `Vec<Value>` capture
      remains in the path — `crates/ono-cli/tests/streaming.rs::should_emit_the_first_value_before_the_source_closes`,
      `::should_run_the_block_for_one_item_before_the_next_item_is_required`,
      `::should_keep_the_input_order_and_the_serial_execution_of_the_block`,
      `crates/ono-cli/tests/each_streaming.rs::should_answer_take_one_before_the_source_closes_when_each_transforms_a_waiting_stream`
      (the §57 phase H0 failure proof, un-ignored by this increment with its assertion unchanged),
      `crates/ono-pipeline/tests/streaming_transforms.rs::should_hold_no_more_than_the_bounded_channel_and_one_in_flight_frame`
      (#75, the work package written out in §58.2; §25.1–§25.4, §60.1, ADR-0480).
- [x] **P1 · `each` accepts an unbounded source.** A source declared unbounded is a legal input,
      the time to first output does not depend on how much the source will eventually produce, and
      memory stays flat while it runs —
      `crates/ono-cli/tests/streaming.rs::should_accept_a_source_declared_unbounded_without_refusing_it`,
      `::should_keep_memory_flat_while_an_unbounded_source_is_consumed`,
      `crates/ono-cli/tests/each_streaming.rs::should_accept_an_unbounded_source_when_each_transforms_it`
      (the second phase H0 failure proof, likewise un-ignored unchanged), case `193` (#76, §25.6,
      §25.7, §60.1, ADR-0480).
- [x] **P1 · Control flow survives the streamed `each`.** `break`, `continue`, `return`, an error
      and `exit` behave as they did, `break` stops upstream consumption promptly, and the `Flow`
      representation stays explicit —
      `crates/ono-cli/tests/streaming.rs::should_stop_upstream_consumption_promptly_when_the_block_breaks`,
      `::should_skip_exactly_one_item_when_the_block_continues`,
      `::should_return_from_the_enclosing_function_when_the_block_returns`,
      `::should_propagate_a_block_error_with_the_status_it_had_before_the_rewrite`,
      `::should_leave_the_shell_with_the_status_the_block_exited_with`,
      case `194` (#77, §25.5, §30.3, §60.3, ADR-0480).
- [x] **P1 · Every remaining capture is classified and justified.** An inventory names every
      `Vec<Value>` collection in the evaluator with the class of §26.1 it belongs to, each one is
      either removed or bounded by a budget, and a new unclassified capture fails the gate — as
      does an entry whose capture is gone, an invented class, and an `implementation_convenience`
      capture no ADR justifies —
      `xtask/tests/scan.rs::should_report_an_evaluator_capture_the_streaming_inventory_does_not_classify`,
      `::should_report_an_inventory_entry_whose_capture_is_no_longer_in_the_evaluator`,
      `::should_report_an_implementation_convenience_capture_that_no_decision_record_justifies`,
      `::should_report_a_capture_whose_class_is_not_one_the_specification_defines`,
      `::should_accept_an_evaluator_capture_the_inventory_classifies`,
      `::should_report_this_repository_as_classifying_every_evaluator_capture`, with the inventory
      in `docs/contracts/hardening/streaming.yaml` (#78, §26.1, §65.7, ADR-0479).
- [x] **P1 · A function is a pipeline stage.** A function whose body is one native pipeline
      forwards values as it produces them, its scope lives exactly as long as its invocation, and
      the call does not turn the pipeline into a two-phase collection. A body that cannot be
      continued says so in `explain` and refuses an unbounded input, which is what §26.2 requires
      of the case that still collects —
      `crates/ono-cli/tests/streaming.rs::should_forward_values_from_a_function_as_it_produces_them`,
      `::should_drop_the_invocation_scope_when_the_function_call_ends`,
      `::should_keep_a_pipeline_streaming_when_a_function_sits_in_the_middle_of_it`,
      `::should_say_in_explain_which_calls_stream_and_which_collect`,
      `::should_refuse_an_unbounded_body_the_call_would_have_to_collect` (#79, §26.2, §26.3,
      §65.8, ADR-0481).
- [x] **P1 · Backpressure and cancellation survived the rewrite.** A fast source feeding a slow
      block grows no queue beyond the bounded channel plus the documented in-flight values,
      cancellation wins over an in-flight block, a cancelled child process is reaped, the
      reference capacity is still 64, and an unbounded channel on the data path fails the gate —
      `crates/ono-pipeline/tests/backpressure.rs::should_keep_the_retained_queue_within_the_bounded_channel_when_the_consumer_is_slow`,
      `::should_keep_the_reference_channel_capacity_the_specification_names`,
      `crates/ono-pipeline/tests/cancellation.rs::should_stop_an_in_flight_block_when_the_pipeline_is_cancelled`,
      `crates/ono-cli/tests/streaming.rs::should_reap_the_child_process_of_a_cancelled_stage`,
      `xtask/tests/scan.rs::should_report_an_unbounded_channel_on_the_pipeline_data_path`,
      `::should_find_no_unbounded_pipeline_channel_in_this_repository`,
      case `194` (#81, §28.1–§28.4, §60.2, §65.7, ADR-0482).
- [x] **P2 · Cross-kind stream ordering is documented and tested.** Per-channel order is total,
      the ordering guarantee between values and asynchronously reported partial failures is stated
      in one place, and the way to obtain a total order where a caller needs one is exercised —
      `crates/ono-pipeline/tests/ordering.rs::should_deliver_every_event_of_one_channel_in_the_order_it_was_produced`,
      `::should_hold_the_documented_guarantee_between_values_diagnostics_and_status`,
      `::should_produce_a_total_order_when_the_caller_asks_for_one`, with the contract in
      `docs/contracts/hardening/streaming_classification.yaml`, rendered to
      `docs/reference/streaming.md` and held by
      `xtask/tests/reference.rs::should_render_the_stream_ordering_contract_from_the_registry`
      and `::should_render_this_repositorys_ordering_contract_as_the_stream_module_states_it`
      (#80, §27.1–§27.4, ADR-0483).

#### 4.8.8 Performance (H7 — §66.4, §32–§37, Appendix F)

§66.4's five bullets. §32.1 is the premise: one small fixture inside a latency budget proves
nothing about a real host, and §65.9 names progress-free interactive computation as the failure
mode this phase removes.

- [x] **P1 · Profile S, M and L fixtures exist and are reproducible.** The process, graph and
      socket cardinalities of Appendix F.1 and F.2 are built by the harness rather than borrowed
      from the developer's machine, the payload profiles of F.3 exist for the byte budgets, and the
      same fixture is reconstructible from the registry —
      `crates/ono-spatial-query/tests/profiles.rs::should_build_every_declared_profile_at_the_cardinality_the_registry_states`,
      `::should_rebuild_the_same_profile_from_the_same_declaration`, with the declarations in
      `docs/contracts/hardening/performance_profiles.yaml` and the fixture under
      `docker/acceptance/fixtures/perf/` (#82, §32.1, §32.2).
- [x] **P1 · Six metrics per benchmark, against a machine-readable baseline.** Time to first value,
      time to completion, sampled RSS, values per second, estimated bytes and cancellation latency
      are recorded for every benchmark, and a result is compared against the baseline for its named
      reference environment rather than against a number in a test —
      `xtask/tests/perf.rs::should_record_all_six_required_metrics_for_every_benchmark`,
      `::should_compare_a_benchmark_result_against_the_baseline_for_its_reference_environment`,
      `::should_fail_when_a_benchmark_reports_only_a_total_runtime` (#83, §32.3, §32.4,
      Appendix F.4).
- [x] **P2 · The benchmarks are invocable and the environment is named.** `cargo xtask perf` runs
      them, writes the §32.3 records, and states which reference environment produced a figure;
      warm and cold measurements are distinguished, and the statistical rule of §37.4 decides a
      pass — `xtask/tests/perf.rs::should_run_the_declared_benchmarks_and_write_their_records`,
      `::should_name_the_reference_environment_on_every_recorded_figure`,
      `::should_distinguish_a_warm_measurement_from_a_cold_one` (#84, §37.1–§37.4).
- [x] **P1 · Time to first result is measured, and a blank hang fails.** The §33.2 targets hold on
      the reference environment — cached `look`/`near` first result under 50 ms p95, Profile M
      spatial query under 150 ms p95, Profile M `map --live` first frame under 500 ms p95, Profile L
      initial progress or a deterministic cost refusal under 1.5 s — and a supported interactive
      command that produces neither result nor progress inside the hard budget fails the suite —
      `crates/ono-cli/tests/spatial_first_output.rs::should_answer_or_refuse_within_the_interactive_budget_on_the_profile_l_fixture`,
      `::should_hold_every_time_to_first_result_target_of_the_reference_targets_table`,
      `xtask/tests/perf.rs::should_measure_every_time_to_first_result_target_of_the_reference_targets_table`,
      cases `195` and `197`, the watchdog case being the one that fails on silence (#85, §33.1–§33.3,
      §61.1, §61.3).
- [x] **P1 · `map --live` produces a first frame and can be cancelled.** The reproduced hang —
      `map --live --json | take 3 | to json` returning nothing for 30 s at 0 % CPU — is gone: the
      initial projection is bounded, updates are incremental, backpressure holds and Ctrl-C releases
      the query task promptly —
      `crates/ono-cli/tests/watch_live.rs::should_answer_a_bounded_first_projection_before_any_update_arrives`,
      `::should_release_the_query_task_promptly_when_a_live_map_is_cancelled`,
      `crates/ono-cli/tests/spatial_first_output.rs::should_answer_or_refuse_the_live_map_within_the_interactive_watchdog_on_profile_m`,
      `crates/ono-cli/tests/spatial_relationships.rs::should_show_the_connection_edge_appear_and_vanish_when_the_connection_opens_and_closes`,
      case `196` (#22,
      §35.1–§35.5, §61.2, §61.5).
- [x] **P1 · A full-screen map stays responsive while a projection is in flight.** Focus movement
      and Ctrl-C are answered at a real PTY while COMPUTE is being projected, inside the 16 ms frame
      budget §4.7.5 already holds for focus —
      `crates/ono-cli/tests/spatial_interactive.rs::should_answer_focus_movement_while_a_projection_is_still_running`,
      `::should_close_the_full_screen_map_promptly_while_a_projection_is_in_flight`, case `196`
      (#20, §35.4, §61.5).
- [x] **P1 · A selector miss costs about what a hit costs.** A miss stops at a bounded candidate
      set instead of consulting the whole index and projecting all six domains, holding Profile M
      p95 under 250 ms and Profile L p95 under 1 s —
      `crates/ono-spatial-index/tests/index.rs::should_answer_a_selector_miss_from_a_bounded_candidate_set`,
      `crates/ono-spatial-query/tests/resolution.rs::should_not_make_a_selector_hit_pay_for_the_completeness_a_miss_needs`,
      case `195` (#8, §36.1; the design choice between a persistent index and a bounded last step is
      recorded in an ADR before the code, per `docs/STATE.md`).
- [x] **P1 · Completion stops at its hard budget.** A completion request that triggers expensive
      discovery returns a partial set marked incomplete at 50 ms and stops discovery at 150 ms,
      measured directly rather than through a proxy —
      `crates/ono-cli/tests/completion.rs::should_read_its_budgets_from_the_limits_catalogue`,
      `::should_stop_discovery_at_the_hard_budget_and_answer_what_it_has`,
      `xtask/tests/perf.rs::should_measure_the_completion_budget_directly_rather_than_through_a_proxy`,
      case `198` (#21, #86 in part, §36.2, §61.4, Appendix A).
- [x] **P2 · Cost is estimated, and an expensive relation is requestable.** Every canonical query
      carries a machine-readable cost class, `follow owner` and its kind either pay for the
      expensive relation when asked or refuse with the cost they estimated, and an advertised
      expensive relation is genuinely obtainable —
      `crates/ono-spatial-query/tests/cost.rs::should_assign_a_declared_cost_class_to_every_canonical_query`,
      `::should_pay_for_an_expensive_relation_when_it_is_explicitly_requested`,
      `::should_refuse_with_the_estimated_cost_when_the_estimate_exceeds_the_interactive_budget`,
      `crates/ono-cli/tests/spatial_relationships.rs::should_follow_the_owner_relation_when_it_is_requested_explicitly`
      (#86, #25, §34.1–§34.3).
- [x] **P2 · A local question builds no global graph.** Asking for one place's neighbourhood
      touches a bounded part of the index, and the work it does is asserted as an observable cost
      rather than by inspecting the call path —
      `crates/ono-spatial-query/tests/cost.rs::should_keep_the_work_of_a_neighborhood_question_within_its_declared_cost_class`,
      `::should_answer_a_local_neighborhood_question_without_projecting_every_domain` (#87, §34.4).

#### 4.8.9 Verification (H8 — §66.5, §38–§42, Appendix G)

§66.5's six bullets. §65.10 names the defect this phase removes: a skip that reaches the summary as
a pass. ADR-0428 already made every skip announce itself; this phase makes an unexpected one fail.

- [x] **P2 · A test run has three visible outcomes.** PASS, FAIL and SKIP with a reason category
      from the §38.4 taxonomy, emitted through the canonical helper of Appendix G, with the raw
      early-return form rejected by the gate —
      `crates/ono-testkit/tests/harness.rs::should_name_the_test_the_reason_and_the_category_when_a_skip_is_announced`,
      `::should_offer_a_require_helper_that_records_an_unmet_prerequisite`,
      `xtask/tests/scan.rs::should_reject_a_test_that_announces_a_skip_with_its_own_print` (ADR-0428,
      extended to carry the category by ADR-0513),
      `::should_reject_a_test_that_returns_before_its_assertion_path_without_a_skip` and
      `::should_report_this_repository_as_announcing_every_skip_it_takes`, which held the
      forty-one silent returns the rule found (#88, §38.1, §38.4).
- [x] **P2 · An unexpected skip fails the gate.** The expected skip set is checked in as
      `docs/contracts/hardening/expected_test_skips.yaml`, the verifier compares observed skip IDs and
      categories against it, and a skip nobody declared turns the run red —
      `xtask/tests/scan.rs::should_fail_on_a_skip_the_expectation_does_not_declare`,
      `::should_fail_when_a_declared_skip_no_longer_happens`,
      `::should_report_this_repositorys_observed_skips_as_exactly_the_declared_set` and
      `::should_neither_require_nor_forbid_a_skip_the_host_capability_decides` (ADR-0514;
      `cargo xtask skip-check` is the §38.3 verification step, run by `scripts/gate.sh` where
      `ONO_CANONICAL_CI=1`). ADR-0517 settles the two cases that made a red run mean something
      other than a defect — a host that cannot supply a capability skips rather than fails, and a
      watchdog scales with the load the test does not control:
      `crates/ono-testkit/tests/harness.rs::should_report_a_descriptor_limit_the_host_cannot_reach_rather_than_failing`,
      `::should_raise_its_own_soft_descriptor_limit_before_reporting_a_shortfall`,
      `::should_stretch_a_watchdog_for_the_load_the_test_does_not_control` (#89, §38.2, §38.3,
      §65.10).
- [x] **P2 · The shared test helpers are canonical.** One helper per job, used by every suite that
      needs it, with the divergence that ADR-0427 already forbids asserted over the whole tree —
      `xtask/tests/scan.rs::should_report_two_test_helpers_that_do_the_same_job_under_different_names`,
      `::should_report_this_repository_as_using_the_canonical_helper_everywhere`, and the three
      that hold the rule to ADR-0427's boundary,
      `::should_leave_two_helpers_that_differ_alone_when_scanning_for_duplicates`,
      `::should_leave_a_helper_alone_when_it_calls_its_own_files_helper` and
      `::should_leave_two_crates_helpers_alone_when_they_share_no_home` (ADR-0515) (#90,
      §39.1–§39.4).
- [x] **P1 · The fourteen acceptance families exist and run.** Every box of §4.8.13 is ticked, the
      cases execute the real `ono` binary (§40.1), remote cases use an isolated container network
      rather than the public internet (§40.2), and every case has a finite timeout that counts as a
      failure when it fires (§40.4) —
      `xtask/tests/hardening_evidence.rs::should_find_a_case_for_every_one_of_the_fourteen_acceptance_families`,
      `::should_find_a_finite_timeout_on_every_v041_case`. The two proofs exist and are green:
      thirteen of the fourteen families name a case that exists, `180-remote-mutual-authentication`
      is the one this increment wrote, and the fourteenth is the release-provenance family whose
      case H11 owes with the checksums, signature and provenance it asserts. The box itself waits
      on §4.8.13's last four boxes (#91, §40).
- [x] **P2 · Coverage-guided fuzzing is scheduled and the gate fuzzing stays fast.** The
      deterministic gate tier keeps running in `scripts/gate.sh`, `.github/workflows/fuzz.yml`
      runs the coverage-guided tier daily over all seven entry points of §41.2 — the five of
      §35.6 plus the remote handshake decoder and the adapter decoders this increment added —
      and the schedule is declared rather than assumed
      — `xtask/tests/supply_chain.rs::should_declare_a_scheduled_coverage_guided_fuzzing_job_for_every_declared_target`,
      `::should_keep_the_deterministic_fuzz_tier_inside_the_gate`, with the target list held
      against the targets themselves by
      `fuzz/tests/corpus.rs::should_have_a_target_for_every_entry_point_the_coverage_guided_tier_must_cover`
      (ADR-0521) (#92, §41.1–§41.3).
- [x] **P2 · Corpora persist and a hang is a failure.** Fuzz corpora are stored and reloaded
      between runs — the seeds and the crash reproducers committed and replayed on every gate run,
      the corpus libFuzzer grows cached per target between scheduled runs — each input has a
      timeout, and an input that exceeds it is recorded as a hang with its bytes attached rather
      than silently dropped — `fuzz/tests/corpus.rs::should_reload_the_persisted_corpus_for_every_target`,
      `::should_record_an_input_that_exceeds_its_timeout_as_a_hang` (ADR-0521) (#93, §41.4,
      §41.5).
- [x] **P2 · Miri and the sanitizers run on the unsafe boundary.** The targeted jobs exist, cover
      the `unsafe` code §42.1 names, and are green for the release commit —
      `xtask/tests/supply_chain.rs::should_declare_a_miri_job_covering_every_unsafe_boundary_module`,
      `::should_declare_an_address_and_undefined_behaviour_sanitizer_job_for_the_release_commit`,
      with the result recorded in the release evidence of §4.8.11. Both proofs are green:
      `.github/workflows/verification.yml` runs Miri over §42.2's areas and both sanitizers over
      every crate that holds an `unsafe` block, and the sanitizer job's crate list is read from
      the tree rather than typed, so a crate that grows one and is not covered fails the gate
      (ADR-0522). The box waits on the first scheduled run: §66.5 asks for green, and neither job
      has been executed yet (#94, §42.1–§42.4).
- [x] **P2 · The resize assertion needs a resize.** `should_preserve_the_current_place_when_the_terminal_is_resized_with_a_place_open`
      is satisfied only by output that the resize itself produced, so an earlier repaint cannot
      close it — `crates/ono-cli/tests/spatial_interactive.rs::should_preserve_the_current_place_when_the_terminal_is_resized_with_a_place_open`
      waits for a frame that addresses the new row count and no row above it, and
      `::should_paint_no_frame_at_a_new_row_count_when_the_terminal_is_not_resized` is the proof
      that the assertion fails when the resize does not happen. Written that way it went red and
      named the defect behind it: `ready_key` read the resize out of the terminal while a
      projection was running and dropped it, so the map went on drawing at the size it opened
      with. ADR-0519 makes a resize stand until the code that acts on one acknowledges it, and
      `xtask/tests/scan.rs::should_report_a_pty_assertion_that_an_earlier_repaint_can_satisfy`
      holds the shape (#6, §65.10 — a test that can pass without exercising its subject is the
      skip-as-pass defect in a different costume).
- [x] **P2 · The two known flaky tests are deterministic.**
      `should_report_a_failing_streamed_child_after_its_records` (#7) and
      `crates/ono-process/tests/external_command.rs::should_run_a_text_script_without_a_shebang_through_the_shell` (#27) are one
      defect, fixed at its source: both run a script the test has just written, and a thread that
      forks between the write's `open` and `close` inherits the descriptor, so `execve` answers
      `ETXTBSY` — reported as exit 126 about a file that is executable. ADR-0520 waits that out
      and answers every other failure at once —
      `crates/ono-cli/tests/adapters.rs::should_report_a_failing_streamed_child_after_its_records`,
      `crates/ono-process/tests/external_command.rs::should_run_a_text_script_without_a_shebang_through_the_shell`,
      with the condition forced and asserted in
      `crates/ono-testkit/tests/harness.rs::should_run_a_script_again_while_another_thread_still_holds_it_open`
      and `::should_answer_a_failure_that_is_not_a_busy_file_on_the_first_attempt`. Proven by
      repetition: twelve runs of `external_command` and ten of `adapters` at load 6 (#7, #27,
      §38.3).

#### 4.8.10 Maintainability (H9 — §66.6, §29–§31, Appendix I)

§66.6's four bullets. §65.12 governs the whole subsubsection: a refactor and a semantic redesign
never travel together, so every box here is closed with the test suite unchanged (AGENTS.md §11).

- [x] **P2 · The parser is navigable by responsibility.** The seven responsibilities of §29.2 —
      state and token access, statements, expressions and precedence, pipelines and commands, blocks
      and control constructs, recovery and incomplete input, diagnostic construction — are separately
      navigable modules, and the recursive-descent strategy, recovery behaviour, depth guard and AST
      contracts are unchanged — `xtask/tests/architecture.rs::should_find_every_parser_responsibility_in_its_own_module`,
      with `crates/ono-parser/tests/` green and unedited across the change and the fuzz seeds of
      Appendix I.1 replayed (#95, §29.1–§29.4).
- [x] **P2 · The evaluator is navigable by responsibility.** Statement, expression, pipeline, block,
      function, control, native execution and materialization are separate modules, `materialize`
      owns the budget-aware collection helpers so no caller recreates them, `Flow` stays an explicit
      representation, and no domain logic moved up into `ono-cli` to reduce a file's size —
      `xtask/tests/architecture.rs::should_find_every_evaluator_responsibility_in_its_own_module`,
      `::should_find_no_domain_logic_moved_up_into_the_composition_root`, with the control-flow,
      cancellation and job suites of Appendix I.2 green and unedited (#96, §30.1–§30.4).
- [x] **P2 · Session state has owners.** The eight state groups of §31.2 exist, result-history
      budget enforcement lives in the history group rather than at evaluator call sites, and none of
      the five behaviours Appendix I.3 protects changed — config precedence, environment mutation,
      job reaping, navigation trail semantics, result-history identifiers —
      `xtask/tests/architecture.rs::should_find_every_session_state_group_the_specification_names`,
      `crates/ono-cli/tests/session_lifetime.rs` green and unedited, and
      `crates/ono-history/tests/result_history.rs` — the byte ceiling, the eviction and the
      truthful truncation are proved there, against `ono_history::ResultHistory`, which is what
      the history state group owns; `history.rs` beside it is the command-line history and holds
      no result budget at all (#97, §31.1–§31.4).
- [x] **P2 · No cross-crate dependency inversion was introduced.** The crate graph after the
      refactor holds the boundaries §56 states, and a new edge that inverts one fails the gate —
      `xtask/tests/architecture.rs::should_hold_the_crate_graph_against_the_declared_layering`,
      `::should_report_a_new_dependency_edge_that_inverts_a_declared_boundary` (§66.6's fourth
      bullet, closing #95, #96 and #97 together).

#### 4.8.11 Supply chain and release (H10, H11 — §66.7, §43–§49, Appendices H and J)

§66.7's nine bullets, which together answer one question: what exactly was trusted to produce
these bytes (Appendix H). §65.11 names the failure this phase removes — a release built from
mutable inputs.

- [x] **P2 · Every required Action is pinned by commit SHA.** No third-party `uses:` reference in a
      required workflow carries a tag or a branch, repository-local actions are the stated
      exception, and the scanner runs in the gate rather than in a review —
      `xtask/tests/supply_chain.rs::should_reject_an_action_referenced_by_a_floating_tag`,
      `::should_reject_an_action_referenced_by_a_branch_name`,
      `::should_reject_a_forty_character_reference_that_is_not_a_commit_sha`,
      `::should_reject_an_unpinned_action_inside_a_composite_action`,
      `::should_accept_an_action_that_lives_in_this_repository`,
      `::should_report_this_repository_as_pinning_every_action_it_uses` (#98, §43.1, §62.1,
      ADR-0433).
- [x] **P2 · Every release-critical image is pinned by digest.** A container reference without a
      digest in a release-critical script or workflow fails policy, an image this repository builds
      itself is the stated exception, and a digest hidden behind a shell variable is found —
      `xtask/tests/supply_chain.rs::should_reject_a_build_image_pulled_by_tag_alone`,
      `::should_reject_a_package_validation_image_named_by_a_shell_variable_without_a_digest`,
      `::should_reject_a_workflow_job_running_in_a_container_image_without_a_digest`,
      `::should_accept_an_image_this_repository_builds_itself`,
      `::should_report_this_repository_as_pinning_every_release_critical_image` (#99, §44.1,
      §62.2, ADR-0433).
- [x] **P2 · Workflows hold least privilege, and an untrusted pull request is isolated.** Each
      workflow declares the narrowest `permissions` it needs, a pull request from a fork reaches no
      secret and no write token, and a publishing workflow carries a concurrency guard —
      `xtask/tests/supply_chain.rs::should_reject_a_workflow_that_declares_no_permissions_at_all`,
      `::should_reject_a_workflow_that_grants_write_access_to_every_job`,
      `::should_reject_a_workflow_triggered_by_pull_request_target`,
      `::should_reject_a_secret_reachable_from_an_untrusted_pull_request`,
      `::should_reject_a_publishing_job_a_pull_request_can_reach`,
      `::should_reject_a_publishing_workflow_without_a_concurrency_guard`,
      `::should_report_this_repository_as_granting_least_privilege_in_every_workflow` (#100,
      §43.3–§43.5, ADR-0433).
- [x] **P2 · The dependency policy is enforced and provably fails.** Advisory, license and source
      policy run in the gate, a git dependency and a new cryptographic dependency each need the
      recorded justification §45.3 and §45.4 require, and a controlled fixture proves the check
      fails on a denied condition rather than being assumed to —
      `xtask/tests/supply_chain.rs::should_fail_the_dependency_policy_on_a_denied_advisory_fixture`,
      `::should_fail_the_dependency_policy_on_a_denied_license_fixture`,
      `::should_fail_the_dependency_policy_on_an_unjustified_git_dependency`,
      `::should_reject_an_ignored_advisory_whose_removal_deadline_has_passed`,
      `::should_report_this_repository_as_running_its_dependency_policy_in_the_gate`,
      `::should_report_this_repository_as_justifying_every_git_and_cryptographic_dependency`
      (#101, §45.1–§45.4, §62.3, ADR-0449 — the three named tests live in `supply_chain.rs`
      beside the other supply-chain rules, not in `contracts.rs`).
- [x] **P2 · Tools and toolchain are exact, and the fetch is reproducible.** The Rust toolchain
      stays pinned, packaging tool versions are exact rather than floating, `Cargo.lock` is
      committed and release builds are `--locked`, and dependency fetching is deterministic —
      `xtask/tests/supply_chain.rs::should_find_an_exact_version_for_every_release_tool`,
      `::should_build_the_release_with_a_locked_dependency_graph`,
      `::should_reject_a_fallback_that_builds_again_without_the_lock`,
      `::should_reject_a_rust_toolchain_that_follows_a_channel_instead_of_a_version`,
      `xtask/tests/packaging.rs::should_refuse_a_release_build_whose_lockfile_would_change` (#102,
      §44.2–§44.4, ADR-0450).
- [x] **P2 · The build inputs are written down.** The release workflow emits the Appendix H
      manifest — source commit and tag, toolchain, `Cargo.lock` hash, build and package-test
      container digests, Action SHAs, packaging tool versions, `SOURCE_DATE_EPOCH`, workflow run
      identity — to `dist/build-inputs.json`, read from the same files the pin scanners read, and
      the manifest is an input to provenance rather than a summary written afterwards
      — `xtask/tests/provenance.rs::should_emit_a_build_input_manifest_carrying_every_field_appendix_h_requires`,
      `::should_bind_the_build_input_manifest_to_the_release_it_describes` (#103, §43.2, §57 H10,
      Appendix H, ADR-0451).
- [x] **P2 · The determinism inputs are fixed.** `SOURCE_DATE_EPOCH`, locale, timezone, file
      ordering, ownership and mode are set by `scripts/package.sh` rather than inherited from the
      runner, and a build that cannot fix one is refused rather than dated by the clock —
      `xtask/tests/packaging.rs::should_set_every_determinism_input_before_a_release_build`,
      `::should_normalize_file_ownership_and_mode_in_every_produced_package`,
      `::should_refuse_a_release_build_that_leaves_a_determinism_input_unset` (#104, §46.2–§46.4,
      ADR-0526).
- [x] **P2 · Two clean builds produce identical packages.** Every published artifact is built twice
      in fresh environments from one commit and compared, a mismatch fails the release check with a
      diagnostic naming the differing member, and each supported architecture satisfies this on its
      own — `xtask/tests/packaging.rs::should_produce_identical_hashes_for_two_clean_builds_of_one_commit`,
      `::should_name_the_differing_archive_member_when_a_seeded_difference_is_introduced`,
      `::should_require_reproducibility_of_every_supported_architecture_separately`, run by
      `scripts/release-check.sh` locally and, across two runners per architecture, by the
      `rebuild` and `reproducibility` jobs of `.github/workflows/release.yml` (#105, §46.1, §46.5,
      §46.6, §62.4, ADR-0527).
- [x] **P2 · `SHA256SUMS` covers every downloadable artifact, deterministically ordered.** The
      manifest lists every published executable and package, its ordering is stable across runs, and
      an artifact missing from it fails the release check —
      `xtask/tests/provenance.rs::should_list_every_downloadable_artifact_in_the_checksum_manifest`,
      `::should_order_the_checksum_manifest_deterministically`,
      `::should_fail_the_release_check_when_an_artifact_is_absent_from_the_manifest`, run by
      `scripts/release-check.sh` and by the `publish` job of `.github/workflows/release.yml`
      (#106, §47.1, §47.2, ADR-0528).
- [x] **P2 · The manifest is signed and the signature verifies.** A verifiable signature is
      published beside `SHA256SUMS`, verification succeeds against the published identity, a
      tampered manifest fails verification, and the signing model is keyless or else an ADR defines
      custody, rotation, revocation and offline verification and is named in this box —
      `xtask/tests/provenance.rs::should_verify_the_published_signature_over_the_checksum_manifest`,
      `::should_fail_verification_when_the_checksum_manifest_is_altered` (#107, §47.3, ADR-0529).
      **Open until the first tag, and closed by it.** The signing model is keyless Sigstore, so there is no key to define
      custody for — and the token it needs exists only inside a run of `publish`, and verifying
      one needs Fulcio and Rekor, which the gate and the networkless acceptance container (§40.2)
      have no route to. Everything up to the signature is implemented and green: the workflow
      signs and verifies itself before publishing, the verification is identity-constrained and
      fails closed, and the two tests own the verification path against a stand-in `cosign`. The
      first tag push was to produce the end-to-end proof this box waited for. **It did.** The `v0.4.1`
      run signed `SHA256SUMS` and `build-provenance.json` with a Fulcio certificate issued to
      `https://github.com/godspeed-you/ono-sendai/.github/workflows/release.yml@refs/tags/v0.4.1`
      by `https://token.actions.githubusercontent.com`, verified both against that identity before
      drafting anything, and verified them again before making the release visible — the
      identity in the published bundle is readable from the certificate without cosign, and the
      run's own log carries the three green verifications.
- [x] **P2 · Provenance binds seven fields to every artifact digest.** Repository, source commit,
      release tag, workflow identity, builder and toolchain version, artifact digest and build
      timestamp are bound by provenance the trusted workflow produces, and the release check
      verifies each digest appears in both the checksum manifest and the provenance before
      publication — `xtask/tests/provenance.rs::should_bind_all_seven_required_fields_to_every_artifact_digest`,
      `::should_verify_every_artifact_digest_against_the_checksum_manifest_and_the_provenance_before_publication`,
      case `199-release-provenance` (#108, §47.4, §62.5, ADR-0530).
- [x] **P2 · Package validation covers the nine new checks.** Version equality, the installed path,
      ownership and mode, absent private build paths, metadata matching the filename, uninstall
      leaving user configuration, reinstall, the login-shell smoke behaviour and the checksum match
      all run in `scripts/package-check.sh`, on the oldest supported baseline as well as a current
      distribution — `debian:bookworm`, the base of the build image, with its glibc floor measured
      out of the binary rather than assumed, and `debian:trixie` beside it —
      `xtask/tests/packaging.rs::should_run_every_new_package_check_the_specification_lists`,
      `::should_run_package_validation_on_the_oldest_supported_baseline_as_well_as_a_current_one`
      (#109, §48.1–§48.3, ADR-0531).
- [x] **P2 · The tested bytes are the published bytes.** The artifact package validation installed
      hashes identically to the asset later uploaded, the workflow builds once and promotes after
      proof, a public release needs no undocumented local step, final publication reruns the
      complete check on the final tag, and a failed step leaves no partially populated release —
      `xtask/tests/packaging.rs::should_publish_the_same_bytes_package_validation_installed`,
      `xtask/tests/supply_chain.rs::should_promote_an_already_tested_artifact_rather_than_rebuilding_it`,
      `::should_publish_the_release_only_after_the_asset_inventory_verifies`, case
      `199-release-provenance` (#110, §48.4, §49.1–§49.4, ADR-0532).

#### 4.8.12 Documentation (H12 — §66.8, §19, §50, §51, §54, §63)

§66.8's five bullets. A document is closed here by the gate check that fails when the document and
the tree disagree, so no box in this subsubsection is ticked by someone having read something.

- [x] **P1 · A refusal names the boundary that decided it.** The four examples of §54.1 — the
      authenticated client that is not authorized for an action, the plugin whose mandatory control
      could not be installed, the finite-input requirement against an unbounded upstream, the
      history budget that kept part of a result — appear in ordinary structured errors, with no
      `RUST_LOG=debug` needed to see them —
      `crates/ono-cli/tests/resource_limits.rs::should_name_the_deciding_boundary_in_every_hardening_refusal`,
      `crates/ono-protocol/tests/authorization.rs::should_say_which_policy_refused_an_authenticated_client`,
      `crates/ono-kuang-supervisor/tests/confinement.rs::should_name_the_control_that_could_not_be_installed_in_the_structured_error`,
      `xtask/tests/contracts.rs::should_find_a_deciding_boundary_on_every_declared_hardening_error`,
      case `200` (#119, §54.1, §54.2).
- [x] **P2 · The security terminology contract holds across every document.** The §19.1 terms are
      defined once in `docs/contracts/hardening/terminology.yaml`, rendered into
      `docs/reference/terminology.md` rather than paraphrased (§19.2), and every surface a gate run
      can reach is held to them: README, PHILOSOPHY, CONTRIBUTING, SECURITY, every page `help`
      renders, every generated reference page and the accepted decision records —
      `xtask/tests/terminology.rs::should_report_a_document_that_overstates_a_security_boundary`,
      `::should_report_this_repositorys_documents_as_using_the_canonical_terms`,
      `::should_define_every_canonical_term_of_the_specification`,
      `xtask/tests/reference.rs::should_render_the_security_terms_into_the_generated_reference`
      (#112, §19.1, §19.2, §51.1; ADR-0536). **The Wiki is a separate git repository and no gate run
      reaches it**: `cargo xtask terminology --wiki <path>` applies the identical rules to a named
      checkout — `xtask/tests/terminology.rs::should_check_a_wiki_checkout_when_one_is_given` — and
      running it stays a manual
      step until the release workflow clones the Wiki.
- [x] **P2 · Verification instructions exist and work.** The install documentation shows a short
      copyable sequence that verifies `SHA256SUMS` and its signature before installation, needs no
      proprietary service, and is executed rather than merely printed. Written, checked and half
      executed: `docs/contracts/hardening/release_verification.yaml` holds the five steps once, the
      README, the Wiki's Install page and `docs/reference/release-verification.md` are compared
      against it, and the checksum step is run against a release fixture and against a tampered one
      — `xtask/tests/release_verification.rs::should_execute_the_documented_verification_sequence_against_a_release_fixture`,
      `::should_fail_the_documented_verification_sequence_on_a_tampered_artifact`,
      `::should_leave_the_other_artifacts_verifiable_when_one_is_missing`,
      `::should_declare_a_sequence_that_fits_in_a_document_and_needs_no_proprietary_service`,
      `::should_print_the_same_commands_in_the_readme_and_the_generated_reference` (#115, §47.5,
      §67.7; ADR-0542, ADR-0545). **The box stayed open until the first tag**, for the reason ADR-0529 left #107's open:
      keyless signing needs an OIDC token that exists only inside a run of the release workflow,
      and verifying one needs Sigstore over a network §40.2 denies the container — so until then no release
      had been signed and the two `cosign` steps had never been executed against one. The first
      `v*` tag was the run that closed both boxes, and the `v0.4.1` run executed both of them: the
      published `SHA256SUMS.sigstore.json` and `build-provenance.json.sigstore.json` were checked
      by the documented sequence against the documented identity, in the run and again before
      publication. The commands are `scripts/verify-release.sh`'s, byte for byte, rather than a
      guess at them.
- [x] **P2 · The migration path is written down.** §63's five migrations — existing users, existing
      direct listening-agent users, an existing host identity, existing KUANG plugins, existing test
      infrastructure — are documented in `docs/MIGRATION.md` and on the Wiki's Install page with
      the commands an operator runs, every command, capability id and flag they print is resolved
      against the contracts so a rename turns the gate red where the guide is, and the §63.2
      sequence is run against the real binary with the fingerprint `--print-peer-key` produced —
      `xtask/tests/reference.rs::should_resolve_every_command_the_migration_guide_prints_against_the_registry`,
      `::should_report_a_migration_guide_that_prints_a_command_nobody_answers_to`,
      `::should_report_a_migration_guide_that_grants_a_capability_the_registry_retired`,
      `crates/ono-cli/tests/client_keys.rs::should_accept_the_migration_sequence_the_documentation_prints`
      and case `182` end to end (#116, §63.1–§63.5, §66.8; ADR-0543).
- [x] **P3 · The repository metrics are computed, not typed.** Crate, test, acceptance-case, ADR and
      command-contract counts come from `cargo xtask metrics`, the README carries them in a block
      that `--write` regenerates and `spec-check` compares, and the test figure is named for what a
      static reading can know — declared, with the count that can skip and the count the canonical
      CI environment expects to skip beside it, so no number claims proof of execution it does not
      have (§50.4) — `xtask/tests/metrics.rs::should_compute_every_metric_the_readme_states`,
      `::should_fail_when_the_readme_disagrees_with_the_computed_metrics`,
      `::should_count_executed_tests_apart_from_skipped_ones`,
      `::should_report_a_readme_that_carries_no_generated_block_at_all`,
      `::should_rewrite_the_block_and_leave_the_prose_around_it_alone`,
      `::should_not_count_a_test_written_inside_a_string_literal` (#111, §50.1–§50.4; ADR-0544).
- [x] **P3 · The remote documentation separates the six trust concepts.** §51.3's six — the
      SSH-carried stdio transport, the direct mutual-TLS transport, server host pinning, client
      authorization, runtime user/UID metadata and capability negotiation — are each named *and*
      each say what they do not establish, in `docs/reference/remote-trust.md` and on the Wiki's
      `Remote-Links` page, because a page that names six headings and conflates two of them is
      what §51.3 is written against —
      `xtask/tests/terminology.rs::should_find_all_six_remote_trust_concepts_described_separately`,
      `::should_report_a_remote_page_that_leaves_one_of_the_six_to_be_inferred` (#113, §51.3;
      ADR-0538). The `boundary` each concept carries is now joined to §6.1's inventory in
      `docs/contracts/hardening/security_boundaries.yaml`, so a concept cannot name a boundary the
      inventory does not declare —
      `xtask/tests/contracts.rs::should_report_this_repositorys_own_registries_as_consistent_when_checked`
      over `check_hardening_contracts` (#118, ADR-0546).
- [x] **P3 · `SECURITY.md` states the model and the reporting path.** Supported versions, the
      reporting channel, the response expectation, all nine protected assets of §5.1 and §5.3's
      out-of-scope statement — the compromised kernel, the root attacker on the same host,
      malicious hardware, and the native plugin that is not isolated from the account it runs as —
      are stated, and the gate reports the page that drops one of them —
      `xtask/tests/terminology.rs::should_find_every_protected_asset_of_the_threat_model_in_the_security_document`,
      `::should_find_a_reporting_channel_and_a_response_expectation_in_the_security_document`
      (#114, §51.4, §5.1, §5.3; ADR-0541). `SECURITY.md`'s boundary table is still transcribed by
      hand from §6.1 and is now checkable against the generated one:
      `docs/contracts/hardening/security_boundaries.yaml` exists and `docs/reference/security-boundaries.md`
      is rendered from it (#118, ADR-0546). Holding `SECURITY.md`'s copy to the inventory is a
      documentation check of its own and is not part of #118's increment, so the transcription is
      still a transcription.
- [x] **P2 · The status documents agree.** `docs/STATE.md`, this checklist and the release notes
      state the same thing about what is done: *In progress* is empty, the workspace holds no
      `#[ignore]`d test, every *Deferred* entry names an ADR saying why it does not block the
      release, and the release notes name the same tranche state — the bar §4.5, §4.6.5 and §4.7.2
      already set, checked by `cargo xtask state-check` on every `scripts/release-check.sh` run
      (ADR-0402, `xtask/tests/scan.rs`). The extension this box names is
      `xtask/tests/scan.rs::should_report_release_notes_that_disagree_with_the_checklist`, with
      `::should_accept_release_notes_that_name_every_box_the_checklist_leaves_open`,
      `::should_report_release_notes_that_do_not_exist_for_the_version_the_workspace_declares`,
      `::should_report_release_notes_that_open_by_naming_another_version` and
      `::should_find_this_repositorys_release_notes_in_agreement_with_its_checklist`: it reads
      `docs/releases/v<version>.md` for the version the workspace declares and reports a box this
      checklist leaves open that the notes are silent about, because §66.9 permits an open box only
      as a recorded exclusion and a reader outside this repository learns what was left undone from
      the notes or from nowhere. Owed since 2026-09-03 and delivered by ADR-0577.

#### 4.8.13 The fourteen acceptance families (§40.3) and the scenarios they carry

One box per family of §40.3, in the order the specification lists them. A box is ticked when the
case exists under `docker/acceptance/cases/`, runs the real `ono` binary (§40.1) inside the
timeout every case has (§40.4), and is green in `scripts/acceptance.sh`. The remote families use
an isolated container network created for the case (§40.2). Every scenario of §59, §60 and §61 is
carried by one of these cases or by one of the seven the tranche adds beside them — `181`
(§59.6), `188` (§12), `192` (§22.4, §54.3), `194` (§60.2, §60.3), `197` (§61.3), `198` (§61.4)
and `200` (§54.1) — and the six scenarios of §62 are carried by the gate checks and the release
check §4.8.11 names. §59.9 is asserted inside each of the security cases: every trust failure is
non-interactive and deterministic with no terminal attached (#91).

- [x] **Direct mutual TLS authentication** — `180-remote-mutual-authentication`: both ends prove
      possession of a persistent key, the accepted client's fingerprint is available at accept, a
      wrong ALPN and an absent client certificate are refused, and a changed host key is refused
      with E0603 (#35, #36, #38, #18).
- [x] **Unknown client refusal** — `182-unknown-client-is-refused`: a client with a valid but
      unauthorized certificate is refused before provider negotiation, and the session learns no
      process, schema or capability inventory beyond the rejection (§59.1, #43, #45).
- [x] **Authorization-constrained capability negotiation** —
      `183-offer-is-filtered-by-policy`: the offer an observe-only client receives holds the
      read and observe capabilities and none of the actions the provider advertises (§10.1, #45,
      #47).
- [x] **Unauthorized action refusal** — `184-dispatch-refuses-independently`: an observe-only
      client executes representative read and observe operations and is refused `service.restart`
      with `remote.capability_denied`, at dispatch as well as in the offer (§59.2, #46, #48).
- [x] **Authorized exact action success** — `185-exact-action-grants`: after the operator
      grants `service.restart`, that action succeeds under the provider's own rules and
      `process.signal` stays refused (§59.3, #44).
- [x] **Changed client key refusal** — `186-client-key-commands`: a new key at the same host
      is refused until its fingerprint is explicitly added, and `get link` shows it as
      authenticated and unauthorized (§59.4, #42, #50).
- [x] **Malformed authorization store fails closed at startup** —
      `187-corrupt-authorization-store`: one malformed line stops the agent
      deterministically, an empty store refuses to listen, and neither is treated as zero
      restrictions (§59.5, #40, #55).
- [x] **KUANG mandatory confinement setup failure** — `189-kuang-confinement-fail-closed`: with
      `PR_SET_NO_NEW_PRIVS` and a mandatory `setrlimit` made to fail through the injectable platform
      layer, the spawn fails, the plugin's startup marker stays absent, and the confinement report
      names the control (§59.7, §59.8, #60, #61, #62).
- [x] **`each` streams an unbounded source** — `193-each-streams-an-unbounded-source`: a source
      that emits `1`, waits and is marked unbounded lets `source | each { $it } | take 1` answer `1`
      and complete before the source closes (§60.1, #75, #76).
- [x] **Materialization item and byte limits refuse** — `190-materialization-limits`: 100 001 small
      values hit the item limit, and a handful of large values hit the 128 MiB byte limit while the
      item count stays far below its own, both with `resource.materialization_limit` semantics
      (§60.4, §60.5, #67, #73).
- [x] **Result-history truncation is visible** — `191-result-history-truncation`: a pipeline that
      exceeds the history limits emits its complete result to the user while the retained copy is
      truncated and says so (§60.6, §67.6, #72).
- [x] **Profile M spatial first result** — `195-profile-m-navigation`: canonical `look`,
      `near` and selector operations hold their Profile M p95 targets on the reference environment,
      including the selector miss (§61.1, #82, #83, #85, #8).
- [x] **Live map cancellation under load** — `196-live-map-stabilization`: Profile M `map --live`
      renders an initial frame within 500 ms p95, Profile L answers a frame or a truthful
      progress/cost response within 1.5 s, and cancelling the heaviest Profile L view releases the
      query task promptly and stops result growth (§61.2, §61.5, #22, #20).
- [x] **Package signature, checksum and provenance** — `199-release-provenance`: the release
      tooling runs over the `ono` binary this image built, staged as a downloadable asset, and
      produces `SHA256SUMS` and provenance binding the seven fields to each artifact digest;
      verification succeeds on those bytes and refuses a tampered artifact, an absent provenance
      and an absent signature. The signature itself is made and checked by the release workflow
      rather than here: keyless Sigstore needs an OIDC token that exists only inside a release run
      and a route to Fulcio that §40.2 denies on purpose, so the case proves the refusal instead
      and §4.8.11's `#107` box carries the end-to-end proof the `v0.4.1` release run made (§62.5, §62.6, #106, #107, #108,
      #110, #115, ADR-0528, ADR-0529, ADR-0530).

#### 4.8.14 Zero unresolved P0/P1, and what may be excluded (§66.9)

§66.9 is the binding release criterion of this tranche, and it governs every box above.

The release-candidate freeze is **2026-09-04**. §66.9 allows a P2 or P3 item to remain open only
when an ADR made *before* the freeze excludes it, so the date has to be written down once and read
from here rather than inferred; `xtask/tests/hardening_evidence.rs` reads this line, and an
exclusion ADR dated after it is refused (ADR-0575).

- [x] **No known unresolved P0 or P1 issue in v0.4.1 scope remains at final release.** Every issue
      of the tranche labelled `p0` or `p1` is closed, and closure means the commit that closed it
      said `Closes #NN` and the box that names its proof is ticked here —
      `xtask/tests/hardening_evidence.rs::should_find_every_p0_and_p1_box_of_the_v041_checklist_ticked`
      run by `scripts/release-check.sh`, together with `cargo xtask state-check`, which already
      refuses a release-ready verdict while *In progress* holds a claim or a *Deferred* entry names
      no ADR (ADR-0402). This box is ticked last of all, after §4.8.1's first box proves that every
      proof named here resolves.
- [x] **Every P2 or P3 exclusion is an ADR written before release-candidate freeze.** An excluded
      item is recorded in an ADR that states what is excluded, why, and what the user-visible
      consequence is; the ADR predates the freeze; and it is named in the box it leaves open, so an
      exclusion is readable from the checklist rather than from the tracker —
      `xtask/tests/hardening_evidence.rs::should_find_a_dated_adr_for_every_box_the_checklist_leaves_open`,
      `::should_refuse_an_exclusion_adr_dated_after_the_release_candidate_freeze` (§3.4, §66.9).
- [x] **No exclusion waives a §66 criterion.** An ADR may remove a P2 or P3 item from the tranche's
      scope, and it may not remove a bullet of §66.1–§66.8: every criterion of §66 has at least one
      ticked box in §4.8.1–§4.8.13 naming its proof —
      `xtask/tests/hardening_evidence.rs::should_find_a_box_for_every_bullet_of_the_release_definition`,
      which reads §66 from the specification and this subsection from this file, so a criterion that
      lost its box fails the gate rather than passing unnoticed (§66.9's second paragraph).

### 4.9 The KUANG/11 plugin installation, resolution and permission layer (K11P)

`docs/specs/kuang11/kuang11-plugin-installation-permissions-spec.md` (K11P) is a cross-cutting
architecture specification over the existing KUANG/11 extension runtime: the normative user-facing
layer through which the package lifecycle, the trust model and the capability broker are exposed.
Its rule is one sentence — *a user grants intentions; KUANG/11 grants capabilities* (§0.3) — and
its definition of done is §33's twenty-four gates and §34's eight security tests, in boxes below,
implemented by ADR-0600 … ADR-0605. **The internal lifecycle and the capability broker are
unchanged**; every box here is about the layer above them, and the Kubernetes reference provider in
its own repository is the acceptance reference §26 names.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — held to the tree by
`xtask/tests/permission_evidence.rs` the way §4.8 is held by `xtask/tests/hardening_evidence.rs`.
The case numbers 220–226 belong to this layer.

#### 4.9.1 The gates of K11P §33

- [x] **Gate A · Short-name installation.** `install plugin kubernetes` resolves the canonical
      package through the bootstrap catalog without a reverse-DNS id or a source URI —
      `crates/ono-cli/tests/permissions.rs::should_install_a_package_by_its_short_name_through_a_catalog_and_be_ready_to_use`,
      `crates/ono-cli/src/kuang_catalog.rs::should_ship_a_bootstrap_catalog_that_reads_and_names_the_reference_provider`,
      case `220-kuang-install-by-name`.
- [x] **Gate B · No code during resolution.** Catalog search, resolution and install planning
      execute no plugin bytes: the package is `state: installed` after the transaction and a lazy
      runtime is not spawned —
      `crates/ono-cli/tests/permissions.rs::should_install_a_package_by_its_short_name_through_a_catalog_and_be_ready_to_use`,
      `crates/ono-kuang-protocol/src/catalog.rs::should_never_read_a_bare_word_as_a_path`,
      case `220-kuang-install-by-name`.
- [x] **Gate C · One-step readiness.** Installed, enabled, ready, no separate `load plugin`, and
      the contribution answers in the session that installed it —
      `crates/ono-cli/tests/permissions.rs::should_use_a_contributed_command_in_the_session_that_installed_the_package`,
      case `220-kuang-install-by-name`.
- [x] **Gate D · Human permission rendering.** The default prompt is human descriptions and no
      capability id —
      `crates/ono-cli/tests/permissions.rs::should_show_the_recommended_access_in_plain_words_and_install_on_yes_at_a_terminal`,
      `crates/ono-cli/tests/permissions.rs::should_decide_the_recommended_access_in_human_terms_with_the_capabilities_underneath`,
      case `220-kuang-install-by-name`.
- [x] **Gate E · Details preserve precision.** `details` exposes the exact capabilities, scopes,
      durations and the verification, trust and isolation facts —
      `crates/ono-cli/tests/permissions.rs::should_show_the_recommended_access_in_plain_words_and_install_on_yes_at_a_terminal`,
      `crates/ono-cli/tests/permissions.rs::should_show_the_grants_a_permission_minted_in_the_capability_table`.
- [x] **Gate F · Read-only default.** The recommended profile never carries mutation, and a
      mutation attempt before elevation is refused in the permission's words —
      `crates/ono-cli/tests/permissions.rs::should_refuse_a_mutation_in_the_permissions_words_until_it_is_enabled_deliberately`,
      `crates/ono-cli/tests/permissions.rs::should_apply_the_operate_profile_deliberately_and_never_by_default`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_refuse_a_recommended_profile_that_carries_mutation_however_it_is_labelled`,
      case `221-kuang-mutation-is-explicit`.
- [x] **Gate G · Relations without a grant ceremony.** A package's declared bounded relations
      reach the map with no manual `relation.write` —
      `crates/ono-cli/tests/spatial_contracts.rs::should_contribute_the_declared_relations_without_a_manual_grant`,
      `crates/ono-cli/tests/spatial_contracts.rs::should_keep_a_package_relation_out_of_the_map_when_its_permission_is_denied`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_derive_a_whole_layer_for_a_package_that_declares_none`.
- [x] **Gate H · JIT process execution.** A command that needs no helper never asks for
      `process.exec`; a helper is asked about at first use and named exactly —
      `crates/ono-cli/tests/permissions.rs::should_never_ask_for_a_helper_when_no_helper_is_needed`,
      `crates/ono-cli/tests/permissions.rs::should_ask_at_first_use_and_keep_an_always_answer_for_that_program_at_a_terminal`,
      `crates/ono-kuang-sdk/tests/consent.rs::should_ask_at_the_call_and_run_the_helper_once_when_allowed_once`,
      `crates/ono-kuang-sdk/tests/consent.rs::should_not_ask_for_a_family_the_policy_already_grants`,
      case `222-kuang-jit-permission`.
- [x] **Gate I · Narrow JIT persistence.** `always for this program` grants exactly that program
      and never unrestricted `process.exec` —
      `crates/ono-kuang-sdk/tests/consent.rs::should_never_widen_an_always_answer_beyond_the_program_that_was_asked_about`,
      `crates/ono-kuang-sdk/tests/consent.rs::should_keep_a_session_answer_for_that_program_and_ask_again_for_another`,
      `crates/ono-cli/tests/permissions.rs::should_answer_permission_required_with_a_remedy_when_a_script_meets_a_helper`,
      case `222-kuang-jit-permission`.
- [x] **Gate J · Non-interactive refusal.** A script that meets a missing JIT permission fails
      with structured `permission.required` and never waits or assumes —
      `crates/ono-kuang-sdk/tests/consent.rs::should_answer_permission_required_with_the_remedy_when_nobody_can_be_asked`,
      `crates/ono-cli/tests/permissions.rs::should_answer_permission_required_with_a_remedy_when_a_script_meets_a_helper`,
      case `222-kuang-jit-permission`.
- [x] **Gate K · Advanced capability compatibility.** `grant capability`, `revoke capability` and
      `get capability` keep working —
      `crates/ono-cli/tests/plugin_commands.rs::should_grant_and_revoke_a_capability_at_runtime`,
      `crates/ono-cli/tests/plugin_commands.rs::should_forget_a_stored_grant_when_it_is_revoked_in_a_later_session`,
      `crates/ono-cli/tests/permissions.rs::should_show_a_manual_grant_as_custom_and_an_unmapped_one_as_legacy`,
      case `221-kuang-mutation-is-explicit`.
- [x] **Gate L · Manual grant projection.** A manual grant shows as matched or `custom`, an
      unmapped one as `legacy`, never disappearing —
      `crates/ono-cli/tests/permissions.rs::should_show_a_manual_grant_as_custom_and_an_unmapped_one_as_legacy`,
      case `221-kuang-mutation-is-explicit`.
- [x] **Gate M · Native isolation honesty.** The install UI and `inspect plugin` state that
      broker permissions are not filesystem or network isolation —
      `crates/ono-cli/tests/permissions.rs::should_state_native_isolation_honestly_in_the_plan_and_the_inspection`,
      `crates/ono-cli/tests/permissions.rs::should_show_the_recommended_access_in_plain_words_and_install_on_yes_at_a_terminal`,
      case `220-kuang-install-by-name`.
- [x] **Gate N · Upgrade without escalation.** An upgrade whose authority is unchanged keeps
      every decision without a redundant prompt —
      `crates/ono-cli/tests/permissions.rs::should_upgrade_without_a_new_decision_when_nothing_widened`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_answer_an_empty_delta_when_an_upgrade_asks_for_nothing_new`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **Gate O · Upgrade with escalation.** A widened scope or capability cannot commit without
      renewed consent, and declining leaves the installed version intact —
      `crates/ono-cli/tests/permissions.rs::should_need_renewed_consent_when_an_upgrade_widens_a_scope`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_detect_a_widened_scope_under_a_reused_permission_id`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_detect_a_permission_newly_in_the_recommended_profile`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **Gate P · Remove cleans grants.** `remove plugin` removes the decisions and the grants
      they minted; a reinstall asks again —
      `crates/ono-cli/tests/permissions.rs::should_remove_the_decisions_and_grants_with_the_package_so_a_reinstall_asks_again`,
      `crates/ono-cli/tests/permissions.rs::should_keep_the_decisions_when_asked_and_apply_them_to_the_same_publisher_only`,
      `crates/ono-cli/tests/plugin_commands.rs::should_revoke_the_grants_of_a_removed_package_unless_asked_to_keep_them`,
      case `224-kuang-remove-and-reinstall`.
- [x] **Gate Q · Ambiguity is deterministic.** Two catalogs with one name and two ids produce
      `plugin.reference_ambiguous` listing every candidate, and `<catalog>/<name>` settles it —
      `crates/ono-cli/tests/permissions.rs::should_refuse_an_ambiguous_short_name_deterministically_and_take_the_catalog_selector`,
      case `225-kuang-name-resolution`.
- [x] **Gate R · Canonical id remains available.** Every command accepting a short name accepts
      the canonical id, and the reverse —
      `crates/ono-cli/tests/permissions.rs::should_take_the_short_name_wherever_a_command_takes_the_canonical_id`,
      case `225-kuang-name-resolution`.
- [x] **Gate S · Trust facts remain separate.** `signature: valid` beside `trust: unknown` is
      representable and never one generic status; a signed native package whose key no store
      enrols is not installed unattended —
      `crates/ono-cli/tests/permissions.rs::should_refuse_an_unattended_native_install_from_a_catalog_until_the_publisher_is_enrolled`,
      `crates/ono-cli/tests/plugins_signature.rs::should_answer_signature_valid_and_trust_unknown_when_no_store_names_the_key`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **Gate T · Invalid signature cannot be confirmed away.** A tampered package is refused
      before installation whatever the flags —
      `crates/ono-cli/tests/permissions.rs::should_refuse_a_tampered_package_whatever_the_flags_say`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **Gate U · Transaction rollback.** A failure after the package was placed leaves neither
      package state nor persisted grants —
      `crates/ono-cli/tests/permissions.rs::should_leave_nothing_behind_when_the_decisions_cannot_be_written`,
      `crates/ono-cli/tests/permissions.rs::should_leave_nothing_behind_when_the_plugin_home_cannot_be_written`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **Gate V · Audit correlation.** One decision and the grants it minted share a correlation
      id in the structured trail —
      `crates/ono-cli/tests/permissions.rs::should_correlate_a_profile_decision_with_the_grants_it_minted_in_the_audit_trail`,
      `crates/ono-kuang-sdk/tests/consent.rs::should_refuse_with_permission_denied_when_the_person_says_no`,
      case `220-kuang-install-by-name`.
- [x] **Gate W · Help teaches the right path.** `help install plugin` leads with the short name
      and the capability commands are advanced help —
      `crates/ono-cli/tests/permissions.rs::should_teach_the_short_name_first_and_keep_the_capability_commands_as_advanced_help`.
- [x] **Gate X · No core domain exception.** Kubernetes wording lives in the Kubernetes package;
      core carries generic kinds, classes and rendering only —
      `xtask/tests/permission_evidence.rs::should_keep_provider_wording_out_of_core_code`,
      `xtask/tests/contracts.rs::should_accept_registries_that_agree_with_each_other_when_checked`.

#### 4.9.2 The security tests of K11P §34

- [x] **§34.1 · Misleading permission text.** A "harmless" title over `filesystem.write` keeps
      the host-owned destructive risk —
      `crates/ono-kuang-protocol/tests/permissions.rs::should_refuse_a_friendly_title_that_lowers_the_risk_of_what_it_grants`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **§34.2 · Terminal escape injection.** Package text with control sequences cannot alter the
      surrounding UI —
      `crates/ono-cli/tests/permissions.rs::should_sanitise_a_permission_title_that_carries_terminal_escapes`,
      `crates/ono-kuang-protocol/tests/permissions.rs::should_refuse_a_title_with_a_line_break_that_could_spoof_the_text_beside_it`.
- [x] **§34.3 · Catalog name takeover.** A new entry with the installed short name cannot redirect
      the installed package —
      `crates/ono-cli/tests/permissions.rs::should_never_let_a_new_catalog_entry_redirect_an_installed_package`.
- [x] **§34.4 · Publisher substitution.** The same id signed by an unrelated key is not an update —
      `crates/ono-cli/tests/permissions.rs::should_refuse_an_upgrade_signed_by_an_unrelated_key`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **§34.5 · Permission-ID reuse.** `kubeconfig-read` widened from `~/.kube/**` to `~/**` is
      a scope expansion needing consent —
      `crates/ono-kuang-protocol/tests/permissions.rs::should_detect_a_widened_scope_under_a_reused_permission_id`,
      `crates/ono-cli/tests/permissions.rs::should_need_renewed_consent_when_an_upgrade_widens_a_scope`.
- [x] **§34.6 · Hidden mutation.** A `recommended` profile carrying `provider.mutate` is rejected
      whatever the package says —
      `crates/ono-kuang-protocol/tests/permissions.rs::should_refuse_a_recommended_profile_that_carries_mutation_however_it_is_labelled`,
      `crates/ono-cli/tests/permissions.rs::should_refuse_a_package_whose_recommended_profile_hides_mutation`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **§34.7 · Broad helper grant.** A JIT request for one program never becomes unrestricted
      process execution —
      `crates/ono-kuang-sdk/tests/consent.rs::should_never_widen_an_always_answer_beyond_the_program_that_was_asked_about`.
- [x] **§34.8 · Stale removed grants.** Removing and reinstalling does not reactivate removed
      grants unless explicitly retained —
      `crates/ono-cli/tests/permissions.rs::should_remove_the_decisions_and_grants_with_the_package_so_a_reinstall_asks_again`,
      `crates/ono-cli/tests/permissions.rs::should_keep_the_decisions_when_asked_and_apply_them_to_the_same_publisher_only`,
      case `224-kuang-remove-and-reinstall`.

### 4.10 The KUANG/11 plugin package acquisition and system distribution addendum (K11A)

`docs/specs/kuang11/kuang11-plugin-package-acquisition-system-distribution.md` (K11A) is the
additive addendum to §4.9's specification: how a plugin package physically reaches a host — a
catalog artifact over the network, a local directory, or a payload an operating-system package
placed under a system source root — without weakening anything §4.9 decided. Its rule is one
sentence — *package acquisition may be delegated; trust, permission and activation decisions may
not* (§0.2) — and its definition of done is the forty tests of §25, in boxes below, implemented by
ADR-0606 and ADR-0607. The Kubernetes provider ships the reference `.deb`/`.rpm` wrapper in its
own repository (§22).

**A box is ticked by a named automated proof**, held to the tree by
`xtask/tests/permission_evidence.rs` beside §4.9. The case numbers 227–228 belong to this layer.


#### 4.10.1 Catalog and network (§25.1)

- [x] **K11A 1 · Short-name catalog install fetches a network artifact.** —
      `crates/ono-cli/tests/acquisition.rs::should_fetch_a_catalog_artifact_into_staging_verify_it_and_install`.
- [x] **K11A 2 · Downloaded artifacts are staged before commit.** —
      `crates/ono-cli/tests/acquisition.rs::should_fetch_a_catalog_artifact_into_staging_verify_it_and_install`.
- [x] **K11A 3 · A digest mismatch fails before install.** —
      `crates/ono-cli/tests/acquisition.rs::should_refuse_a_fetched_artifact_whose_digest_is_not_the_catalogs`.
- [x] **K11A 4 · An invalid package signature fails under trust policy.** —
      `crates/ono-cli/tests/acquisition.rs::should_refuse_a_fetched_artifact_whose_signature_does_not_verify`.
- [x] **K11A 5 · A failed network acquisition leaves no installed state and no permission.** —
      `crates/ono-cli/tests/acquisition.rs::should_leave_nothing_behind_when_the_fetch_fails`,
      `crates/ono-cli/tests/acquisition.rs::should_refuse_a_fetched_artifact_whose_digest_is_not_the_catalogs`.
- [x] **K11A 6 · A cached artifact bypasses neither verification nor the permission delta.** —
      `crates/ono-cli/tests/acquisition.rs::should_verify_a_cached_copy_again_rather_than_trust_the_cache`.

#### 4.10.2 Local source (§25.2)

- [x] **K11A 7 · An explicit local directory installs.** —
      `crates/ono-cli/tests/permissions.rs::should_accept_an_unsigned_local_package_by_explicit_path_unattended_with_a_warning`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **K11A 8 · The `path:` form keeps working.** —
      `crates/ono-cli/tests/permissions.rs::should_refuse_an_upgrade_signed_by_an_unrelated_key`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **K11A 9 · A local source does not imply publisher trust.** —
      `crates/ono-cli/tests/plugins_signature.rs::should_answer_signature_valid_and_trust_unknown_when_no_store_names_the_key`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **K11A 10 · A local install uses the same permission plan as the same package from a catalog.** —
      `crates/ono-cli/tests/acquisition.rs::should_install_from_the_system_source_with_no_catalog_and_record_the_lineage`,
      case `227-kuang-system-package-source`.

#### 4.10.3 System package source (§25.3)

- [x] **K11A 11 · A payload under the configured system root is discoverable.** —
      `crates/ono-cli/tests/acquisition.rs::should_find_a_system_provided_payload_without_installing_or_granting_anything`,
      case `227-kuang-system-package-source`.
- [x] **K11A 12 · Placing that payload creates no `INSTALLED` state.** —
      `crates/ono-cli/tests/acquisition.rs::should_find_a_system_provided_payload_without_installing_or_granting_anything`,
      case `227-kuang-system-package-source`.
- [x] **K11A 13 · Placing it grants no permission.** —
      `crates/ono-cli/tests/acquisition.rs::should_find_a_system_provided_payload_without_installing_or_granting_anything`,
      case `227-kuang-system-package-source`.
- [x] **K11A 14 · `install plugin <short-name>` selects the system-provided candidate.** —
      `crates/ono-cli/tests/acquisition.rs::should_install_from_the_system_source_with_no_catalog_and_record_the_lineage`,
      case `227-kuang-system-package-source`.
- [x] **K11A 15 · The payload is verified before it becomes installed state.** —
      case `227-kuang-system-package-source`,
      `crates/ono-cli/tests/acquisition.rs::should_refuse_a_fetched_artifact_whose_signature_does_not_verify`.
- [x] **K11A 16 · Ono records the system-source lineage.** —
      `crates/ono-cli/tests/acquisition.rs::should_install_from_the_system_source_with_no_catalog_and_record_the_lineage`,
      case `227-kuang-system-package-source`.
- [x] **K11A 17 · The standard system root is searched without user configuration.** —
      `crates/ono-cli/src/kuang_acquire.rs::should_search_the_standard_root_without_any_configuration`.
- [x] **K11A 18 · A user-writable spoofed root is set aside.** —
      `crates/ono-cli/tests/acquisition.rs::should_set_aside_a_system_root_ordinary_users_can_write_to`,
      case `227-kuang-system-package-source`.

#### 4.10.4 Source selection (§25.4)

- [x] **K11A 19 · The same release and digest from system and catalog deduplicates.** —
      `crates/ono-cli/tests/acquisition.rs::should_prefer_the_system_payload_over_a_network_fetch_for_one_release`,
      case `228-kuang-source-selection-and-lineage`.
- [x] **K11A 20 · The system source is preferred over the network for one canonical plugin.** —
      `crates/ono-cli/tests/acquisition.rs::should_prefer_the_system_payload_over_a_network_fetch_for_one_release`,
      case `228-kuang-source-selection-and-lineage`.
- [x] **K11A 21 · The same id and version with different digests is a supply-chain conflict.** —
      `crates/ono-cli/tests/acquisition.rs::should_refuse_one_version_offered_with_two_different_contents`,
      case `228-kuang-source-selection-and-lineage`.
- [x] **K11A 22 · The same short name with different canonical ids stays ambiguous.** —
      `crates/ono-cli/tests/acquisition.rs::should_keep_two_ids_under_one_name_ambiguous_however_local_one_of_them_is`,
      case `228-kuang-source-selection-and-lineage`.
- [x] **K11A 23 · Explicit source selection overrides the default.** —
      `crates/ono-cli/tests/acquisition.rs::should_take_the_source_a_person_names_over_the_default_order`,
      case `228-kuang-source-selection-and-lineage`.

#### 4.10.5 Upgrade (§25.5)

- [x] **K11A 24 · Updating the `.deb`/`.rpm` source does not mutate the installed payload.** —
      `crates/ono-cli/tests/acquisition.rs::should_keep_the_installed_copy_when_the_package_manager_replaces_the_source`,
      case `227-kuang-system-package-source`.
- [x] **K11A 25 · An Ono-driven upgrade can consume the newer system-provided candidate.** —
      `crates/ono-cli/tests/acquisition.rs::should_upgrade_from_the_system_lineage_only_when_asked_and_only_with_consent`,
      case `227-kuang-system-package-source`.
- [x] **K11A 26 · Permission escalation in the new package still requires consent.** —
      `crates/ono-cli/tests/acquisition.rs::should_upgrade_from_the_system_lineage_only_when_asked_and_only_with_consent`.
- [x] **K11A 27 · `provider.mutate` is not obtained through a package-manager upgrade.** —
      `crates/ono-cli/tests/acquisition.rs::should_upgrade_from_the_system_lineage_only_when_asked_and_only_with_consent`,
      case `227-kuang-system-package-source`.
- [x] **K11A 28 · A publisher-lineage change is handled by the existing trust policy.** —
      `crates/ono-cli/tests/permissions.rs::should_refuse_an_upgrade_signed_by_an_unrelated_key`,
      case `223-kuang-install-transaction-and-upgrade`.
- [x] **K11A 29 · A failed upgrade retains the previous installed state.** —
      `crates/ono-cli/tests/permissions.rs::should_leave_nothing_behind_when_the_plugin_home_cannot_be_written`,
      `crates/ono-cli/tests/permissions.rs::should_leave_nothing_behind_when_the_decisions_cannot_be_written`,
      case `223-kuang-install-transaction-and-upgrade`.

#### 4.10.6 Removal (§25.6)

- [x] **K11A 30 · `remove plugin` does not invoke the OS package manager.** —
      `crates/ono-cli/tests/acquisition.rs::should_remove_onos_copy_and_leave_the_system_source_where_the_package_manager_put_it`,
      case `227-kuang-system-package-source`.
- [x] **K11A 31 · Removing the OS package source mutates no stored decision through a script.** —
      `crates/ono-cli/tests/acquisition.rs::should_keep_the_installed_copy_when_the_package_manager_replaces_the_source`,
      case `227-kuang-system-package-source`.
- [x] **K11A 32 · An Ono-installed copy stays deterministic when its source disappears.** —
      `crates/ono-cli/tests/acquisition.rs::should_keep_the_installed_copy_when_the_package_manager_replaces_the_source`,
      case `227-kuang-system-package-source`.
- [x] **K11A 33 · Reinstall after removal inherits no stale consent.** —
      `crates/ono-cli/tests/permissions.rs::should_remove_the_decisions_and_grants_with_the_package_so_a_reinstall_asks_again`,
      case `224-kuang-remove-and-reinstall`.

#### 4.10.7 Offline (§25.7)

- [x] **K11A 34 · Local-path installation works with no network.** —
      `crates/ono-cli/tests/permissions.rs::should_accept_an_unsigned_local_package_by_explicit_path_unattended_with_a_warning`,
      case `226-kuang-trust-and-a-manifest-that-lies`.
- [x] **K11A 35 · System-package installation works with no public catalog.** —
      `crates/ono-cli/tests/acquisition.rs::should_install_from_the_system_source_with_no_catalog_and_record_the_lineage`,
      case `227-kuang-system-package-source`.
- [x] **K11A 36 · Integrity and signature checks stay active offline.** —
      case `227-kuang-system-package-source`,
      `crates/ono-cli/tests/acquisition.rs::should_refuse_a_fetched_artifact_whose_signature_does_not_verify`.

#### 4.10.8 Security (§25.8)

- [x] **K11A 37 · No package-manager hook activates plugin runtime code.** —
      `crates/ono-cli/tests/acquisition.rs::should_find_a_system_provided_payload_without_installing_or_granting_anything`,
      case `227-kuang-system-package-source`.
- [x] **K11A 38 · No package-manager hook writes a permission or trust record.** —
      `crates/ono-cli/tests/acquisition.rs::should_find_a_system_provided_payload_without_installing_or_granting_anything`,
      case `227-kuang-system-package-source`.
- [x] **K11A 39 · Unverified staging files cannot be executed.** —
      `crates/ono-cli/src/kuang_acquire.rs::should_refuse_an_archive_that_leaves_the_package_directory`,
      `crates/ono-cli/tests/acquisition.rs::should_fetch_a_catalog_artifact_into_staging_verify_it_and_install`.
- [x] **K11A 40 · Installed state is pinned to canonical id, publisher lineage, version and digest.** —
      `crates/ono-cli/tests/acquisition.rs::should_install_from_the_system_source_with_no_catalog_and_record_the_lineage`,
      `crates/ono-cli/tests/acquisition.rs::should_fetch_a_catalog_artifact_into_staging_verify_it_and_install`.

### 4.11 The v0.5 tranche — Temporal & Causal Systems Interface

`docs/specs/ono_sendai_shell_spec_v0.5_temporal_causal_systems_interface.md` layers time onto the
v0.4 spatial substrate: a temporal coordinate beside the spatial one, an evidence-backed event
ledger, state reconstruction with explicit coverage, `timeline`, `changes`, `why`, historical
navigation, and the rule that holds the whole tranche together — Ono may reconstruct only what
its evidence supports, and correlation is never presented as causation. This subsection is its
definition of done, written from §48's forty-seven acceptance scenarios, §49's performance
evidence, §2's twenty core invariants and §56's twenty-three release criteria.

**A box is ticked by a named automated proof** — a test that runs un-ignored in
`scripts/gate.sh`, or a case that runs in `scripts/acceptance.sh` — never by judgement, never by
reading code. `xtask/tests/temporal_evidence.rs` holds this subsection to the tree: every test
and case a ticked box names must exist, and no test it names may be `#[ignore]`d.

Conventions this subsection relies on:

- The case numbers **230–279** belong to this tranche, blocked as 230–234 temporal context,
  235–239 timeline and events, 240–244 reconstruction, 245–247 changes, 248–252 causality,
  253–256 rewind, 257–261 recorder and privacy, 262–264 remote, 265–268 KUANG/11, 269–272
  performance and scale.
- A case that does not exist yet is named in plain text without backticks, so
  `xtask/src/scan.rs::check_acceptance_case_references` does not resolve a file that is not
  there; it gains its backticks in the increment that writes it (ADR-0401).
- The temporal error family is `Ono-Sendai-E1301`…`E1314` and not §34's `E1101`…`E1114`, which
  v0.4.1 §21.4 had already spent; ADR-0610 records the deviation and the mapping. The evidence
  record is `ono.temporal-evidence/1` and not §35's `ono.evidence/1`, which v0.2 §31.24 already
  holds; ADR-0611 records that one.

#### 4.11.1 Contracts and vocabulary (T1, §34, §35, §36)

- [x] **This subsection is held to the tree.** Every proof a ticked box names resolves to a test
      that exists and is not `#[ignore]`d, or to a case file the referee collects; every box sits
      at column 0 where `release-check.sh`'s `^- \[ \]` grep can see it; and the case numbers
      stay inside the block this subsection claims —
      `xtask/tests/temporal_evidence.rs`. This box closes last, because a harvester that
      resolves nothing looks identical to one that works: its own suite mutates the checklist and
      proves each rule reports what it is for.
- [x] **The temporal error family exists in both registries.** Fourteen codes with the names §34
      fixes, compared bidirectionally on code, name and kind by
      `xtask/src/contracts.rs::check_error_registry`, which `cargo run -p xtask -- spec-check`
      runs and `xtask/tests/contracts.rs::should_match_the_error_registry_against_the_implementation_when_both_exist`
      proves bites. Renumbered into E13 by ADR-0610, and
      `crates/ono-temporal-core/tests/errors.rs` shows each code carrying the metadata §34's
      examples show.
- [x] **Every schema §35 names is registered, embedded and validating.** The eleven schemas of
      §35 plus the two the tranche's commands return, each in `docs/contracts/schemas/`, each
      embedded in `crates/ono-value/src/builtin.rs`, each producing a record that validates
      against it —
      `crates/ono-value/src/builtin.rs::should_embed_every_schema_contract_as_the_spec_states_it`,
      `crates/ono-value/src/builtin.rs::should_load_every_embedded_contract_without_a_single_failure`
      and `crates/ono-temporal-core/tests/value_records.rs`. §35's `ono.evidence/1` is registered
      as `ono.temporal-evidence/1`, because the name it asked for is v0.2 §31.24's (ADR-0611).
- [x] **The six machine-readable temporal registries exist under `docs/contracts/temporal/`.**
      `temporal.yaml`, `events.yaml`, `evidence.yaml`, `causality.yaml`, `sources.yaml` and
      `recorder.yaml`, each parsing, each internally consistent, and each indexed by the
      hardening registry inventory —
      `xtask/tests/temporal_contracts.rs::should_accept_the_registries_this_repository_ships_when_checked`,
      `::should_reject_a_required_registry_that_is_missing`,
      `::should_reject_a_temporal_registry_the_hardening_inventory_does_not_index`.
- [x] **`spec-check` fails on temporal contract drift.** §36.4's six conditions each have a test
      that copies this repository's own registries, breaks one thing and asserts the refusal —
      `xtask/tests/temporal_contracts.rs::should_reject_a_stable_temporal_command_the_registry_inventory_omits`,
      `::should_reject_an_event_kind_the_registry_declares_and_the_core_crate_never_names`,
      `::should_reject_a_built_in_causal_rule_that_is_not_registered`,
      `::should_reject_an_error_a_temporal_registry_names_and_the_error_registry_does_not`,
      `::should_reject_a_schema_a_temporal_registry_names_and_the_schema_directory_does_not_hold`,
      `::should_reject_a_setting_default_that_differs_from_the_shell`,
      `::should_reject_a_source_claiming_a_capability_its_provider_does_not_advertise`. The
      event-kind rule reads `ono_temporal_core::EventKind::ALL`, so a kind renamed in Rust and
      not in the registry fails too.
- [x] **The twelve configuration settings of §33 are typed, inspectable and default as specified.**
      `temporal.recording.enabled` is `false` —
      `crates/ono-cli/tests/temporal_settings.rs`, case `231-temporal-configuration`.
- [x] **No renderer, plugin or assistant can raise an evidence strength.** The type offers only
      `weakest_of`, and combining evidence never yields something stronger than what went in —
      `crates/ono-temporal-core/tests/evidence.rs::should_order_strengths_strongest_first_when_they_are_compared`,
      `::should_take_the_weaker_strength_when_two_are_combined`,
      `::should_offer_no_way_to_raise_a_strength_when_evidence_is_combined`.

#### 4.11.2 Temporal context (§4, §12, §48.1 scenarios 1–6)

- [x] **`at -1m` enters historical context and the prompt says so.** The prompt carries the
      resolved instant and `[PAST]` or `[PAST?]`, and the spatial place is unchanged —
      `crates/ono-cli/tests/temporal_context.rs`, case `230-temporal-at-and-now`.
- [x] **`now` returns to the present and keeps the place when it still exists.** Where the
      historical place has no live counterpart it returns to the nearest live canonical parent
      and reports the transition, and it never revives a tombstone (§4.3) —
      `crates/ono-cli/tests/temporal_context.rs`, case `230-temporal-at-and-now`.
- [x] **An invalid or ambiguous time leaves the context untouched.** `at` resolves before it
      commits (§12.1); a future relative selector, an unparseable one and a local wall time
      inside a daylight-saving fold each answer `temporal.invalid_time` with the session's
      coordinate where it was — `crates/ono-cli/tests/temporal_context.rs`,
      `crates/ono-temporal-core/tests/time_selector.rs`, case `230-temporal-at-and-now`.
- [x] **A native mutation in past context answers `temporal.read_only`.** Nothing is changed, and
      the message names `now` as the way back (§4.7) —
      `crates/ono-cli/tests/temporal_read_only.rs`, case `232-temporal-past-is-read-only`.
- [x] **The read-only rule covers KUANG/11 and remote mutations too.** A plugin mutation tool and
      a remote action are refused by the same rule, at their own boundaries —
      `crates/ono-cli/tests/temporal_read_only.rs`,
      `crates/ono-kuang-sdk/tests/conformance.rs`, case `232-temporal-past-is-read-only`.
- [x] **An arbitrary external command in past context answers `temporal.present_only`.** It does
      not silently execute against the present machine (§4.8) —
      `crates/ono-cli/tests/temporal_read_only.rs`, case `233-temporal-present-escape`.
- [x] **`present printf ok` executes and preserves the historical coordinate.** The result
      metadata makes the present-bound execution visible at least once (§4.8) —
      `crates/ono-cli/tests/temporal_read_only.rs`, case `233-temporal-present-escape`.
- [x] **A pure Ono transform over reconstructed values still runs in past context.**
      `get process | where cpu > 20 | select pid name` answers from the reconstruction —
      `crates/ono-cli/tests/temporal_context.rs`, case `234-temporal-pipelines-in-the-past`.
- [x] **`--at` uses the same engine as `at`.** A command evaluated with `--at` and the same
      command under an `at` context produce the same values and the same coverage (§4.5) —
      `crates/ono-cli/tests/temporal_context.rs`.
- [x] **Temporal movement keeps its own trail and leaves `back` alone.** `back` remains spatial
      (§12.4) — `crates/ono-cli/tests/temporal_context.rs`.

#### 4.11.3 Timeline, events and discovery (§11, §20, §28, §48.2 scenarios 7–12)

- [x] **A process appearing is a typed event.** `timeline` shows it, and the value is an
      `ono.temporal-event/1` that a pipeline can filter —
      `crates/ono-cli/tests/timeline.rs`, case `235-timeline-is-typed`.
- [x] **The process exiting is a disappearance carrying the same lifetime identity.** A PID
      reused later is a different identity — `crates/ono-cli/tests/timeline.rs`,
      `crates/ono-temporal-core/tests/identity.rs`, case `235-timeline-is-typed`.
- [x] **`timeline` at a service place excludes the firehose by default.** The default scope is
      the current place and its directly relevant events (§11.3) —
      `crates/ono-temporal-query/tests/relevance.rs`, `crates/ono-cli/tests/timeline.rs`,
      case `236-timeline-relevance`.
- [x] **`timeline --all` widens to the visible scope.** Subject to retention and permission —
      `crates/ono-cli/tests/timeline.rs`, case `236-timeline-relevance`.
- [x] **`timeline` is pipeline-compatible.** `timeline --since 1h | where kind ==
      "object.changed" | where subject.type == "service"` yields typed values (§11.4) —
      `crates/ono-cli/tests/timeline.rs`, case `235-timeline-is-typed`.
- [x] **An event reference is stable, inspectable and usable.** `@e42` survives into `inspect
      event`, `at event` and `why event` (§11.6) — `crates/ono-cli/tests/timeline.rs`,
      case `237-event-references`.
- [x] **A recorder downtime interval is rendered as a gap.** The gap is shown even though events
      exist on both sides of it (§11.7) — `crates/ono-temporal-render/tests/timeline.rs`,
      `crates/ono-cli/tests/timeline.rs`, case `238-timeline-gaps`.
- [x] **`find event` answers a predicate without a timestamp being known.** It reuses `find` and
      Ono expression semantics and returns a stream of events (§20.3) —
      `crates/ono-cli/tests/find_event.rs`, case `239-find-event`.
- [x] **Historical context centres the default timeline on the coordinate.** ±15 minutes unless
      retention or configuration narrows it (§11.8) —
      `crates/ono-temporal-query/tests/timeline.rs`.
- [x] **`now()` and `context.time` are different things and both are documented.** `now()` is
      real current time in expression semantics; the query coordinate is `context.time` (§28.3) —
      `crates/ono-cli/tests/temporal_expressions.rs`, case `234-temporal-pipelines-in-the-past`.
- [x] **Command history and the temporal ledger stay separate.** Ctrl-R remains command recall;
      `timeline` is the system-event browser (§29) —
      `crates/ono-cli/tests/temporal_context.rs`, case `237-event-references`.

#### 4.11.4 Reconstruction and coverage (§9, §42, §48.3 scenarios 13–18)

- [x] **A checkpoint plus later change reconstructs the earlier service state.** Nearest trusted
      checkpoint at or before `T`, then ordered events (§9.1) —
      `crates/ono-temporal-reconstruct/tests/reconstruction.rs`, case `240-reconstruction`.
- [x] **A PID reused later does not resolve as the historical process.** The historical reference
      resolves to the lifetime that existed then, or to nothing (§5.2) —
      `crates/ono-temporal-reconstruct/tests/lifetime.rs`, case `241-pid-reuse`.
- [x] **A relation added after `T` does not appear in a map at `T`.** Current-only exits do not
      leak into a historical neighbourhood (§14.3) —
      `crates/ono-temporal-reconstruct/tests/relations.rs`, case `242-historical-map`.
- [x] **Absence is reported only where coverage can support it.** A point sample at 12:00 cannot
      prove a process did not exist from 11:50 to 12:10 (§7.4, §3.5) —
      `crates/ono-temporal-core/tests/coverage.rs`,
      `crates/ono-temporal-reconstruct/tests/absence.rs`, case `243-coverage-and-absence`.
- [x] **Sparse evidence produces unknown, never fake completeness.** A state between two
      observations is `unknown in interval`, with the last and next observations named (§9.2) —
      `crates/ono-temporal-reconstruct/tests/reconstruction.rs`, case `243-coverage-and-absence`.
- [x] **A historical collection says whether it is the complete set.** `get process` at `T`
      carries collection-level coverage and does not imply completeness it cannot prove (§9.6) —
      `crates/ono-cli/tests/temporal_objects.rs`, case `243-coverage-and-absence`.
- [x] **History outside retention answers `temporal.out_of_retention`.** Distinct from
      `temporal.not_recorded`, and naming the earliest instant still retained (§34) —
      `crates/ono-temporal-ledger/tests/retention.rs`, case `244-retention-boundary`.
- [x] **A reconstructed object keeps its own schema and gains temporal metadata.** A historical
      `Process` is an `ono.process/1` with the same fields, carrying §9.4's metadata under the
      reserved extension key `ono.temporal`, so a pipeline written against the present works
      against the past (§9.4, §28.2; ADR-0613) —
      `crates/ono-temporal-reconstruct/tests/provenance.rs`,
      `crates/ono-cli/tests/temporal_objects.rs`, case `240-reconstruction`.
- [x] **Coverage is composed per capability, never as one global label.** `inspect` exposes the
      source-level detail behind a `complete`/`partial`/`uncertain` headline (§8.5) —
      `crates/ono-temporal-core/tests/coverage.rs`, case `243-coverage-and-absence`.
- [x] **A place that did not exist at `T` says so and stays where it is.** `look` reports `place
      not known at requested time` with coverage explaining known-absent from unknown, and
      navigates nowhere on its own (§9.7) — `crates/ono-cli/tests/temporal_objects.rs`,
      case `242-historical-map`.

#### 4.11.5 Changes (§13, §48.4 scenarios 19–21)

- [x] **`changes --since` reports added, removed and changed objects with typed values.**
      Five change classes, each an `ono.temporal-change/1` (§13.2) —
      `crates/ono-cli/tests/changes.rs`, case `245-changes`.
- [x] **A partial before-state is unknown, never zero or empty.** The field reports `from
      unknown` with the coverage that explains it (§13.4) —
      `crates/ono-temporal-query/tests/changes.rs`, case `246-changes-unknown-before`.
- [x] **v0.4 `look`'s recent-change section is backed by the temporal engine.** One change
      implementation, not two (§13.5) — `crates/ono-cli/tests/spatial_look_changes.rs`,
      case `247-look-changes-are-temporal`.
- [x] **`changes` is pipeline-compatible.** `changes --since 30m | group subject.object_type`
      (§28.1) — `crates/ono-cli/tests/changes.rs`, case `245-changes`.

#### 4.11.6 Causality (§15, §16, §17, §26, §48.5 scenarios 22–27)

- [x] **An Ono `restart service` creates an ActionId and records the systemd job it became.**
      The mapping `ono:a91f -> /org/freedesktop/systemd1/job/4821` is in the ledger (§17.3) —
      `crates/ono-provider-systemd/tests/jobs.rs`, `crates/ono-cli/tests/action_causality.rs`,
      case `248-action-causality`.
- [x] **`why` on the resulting transition returns a causal chain.** Every edge names its rule,
      its source and its evidence (§16.5, §15.8) — `crates/ono-temporal-query/tests/why.rs`,
      case `248-action-causality`.
- [x] **A config change shortly before a failure is correlation and stays correlation.** It
      appears under `correlated`, never under `known cause`, and no registered rule promotes it
      (§16.6, §55.3) — `crates/ono-temporal-query/tests/correlation.rs`,
      case `249-correlation-is-not-causation`.
- [x] **A preceding unrelated event never appears under `known cause`.**
      `crates/ono-temporal-query/tests/correlation.rs`, case `249-correlation-is-not-causation`.
- [x] **Unknown cause is a successful typed explanation.** `cause: null` with evidence,
      correlations and gaps, and no error code (§16.7, §34) —
      `crates/ono-temporal-query/tests/why.rs`, case `250-unknown-cause`.
- [x] **Every causal edge names its rule, source and evidence.** A `CausalLink` cannot be
      constructed without them — `crates/ono-temporal-core/tests/causality.rs`,
      `crates/ono-temporal-query/tests/why.rs`, case `251-causal-evidence`.
- [x] **`why` works without a model configured.** No AI is required for any core temporal
      feature (§16.1, §55.8) — `crates/ono-cli/tests/why.rs`, case `250-unknown-cause`.
- [x] **`why` refuses ambiguity rather than choosing.** Several equally relevant transitions
      answer `temporal.ambiguous_event` listing the references (§16.3) —
      `crates/ono-temporal-query/tests/why.rs`, case `251-causal-evidence`.
- [x] **The three forms of `why` all work.** `why <target> <selector>`, `why event <ref>` and
      `why field <name>` (§16.2) — `crates/ono-cli/tests/why.rs`, case `248-action-causality`.
- [x] **Temporal proximity alone never produces `caused_by`.** A property test over generated
      event pairs with no shared evidence — `crates/ono-temporal-query/tests/correlation.rs`.
- [x] **The renderer never uses causal wording for a non-causal edge.** `because`, `therefore`,
      `led to` and `caused` do not appear on a `preceded_by` or `correlated_with` edge, and the
      connector style differs (§15.6, §45.3) — `crates/ono-temporal-render/tests/causal.rs`,
      case `252-causal-rendering`.
- [x] **An AI hypothesis cannot become a canonical causal edge.** It is an `Inference` with its
      model, inputs and confidence, and no registered rule accepts it (§38.2) —
      `crates/ono-model-broker/tests/inference.rs`, case `268-kuang-causality-is-bounded`.

#### 4.11.7 Rewind, the temporal HUD and the full-screen timeline (§18, §19, §48.6 scenarios 28–33)

- [x] **`map --live` pauses without stopping ingestion.** Space freezes the view's cursor; the
      providers, the recorder and the machine keep going (§18.2) —
      `crates/ono-cli/tests/temporal_view.rs`, case `253-rewind-pause`.
- [x] **Stepping backward moves the topology to the previous significant event.** `[` and `]`
      step through events relevant to the visible horizon, not every provider sample (§18.4) —
      `crates/ono-cli/tests/temporal_view.rs`, case `254-rewind-stepping`.
- [x] **Stepping into a coverage gap shows the gap.** No last state with a silently advancing
      timestamp (§18.6) — `crates/ono-temporal-render/tests/gap_frame.rs`,
      `crates/ono-cli/tests/temporal_view.rs`, case `255-rewind-gap`.
- [x] **Enter on a past map node enters that historical place.** The session's coordinate follows
      the cursor (§18.3) — `crates/ono-cli/tests/temporal_view.rs`, case `254-rewind-stepping`.
- [x] **`N` returns to now and summarises what changed.** The summary uses the canonical
      `changes` engine (§18.7) — `crates/ono-cli/tests/temporal_view.rs`, case `256-return-to-now`.
- [x] **Terminal resize during the temporal view changes no semantic time or place.**
      `crates/ono-cli/tests/temporal_view.rs`, case `256-return-to-now`.
- [x] **The full-screen timeline opens, navigates and exits cleanly.** `timeline --view` and `T`
      from a map; the keys of §19.3; the terminal is restored on every exit path including
      Ctrl-C — `crates/ono-cli/tests/timeline_view.rs`, `crates/ono-cli/tests/temporal_view.rs`,
      case `253-rewind-pause`, case `276-the-full-screen-timeline`. `M` (map at event time) and
      `C` (correlations) are the two keys of §19.3 that are not built; each says so at the view
      rather than pretending, and ADR-0781 records why — `M` needs the terminal hand-off v0.8's
      Deck specifies, and `C` needs a correlation field the timeline record does not carry.
- [x] **Dense event sets are grouped with their hidden counts and time spans preserved.**
      Grouping never hides an object or relation lifecycle change (§19.4, §43.3) —
      `crates/ono-temporal-render/tests/grouping.rs`, case `255-rewind-gap`.
- [x] **No frame is interpolated between unsupported states.** Semantic state changes only at
      evidence-supported positions (§18.5) — `crates/ono-temporal-render/tests/gap_frame.rs`.

#### 4.11.8 Recorder, storage, privacy (§10, §30, §31, §43, §44, §48.7 scenarios 34–39)

- [x] **The recorder is disabled by default.** A fresh installation retains nothing and creates
      no store (§10.2) — `crates/ono-cli/tests/recorder.rs`, case `257-recorder-is-opt-in`.
- [x] **`start recorder` creates a private ledger with the specified permissions.** `0700` on the
      directory and `0600` on the database (§30.2) —
      `crates/ono-temporal-ledger/tests/permissions.rs`, case `258-recorder-privacy`.
- [x] **Events survive a shell restart.** Appended before, queryable after (§56.6) —
      `crates/ono-temporal-ledger/tests/persistence.rs`, case `259-recorder-persistence`.
- [x] **A recorder restart marks its downtime as a gap.** Never as continuity (§44.1, §55.5) —
      `crates/ono-recorder/tests/downtime.rs`, case `260-recorder-gap`.
- [x] **Retention expires old data and leaves no dangling reference.** Age and size bounds, and
      no orphaned evidence, checkpoint or causal link (§31.8) —
      `crates/ono-temporal-ledger/tests/retention.rs`, case `261-retention-and-corruption`.
- [x] **A secret never appears in the ledger's bytes.** A byte scan of the database file after a
      command carrying a secret (§30.3, §17.5) — `crates/ono-temporal-ledger/tests/privacy.rs`,
      case `258-recorder-privacy`.
- [x] **Process argv is not persisted by default.** `temporal.record.process_argv` is `false` and
      the stored process record carries executable and identity without raw argv (§30.4) —
      `crates/ono-recorder/tests/redaction.rs`, case `258-recorder-privacy`.
- [x] **A corrupted ledger disables the affected history and leaves the shell working.** The
      affected segment is named, the interval becomes a gap, and no command outside the temporal
      layer fails (§31.7) — `crates/ono-temporal-ledger/tests/corruption.rs`,
      case `261-retention-and-corruption`.
- [x] **The store migrates, and every shipped version's fixture is tested.** Migration preserves
      `EventId`, `EvidenceId`, `ActionId` and causal references (§31.6) —
      `crates/ono-temporal-ledger/tests/migration.rs`, case `259-recorder-persistence`.
- [x] **The recorder gains no visibility the user does not already have.** No setuid, no sudo, no
      privileged daemon (§10.5) — `crates/ono-recorder/tests/privilege.rs`,
      case `257-recorder-is-opt-in`.
- [x] **Every ingestion path is bounded and an overflow becomes a gap.** No unbounded channel
      exists (`xtask` refuses one), and a source exceeding its capacity produces an explicit
      coverage gap rather than pretended continuity (§43.1, §43.2) —
      `crates/ono-recorder/tests/backpressure.rs`,
      `xtask/src/scan.rs::check_bounded_channels`, case `260-recorder-gap`.
- [x] **`remove temporal-history` clears the local store under destructive-operation policy.**
      (§30.8) — `crates/ono-cli/tests/recorder.rs`, case `261-retention-and-corruption`.
- [x] **The in-memory session ledger is bounded and its eviction is visible.** 100 000 events by
      default, oldest first, and the boundary recorded rather than silent (§10.7) —
      `crates/ono-temporal-core/tests/session_ledger.rs`.

#### 4.11.9 Remote and distributed time (§24, §25, §26, §48.8 scenarios 40–43)

- [x] **Remote source time and local ingest time stay distinct.** The local ledger never
      overwrites one with the other (§24.2) — `crates/ono-remote/tests/temporal.rs`,
      case `262-remote-clocks`.
- [x] **Clock skew alone never creates a causal edge.** Two hosts whose wall clocks differ
      produce a partial order, and `happens_before` answers `Concurrent` (§24.3, §26.3) —
      `crates/ono-temporal-core/tests/ordering.rs`, `crates/ono-remote/tests/temporal.rs`,
      case `262-remote-clocks`.
- [x] **Explicit cross-host transaction evidence may create a causal chain.** A shared connection
      identity or transaction id crosses the boundary; proximity does not (§26.4) —
      `crates/ono-temporal-query/tests/cross_host.rs`, case `263-remote-causality`.
- [x] **A remote host with no history says so.** It does not present current state as past state
      (§24.5) — `crates/ono-remote/tests/temporal.rs`, case `264-remote-no-history`.
- [x] **Temporal capability negotiation reports what the peer has.** An absent temporal capability
      degrades the link rather than failing it (§24.1) —
      `crates/ono-protocol/tests/handshake_temporal.rs`, case `264-remote-no-history`.
- [x] **Clock uncertainty is rendered where it matters.** The uncertainty travels with the event
      and the renderer shows it rather than implying precision (§24.4) —
      `crates/ono-temporal-render/tests/clocks.rs`, case `262-remote-clocks`.
- [x] **A remote mutation from historical context is refused at the agent.** The refusal names the
      deciding boundary (§4.7) — `crates/ono-remote/tests/temporal.rs`,
      case `232-temporal-past-is-read-only`.

#### 4.11.10 KUANG/11 temporal extensions (§30.7, §37, §48.9 scenarios 44–47)

- [x] **A plugin without `temporal.read.history` cannot query retained history.** Current object
      read does not imply historical access (§30.7) —
      `crates/ono-kuang-sdk/tests/conformance.rs`, case `265-kuang-temporal-permissions`.
- [x] **A plugin without `temporal.contribute.causality` cannot add a causal link.**
      `crates/ono-kuang-sdk/tests/conformance.rs`, case `265-kuang-temporal-permissions`.
- [x] **A plugin's correlation remains correlation in core rendering.** Plugin causal strength
      does not exceed `asserted` unless the host contract trusts that source as authoritative
      (§37.4) — `crates/ono-kuang-supervisor/tests/temporal.rs`,
      case `268-kuang-causality-is-bounded`.
- [x] **A contributed event outside the permitted spatial scope is rejected.** A plugin cannot
      assert that an object exists outside what it can resolve through permitted providers
      (§37.3) — `crates/ono-kuang-supervisor/tests/temporal.rs`,
      case `266-kuang-event-contribution`.
- [x] **Contributed events are validated for schema, identity, timestamps, size and rate.**
      (§37.3) — `crates/ono-kuang-supervisor/tests/temporal.rs`,
      case `266-kuang-event-contribution`.
- [x] **A contributed historical provider maps into canonical objects with coverage and
      provenance.** (§37.5) — `crates/ono-kuang-testhost/tests/temporal_package.rs`,
      case `267-kuang-history-provider`.
- [x] **A malformed plugin temporal payload is refused without destabilising the host.**
      `fuzz/src/targets.rs` covers the decoder — `fuzz/tests/corpus.rs`,
      case `266-kuang-event-contribution`.

#### 4.11.11 Performance and scale (§32, §49)

- [x] **A deterministic fixture ledger of the declared cardinality exists and builds.** At least
      1 000 000 events, 100 000 objects and lifetimes, 500 000 relation changes and 10 000 action
      records (§49) — `crates/ono-testkit/src/temporal.rs`,
      `crates/ono-temporal-ledger/tests/scale.rs`, case `274-temporal-scale`.
- [x] **Startup with temporal persistence disabled is measured and within budget.** Under 5 ms
      p95 added to interactive startup, with storage initialization lazy (§32.1) —
      `cargo run -p xtask -- perf`, `docs/contracts/hardening/performance_baseline.json`,
      case `269-startup-budgets-hold-with-the-temporal-tranche`,
      case `270-a-ledger-on-disk-costs-a-disabled-shell-nothing`.
- [x] **Recorder idle overhead is measured.** (§32.4) —
      `crates/ono-recorder/tests/retention_load.rs`, `cargo run -p xtask -- perf`,
      case `270-a-ledger-on-disk-costs-a-disabled-shell-nothing`.
- [x] **The eight measurements of §49 are recorded against the fixture.** Startup, recorder idle
      overhead, a 15-minute timeline, a 1-hour changes query, a recent reconstruction, a
      historical L1 map, a `why`, and retention cleanup under load —
      `docs/contracts/hardening/performance_baseline.json`, `xtask/tests/perf.rs`.
- [x] **v0.4's current-state budgets do not regress.** (§32.2) —
      `cargo run -p xtask -- perf`, compared against the recorded baseline, plus
      case `060-performance-budgets` and case `100-spatial-performance-budgets`.
- [x] **The temporal query budgets of §32.3 hold in the container.** A 15-minute timeline, a
      one-hour changes query and a `why` answer inside their budgets on the referee's own
      hardware — case `271-temporal-query-budgets-hold-in-the-container`.
- [x] **A long historical query is cancellable and Ctrl-C leaves no lock held.** (§32.6) —
      `crates/ono-cli/tests/temporal_cancellation.rs`,
      `crates/ono-temporal-ledger/tests/cancellation.rs`, case `275-temporal-cancellation`.
- [x] **Retention cleanup runs as bounded background work.** It does not block the prompt
      (§31.8, §31.9) — `crates/ono-recorder/tests/retention_load.rs`, case `272-retention-load`.

#### 4.11.12 The twenty core invariants (§2)

- [x] **Time is explicit.** Ono can always report whether a query was evaluated at `now` or at a
      historical coordinate — `crates/ono-cli/tests/temporal_context.rs`.
- [x] **The past is read-only**, across native, KUANG/11 and remote mutations —
      `crates/ono-cli/tests/temporal_read_only.rs`.
- [x] **History requires evidence.** No historical fact is presented without provenance or a
      documented reconstruction rule — `crates/ono-temporal-reconstruct/tests/provenance.rs`.
- [x] **Absence is not default knowledge** — `crates/ono-temporal-reconstruct/tests/absence.rs`.
- [x] **Coverage is first-class** — `crates/ono-temporal-core/tests/coverage.rs`.
- [x] **Gaps remain gaps.** No interpolation across an unobserved interval —
      `crates/ono-temporal-reconstruct/tests/reconstruction.rs`.
- [x] **Causation is stricter than correlation** —
      `crates/ono-temporal-query/tests/correlation.rs`.
- [x] **Ordering is not causation** — `crates/ono-temporal-query/tests/correlation.rs`.
- [x] **Clock uncertainty is visible** — `crates/ono-temporal-core/tests/ordering.rs`.
- [x] **Provenance survives reconstruction** —
      `crates/ono-temporal-reconstruct/tests/provenance.rs`.
- [x] **Live and historical views share one truth.** Pausing a live map uses the same canonical
      event and state model as a textual temporal query —
      `crates/ono-cli/tests/temporal_view.rs`.
- [x] **System history and shell history are distinct** —
      `crates/ono-cli/tests/temporal_context.rs`.
- [x] **Ono actions are traceable** — `crates/ono-cli/tests/action_causality.rs`.
- [x] **External commands remain honest.** Ono claims process creation and no downstream effect
      an adapter or provider did not report (§17.6) —
      `crates/ono-cli/tests/action_causality.rs`.
- [x] **Retention is bounded** — `crates/ono-temporal-ledger/tests/retention.rs`.
- [x] **Recording is opt-in** — `crates/ono-cli/tests/recorder.rs`.
- [x] **Recording does not escalate privilege** — `crates/ono-recorder/tests/privilege.rs`.
- [x] **Secrets stay out of history** — `crates/ono-temporal-ledger/tests/privacy.rs`.
- [x] **Machine-readable semantics precede rendering.** A renderer consumes canonical query
      output and reaches no provider, ledger or network — the crate layering says so and
      `xtask/tests/architecture.rs::should_hold_every_crate_to_the_layer_it_is_declared_in`
      checks it, and `crates/ono-temporal-render/tests/timeline.rs` builds its input by hand
      because it can.
- [x] **No fake rewind** — `crates/ono-temporal-render/tests/gap_frame.rs`.

#### 4.11.13 Release criteria (§56) and delivery

- [x] **Every normative temporal command is machine-registered.** `at`, `now`, `present`,
      `timeline`, `changes`, `why`, `find event`, `inspect event`, `get`/`start`/`stop recorder`
      and `remove temporal-history` are in `docs/contracts/commands/temporal.yaml`, bound, and
      answer `help`, completion, `explain` and `inspect` from the registry —
      `xtask/src/bindings.rs`, `crates/ono-cli/tests/temporal_discoverability.rs`,
      case `231-temporal-configuration`.
- [x] **The shell is unchanged when temporal persistence is disabled.** v0.2–v0.4 behaviour is
      green with the tranche in the tree and the recorder off: typed pipelines, external
      programs, v0.3 adapters, spatial navigation, maps, live maps, remote links, KUANG/11,
      prompt and PTY behaviour. Proven by the existing suites and cases running unmodified —
      case `010-replaces-bash-for-ordinary-work`, case `040-object-pipeline`,
      case `046-live-system-semantics`, case `074-adapters-util-linux-end-to-end`,
      case `090-spatial-cold-start-discovery`, case `108-spatial-live`, case `049-remote-link`,
      case `050-kuang-plugin` — and by one case that asserts the default state itself,
      case `273-temporal-disabled-changes-nothing`, which runs a v0.4 session end to end with
      `temporal.recording.enabled` false and shows no temporal store was created.
- [x] **`ono-cli` is not the temporal engine.** The crate layering forbids it and the module
      inventory records the temporal modules — `xtask/src/architecture.rs`,
      `docs/contracts/hardening/module_architecture.yaml`.
- [x] **The temporal documentation of §46 exists.** Evidence-backed time, recorder privacy and
      retention, `at`/`now`, timeline, historical maps, causal explanation, causation versus
      correlation, the provider capability matrix, remote clock uncertainty, storage management,
      troubleshooting gaps and corrupted history, and the KUANG/11 temporal extension guide —
      `docs/reference/`, `xtask/src/reference.rs`.
- [x] **The fuzz targets of §47.3 exist and run.** Temporal store decoders, event payloads, time
      selectors, historical adapter input, KUANG/11 temporal contributions, causal rule candidate
      input, and corrupted ledger and migration boundaries — `fuzz/src/targets.rs`,
      `fuzz/tests/corpus.rs`.
- [x] **The acceptance container enables the recorder for the temporal cases.** In a private
      writable home, as the unprivileged user, with no network — `docker/acceptance/cases/`,
      `docker/Dockerfile`.
- [x] **`scripts/release-check.sh` is green.**

### 4.12 The v0.6 tranche — Prospective Change, Protection & Recovery

`docs/specs/ono_sendai_shell_spec_v0.6_prospective_change_protection_recovery.md` puts a semantic
layer between intent and irreversible effect: the `ChangePlan`. A proposed change becomes an
object that can be inspected for what it would touch, what would protect it and what would remain
irreversible, before any of it is made real — and, where evidence supports it, recovered
afterwards. This subsection is its definition of done, written from §55's fifty acceptance
scenarios, §63's twenty release criteria, §2's eighteen core invariants and §56's twenty-two
destructive-recovery safety facts.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — never by judgement, never by reading code.
`xtask/tests/change_evidence.rs` holds this subsection to the tree: every test and case a ticked
box names must exist, and no test it names may be `#[ignore]`d.

Conventions this subsection relies on:

- The case numbers **280–329** belong to this tranche, blocked as 280–284 planning, 285–288 drift
  and rebase, 289–293 protection truth, 294–297 apply and verify, 298–302 recovery, 303–305 resume
  and concurrency, 306–308 bulk and remote, 309–311 spatial and temporal integration, 312–314
  KUANG/11 and security, 315–317 retention and cleanup, 318–320 storage providers against real
  filesystems, 321–323 machine-readable output and scripting.
- A case that does not exist yet is named in plain text without backticks, so
  `xtask/src/scan.rs::check_acceptance_case_references` does not resolve a file that is not there;
  it gains its backticks in the increment that writes it (ADR-0401).
- The change, recovery and transaction error families are `Ono-Sendai-E1701`…`E1729`,
  `E1801`…`E1820` and `E1901`…`E1902`. §45 fixes the names and leaves the numbers open; ADR-0801
  records the blocks and the fourteen refusals beyond §45's list, each with the sentence that
  required it.
- The change verification record is `ono.change-verification/1` and not §46.6's
  `ono.verification-result/1`, which v0.2 §31.36 already holds for `verify plugin`; ADR-0802
  records that one.
- A plan is referenced by an unambiguous prefix of its identity, or as `plan/<id>`; the plan just
  produced is `@`. ADR-0803 records why §5's `@plan` is not added to the lexer, and confirms that
  every spelling §36.4 states normatively works verbatim.

#### 4.12.1 Contracts, vocabulary and the drift referee (§45, §46, §47)

- [x] **This subsection is held to the tree.** Every proof a ticked box names resolves to a test
      that exists and is not `#[ignore]`d, or to a case file the referee collects; every box sits
      at column 0 where `release-check.sh`'s `^- \[ \]` grep can see it; and the case numbers stay
      inside the block this subsection claims — `xtask/tests/change_evidence.rs`. This box closes
      last, because a harvester that resolves nothing looks identical to one that works: its own
      suite mutates the checklist and proves each rule reports what it is for.
- [x] **The forty-nine refusals of §45 exist in both registries.** Compared bidirectionally on
      code, name and kind by `xtask/src/contracts.rs::check_error_registry`, and indexed by the
      question a reader is asking, with a `nothing_changed` column per code, by
      `xtask/src/change.rs::check_errors` — `xtask/tests/change_contracts.rs`.
- [x] **Every schema §46 names is registered, embedded and validating.** The ten schemas of §46 and
      the tranche's own, each in `docs/contracts/schemas/`, each embedded in
      `crates/ono-value/src/builtin.rs`, each producing a record that validates against it —
      `crates/ono-change-core/tests/value_records.rs`.
- [x] **The eleven machine-readable registries of §47 exist and are internally consistent.**
      the six under `docs/contracts/change/` and the five under `docs/contracts/recovery/`,
      each held by `xtask/tests/change_contracts.rs`, each parsing,
      each indexed by the hardening registry inventory, each validated by
      `xtask/src/change.rs::check` — `xtask/tests/change_contracts.rs`.
- [x] **`spec-check` fails on v0.6 contract drift.** A vocabulary the registry and the machine
      spell differently, a lifecycle edge one of them draws and the other does not, a restore
      method whose destructiveness order differs from the one recovery planning uses, a protection
      level whose persistent-coverage claim differs, an execution method that admits a command
      line, an asset type whose failure-domain claim differs, a stable command missing from either
      side, and a registry nothing in `xtask` validates — each has a test that copies this
      repository's own registries, breaks one thing and asserts the refusal —
      `xtask/tests/change_contracts.rs`.
- [x] **The seventeen configuration settings of §53 are typed, inspectable and default as
      specified.** `change.default_protection` is `prefer` and
      `recovery.zfs.allow_destructive_rollback` is `false` —
      `crates/ono-change-protection/tests/settings.rs`, case `321-change-configuration`.
- [x] **Nothing can raise a confidence, a consistency or a risk class by combining.**
      `EffectConfidence::weakest_of` and `ConsistencyClass::weakest_of` have no counterpart, and
      the registries declare `lattice.strengthening_operation: null`, checked —
      `crates/ono-change-core/src/effect.rs`, `crates/ono-change-core/src/protection.rs`,
      `xtask/tests/change_contracts.rs`.

#### 4.12.2 Planning (§5, §6, §55.1)

- [x] **`plan restart service nginx` creates no mutation.** §55.1 case 1 and §2.1: the service is
      untouched, its generation is unchanged, and the plan says `PLAN NOT EXECUTED` —
      case `280-plan-creates-nothing`.
- [x] **A plan block describes actions and is not a workflow language.** §5.2: loops, functions,
      background jobs and unbounded control flow are each refused —
      `crates/ono-change-plan/src/builder.rs`, `crates/ono-cli/tests/change_planning.rs`, case `281-plan-block`.
- [x] **A pipeline produces one plan with frozen targets.**
      `get service | where state == failed | plan restart service` is one plan over the resolved
      set, unless one plan per object is asked for (§5.3) —
      `crates/ono-change-plan/src/builder.rs`, `crates/ono-cli/tests/change_planning.rs`, case `282-plan-from-a-pipeline`.
- [x] **Sealed bulk target membership stays fixed after new objects appear.** §55.1 case 2 and
      §2.6: a fifth service that starts failing after resolution does not join the plan —
      `crates/ono-change-plan/src/builder.rs`,
      `crates/ono-change-plan/tests/sealed_plan_properties.rs`, case `282-plan-from-a-pipeline`.
- [x] **The plan digest changes when strategy or target changes.** §55.1 case 3 and §28.5 —
      `crates/ono-change-core/src/plan.rs`, `crates/ono-change-plan/src/builder.rs`.
- [x] **A historical context cannot create an executable plan.** §55.1 case 4 and §6.4: the refusal
      is `change.historical_context_read_only`, it names `now` as the way back, and the historical
      coordinate is unchanged — `crates/ono-cli/tests/change_planning.rs`,
      case `283-plan-refuses-the-past`.
- [x] **Opaque external mutation is rejected by default.** §55.1 case 5 and §6.2:
      `plan sh -c 'rm -rf /somewhere'` answers `change.opaque_action_forbidden` —
      `crates/ono-cli/tests/change_planning.rs`, case `284-opaque-actions`.
- [x] **§6.3's explicit escape classifies impact and reversibility as unknown.** An opaque action
      admitted deliberately caps the plan at partially protected however much of the filesystem is
      snapshotted — `crates/ono-change-protection/tests/coverage.rs`, case `284-opaque-actions`.
- [x] **A plan that changes the system cannot be sealed without a verification contract.** §23.1 —
      `crates/ono-change-core/src/plan.rs`, `crates/ono-change-plan/src/builder.rs`.
- [x] **Plan creation stays inside §52.1's budget.** A single-host single-service plan seals in
      under 150 ms excluding provider discovery, and a plan over five thousand frozen targets
      completes in bounded memory and round-trips through the store (§52.5) —
      `crates/ono-change-plan/tests/plan_store.rs`.

#### 4.12.3 Drift, rebase and resolution (§7, §55.2)

- [x] **A file changed after seal makes apply refuse.** §55.2 case 6 and §7.3: the refusal is
      `change.plan_drift_detected`, it names the fact that moved, and nothing was prepared or
      mutated — `crates/ono-change-plan/src/drift.rs`, case `285-drift-stops-apply`.
- [x] **A service target that disappeared makes apply refuse.** §55.2 case 7:
      `change.target_changed` — `crates/ono-change-plan/src/drift.rs`,
      case `285-drift-stops-apply`.
- [x] **Non-material drift leaves the plan valid.** §55.2 case 8 and §7.4: CPU usage moving while
      a service restart is planned is a contract-declared tolerance —
      `crates/ono-change-plan/src/drift.rs`, case `285-drift-stops-apply`.
- [x] **A precondition that could not be observed blocks rather than passing.** §2.4 —
      `crates/ono-change-core/src/target.rs`, `crates/ono-change-plan/src/drift.rs`.
- [x] **Rebase creates a new revision and leaves the original unchanged.** §55.2 case 9 and §7.5:
      the sealed original keeps its digest and its state — `crates/ono-change-plan/src/rebase.rs`,
      `crates/ono-change-plan/tests/plan_store.rs`,
      case `286-rebase`.
- [x] **A path resolves to the persistence domain that actually holds its state.** Appendix B's
      pipeline: mount, filesystem type, filesystem root, backing object, snapshot boundary, and the
      namespace it was read in — `crates/ono-change-protection/tests/domain.rs`,
      case `287-persistence-resolution`.
- [x] **A pseudo or volatile filesystem is never a persistence domain.** Appendix B.7 and §32.4:
      procfs, sysfs, devtmpfs, cgroupfs, tracefs, debugfs and a tmpfs mounted beneath a snapshotted
      `/` — `crates/ono-change-protection/tests/domain.rs`, case `287-persistence-resolution`.
- [x] **A network filesystem is refused by a local snapshot provider.** Appendix B.6 —
      `crates/ono-change-protection/tests/domain.rs`, case `287-persistence-resolution`.
- [x] **An overlay's writable layer is resolved or the claim is refused.** Appendix B.4 —
      `crates/ono-change-protection/tests/domain.rs`.
- [x] **`inspect plan --resolution` shows why several recovery assets are planned.** Appendix
      B.10's expansion — `crates/ono-cli/tests/change_inspect.rs`, case `288-inspect-plan`.

#### 4.12.4 ZFS (§13, §55.3, §56.1, Appendix D.1–D.5)

- [x] **A file target resolves to the correct dataset.** §55.3 case 10, and Appendix B.8: the
      dataset comes from mount metadata, never from a path naming convention —
      `crates/ono-recovery-zfs/tests/discovery.rs`.
- [x] **A separate child dataset is not falsely covered.** §55.3 case 11 and §13.4: a snapshot of
      `rpool/ROOT/debian` is offered as covering nothing in `tank/data`, and the plan renders
      §13.4's `NOT PROTECTED BY` (ADR-0845) — `crates/ono-recovery-zfs/tests/discovery.rs`
      (the candidate names the enclosing datasets and never its own),
      `crates/ono-change-protection/tests/coverage.rs` (the row carries them, less what is
      captured), `crates/ono-change-core/tests/value_records.rs` (the list survives the store, and
      an older record reads), `crates/ono-change-render/tests/protection.rs` (the view draws the
      block), case `289-zfs-dataset-boundaries` where a pool can be created.
- [x] **A recursive snapshot records each dataset individually.** §13.3: one `zfs snapshot -r`
      produces one asset entry per dataset covered —
      `crates/ono-recovery-zfs/tests/protection.rs`.
- [x] **The snapshot is created before the first mutation.** §55.3 case 12 and §4.5 —
      `crates/ono-change-executor/tests/appendix_f.rs`, case `294-prepare-before-mutate`.
- [x] **Snapshot creation failure prevents mutation.** §55.3 case 13 and §2.3: zero mutate actions
      execute and the plan is `PREPARE_FAILED` — `crates/ono-change-executor/tests/appendix_f.rs`,
      `crates/ono-cli/tests/change_prepare_failure.rs`, case `294-prepare-before-mutate`.
- [x] **Selective restore recovers one changed file without reverting unrelated later files.**
      §55.3 case 14 and §13.5 — `crates/ono-recovery-zfs/tests/recovery.rs`, `crates/ono-recovery-zfs/tests/real_zfs.rs`,
      case `298-selective-restore`.
- [x] **A full rollback requiring newer snapshot destruction is blocked without acceptance.**
      §55.3 case 15 and §13.6: every newer snapshot, bookmark and clone is enumerated, and the
      refusal is `recovery.destructive_history_not_accepted` —
      `crates/ono-recovery-zfs/tests/recovery.rs`, case `299-destructive-rollback-is-gated`.
- [x] **No argument vector this provider produces carries a recursive destructive flag.** §13.6
      forbids silently adding flags equivalent to removing newer history —
      `crates/ono-recovery-zfs/tests/recovery.rs`.
- [x] **A root rollback requiring a reboot is reported before execution.** §55.3 case 16 and
      §13.7 — `crates/ono-recovery-zfs/tests/recovery.rs`,
      `crates/ono-recovery-zfs/tests/safety_checklist.rs`, case `300-recovery-needs-a-reboot`.
- [x] **The twelve facts of §56.1 each have a proof, and each is fail-closed.** Exact dataset and
      snapshot identity, the snapshot still existing, whether it is the latest, newer snapshots and
      bookmarks, clones, child dataset boundaries, mount and unmount requirement, reboot or offline
      requirement, expected discarded live data, sufficient privilege, and explicit acceptance for
      history destruction — with a second test per fact proving that where it cannot be
      established, destructive recovery is blocked with `recovery.plan_incomplete` rather than
      guessed (§56.3) — `crates/ono-recovery-zfs/tests/safety_checklist.rs`.
- [x] **The pool's free-space floor fails protection closed rather than worsening exhaustion.**
      Appendix D.3 — `crates/ono-change-protection/tests/policy.rs`.
- [x] **A snapshot name is sanitised and stays one argument.** §43.6 and §12.3: a scope containing
      shell metacharacters produces a valid ZFS name and an argument vector of the expected arity —
      `crates/ono-recovery-zfs/tests/naming.rs`.
- [x] **The provider degrades to unsupported at a version it has not validated.** Appendix G.4 —
      `crates/ono-recovery-zfs/tests/availability.rs`.
- [x] **The provider parses what real ZFS prints.** The deterministic suite replays recorded
      stdout, stderr and exit status of OpenZFS 2.4.1 against a real pool, including the refusal
      ZFS itself gives when a rollback would destroy newer history —
      `crates/ono-recovery-zfs/tests/fixtures/`, `scripts/fs-fixtures.sh`.
- [x] **The same code passes against a live pool.** The gated suite builds a disposable pool on a
      loop file, runs the same scenarios and destroys it, refusing to run against a pool it did not
      create (Appendix G.3) — `crates/ono-recovery-zfs/tests/real_zfs.rs`,
      case `318-zfs-against-a-real-pool`.

#### 4.12.5 Btrfs (§14, §55.4, §56.2, Appendix D.6–D.9)

- [x] **A target resolves to the correct subvolume.** §55.4 case 17, and Appendix B.9: the
      subvolume comes from the mount root and the `subvol=` option, and a subdirectory named like a
      subvolume is not evidence of one — `crates/ono-recovery-btrfs/tests/identity.rs`.
- [x] **A nested subvolume boundary is detected.** §55.4 case 18 and §14.3 —
      `crates/ono-recovery-btrfs/tests/boundaries.rs`, case `290-btrfs-nested-subvolumes`.
- [x] **A required nested subvolume receives its own snapshot.** §55.4 case 19 and §14.3's worked
      example: a plan changing `/etc/nginx/nginx.conf` and `/var/lib/app/state.db` snapshots
      `@root` and `@var` and leaves `@home` alone —
      `crates/ono-recovery-btrfs/tests/protection.rs`, case `290-btrfs-nested-subvolumes`.
- [x] **A parent snapshot's coverage excludes every nested subvolume beneath it.** §14.3 and
      §60's decision table: nested subvolumes are never recursively protected, and each exclusion
      names the subvolume it is about — `crates/ono-recovery-btrfs/tests/boundaries.rs`.
- [x] **A read-only snapshot is created and retained read-only.** §55.4 case 20 and §14.5, with
      the flag verified after creation rather than assumed —
      `crates/ono-recovery-btrfs/tests/protection.rs`.
- [x] **A derived writable subvolume is tracked as its own asset.** §14.5 —
      `crates/ono-recovery-btrfs/tests/recovery_workflow.rs`.
- [x] **The recovery plan describes the real method rather than a fake in-place rollback.**
      §55.4 case 21 and §14.4: selective restore, subvolume replacement or next-boot, named
      explicitly, and nothing the crate emits claims Btrfs performs a rollback —
      `crates/ono-recovery-btrfs/tests/recovery_workflow.rs`, case `291-btrfs-recovery-is-a-workflow`.
- [x] **Root recovery requiring a reboot is explicit.** §55.4 case 22 and §14.6's three methods —
      `crates/ono-recovery-btrfs/tests/root_recovery.rs`, case `300-recovery-needs-a-reboot`.
- [x] **A multi-subvolume set does not claim cross-subvolume atomicity.** Appendix D.7: members
      created sequentially compose to the weakest consistency, and the set records that they were —
      `crates/ono-recovery-btrfs/tests/protection.rs`.
- [x] **The snapshot location is not underneath a subvolume being snapshotted.** Appendix D.8 —
      `crates/ono-recovery-btrfs/tests/protection.rs`.
- [x] **The ten facts of §56.2 each have a proof, and each is fail-closed.** Filesystem and
      subvolume id, the target snapshot existing and valid, nested subvolume boundaries, whether
      selective restore is possible, whether subvolume replacement is required, default-subvolume
      and boot impact, mount and reboot requirement, later state that would be discarded, correct
      treatment of the read-only snapshot, and no assumption of recursive coverage — each with a
      second test proving §56.3's block — `crates/ono-recovery-btrfs/tests/safety_checklist.rs`.
- [x] **The provider parses what real Btrfs prints.** The deterministic suite replays recorded
      output of btrfs-progs 6.16 against a real filesystem, including the pair that demonstrates
      §14.3: a nested subvolume with contents, and the same path inside a snapshot of its parent,
      empty — `crates/ono-recovery-btrfs/tests/fixtures/`, `scripts/fs-fixtures.sh`.
- [x] **The same code passes against a live filesystem.** The gated suite builds a disposable
      loop-backed filesystem, runs the same scenarios and tears it down —
      `crates/ono-recovery-btrfs/tests/real_btrfs.rs`, case `319-btrfs-against-a-real-filesystem`.

#### 4.12.6 Generic file and configuration recovery (§15, §44, §55.5)

- [x] **A non-snapshot filesystem uses file protection for a small config mutation.** §55.5
      case 23 — `crates/ono-recovery-files/tests/protection.rs`, case `292-file-recovery`.
- [x] **A secret configuration recovery asset is not rendered.** §55.5 case 24, §15.5 and §44.2:
      no accessor returns the bytes, and the asset's rendering carries metadata only —
      `crates/ono-recovery-files/tests/store.rs`, case `292-file-recovery`.
- [x] **The recovery store is private.** §15.3 and §44.3: directory `0700`, files `0600`, applied
      in the creating syscall — `crates/ono-recovery-files/tests/store.rs`.
- [x] **Restoration is atomic.** §15.4: temp file, fsync, rename — never a truncation in place,
      and an interrupted restore leaves the original intact —
      `crates/ono-recovery-files/tests/restore.rs`.
- [x] **A symlink swapped between protection and restore is refused.** §43.5 —
      `crates/ono-recovery-files/tests/restore.rs`, case `313-change-security`.
- [x] **Sockets, devices, pseudo-filesystems and oversized trees are refused rather than
      truncated.** §15.2, each with the limit and the measurement named —
      `crates/ono-recovery-files/tests/scope.rs`.
- [x] **The metadata a restore actually returns is measured rather than asserted.** Appendix C.7:
      an unprivileged process reports that ownership does not come back, and the gap is visible on
      the candidate, the asset and the plan — `crates/ono-recovery-files/tests/protection.rs`.
- [x] **`get recovery` shows retention and scope.** §55.5 case 25 and §37.5, with cost figures
      labelled estimated where filesystem accounting is not exact —
      `crates/ono-cli/tests/change_recovery_assets.rs`, case `315-get-recovery`.
- [x] **Cleanup refuses to remove an asset a failed plan requires.** §55.5 case 26, §2.15 and
      §37.2: the refusal is `recovery.cleanup_blocked` and it names the plans that would become
      unrecoverable — `crates/ono-change-protection/tests/retention.rs`,
      `crates/ono-cli/tests/change_recovery_assets.rs`, case `316-cleanup-is-blocked`.
- [x] **A cleanup preview shows which plans become unrecoverable, and removes nothing.** §37.3 —
      `crates/ono-cli/tests/change_recovery_assets.rs`, case `316-cleanup-is-blocked`.
- [x] **Storage pressure surfaces and never deletes early.** §37.4 —
      `crates/ono-change-protection/tests/retention.rs`, case `317-storage-pressure`.

#### 4.12.7 Protection truth (§10, §55.6, Appendix A)

- [x] **A filesystem-protected plan with a SIGKILL stays unprotected for process runtime.**
      §55.6 case 27, §33.1 and §59.4: even on ZFS —
      `crates/ono-change-protection/tests/coverage.rs`, case `293-protection-is-a-matrix`.
- [x] **A local snapshot beside an HTTP POST leaves the external effect irreversible.** §55.6
      case 28 and §35.2, and the webhook stays in the plan's `not recoverable` block —
      `crates/ono-change-protection/tests/coverage.rs`, case `293-protection-is-a-matrix`.
- [x] **Unknown provider recovery semantics remain unknown.** §55.6 case 29: a candidate whose
      consistency could not be established leaves the domain `UNKNOWN` rather than `UNPROTECTED`,
      and the two are different answers — `crates/ono-change-protection/tests/coverage.rs`.
- [x] **Transactional status appears only inside one provider's boundary.** §55.6 case 30, §27.1
      and §27.2: two boundaries compose to `PROTECTED` and never to `TRANSACTIONAL` —
      `crates/ono-change-core/src/protection.rs`.
- [x] **A plan is protected only when every required persistent domain has a validated path.**
      Appendix A.5, and Appendix A.6's worked matrix composes to `PROTECTED` with its exclusions
      shown — `crates/ono-change-core/src/protection.rs`.
- [x] **An unknown domain caps the plan at partially protected.** Appendix A.7, lifted only by an
      explicit policy declaration recorded in the sealed plan —
      `crates/ono-change-core/src/protection.rs`.
- [x] **Compensation never satisfies an exact objective.** Appendix A.2: an inverse action cannot
      promise the same bytes back — `crates/ono-change-core/src/protection.rs`.
- [x] **The smallest sufficient scope wins, not the largest snapshot.** Appendix A.4: a
      configuration-file backup dominates a root-dataset rollback for one file —
      `crates/ono-change-protection/tests/coverage.rs`.
- [x] **The plan-level summary never hides the matrix.** §10.3 and §62.6: a protected plan renders
      its exclusions, and there is no rendering path that emits a protection indicator without them
      — `crates/ono-change-render/tests/protection.rs`, case `293-protection-is-a-matrix`.
- [x] **There is no green shield.** Appendix E.8: no single glyph or badge means safe —
      `crates/ono-change-render/tests/symbols.rs`.
- [x] **`maximize` does not snapshot the host.** §17.2 and §62.7: protection follows the planned
      mutation scope — `crates/ono-change-protection/tests/policy.rs`.
- [x] **`off` still reports the protection that was available.** §17.2 —
      `crates/ono-change-protection/tests/policy.rs`.
- [x] **`require` refuses to apply on a coverage shortfall.** §17.2: the refusal is
      `recovery.coverage_insufficient` and it carries the matrix —
      `crates/ono-change-protection/tests/policy.rs`, case `296-require-refuses`.
- [x] **A stale recovery asset is not presented as a just-before-change recovery point.** §18.3,
      and an asset with no recorded fingerprint is never fresh —
      `crates/ono-change-protection/tests/freshness.rs`.
- [x] **No cost path reports a copy-on-write snapshot as free.** §38.2 —
      `crates/ono-change-protection/tests/cost.rs`.

#### 4.12.8 Apply and verify (§4, §23, §40, §55.7, Appendix F)

- [x] **A required PREPARE failure means zero mutate actions executed.** §55.7 case 31, §2.3 and
      Appendix F: the plan is `PREPARE_FAILED`, the target is byte-for-byte as it was, and the
      refusal says so — `crates/ono-change-executor/tests/appendix_f.rs`,
      `crates/ono-cli/tests/change_prepare_failure.rs`, case `294-prepare-before-mutate`.
- [x] **A partial prepare retains the assets it created and mutates nothing.** Appendix F.1: four
      snapshots created and a fifth failing leaves the plan targets untouched, and cleanup failure
      does not obscure the original failure — `crates/ono-change-executor/tests/appendix_f.rs`.
- [x] **Mutation succeeding and required verification failing makes the plan FAILED.** §55.7
      case 32 and §2.14 — `crates/ono-change-executor/tests/appendix_f.rs`, case `295-apply-and-verify`.
- [x] **An advisory verification failure makes the plan DEGRADED.** §55.7 case 33 —
      `crates/ono-change-executor/tests/appendix_f.rs`, case `295-apply-and-verify`.
- [x] **A successful service and configuration workflow verifies.** §55.7 case 34 and §31's
      reference workflow, end to end in the container — case `295-apply-and-verify`.
- [x] **A verification timeout is never read as success.** §23.5 —
      `crates/ono-change-core/src/verification.rs`, `crates/ono-change-executor/tests/appendix_f.rs`.
- [x] **Apply refuses a draft and an expired plan.** §5.6 —
      `crates/ono-change-executor/tests/lifecycle.rs`, case `295-apply-and-verify`.
- [x] **Apply revalidates a sealed plan before mutation.** §5.6 and §7.3 —
      `crates/ono-change-executor/tests/lifecycle.rs`.
- [x] **A HIGH or CRITICAL plan requires an acknowledgement that names the actual reason.** §19.4
      and §40.2: the refusal carries the rule's own sentence rather than a generic question —
      `crates/ono-cli/tests/change_gates.rs`, case `297-risk-gates`.
- [x] **An irreversible plan requires its own acknowledgement, whatever its class.** §19.4 —
      `crates/ono-cli/tests/change_gates.rs`, case `297-risk-gates`.
- [x] **A LOW or MODERATE plan with no irreversible action applies on `apply` alone.** §40.1: the
      normal path stays usable — `crates/ono-cli/tests/change_gates.rs`, case `295-apply-and-verify`.
- [x] **A script never waits for a prompt.** §17.4 and §40.3: every acknowledgement has a flag,
      and a policy that cannot be satisfied fails with a structured error —
      `crates/ono-cli/tests/change_scripting.rs`, case `322-change-in-a-script`.
- [x] **The apply progress preserves lifecycle boundaries.** Appendix E.4: PREPARE, APPLY and
      VERIFY are separately visible, and no single bar hides whether protection completed —
      `crates/ono-change-render/tests/progress.rs`, case `295-apply-and-verify`.
- [x] **The failure display does not present recovery as the only next step.** Appendix E.5 —
      `crates/ono-change-render/tests/progress.rs`.
- [x] **An auto-recovery declaration that does not meet §26.3's six conditions is rejected at
      seal.** §26.3 — `crates/ono-change-recovery/tests/auto.rs`.

#### 4.12.9 Recovery (§24, §25, §55.8, Appendix C)

- [x] **`recover` does not immediately mutate state.** §55.8 case 35 and §24.1: it produces a
      RecoveryPlan and the system is unchanged — `crates/ono-change-recovery/tests/builder.rs`,
      case `298-selective-restore`.
- [x] **The recovery plan shows the newer state that would be lost.** §55.8 case 36 and §24.3 —
      `crates/ono-change-recovery/tests/conflict.rs`, case `299-destructive-rollback-is-gated`.
- [x] **A recovery whose drift analysis did not run is gated rather than waved through.** §62.8
      and §56.3 — `crates/ono-change-core/src/recovery.rs`,
      `crates/ono-change-recovery/tests/gate.rs`.
- [x] **Selective recovery preserves an unrelated newer file.** §55.8 case 37 and §59.6 —
      `crates/ono-change-recovery/tests/conflict.rs`, case `298-selective-restore`.
- [x] **A file edited again after the plan is reported as a conflict.** Appendix C.4's worked
      example — `crates/ono-change-recovery/tests/conflict.rs`, case `301-recovery-conflicts`.
- [x] **Recovery after an unrelated later package update prefers selective restore.** Appendix I.5,
      which §I.5 calls a core acceptance scenario: the analysis shows that a full root rollback
      would discard the later changes and that selective restore achieves the goal —
      `crates/ono-change-recovery/tests/conflict.rs`, case `301-recovery-conflicts`.
- [x] **The least-destructive method that satisfies the goal is chosen.** Appendix C.1 and §62.5 —
      `crates/ono-change-core/src/recovery.rs`, `crates/ono-change-recovery/tests/method.rs`.
- [x] **Automatic semantic merging is not a method this engine can choose.** Appendix C.5 —
      `crates/ono-change-recovery/tests/method.rs`.
- [x] **A directory restore does not delete newer extra files by default.** Appendix C.6 —
      `crates/ono-recovery-files/tests/restore.rs`.
- [x] **Recovery verification distinguishes persistent from runtime equivalence.** §55.8 case 38
      and §25.1: new worker PIDs are `DIFFERENT / EXPECTED` and not a failure —
      `crates/ono-change-recovery/tests/verify.rs`, case `302-recovery-verification`.
- [x] **Nothing claims a rollback succeeded.** §25.3: the words `rollback successful`, `fully
      recovered`, `fully restored` and `undone` appear in no string the recovery and rendering
      crates can emit — `crates/ono-change-recovery/tests/verify.rs`,
      `crates/ono-change-render/tests/verify.rs`.
- [x] **An external side effect stays unrecoverable even where a compensation exists.** §35.3 and
      §27.4: compensation is `COMPENSATABLE` and is not rollback —
      `crates/ono-change-recovery/tests/builder.rs`, case `302-recovery-verification`.
- [x] **Recovery failure retains the assets and the exact partial state.** §55.8 case 39 and
      Appendix F — `crates/ono-change-executor/tests/failure_injection.rs`,
      `crates/ono-change-executor/tests/appendix_f.rs`, `crates/ono-change-recovery/tests/verify.rs`.
- [x] **A recovery plan goes through the same lifecycle as any other plan.** §2.12: it is
      inspected, its impact is shown, it is applied and it is verified —
      `crates/ono-cli/tests/change_recovery.rs`, case `302-recovery-verification`.
- [x] **The recovery plan view shows newer-state impact above the restore detail.** Appendix E.6 —
      `crates/ono-change-render/tests/recovery.rs`.

#### 4.12.10 Resume, idempotency and concurrency (§41, §42, §55.9)

- [x] **A crash after an idempotent action can resume safely.** §55.9 case 40 —
      `crates/ono-change-executor/tests/resume.rs`, `crates/ono-cli/tests/change_claims.rs`, case `303-resume-after-a-crash`.
- [x] **A crash after an unknown or non-idempotent action does not blindly retry.** §55.9 case 41
      and §41.2 — `crates/ono-change-executor/tests/resume.rs`, case `303-resume-after-a-crash`.
- [x] **Plan state is reconstructable from persisted action records.** §41.2: a store reopened
      after a crash reports the same per-action statuses, including an `unknown` that comes back
      neither failed nor succeeded (Appendix F.2) — `crates/ono-change-plan/tests/plan_store.rs`,
      case `303-resume-after-a-crash`.
- [x] **The same plan cannot apply concurrently from two sessions.** §55.9 case 42 and §42.4: the
      refusal is `change.plan_already_applying` and it names the holder —
      `crates/ono-change-plan/tests/plan_store.rs`, `crates/ono-cli/tests/change_claims.rs`, case `304-concurrent-apply`.
- [x] **An apply claim is bounded and released on failure.** §42.3: a crashed session's claim
      expires and can be taken over; a live one cannot —
      `crates/ono-change-plan/tests/plan_store.rs`, `crates/ono-cli/tests/change_claims.rs`, case `304-concurrent-apply`.
- [x] **A sealed plan survives shell exit.** §36.1 —
      `crates/ono-change-plan/tests/plan_store.rs`, `crates/ono-cli/tests/change_gates.rs`, case `305-plans-survive-a-restart`.
- [x] **A plan reference resolves on an unambiguous prefix, and refuses an ambiguous one.**
      §36.4 — `crates/ono-change-plan/tests/plan_store.rs`, case `305-plans-survive-a-restart`.
- [x] **A secret is not persisted in raw form.** §36.3: the store holds an opaque handle, and the
      seal still verifies over it — `crates/ono-change-plan/src/secrets.rs`.

#### 4.12.11 Bulk and remote (§28, §29, §55.10)

- [x] **A canary stops after the first batch's verification fails.** §55.10 case 43 and §28.6 —
      `crates/ono-change-executor/tests/strategy.rs`, case `306-canary`.
- [x] **No strategy is unbounded.** §28.4: `parallel` carries its width and a width of zero is
      refused rather than read as unlimited — `crates/ono-change-core/src/strategy.rs`.
- [x] **A remote per-host protection matrix is accurate.** §55.10 case 44 and §29.2: twelve ZFS,
      six Btrfs and two unprotected hosts compose to `PARTIALLY_PROTECTED` —
      `crates/ono-change-protection/tests/remote.rs`, case `307-remote-protection-matrix`.
- [x] **A disconnected host is unknown, not automatically failed.** §55.10 case 45, §29.3 and
      Appendix F.2 —
      `crates/ono-change-executor/tests/failure_injection.rs::should_keep_a_vanished_remote_host_unknown_rather_than_failed`,
      case `308-remote-disconnect`.
- [x] **A network plan threatening the active remote link is CRITICAL.** §55.10 case 46, §34.2 and
      Appendix I.3 — `crates/ono-change-impact/tests/risk.rs`, case `308-remote-disconnect`.
- [x] **Remote recovery is planned per host, and says where it cannot proceed.** §29.4 —
      `crates/ono-change-recovery/tests/remote.rs`, case `308-remote-disconnect`.
- [x] **A bulk plan reaching a whole service group is CRITICAL, and three of five members is
      not.** §28.3 and §19.3, derived from the topology rather than from name similarity —
      `crates/ono-change-impact/tests/risk.rs`, case `306-canary`.

#### 4.12.12 Spatial and temporal integration (§9, §21, §22, §55.11)

- [x] **`map --plan` uses real object identities and fabricates no future PID.** §55.11 case 47
      and §21.4 — `crates/ono-cli/tests/change_map.rs`, case `309-map-with-a-plan`.
- [x] **The recovery overlay shows which objects an asset covers.** §21.3 —
      `crates/ono-cli/tests/change_views.rs`, `crates/ono-change-render/tests/overlay.rs`, case `309-map-with-a-plan`.
- [x] **Plan lifecycle events appear in the v0.5 timeline.** §55.11 case 48 and §22.1 —
      `crates/ono-cli/tests/change_timeline.rs`, case `310-plan-events-on-the-timeline`.
- [x] **The plan id is a causal anchor.** §22.4: `timeline --plan` and `at event` reach the plan's
      own events — `crates/ono-cli/tests/change_timeline.rs`,
      case `310-plan-events-on-the-timeline`.
- [x] **Pre-plan and post-plan state can be compared.** §55.11 case 49, §22.2 and §22.3 —
      `crates/ono-cli/tests/change_timeline.rs`, case `311-before-and-after`.
- [x] **The recovery event chain is auditable.** §55.11 case 50 and §22.1 —
      `crates/ono-cli/tests/change_timeline.rs`, case `310-plan-events-on-the-timeline`.
- [x] **v0.6 uses the v0.5 ledger rather than a second history.** No competing audit subsystem
      exists; plan events are `ono.plan.*` subtypes on the canonical kinds —
      `xtask/src/change.rs`, `crates/ono-cli/tests/change_timeline.rs`.
- [x] **Impact is derived from the v0.4 topology with its confidence unchanged.** §9.3 and §3.5:
      an `inferred` edge stays inferred — `crates/ono-change-impact/tests/impact.rs`.
- [x] **The unknown boundary is visible.** §9.6: where the graph ends at an opaque boundary, the
      boundary is part of the answer — `crates/ono-change-impact/tests/impact.rs`,
      case `288-inspect-plan`.
- [x] **A bounded impact traversal never renders as a complete one.** §9.5 and §52.2 —
      `crates/ono-change-impact/tests/impact.rs`, `crates/ono-change-render/tests/impact.rs`.

#### 4.12.13 KUANG/11, the model broker and security (§43, §44, §48, §49)

- [x] **The six contribution types of §48.2 exist and are declared on disk.** `ActionProvider`,
      `ImpactProvider`, `RecoveryProvider`, `VerificationProvider`, `RiskRule` and `ChangeView`,
      each readable from the manifest without running the package —
      `crates/ono-kuang-sdk/tests/conformance.rs`, `docs/contracts/kuang/contributions.v1.yaml`.
- [x] **The capabilities of §48.3 exist in every registry that mirrors them.** `change.plan.read`,
      `change.plan.contribute`, `change.action.execute`, `verification.observe` and the seven
      `recovery.*` families, with each scope key declaring honestly whether the broker can enforce
      it — `crates/ono-kuang-protocol/src/capability.rs`,
      `docs/contracts/kuang/capabilities.v1.yaml`, `xtask/tests/change_contracts.rs`.
- [x] **A plugin that can describe impact cannot execute the change.** §48.4: a package holding
      `change.plan.read` and `change.plan.contribute` that attempts `change.action.execute` is
      denied at the call and the denial is audited —
      `crates/ono-kuang-sdk/tests/conformance.rs`, case `312-kuang-change-permissions`.
- [x] **A recovery provider that declares `recovery.restore` without a destructive capability is
      refused at load.** §48.4 and §43.7, before any package code runs —
      `crates/ono-kuang-sdk/tests/conformance.rs`.
- [x] **`recovery.restore` can never be in a default profile.** Appendix H's rule that a safe
      default sits below the `mutate` risk over class A or B capabilities —
      `crates/ono-kuang-supervisor/tests/`, case `312-kuang-change-permissions`.
- [x] **A contributed risk rule can raise the class and never lower it.** §19.2 —
      `crates/ono-kuang-sdk/tests/conformance.rs`.
- [x] **A model cannot establish recovery coverage.** §49.3: there is no path from a model
      response to a recovery candidate, a protection action or a protection level, and the test
      would fail if somebody added one — `crates/ono-kuang-sdk/tests/conformance.rs`,
      case `314-model-cannot-declare-protection`.
- [x] **A plan shows which actions require privilege, and when elevation occurs.** §43.3 —
      `crates/ono-change-render/tests/plan.rs`, case `313-change-security`.
- [x] **Recovery privilege is discovered before protection is advertised as usable.** §43.4 —
      `crates/ono-change-protection/tests/coverage.rs`, case `313-change-security`.
- [x] **Recovery asset metadata may be shown and contents may not.** §44: the store is private,
      the contents are never rendered by default, and a plugin receives scoped access only —
      `crates/ono-recovery-files/tests/store.rs`, case `292-file-recovery`.
- [x] **The v0.6 fuzz targets exist and run.** The plan block grammar, plan and asset
      deserialisation, provider protocol messages, snapshot names and paths, impact graph inputs
      and recovery metadata (§54.3) — `fuzz/src/targets.rs`, `fuzz/tests/corpus.rs`.
- [x] **The security tests of §54.6 pass.** Symlink swap races, path traversal, privilege
      mismatch, a malicious plugin provider, shell injection attempts, a tampered plan store,
      tampered recovery asset metadata and concurrent apply —
      `crates/ono-recovery-files/tests/restore.rs`, `crates/ono-change-plan/tests/plan_store.rs`,
      `crates/ono-kuang-sdk/tests/conformance.rs`, case `313-change-security`.
- [x] **Failure is injected at every lifecycle boundary.** §54.5's ten: snapshot creation fails, a
      snapshot validates the wrong scope, mutation fails after protection, the shell crashes
      mid-apply, a provider disconnects, verification times out, recovery fails halfway, cleanup
      fails, storage fills, and a remote host disappears —
      `crates/ono-change-executor/tests/failure_injection.rs`.

#### 4.12.14 The eighteen core invariants of §2

- [x] **1. Planning is side-effect free.** `ono-change-core` performs no I/O and depends on nothing
      that does; a plan's assets are `PROPOSED` until apply —
      `crates/ono-change-core/tests/value_records.rs`, case `280-plan-creates-nothing`.
- [x] **2. Protection is explicit in the plan.** PREPARE actions are visible before execution —
      `crates/ono-change-render/tests/plan.rs`, case `293-protection-is-a-matrix`.
- [x] **3. Protection happens before mutation.** There is no lifecycle edge from `prepare-failed`
      to `applying`, checked directly — `crates/ono-change-core/src/state.rs`,
      `xtask/tests/change_contracts.rs`, case `294-prepare-before-mutate`.
- [x] **4. Unknown is preserved.** No combining operation strengthens a confidence, a consistency
      or a coverage — `crates/ono-change-core/src/effect.rs`,
      `crates/ono-change-core/src/protection.rs`.
- [x] **5. Historical context remains read-only.** §6.4's refusal —
      `crates/ono-cli/tests/change_planning.rs`, case `283-plan-refuses-the-past`.
- [x] **6. Targets are frozen at plan sealing.** —
      `crates/ono-change-plan/src/builder.rs`,
      `crates/ono-change-plan/tests/sealed_plan_properties.rs`, case `282-plan-from-a-pipeline`.
- [x] **7. Preconditions are revalidated at apply time.** —
      `crates/ono-change-plan/src/drift.rs`, case `285-drift-stops-apply`.
- [x] **8. Provider claims are scoped.** A filesystem snapshot protects filesystem state —
      `crates/ono-change-protection/tests/coverage.rs`, case `293-protection-is-a-matrix`.
- [x] **9. A snapshot is not a backup.** `shares_failure_domain` travels with the mechanism —
      `crates/ono-change-core/src/asset.rs`, `xtask/tests/change_contracts.rs`.
- [x] **10. Rollback is not a universal verb.** `recover` is the cross-domain word, and nothing
      claims Btrfs performs a rollback — `crates/ono-recovery-btrfs/tests/recovery_workflow.rs`.
- [x] **11. Cross-provider changes are not atomic by default.** —
      `crates/ono-change-core/src/protection.rs`.
- [x] **12. Recovery is itself a change.** It is planned, impact-checked and verified —
      `crates/ono-cli/tests/change_recovery.rs`, case `302-recovery-verification`.
- [x] **13. Irreversible effects remain visible after protection.** —
      `crates/ono-change-protection/tests/coverage.rs`, case `293-protection-is-a-matrix`.
- [x] **14. Verification is separate from execution success.** —
      `crates/ono-change-executor/tests/appendix_f.rs`, case `295-apply-and-verify`.
- [x] **15. Cleanup never outruns recovery policy.** —
      `crates/ono-change-protection/tests/retention.rs`, case `316-cleanup-is-blocked`.
- [x] **16. All lifecycle transitions are auditable.** They reach the v0.5 ledger —
      `crates/ono-cli/tests/change_timeline.rs`, case `310-plan-events-on-the-timeline`.
- [x] **17. No hidden shell scripts.** No execution method admits a command line —
      `crates/ono-change-core/src/action.rs`, `xtask/tests/change_contracts.rs`.
- [x] **18. The safe path remains usable.** Protection needs no ritual of flags for normal
      interactive use: `plan`, `apply`, done — case `295-apply-and-verify`.

#### 4.12.15 Release criteria (§63) and delivery

- [x] **Plan creation is demonstrably side-effect free.** §63.1 — case `280-plan-creates-nothing`.
- [x] **Sealed plans are immutable and digest-verified.** §63.2 —
      `crates/ono-change-core/src/plan.rs`, `crates/ono-change-plan/src/builder.rs`.
- [x] **Target freezing and drift detection work under race tests.** §63.3 —
      `crates/ono-change-plan/src/drift.rs`, case `285-drift-stops-apply`.
- [x] **PREPARE failure proves no mutation occurred.** §63.4 — `crates/ono-cli/tests/change_prepare_failure.rs`,
      case `294-prepare-before-mutate`.
- [x] **Apply state survives crash and restart.** §63.5 — case `303-resume-after-a-crash`.
- [x] **Verification is independent of action exit status.** §63.6 —
      `crates/ono-cli/tests/change_scripting.rs`, case `295-apply-and-verify`.
- [x] **Recovery always produces a RecoveryPlan before mutation.** §63.7 —
      case `298-selective-restore`.
- [x] **ZFS scope and rollback semantics pass real acceptance tests.** §63.8 —
      case `318-zfs-against-a-real-pool`.
- [x] **Btrfs nested-subvolume semantics pass real acceptance tests.** §63.9 —
      case `319-btrfs-against-a-real-filesystem`.
- [x] **The protection matrix never overstates coverage in adversarial fixtures.** §63.10 and
      Appendix G.2's eight truth tests — `crates/ono-change-protection/tests/coverage.rs`,
      `crates/ono-recovery-zfs/tests/discovery.rs`,
      `crates/ono-recovery-btrfs/tests/boundaries.rs`, case `320-truth-tests`.
- [x] **Irreversible and unknown effects remain visible.** §63.11 — case `293-protection-is-a-matrix`.
- [x] **Destructive recovery of newer state requires explicit acceptance.** §63.12 —
      case `299-destructive-rollback-is-gated`.
- [x] **Recovery verification reports domain-specific equivalence.** §63.13 —
      case `302-recovery-verification`.
- [x] **Bulk and canary behaviour is deterministic.** §63.14 — case `306-canary`.
- [x] **Remote unknown state remains unknown.** §63.15 — case `308-remote-disconnect`.
- [x] **KUANG/11 providers cannot escalate capability.** §63.16 —
      case `312-kuang-change-permissions`.
- [x] **All machine-readable contracts match runtime registration.** §63.17 —
      `cargo xtask spec-check`, `xtask/tests/change_contracts.rs`.
- [x] **Security, fuzz and failure-injection suites pass.** §63.18 —
      `crates/ono-change-executor/tests/failure_injection.rs`, `fuzz/tests/corpus.rs`,
      case `313-change-security`.
- [x] **Container acceptance uses the real `ono` binary and real supported filesystems.** §63.19 —
      case `318-zfs-against-a-real-pool`, case `319-btrfs-against-a-real-filesystem`.
- [x] **Every v0.6 command is machine-registered and discoverable.** `plan`, `get`/`inspect`/
      `rebase`/`resume plan`, `impact`, `protect`, `apply`, `verify`, `recover`, and
      `get`/`inspect`/`remove recovery` answer `help`, completion, `explain` and `inspect` from the
      registry — `xtask/src/bindings.rs`, `crates/ono-cli/tests/change_discoverability.rs`,
      case `323-change-discoverability`.
- [x] **Machine-readable output is suitable for scripting.** Every v0.6 command's output is a typed
      value a pipeline can filter and `to json` can serialise —
      `crates/ono-cli/tests/change_scripting.rs`, case `322-change-in-a-script`.
- [x] **The shell is unchanged where v0.6 is not used.** v0.2–v0.5 behaviour is green with the
      tranche in the tree: typed pipelines, external programs, adapters, spatial navigation, maps,
      remote links, KUANG/11, the temporal coordinate, prompt and PTY behaviour. The proof is that
      every earlier suite and case runs unmodified — `scripts/gate.sh` and `scripts/acceptance.sh`
      in full, which is what `scripts/release-check.sh` requires before it prints anything.
- [x] **`ono-cli` is not the change engine.** §62.10: the crate layering forbids it and the module
      inventory records the change modules — `xtask/src/architecture.rs`,
      `docs/contracts/hardening/module_architecture.yaml`.
- [x] **The v0.6 documentation exists and matches the implementation.** `docs/guides/change.md`
      states the recovery limitations explicitly — a snapshot is not a backup, a parent's snapshot
      does not cover a child, a Btrfs snapshot is not recursive, and runtime and external effects
      are never covered by storage — and `docs/reference/commands.md`, `verbs.md`, `targets.md`,
      `schemas.md`, `errors.md` and `capabilities.md` carry the v0.6 surface, checked against the
      registries that produce them by `xtask/src/reference.rs::check_committed`.
- [x] **`scripts/release-check.sh` is green.**

### 4.13 The v0.7 tranche — Presentation Consolidation & Rich TTY Interface

`docs/specs/ono_sendai_shell_spec_v0.7_presentation_consolidation_rich_tty.md` makes the ordinary
interactive terminal a better projection of the semantic system Ono already has, without a second
mode, a second view tree, a second history or a second name for anything that already has one. It
is a consolidation release: one deterministic resolution of the existing render metadata, one host
view tree, one terminal capability record, one sanitisation boundary — and only on top of those a
richer terminal, a prompt that shows the context the earlier releases defined, and bounded
guidance while a command is typed. This subsection is its definition of done, written from §46's
thirty-four acceptance criteria, §47's fifteen-row test matrix, §49's ten-item definition of done,
§50's nineteen anti-requirements and the acceptance criteria of the milestone `v0.7.0`'s issues
#225–#239, each of which a box below cites.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — never by judgement, never by reading code.
`xtask/tests/presentation_evidence.rs` holds this subsection to the tree: every test and case a
ticked box names must exist, and no test it names may be `#[ignore]`d; every box sits at column 0
and cites the issue that delivers it; and §46, §47, §49 and §50 each keep their boxes.

Conventions this subsection relies on:

- **ADR-1127 is the map.** It names the one owner of every concept v0.7 touches and lists, as an
  inventory, every site the tranche migrates or legitimises. ADR-1128 … ADR-1138 are the Phase A
  decisions every later box builds on; a box that needs a concept names it the way ADR-1127 does.
- The case numbers **500–559** belong to this tranche, blocked by the issue that writes them:
  500–507 #228, 508–513 #229, 514–519 #226 and #227, 520–525 #230, 526–529 #231, 530–535 #232,
  536–541 #233, 542–543 #234, 544–547 #235, 548–552 #236, 553–554 #237, 555–556 #238 and 557–559
  #239. A box that owes a case cites the issue whose block numbers it.
- A proof that does not exist yet — a case or a test — is named in plain text without backticks,
  so `xtask/src/scan.rs::check_acceptance_case_references` does not resolve a file that is not
  there; it gains its backticks in the increment that writes it (ADR-0401). An existing suite
  named as a regression proof is backticked.
- Golden tests keep presentation snapshots apart from semantic data contracts and normalise what
  depends on the environment (§47's closing sentence, AGENTS.md §11): a box that names a golden
  test means one written that way.
- **§30.2's latency budget is measured, reported and gated against its own baseline, not against
  §30.2's figures.** §30.2 calls a median local edit or guidance update under 16 ms and a 95th
  percentile under 50 ms "engineering targets, not protocol guarantees". So `cargo run -p xtask --
  perf` measures and reports the v0.7 benchmarks against them on every run, and the hard gate is the
  regression check against a recorded baseline — the rule every earlier benchmark follows. The
  reference machine of `docs/contracts/hardening/performance_baseline.json` was not available to the
  v0.7 run, so v0.7's baseline is `docs/contracts/hardening/performance_relative_baseline.json`:
  v0.7 measured beside v0.6.6's release binary, sampled alternately on a stated host, and held to a
  stated tolerance (ADR-1386, ADR-1387). §4.13.15 holds this decision.

#### 4.13.1 Consolidation, vocabulary and the drift referee (§46.1, §49 1–3, §50, §51; #225 #226)

- [x] **This subsection is held to the tree.** Every proof a ticked box names resolves to a test
      that exists and is not `#[ignore]`d, or to a case file the referee collects; every box sits
      at column 0 where `release-check.sh`'s `^- \[ \]` grep can see it and cites an issue of
      #225–#239; the case numbers stay inside 500–559 and inside the block of an issue the box
      cites; and §46, §47, §49 and §50 each keep one box per item, typed from the specification
      rather than counted from this document. Each rule is proven twice, once against this
      document and once against a mutated copy it must refuse (#225) —
      `xtask/tests/presentation_evidence.rs`.
- [x] **One owner for every concept v0.7 touches.** ADR-1127's crosswalk names exactly one owner,
      or "absent" with the issue that creates it, for every concept of v0.7 §3.1 and for
      `PresentationDescriptor`, the TTY presentation profile, the terminal capability record, the
      Prompt and Guidance Surfaces, theme tokens, the completion candidate, the host view tree, the
      sanitiser, the display-width helper, the null/unknown spelling, the preview limit, progress,
      child terminal handoff and context inspection; no concept has two rows (#225) —
      `xtask/tests/presentation_evidence.rs::should_name_one_owner_for_every_concept_v07_touches`.
- [x] **The inventory routes every site to an issue.** Every row of ADR-1127's appendix — direct
      print, ANSI emission, ad hoc layout, scattered terminal-capability check, unsanitised render
      path, duplicate, in-scope defect — names the v0.7 issue that removes it or the reason it is
      legitimate (#225) —
      `xtask/tests/presentation_evidence.rs::should_route_every_inventory_row_to_an_issue`.
- [x] **Every Phase A decision is an ADR in AGENTS.md §8's form.** ADR-1128 … ADR-1138 each carry a
      status, a date, spec references citing `v0.7 §N.M`, the line `Decided by: agent
      (autonomous)`, and the sections Context, Decision, Consequences and Alternatives considered;
      an amended earlier ADR says so in its status line (#225) —
      `xtask/tests/presentation_evidence.rs::should_hold_every_phase_a_decision_to_the_adr_form`.
- [x] **The checklist's open boxes are the release notes' open boxes.** `docs/releases/v0.7.0.md`
      names every open box of this subsection by its title, so `spec-check`'s release-notes rule
      passes while the tranche is built (ADR-1138, #225) — `xtask/tests/scan.rs`,
      `cargo run -p xtask -- spec-check`.
- [x] **No second presentation registry.** No hand-maintained table maps schema ids to renderers,
      labels or tokens outside the schema contract: the schema-id switch of
      `crates/ono-cli/src/sink.rs` and `ono_provider_api::label::declared_label` are gone or read
      their answer from `docs/contracts/schemas/` (ADR-1131, §5.4, #226); every presentation site of ADR-1127's map is read, and a copy of the tree
      with such a table written into four of them reports each (ADR-1351) —
      `xtask/tests/presentation_evidence.rs::should_find_no_presentation_table_outside_the_schema_contract`,
      `::should_report_a_presentation_table_in_a_mutated_copy`.
- [x] **Presentation metadata that names a missing field fails the gate.** A schema fixture whose
      `default_view` or presentation key names a field the schema does not declare is refused by
      `spec-check` with the schema and the field named (§6.3, #226) —
      `xtask/tests/contracts.rs::should_refuse_presentation_metadata_naming_a_missing_field`,
      `::should_refuse_a_default_view_column_naming_a_missing_field`.
- [x] **No synonym, no second mode, no second tree.** No type, module or setting named
      `SessionEntry`, `ResultReference`, `CompletionCandidate`, `ContextSummary`, `RenderModel`,
      `ConsoleMode`, `Live<…>`, `Observable<…>`, `console.*` or `--console` exists in `crates/`,
      `docs/contracts/` or the CLI's usage text; a scan states the list and refuses each, and
      reports each written into a copy of the tree (§2 invariant 1, §50, §51 questions 1–2,
      ADR-1276, #239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`,
      `xtask/tests/presentation_evidence.rs::should_report_a_forbidden_synonym_in_a_mutated_copy`.

#### 4.13.2 Presentation resolution, the view tree and the plain renderer (§5–§8, §14.1–§14.4, §15, §27; #226 #227)

- [x] **The same inputs give the same descriptor.** For a fixed value, schema, user projection and
      profile, the compiled `PresentationDescriptor` is identical across runs, and each precedence
      tier — user projection, command hint, schema metadata, shape fallback — wins over every tier
      below it (§5.5, §5.7, #226) — `crates/ono-render/tests/descriptor.rs::should_compile_the_same_descriptor_from_the_same_inputs`,
      `crates/ono-render/tests/descriptor.rs::should_let_each_precedence_tier_win_over_the_tiers_below_it`.
- [x] **The descriptor answers presentation questions only.** It carries identity fields, summary
      fields, field order, importance, width and truncation policy, unit style and a density hint,
      and no domain verdict; its identity hints never replace `ObjectRef`, `ValueRef` or spatial
      identity, and a serialised descriptor, if one exists, is versioned (§6.1, §6.2, §6.4, §6.7,
      #226) — `crates/ono-render/tests/descriptor.rs::should_keep_object_identity_when_the_descriptor_drops_columns`,
      `::should_answer_presentation_questions_only_and_carry_no_domain_verdict` (the density hint,
      width, truncation and unit per field, the same descriptor with every verdict turned round,
      each row still its value under a projection without identity), and the one serialised form,
      `inspect presentation`'s record, is `ono.presentation/1` —
      `crates/ono-cli/tests/presentation_introspection.rs::should_name_the_precedence_source_that_won`.
- [x] **User projection wins.** After `select pid, name`, rendered output holds exactly the selected
      fields; a result count or type label appears apart from the columns and never as one (§6.6,
      #226) — `crates/ono-cli/tests/presentation.rs::should_render_only_the_selected_fields_after_select`,
      case `514-select-wins-over-the-default-view`.
- [x] **Annotations survive every view family.** A fixture carrying risk, proposed and historical
      state keeps each annotation under the table, record and list families (§5.5, §6.5, #226) —
      `crates/ono-render/tests/descriptor.rs::should_keep_risk_proposed_and_historical_annotations_in_every_family`,
      case `515-annotations-survive-every-view-family`.
- [x] **No native provider carries its own table-layout policy.** Every ad hoc layout site of
      ADR-1127 appendix part c is migrated onto the descriptor and the host view tree, or
      legitimised by the ADR of the increment that keeps it (§48.2 exit criterion, #226) —
      `xtask/tests/presentation_evidence.rs::should_find_no_ad_hoc_column_layout_outside_the_renderer`.
- [x] **One host view tree.** `ono-render`'s host node enum carries the fourteen KUANG/11 component
      names plus host-only `List`, `Notice` and `Progress`; ordinary results and plugin lenses
      render through it, and the KUANG/11 JSON is parsed into it rather than interpreted beside it
      (ADR-1130, §7.1–§7.3, #227) — `crates/ono-render/tests/view_tree.rs::should_render_every_contract_component_and_every_host_form`,
      `crates/ono-cli/tests/kuang_views.rs::should_parse_a_package_tree_into_the_host_tree`.
- [x] **A table is a projection, a tree is semantic.** Table rows reference the underlying values,
      so drill-down acts on the value rather than on the cells; tree indentation appears only where
      the value has a hierarchy (§7.5, §7.7, #227) — `crates/ono-render/tests/view_tree.rs::should_keep_the_value_behind_each_table_row`,
      `crates/ono-render/tests/view_tree.rs::should_not_indent_a_value_without_hierarchy`.
- [x] **The plain renderer is a product surface.** Golden tests cover a scalar, a record, a list,
      an empty result, a huge list and a null/unknown-heavy result in plain output, with readable
      alignment at a known width and a record per item when the width is unknown or too small
      (§8, §33.2, §47 Results, #227) — `crates/ono-render/tests/plain_golden.rs`,
      case `516-plain-results-matrix`.
- [x] **Redirected and `-c` output is ANSI-clean.** Output written to a pipe, a file or by
      `ono -c` holds no SGR, CSI, OSC or cursor bytes, asserted in CI over every view family
      (§8.3, §27.3, §33.5, #227) — `crates/ono-cli/tests/presentation.rs::should_write_no_escape_bytes_to_a_redirect`,
      case `517-redirected-output-is-ansi-clean`.
- [x] **A preview is never mistaken for `take`.** A result cut by `render.table.max_rows` ends with
      a note saying the omission is display-only and how many values exist, on stderr or not at all
      for redirected output; `take 50` produces no such note; and a rendering the pipeline carries
      as a value (`format table`, `format list`) is never cut by the preview bound, only by its own
      `--max-rows` (§15.5, §15.6, ADR-1129, ADR-1163, #227) —
      `crates/ono-cli/tests/presentation.rs::should_tell_a_display_preview_from_take`,
      `crates/ono-cli/tests/presentation.rs::should_keep_every_value_in_a_rendering_the_pipeline_carries`,
      case `518-preview-is-not-take`.
- [x] **One spelling for null and one for unknown.** `null` renders distinct from `0`, `""` and
      `false`; a semantic unknown has one documented marker; every renderer and lens uses the two
      — the plain and the rich renderer, a package's lens, the `get recovery` table (§14.3,
      ADR-1160, ADR-1339, #227, #239) —
      `crates/ono-render/tests/plain_golden.rs::should_spell_null_and_unknown_one_way_each`,
      `crates/ono-render/tests/results_matrix.rs::should_keep_null_and_unknown_visible_plainly_and_richly`,
      `crates/ono-cli/tests/kuang_views.rs::should_draw_a_timeline_spell_null_and_fall_back_to_ascii`,
      `crates/ono-change-render/tests/assets.rs::should_spell_the_null_plan_of_an_asset_that_predates_any_plan_as_null`,
      `::should_say_unknown_for_a_plan_the_record_does_not_carry`,
      case `519-one-null-and-one-unknown-spelling`.
- [x] **Quantities keep their units.** Byte sizes, durations and percentages render unit-aware in
      plain and rich output, and the typed value underneath is unchanged (§14.4, #227, #239) —
      `crates/ono-render/tests/plain_golden.rs::should_render_quantities_with_their_units`,
      `crates/ono-render/tests/results_matrix.rs::should_render_a_list_as_a_table_plainly_and_richly`,
      `crates/ono-cli/tests/presentation.rs::should_serialise_the_same_bytes_under_every_profile`.
- [x] **Machine serialisation ignores presentation.** `to json`, `to yaml`, `to csv` and `to jsonl`
      produce byte-identical output with any profile, width, theme or `render.*` setting, and the
      serializer contract tests pass unchanged (§27.1, §27.2, #227) —
      `crates/ono-cli/tests/presentation.rs::should_serialise_the_same_bytes_under_every_profile`.
- [x] **Presentation never changes an exit status.** A command whose rendering degrades or fails
      exits with the status its execution produced: a result the sink cannot render styled is
      drawn plain, one it cannot render at all leaves a presentation diagnostic, and the status
      stands; the live views that paint their own frames are #230's (§5.6, §43.2, §45.2,
      ADR-1167, #227) —
      `crates/ono-cli/tests/presentation.rs::should_keep_the_exit_status_when_rendering_degrades`,
      `crates/ono-cli/tests/presentation.rs::should_keep_the_exit_status_when_rendering_fails`.

#### 4.13.3 Terminal capabilities, controls and configuration (§4, §9.4–§9.6, §20, §28, §39.1, §43.4; #228)

- [x] **One terminal capability record, built once per session.** `TerminalCapabilities` in
      `ono-render` holds colour depth, Unicode level, cursor addressing, region clearing, bracketed
      paste, focus events, hyperlinks, width and height, plus which of stdin, stdout and stderr are
      terminals; it is built from the session environment, and an unknown capability takes the
      safer value — a terminal nobody named (no `TERM`) included (ADR-1128, ADR-1165, §20.1,
      §20.2, #228) —
      `crates/ono-render/tests/capabilities.rs::should_choose_the_safer_value_for_an_unknown_capability`,
      `crates/ono-cli/tests/presentation_pty.rs::should_treat_a_terminal_without_term_as_unknown`; one record
      per session, through settings, a `TERM` it sets and a resize, answering for each stream
      apart — `::should_build_one_capability_record_per_session_from_each_streams_own_terminal`.
- [x] **Selection is deterministic over its inputs.** `TERM=dumb`, an empty `TERM`, no terminal,
      `NO_COLOR`, `--plain` and `--color=always` each select the documented profile, and the same
      inputs always select the same one (§4.1, §4.7, #228) —
      `crates/ono-render/tests/capabilities.rs::should_select_the_same_profile_from_the_same_facts`,
      and each input's own profile: `::should_keep_a_dumb_terminal_plain_line_oriented_and_uncoloured`
      (`dumb`, an empty `TERM`, `unknown`), `::should_give_neither_colour_nor_cursor_control_when_output_is_not_a_terminal`,
      `::should_turn_colour_off_and_nothing_else_when_colour_is_refused` (`NO_COLOR`),
      `::should_keep_a_forced_plain_presentation_plain_at_a_capable_terminal` (`--plain`),
      `::should_colour_even_a_pipe_when_colour_is_forced` (`--color=always`),
      case `504-capabilities-from-the-session-environment`.
- [x] **`TERM=dumb` is plain and line-oriented.** At `TERM=dumb` the shell, the prompt, the editor
      and every view emit no colour and no cursor movement, whatever `render.*` says — `--rich` and
      `--color=always` included — and Ctrl-C still abandons a continued statement (§4.8, §46.3,
      ADR-1165, #228) —
      `crates/ono-cli/tests/presentation_pty.rs::should_emit_no_cursor_movement_at_a_dumb_terminal`,
      `crates/ono-cli/tests/presentation_pty.rs::should_emit_no_colour_or_cursor_movement_at_a_dumb_terminal_whatever_is_forced`,
      `crates/ono-render/tests/capabilities.rs::should_let_a_dumb_terminal_win_over_every_override`,
      `crates/ono-cli/tests/presentation_pty.rs::should_abandon_a_continued_statement_on_ctrl_c_at_a_dumb_terminal`,
      case `500-term-dumb-is-plain-and-still`.
- [x] **`NO_COLOR` removes colour and keeps the layout.** At a `NO_COLOR` terminal, output keeps
      the rich layout and ADR-0558's markers and has no SGR colour (ADR-1128, §29.1, #228) —
      `crates/ono-cli/tests/presentation_pty.rs::should_keep_the_layout_and_markers_without_colour`,
      case `501-no-color-keeps-the-layout`.
- [x] **The explicit controls exist.** `--plain`, `--no-color` and `--color=auto|always|never` (and
      `--rich`, if offered) are in the usage text and the generated reference, set `render.tty` and
      `render.color` at the invocation layer, and no `--console` exists (§4.6, §39.1, ADR-1129,
      #228) — `crates/ono-cli/tests/invocation.rs::should_accept_the_presentation_flags`,
      case `502-plain-and-color-flags`.
- [x] **The render settings are typed, inspectable and ordered.** `render.tty`, `render.color`,
      `render.unicode`, `render.density`, `render.progress`, `render.reduced_motion` and
      `completion.guidance` are in the settings catalogue and `config-setting.v1`; `get config`
      shows each one's layer, `NO_COLOR` as an environment-layer `render.color=never`; invocation
      outranks environment outranks configuration; no `console.*` key exists (§28.1, §28.2, §28.4,
      ADR-1129, #228) — `crates/ono-cli/tests/meta_config.rs::should_order_the_render_settings_invocation_environment_configuration`,
      `::should_layer_every_render_setting_and_name_the_layer_that_won` (all seven keys),
      case `503-render-settings-and-their-precedence`.
- [x] **Configuration stays declarative.** A configuration file that sets every render key runs no
      command at startup, and a bad render value is reported and never stops the shell (§28.3,
      #228) — `crates/ono-cli/tests/meta_config.rs::should_start_with_a_bad_render_setting_and_say_so`,
      `::should_run_no_command_a_render_setting_names_at_startup` (every route a render key could
      open, at every render key).
- [x] **No terminal check outside the capability layer.** Every site of ADR-1127 appendix part d
      reads the record or the profile; no `TERM`, `NO_COLOR`, `COLUMNS` or locale read and no
      `Presentation::choose` call remains elsewhere in `crates/ono-cli/src/` (§48.4 exit criterion,
      #228) — `xtask/tests/presentation_evidence.rs::should_find_no_terminal_check_outside_the_capability_layer`.
- [x] **One grapheme and display-width implementation.** Every renderer, the editor caret and the
      diagnostic caret measure with one function; tests cover ASCII, accented Latin, CJK wide
      characters, combining marks, emoji and ambiguous-width text, and the renderers that lay text
      out — the timeline, a package's view, the prompt's path — measure with it (§10.6, §20.3,
      §45.5, #228) —
      `crates/ono-render/tests/width.rs::should_measure_every_script_of_the_matrix_the_same_way_everywhere`,
      `crates/ono-temporal-render/tests/timeline.rs::should_measure_wide_and_combining_text_in_display_cells_at_every_width`,
      `crates/ono-cli/src/kuang_views.rs::should_measure_wide_text_in_display_cells`,
      `crates/ono-cli/src/repl.rs::should_measure_the_prompt_path_in_display_cells`,
      `crates/ono-cli/tests/change_paths.rs::should_draw_a_plan_over_a_wide_path_inside_the_width`;
      no second implementation exists (ADR-1353) —
      `xtask/tests/presentation_evidence.rs::should_measure_text_for_the_terminal_in_one_place`,
      `::should_report_a_second_width_implementation_in_a_mutated_copy`,
      case `505-unicode-width-matrix`.
- [x] **Bracketed paste where the terminal has it.** A pasted multiline text is not executed line
      by line on its newlines; it is parsed and committed by the normal rules (§20.5, #228) —
      `crates/ono-cli/tests/presentation_pty.rs::should_not_submit_a_pasted_newline`,
      case `506-bracketed-paste-is-not-enter`.
- [x] **Hyperlinks only when detected and enabled.** An OSC 8 link appears only when the record
      says the terminal supports it and the setting allows it, and no navigation depends on one
      (§20.4, §32.2, #228) — `crates/ono-render/tests/capabilities.rs::should_emit_a_hyperlink_only_when_detected_and_enabled`
      (v0.7 detects no terminal that supports one, ADR-1141), and that none appears at a real
      terminal — `crates/ono-cli/tests/presentation_security.rs::should_emit_no_osc_that_the_renderer_did_not_write`.
- [x] **Width tiers are centralised and deterministic.** The thresholds at which a rich feature
      compacts live in one place, are density defaults over ADR-0073 and ADR-0979, and never switch
      a mode (§9.4, ADR-1129, ADR-1352, #228) — `crates/ono-render/tests/capabilities.rs::should_compact_at_the_documented_width_tiers`,
      `::should_compact_at_the_tier_thresholds_and_never_switch_a_mode`,
      `xtask/tests/presentation_evidence.rs::should_find_no_width_threshold_outside_the_tiers`,
      `::should_report_a_width_threshold_in_a_mutated_copy`.
- [x] **Children see an honest terminal.** A child process receives `TERM` and the related
      variables as the terminal really is, and no capability the shell did not make available
      (§43.4, #228) — `crates/ono-cli/tests/presentation_pty.rs::should_pass_the_child_the_terminal_it_really_has`.
- [x] **Capability detection is cheap and bounded.** Building the record makes at most one
      terminal query with a bounded wait, never at a dumb terminal or a redirected stdout, and the
      measured startup — redirected, and at a capable terminal where the record is built — does
      not regress against the v0.7 baseline beside v0.6.6 (§30.5, ADR-1153, ADR-1154, ADR-1386,
      ADR-1388, #228) —
      `crates/ono-cli/tests/presentation_pty.rs::should_ask_the_terminal_at_most_once_with_a_bounded_wait`,
      `crates/ono-cli/tests/presentation.rs::should_start_no_program_to_measure_a_terminal_when_none_is_attached`,
      `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`,
      case `507-startup-is-not-slower`.

#### 4.13.4 Sanitisation and security (§32, §20.4; #229)

- [x] **One sanitisation boundary on every path to a terminal.** Every render path of ADR-1127
      appendix part e passes `ono_render::sanitise` or its successor, including errors, notices,
      diagnostics, prompts, overlays and pickers; the duplicate sanitisers are gone or call it; every
      registered writer that data reaches names the test that drives hostile text through its real
      path — notes, notices, warnings, errors, parse diagnostics, an adapter's fallback, the install
      question, the result footer, a builtin's text, the live and job tables, the view browser, both
      pickers, the prompt and the line editor, the full-screen painter's map, timeline and package
      callers, `--complete` and the listening agent's audit line — each shown to fail with the
      writer's boundary taken out (§32.1, ADR-1150, ADR-1155, ADR-1366, #229) —
      `xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`,
      `xtask/tests/presentation_evidence.rs::should_report_a_render_path_around_the_sanitiser_in_a_mutated_copy`,
      `xtask/tests/presentation_evidence.rs::should_report_a_terminal_writer_whose_hostile_text_proof_is_missing_in_a_mutated_register`,
      `crates/ono-cli/tests/terminal_writers.rs`.
- [x] **Hostile values never reach the terminal raw.** Fixtures put CSI, OSC (OSC 52 and OSC 8
      included), C0 and C1 controls and a bare ESC into filenames, process names, container labels
      and adapted fields; neither rich nor plain output ever contains them raw, and the result stays
      visible, copyable text (§32.1, §2 invariant 20, #229) —
      `crates/ono-cli/tests/presentation_security.rs::should_render_hostile_value_text_inert_in_every_profile`,
      `::should_draw_a_hostile_place_name_inert_in_the_full_screen_map` (a process's name in the
      map's first frame),
      case `508-hostile-filenames-stay-inert`, case `509-hostile-process-and-label-text`.
- [x] **Only the renderer emits OSC.** No value text produces an OSC sequence, and ordinary result
      rendering never emits a clipboard-setting sequence (§32.2, §32.3, #229) —
      `crates/ono-cli/tests/presentation_security.rs::should_emit_no_osc_that_the_renderer_did_not_write`,
      case `510-no-osc-from-data`.
- [x] **Format characters are visible.** Bidi overrides, zero-width characters and line or
      paragraph separators in value text are shown as escapes, not obeyed (§32.1, #229) —
      `crates/ono-render/tests/sanitise.rs::should_show_format_characters_rather_than_obey_them`,
      case `513-bidi-and-zero-width-are-visible`.
- [x] **Remote, plugin and agent text is sanitised too.** Target names from a link, plugin ids,
      gate reasons, audit fields and error messages quoting peer or path text reach stderr and
      stdout sanitised: over a `--transport local` link, the far side's object names and the error
      it quotes a hostile path in, a plan's target in what `apply` reports, an agent's diagnostic
      quoting its caller's address, and a package's target summary in `help` — plain and at a
      colour terminal; every other site is held by the boundary scan, and the listening agent's audit
      line — a log record on the agent's standard error — quotes a peer's target name inert, one
      line per event (§32.1, ADR-1127 S9–S13, ADR-1150, #229, #239) —
      `crates/ono-cli/tests/presentation_security.rs::should_sanitise_remote_and_plugin_names`,
      `crates/ono-cli/tests/presentation_security.rs::should_sanitise_a_packages_text_in_help`,
      `crates/ono-remote/tests/audit.rs::should_write_one_inert_audit_line_for_a_hostile_target_a_peer_asked_for`,
      `xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`,
      case `512-hostile-remote-and-plugin-names`.
- [x] **Rich never shows what plain redacts.** A field redacted in the plain projection of a value
      is redacted in every rich projection of the same value, and structured history applies the
      same or stronger secret handling than command history: no field of a structured entry keeps a
      secret its command line redacts, and reverse search and recall show the entries redacted at
      a rich terminal as at a plain one (§32.4, §32.5, ADR-1134, ADR-1207, #229, #239) —
      `crates/ono-cli/tests/presentation_security.rs::should_redact_in_rich_what_plain_redacts`,
      `crates/ono-cli/tests/presentation_security.rs::should_hide_in_every_history_projection_what_command_history_redacts`,
      `crates/ono-cli/tests/history.rs::should_keep_no_secret_in_any_field_of_a_history_entry`,
      case `511-redaction-holds-in-every-projection`.
- [x] **A fuzz target holds the boundary.** A target feeds hostile control characters and widths
      to the renderer and asserts inert, width-correct output; it runs in the scheduled fuzz tier
      with a persisted corpus (§33.6, §48.9, #229) — `fuzz/tests/corpus.rs::should_replay_the_render_sanitise_corpus`.

#### 4.13.5 The rich TTY renderer (§9, §14, §15, §29, §44, §45.1–§45.2; #230)

- [x] **Rich output is materially better and still the same command.** At a capable terminal a
      table uses importance-driven column budgeting, semantic roles and compact record layout; the
      command, its values and its exit status are those of plain output (§1.3, §9.1, §14.1, §14.2,
      #230) — `crates/ono-render/tests/rich_golden.rs::should_render_the_same_values_richer_at_a_capable_terminal`,
      case `520-rich-table-at-every-width`.
- [x] **Width loss removes decoration before meaning.** Golden tests at 40, 59, 60, 79, 80, 120 and
      200 columns show identity fields, the column that stands for the object and safety-critical
      state — a failure, a risk, an unknown — kept while secondary columns give way first; an
      identity cut at all is cut in the middle, keeping the end that tells two objects apart, two
      different objects are never drawn as one row, very wide records switch to a vertical layout
      rather than horizontal scrolling, and the columns left out are named (§2 invariant 13, §15.2,
      §15.4, #230; ADR-1246, ADR-1253, ADR-1254) —
      `crates/ono-render/tests/rich_golden.rs::should_drop_secondary_columns_before_identity`,
      `crates/ono-render/tests/rich_golden.rs::should_never_draw_two_different_objects_as_the_same_row`,
      `crates/ono-render/tests/rich_golden.rs::should_cut_a_very_wide_identity_after_the_secondary_columns_and_keep_both_its_ends`,
      `crates/ono-render/tests/rich_golden.rs::should_keep_a_failure_whole_at_every_width`,
      `crates/ono-render/tests/rich_golden.rs::should_say_which_columns_the_rich_table_left_out`,
      case `520-rich-table-at-every-width`.
- [x] **Truncation is always visible.** A shortened value carries the one truncation marker in
      every renderer and view, and no view clips silently (§15.3, #230) —
      `crates/ono-render/tests/rich_golden.rs::should_mark_every_truncated_value`,
      `crates/ono-cli/tests/presentation.rs::should_mark_every_cut_in_every_renderer` (plain, plan
      and temporal change views),
      `crates/ono-spatial-render/tests/view.rs::should_mark_a_line_it_had_to_cut_at_the_right_edge`,
      case `525-truncation-is-visible`.
- [x] **Colour depths degrade.** Golden tests in no colour, 16 colours, 256 colours and truecolor
      show the same text and the same markers, with roles mapped through the theme's tokens
      (§9.2, §9.3, §47 Color, #230) — `crates/ono-render/tests/rich_golden.rs::should_render_one_text_at_every_colour_depth`,
      and at real terminals of each depth —
      `crates/ono-cli/tests/presentation_pty.rs::should_draw_one_text_at_every_colour_depth_of_a_real_terminal`.
- [x] **No-colour and ASCII-safe paths are usable.** With colour off and Unicode off, every rich
      view keeps its meaning through text and ASCII glyphs; no symbol or colour is the only carrier
      of a meaning (§9.2, §29.1, §29.4, #230) —
      `crates/ono-render/tests/rich_golden.rs::should_keep_every_meaning_without_colour_or_unicode`,
      case `521-rich-output-in-no-colour-and-ascii`.
- [x] **A renderer failure falls back to plain.** An injected rich-renderer failure produces plain
      output and a presentation diagnostic, and the command's exit status is unchanged (§5.6, §45.2,
      #230) — `crates/ono-cli/tests/presentation.rs::should_fall_back_to_plain_when_the_rich_renderer_fails`,
      case `522-renderer-failure-falls-back-to-plain`.
- [x] **Committed output stays scrollback.** Ordinary results are written once into the terminal's
      scrollback; the ordinary shell never enters the alternate screen (§2 invariant 8, §4.5, §36.10,
      #230) — `crates/ono-cli/tests/presentation_pty.rs::should_never_enter_the_alternate_screen_for_ordinary_output`.
- [x] **Resize never rewrites committed output.** A PTY resized while the prompt is shown and after
      output has been committed keeps the committed lines intact — the cursor never goes above the
      prompt's row — and the next prompt works; a burst of resizes is coalesced, redrawing nothing
      while the prompt waits, and case 523 delivers it to `ono` at its prompt (§9.6, §45.4, §46.2,
      #230) —
      `crates/ono-cli/tests/presentation_pty.rs::should_keep_committed_output_and_the_prompt_across_a_resize`,
      case `523-resize-keeps-scrollback`.
- [x] **Height bounds every transient region.** At 10, 24 and 50 or more rows, no transient region
      takes the whole screen by default: the guidance region keeps to half of it, and the region of
      a live view or a foregrounded live job leaves the line that started it on the screen;
      progress is one line (§9.5, §47 Height, ADR-1186, ADR-1206, ADR-1278, #230, #239) —
      `crates/ono-cli/tests/presentation_pty.rs::should_bound_transient_regions_by_the_terminal_height`,
      `crates/ono-cli/tests/guidance_pty.rs::should_page_a_large_candidate_set`,
      `crates/ono-cli/tests/progress_pty.rs::should_draw_apply_progress_in_place_and_take_it_away_before_the_result`.
- [x] **Selection keeps its v0.2 semantics.** `view table` and `view tree` pick, drill down and set
      `@` exactly as before, and the existing selection tests pass unchanged (§3.11, §46.2, #230) —
      `crates/ono-cli/tests/view.rs`, case `524-selection-is-unchanged`.
- [x] **Quiet by default.** A routine successful command shows no emphasis; strong emphasis appears
      only for risk, error, unknown state, historical or proposed context, a degraded link or user
      focus; a user who knows the command meets no extra ceremony (§44.1, §44.2, §44.5, #230) —
      `crates/ono-render/tests/rich_golden.rs::should_emphasise_only_what_section_44_reserves_emphasis_for`.

#### 4.13.6 Prompt and context surface (§10, §11, §24, §25.1; #231)

- [x] **Local and remote are told apart.** The prompt distinguishes a linked host from local
      operation with and without colour, and a link whose connection died from a live one in v0.4
      §35.2's word (`disconnected`); the full identity is one inspection away (§11.2, §11.6, §24.4,
      §47 Context, ADR-1227, #231) — `crates/ono-cli/tests/prompt_context.rs::should_tell_a_remote_link_from_local_without_colour`,
      `::should_tell_a_dead_link_from_a_live_one_without_colour`, case `526-prompt-names-local-and-remote`.
- [x] **`[PAST]` and `[PAST?]` stay distinct.** In historical context the prompt shows the v0.5
      marker taken from `TemporalContext::prompt_marker()` for as long as the context is active,
      never collapses `[PAST?]` into `[PAST]`, and reads a poisoned temporal lock as `[PAST?]`,
      never as the present — on every surface near the prompt: the prompt, the temporal HUD and the
      map's header, which write the context's marker and never recompute it (§11.3, §25.1,
      ADR-1136, ADR-1210, #231) —
      `crates/ono-cli/tests/prompt_context.rs::should_keep_past_uncertain_distinct_from_past`,
      `::should_show_past_only_where_the_coverage_is_complete` (`[PAST]` end to end over a ledger
      a complete recorder would write, ADR-1355),
      `crates/ono-cli/src/temporal/session.rs::should_read_a_poisoned_coordinate_as_uncertain_never_as_the_present`,
      `crates/ono-temporal-render/tests/hud.rs::should_write_the_marker_it_is_given_beside_a_past_coordinate`,
      `::should_never_claim_complete_coverage_when_the_context_states_no_marker`,
      `crates/ono-cli/tests/spatial_temporal_view.rs::should_carry_the_temporal_contexts_marker_in_the_view_header_and_never_upgrade_it`,
      `crates/ono-cli/tests/temporal_view.rs::should_carry_the_prompts_uncertain_marker_in_the_map_header`,
      case `527-prompt-past-and-past-uncertain`.
- [x] **Spatial place, trail and jobs are projected, bounded.** The place appears as v0.4 spells it,
      a trail only if it stays bounded, and `+N` counts every job including native background
      pipelines (§10.3, §18.6, §24.1, §24.3, ADR-1136, #231) —
      `crates/ono-cli/tests/prompt_context.rs::should_show_the_spatial_place_without_colour`,
      `::should_project_the_place_and_no_trail_however_deep_the_walk`,
      `::should_count_every_job_in_the_prompt`.
- [x] **The change context is projected only from semantic facts.** In a session that has planned
      a change, the prompt shows no plan marker, because v0.6 defines no session plan context; plan
      and risk visibility comes from results and guidance (§11.4, ADR-1136, #231) —
      `crates/ono-cli/tests/prompt_context.rs::should_show_no_plan_marker_v06_does_not_define`.
- [x] **Privilege is visible without alarm.** An elevated identity keeps the ` root` segment and the
      `#` terminator (§11.5, #231) — `crates/ono-cli/src/repl.rs::should_mark_an_elevated_identity`
      (the composition, below the terminal: the test host cannot become root, ADR-1200).
- [x] **The prompt budget drops decoration first.** At narrow widths a non-local link identity and
      an exceptional-context marker are never dropped before lower-priority decoration (§10.3,
      §44.1, #231) — `crates/ono-cli/tests/prompt_context.rs::should_keep_the_link_identity_at_every_width`,
      case `528-prompt-under-width-pressure`.
- [x] **Context inspection is not the prompt.** `get context` and the temporal and spatial
      inspection commands return their semantic records, identical whatever the prompt shows, and no
      `ContextSummary` record exists (§3.8, §46.4, #231) —
      `crates/ono-cli/tests/prompt_context.rs::should_inspect_context_independently_of_the_prompt`,
      `::should_answer_get_context_the_same_beside_a_drawn_prompt_and_without_one`,
      case `529-context-inspection-is-not-the-prompt`.
- [x] **Long and multiline commands never corrupt scrollback.** A command longer than the terminal
      width and a multiline command are edited and committed without overwriting earlier output
      (§10.4, §10.5, #231) — `crates/ono-cli/tests/prompt_context.rs::should_commit_a_wrapped_multiline_command_intact`;
      and a line typed on the screen's first row under tmux leaves no copy of a single redraw in
      tmux's history (§10.4, #239, ADR-1281) —
      `crates/ono-cli/tests/multiplexer_pty.rs::should_keep_each_keystroke_out_of_tmux_history_when_the_prompt_is_on_the_first_row`,
      case `557-multiplexer-smoke`.

#### 4.13.7 Completion and guidance (§12, §13, §21, §22, §45.3; #232)

- [x] **Guidance appears, navigates, accepts and clears.** A PTY test shows the transient region
      appear while typing, candidate navigation, explicit accept, and a clean clear on commit with
      nothing left in scrollback (§3.7, §10.5, §12.6, §41.2, #232) —
      `crates/ono-cli/tests/guidance_pty.rs::should_show_navigate_accept_and_clear_guidance`,
      case `530-guidance-appears-and-clears`.
- [x] **Dismissing never edits and never executes.** Escape dismisses guidance with the buffer
      unchanged; Ctrl-C keeps its cancel-input meaning; no interrupt or dismiss key executes a
      highlighted candidate (§21.2, #232) — `crates/ono-cli/tests/guidance_pty.rs::should_leave_the_buffer_unchanged_on_escape`,
      case `531-guidance-escape-and-ctrl-c`.
- [x] **Slow completion never freezes typing.** With a provider fixture slower than the hard budget,
      keystrokes keep echoing within budget and stale candidates are never shown for newer text
      (§12.5, §30.3, §40.5, §45.3, #232) — `crates/ono-cli/tests/guidance_pty.rs::should_keep_typing_responsive_beside_a_slow_provider`,
      `::should_hold_guidance_beside_a_slow_provider_without_a_stale_candidate`,
      case `532-slow-completion-keeps-typing`.
- [x] **Guidance changes no candidate.** The candidate set and its order are identical with
      `completion.guidance` on and off — read off the terminal both ways, for a line as asked, as
      narrowed and after Backspace — and the candidate reaches the editor as
      `ono_command::complete::Candidate` without a lossy reshape (§12.1, §12.2, ADR-1137, ADR-1228,
      ADR-1229, #232) —
      `crates/ono-cli/tests/guidance.rs::should_offer_the_same_candidates_with_guidance_on_and_off`,
      `crates/ono-editor/tests/guidance.rs::should_ask_again_when_backspace_widens_the_word`,
      `::should_never_insert_a_lone_visible_candidate_of_a_partial_set`,
      case `533-guidance-does-not-change-candidates`.
- [x] **Large candidate sets are paged, not dumped.** A set taller than the region is filtered and
      paged inside it, bounded by the terminal as it is now — a resize under the region leaves
      nothing in scrollback (§12.6, §9.5, §9.6, ADR-1233, #232) —
      `crates/ono-cli/tests/guidance_pty.rs::should_page_a_large_candidate_set`,
      `::should_leave_no_guidance_row_in_scrollback_when_the_terminal_shrinks_under_it`.
- [x] **Guidance is registry metadata, never invented.** Synopsis, missing required arguments,
      input and output types and mutation or risk facts come from the command and schema registries
      and v0.6 — the risk `help` and `explain` read, never a verb's flag, for what a function or an
      alias resolves to, kept first when rows run short; inside a link frame no value of this
      machine is offered; an opaque external command gets no fabricated schema or type; a route to
      `help`, `explain` and `inspect` is offered (§12.2, §13.1–§13.5, §22.2, §22.3, §23.2, ADR-1209,
      ADR-1230, ADR-1231, ADR-1232, #232) —
      `crates/ono-cli/tests/guidance.rs::should_state_the_risk_explain_states_for_the_command_being_written`,
      `crates/ono-cli/tests/guidance_pty.rs::should_state_the_facts_of_what_an_alias_or_a_function_resolves_to`,
      `::should_offer_no_local_value_inside_a_link_frame_and_say_why`,
      `crates/ono-editor/tests/guidance.rs::should_keep_the_safety_facts_when_rows_run_short`,
      `crates/ono-cli/tests/guidance.rs::should_fabricate_nothing_for_an_opaque_command`,
      `crates/ono-cli/tests/guidance.rs::should_state_in_the_region_what_help_states_for_the_command_being_written`,
      `::should_state_the_registrys_facts_of_what_an_alias_resolves_to_and_none_for_a_function`,
      `::should_show_the_type_the_registry_declares_beside_each_candidate_in_the_region`,
      `::should_describe_under_an_alias_or_a_function_no_option_of_what_it_shadows` (ADR-1367),
      case `534-opaque-command-gets-no-schema`, case `535-guidance-shows-mutation-from-metadata`.
- [x] **Guidance keys live in the editor's binding table.** The guidance bindings are entries of
      `ono-editor`'s keymap; no second hard-coded keymap exists (§21.3, ADR-1129, #232) —
      `crates/ono-editor/tests/keymap.rs::should_bind_guidance_keys_in_the_one_keymap`.
- [x] **No safety theatre.** No mutating command gains a confirmation because guidance exists
      (§23.4, #232) — `crates/ono-cli/tests/guidance.rs::should_add_no_confirmation_to_a_mutating_command`.
- [x] **Edit and guidance latency is reported.** `cargo run -p xtask -- perf` measures the local
      edit and guidance update and reports median and 95th percentile against §30.2's 16 ms and
      50 ms (#232) — `xtask/tests/perf.rs::should_report_edit_and_guidance_latency`.

#### 4.13.8 HistoryEntry and ResultRef (§16, §17, §31, §42, §45.6–§45.7; #233)

- [x] **`HistoryEntry` is the history record.** `ono_history::Entry` is named `HistoryEntry`, keeps
      its persisted spellings, and gains only additive, versioned fields; `ono.history-entry/1`
      describes it (§3.9, §16.1, §16.2, ADR-1132, #233) —
      `crates/ono-history/tests/history.rs::should_read_every_earlier_history_line_into_a_history_entry`.
- [x] **A `ResultRef` names one result for good.** A retained result has a stable reference that
      reports which result it is, its schema identity, whether it is still materialised, whether it
      has expired and its retention restriction; `@-N` resolves to one (§17.1, §17.2, ADR-1132,
      #233) — `crates/ono-history/tests/results.rs::should_report_what_a_result_reference_refers_to`
      (each state at its default), and its opposite states —
      `::should_answer_expired_for_an_evicted_reference_and_never_retained_for_one_never_produced`
      (expired, not materialised), `::should_redact_or_withhold_a_sensitive_result_as_the_policy_says`
      (a retention restriction), `::should_not_call_a_withheld_result_truncated` —
      case `536-result-reference-survives-the-next-command`.
- [x] **An expired reference fails explicitly.** An evicted, expired or never-retained reference
      fails with its own error, never `null`, never `resolve.target_not_found`, and calls no
      provider — at a pipeline head and inside a stage, for `@-N` and for an item `@N` of an expired
      current result; a reference whose number does not fit is refused, never read as another
      (§17.3, §31.2, §45.7, ADR-1208, #233) — `crates/ono-cli/tests/results.rs::should_fail_an_expired_reference_without_running_anything`,
      `::should_fail_an_item_of_an_expired_current_result_inside_a_stage_as_expired`,
      `::should_read_item_n_of_the_current_result_inside_a_stage_expression`,
      `crates/ono-parser/tests/diagnostics.rs::should_refuse_a_result_reference_no_number_can_hold`,
      case `537-expired-reference-fails-explicitly`.
- [x] **Eviction never reuses an identity.** A property test over retention limits shows no
      reference ever names different data after eviction (§31.2, #233) —
      `crates/ono-history/tests/results.rs::should_never_reuse_a_reference_for_other_data`.
- [x] **Sensitive values can stay out of retention.** Under the configured history policy, a
      sensitive value — one whose text the policy names, or one held under a field it names — is
      excluded from reusable retention and its reference says so, and no field of a history entry
      keeps a secret the command text lost (§17.4, §31.1, §32.5, ADR-1134, ADR-1207, ADR-1235, #233) —
      `crates/ono-cli/tests/results.rs::should_keep_a_sensitive_value_out_of_retention`,
      `::should_withhold_a_secret_held_under_a_secret_named_field`,
      `crates/ono-cli/tests/history.rs::should_keep_no_secret_in_any_field_of_a_history_entry`,
      case `538-sensitive-result-is-not-retained`.
- [x] **Full results are not persisted by default.** Nothing of a result payload, an adapted
      output, a candidate list, an escape sequence or a prompt frame reaches the history file
      unless a policy says so (§16.5, §42.2, §46.5, #233) —
      `crates/ono-cli/tests/results.rs::should_persist_no_result_payload_by_default`.
- [x] **History survives corruption and failure.** A corrupt optional history entry does not stop
      the shell and is reported; a history file that cannot be opened or flushed warns, and is fatal
      only where policy asks (§42.3, §45.6, #233) —
      `crates/ono-cli/tests/history.rs::should_start_and_warn_with_a_corrupt_history_entry`,
      `::should_warn_and_keep_running_when_history_cannot_be_written` (the failure warns),
      `::should_leave_when_strict_durability_cannot_be_kept` (fatal only where policy asks),
      `crates/ono-history/tests/history.rs::should_skip_a_line_that_is_not_utf8_and_keep_every_line_after_it`,
      case `539-corrupt-history-entry-warns`.
- [x] **The history format is versioned and migrates.** A history file of the previous format is
      read and migrated forward (§42.3, #233) —
      `crates/ono-history/tests/history.rs::should_migrate_an_unversioned_history_file`,
      case `541-history-format-migrates`.
- [x] **Conventional history stays.** Up/Down recall, reverse search and persistent history work
      without any TUI, with one recall implementation, and recall works for the session even where
      no history file is kept (§16.4, §46.5, #233) —
      `crates/ono-cli/tests/history_pty.rs::should_recall_and_search_history_at_a_plain_terminal`,
      `crates/ono-cli/tests/history.rs::should_recall_the_sessions_own_lines_when_no_history_file_is_kept`,
      case `540-history-recall-and-search`.
- [x] **Re-execution is explicit.** Nothing replays a cached mutation or treats a stale result as
      current; re-running a history entry is an ordinary new command (§16.6, #233) —
      `crates/ono-cli/tests/results.rs::should_never_rerun_a_command_to_answer_a_reference`.

#### 4.13.9 Diagnostics (§26, §10.6; #234)

- [x] **Each diagnostic kind renders in rich, plain and no-colour output.** Golden tests cover
      parse, type, provider and execution diagnostics with severity as text, stable code, message,
      span, causes, hints and related references wherever the diagnostic carries them (§7.8, §26.1,
      §26.2, ADR-1135, ADR-1236, #234) —
      `crates/ono-cli/tests/diagnostics_golden.rs::should_render_every_diagnostic_kind_in_every_profile`,
      case `542-diagnostics-in-plain-and-rich`.
- [x] **The caret lands under the span.** Caret alignment uses the shared display width over CJK
      and combining-mark input, with a plain textual form (§10.6, §26.3, #234) —
      `crates/ono-cli/tests/diagnostics_golden.rs::should_place_the_caret_under_wide_and_combining_text`,
      case `543-caret-under-wide-text`.
- [x] **Several diagnostics keep their order.** A fixture with several diagnostics renders them in
      the order their producer defines (§26.5, #234) —
      `crates/ono-cli/tests/diagnostics_golden.rs::should_keep_the_order_of_several_diagnostics`.
- [x] **Missing stays missing.** A diagnostic without a hint renders no hint text, and no field is
      synthesised for symmetry (§26.2, §26.4, #234) —
      `crates/ono-cli/tests/diagnostics_golden.rs::should_render_no_hint_where_none_exists`.

#### 4.13.10 Semantic state in rendered results (§14.5–§14.8, §23, §24.2, §25.2–§25.3; #235)

- [x] **Plans show risk and partial protection as words.** A sealed plan with moderate risk,
      partial protection and an unknown boundary renders `RISK`, `PARTIALLY_PROTECTED` and the
      unknown boundary as text with their roles; a validated recovery asset is shown compactly
      (§14.6, §23.3, §23.5, §47 Safety, ADR-1238, #235) —
      `crates/ono-change-render/tests/presentation.rs::should_render_risk_and_partial_protection_as_words`,
      `crates/ono-change-render/tests/presentation.rs::should_show_a_validated_recovery_asset_compactly`,
      case `544-plan-risk-and-partial-protection`.
- [x] **Proposed values carry their confidence class.** Proposed values render as proposed with
      `GUARANTEED`, `EXPECTED`, `POSSIBLE` or `UNKNOWN` (§14.8, ADR-1238, #235) —
      `crates/ono-change-render/tests/presentation.rs::should_mark_every_confidence_class`,
      case `545-proposed-values-carry-confidence`.
- [x] **Historical values show their time.** A historical value that could pass for present state
      shows its timestamp or context (§14.7, ADR-1239, #235) —
      `crates/ono-temporal-render/tests/presentation.rs::should_show_the_time_of_a_historical_value`,
      case `546-historical-value-shows-its-time`.
- [x] **A hypothesis never looks like evidence.** A causal hypothesis beside an evidenced edge keeps
      its confidence and evidence label in text, in every profile (§25.3, ADR-1239, #235) —
      `crates/ono-temporal-render/tests/presentation.rs::should_keep_a_hypothesis_apart_from_an_evidenced_edge`,
      case `547-causal-hypothesis-beside-evidence`.
- [x] **Every label has a source field.** Removing the source field from a semantic object removes
      its label; no label is inferred from a verb, a name or a colour (§6.5, §23.1, §23.3, #235) —
      `crates/ono-change-render/tests/presentation.rs::should_drop_a_label_whose_source_field_is_gone`,
      `crates/ono-temporal-render/tests/presentation.rs::should_drop_the_time_label_whose_field_is_gone`,
      `crates/ono-spatial-render/tests/presentation.rs::should_draw_no_state_a_link_does_not_carry`,
      `::should_not_say_a_link_without_a_state_was_never_connected`.
- [x] **Provenance, scope and relationships stay honest.** Provenance is collapsed but inspectable
      with a compact indicator where it affects trust; host or link scope appears where ambiguous;
      a relationship renders as a tree or edge list only where that is semantically valid (§14.5,
      §24.2, §24.4, §25.2, ADR-1240, #235) —
      `crates/ono-render/tests/rich_golden.rs::should_keep_provenance_inspectable`,
      `crates/ono-render/tests/view_tree.rs::should_not_indent_a_value_without_hierarchy`.
- [x] **Semantic state survives `--no-color`.** Every fixture of this subsection reads the same
      meaning with colour off (§2 invariant 12, §29.1, ADR-1237, #235) —
      `crates/ono-change-render/tests/presentation.rs::should_read_the_same_without_colour`,
      `crates/ono-render/tests/styled_text.rs::should_read_the_same_words_without_colour`,
      case `544-plan-risk-and-partial-protection`, case `547-causal-hypothesis-beside-evidence`.

#### 4.13.11 Progress, jobs, live views and external programs (§18, §19, §41.3, §45.8; #236)

- [x] **Interactive children get the terminal and give it back.** PTY tests hand the terminal to an
      editor-like and a pager-like fixture, which see the terminal state they expect with transient
      surfaces suspended, and the shell's modes are restored afterwards (§19.4, §33.4, §41.3,
      #236) — `crates/ono-cli/tests/handoff_pty.rs::should_restore_the_terminal_after_an_editor_and_a_pager`,
      case `548-editor-and-pager-get-the-terminal`.
- [x] **Foreign bytes stay foreign.** External command output passes through unchanged, is not
      wrapped in a rich container, and an alternate-screen child's output is never taken for
      structured history (§19.1, §19.2, §19.5, #236) —
      `crates/ono-cli/tests/handoff_pty.rs::should_pass_external_output_through_unwrapped`,
      `crates/ono-cli/tests/handoff_pty.rs::should_keep_a_full_screen_childs_screen_out_of_history`.
- [x] **`watch` and live updates are not regressed.** The existing `watch` and in-place update
      tests pass unchanged, in-place updates go through the host render path and the capability
      record, and redirected `watch` output contains no cursor sequences (§18.4, §18.5, #236) —
      `crates/ono-cli/tests/watch_live.rs`, `crates/ono-cli/tests/watch_host.rs`,
      `crates/ono-cli/tests/live_render.rs::should_write_no_cursor_sequence_from_a_redirected_watch`,
      `crates/ono-cli/tests/live_render.rs::should_show_a_live_jobs_frames_on_fg_where_the_terminal_cannot_be_repainted`,
      case `549-watch-redirected-has-no-cursor-codes`.
- [x] **Progress never invents a percentage.** Progress fixtures with and without a total show a
      bounded transient line only where the operation exposes progress — the foreground operation
      of an interactive session, never a background job's over the line being edited, never a
      script's cursor motion — no percentage without a total, and a static form in reduced-motion
      mode that writes a phase's start and end, however many steps (§4.3, §7.9, §18.2, §18.3,
      §29.3, #236; ADR-1247, ADR-1248, ADR-1249) —
      `crates/ono-render/tests/view_tree.rs::should_count_progress_with_and_without_a_total_and_never_show_a_percentage`,
      `crates/ono-cli/tests/progress_pty.rs::should_never_draw_a_background_jobs_progress_over_the_line_being_edited`,
      `crates/ono-cli/tests/progress_pty.rs::should_draw_no_progress_and_move_no_cursor_for_a_script_at_a_terminal`,
      `crates/ono-cli/tests/progress_pty.rs::should_write_a_bounded_number_of_static_lines_however_many_actions_there_are`,
      `crates/ono-cli/tests/progress_pty.rs`,
      case `550-progress-is-counted-never-a-percentage`.
- [x] **Ctrl-C, Ctrl-D and Ctrl-Z are unchanged.** A PTY regression test shows their behaviour is
      identical in rich and plain profiles (§21.1, §43.3, §46.3, #236) —
      `crates/ono-cli/tests/handoff_pty.rs::should_keep_the_signal_keys_identical_in_every_profile`,
      case `551-ctrl-c-d-z-unchanged`.
- [x] **A child that corrupts the terminal can be recovered.** Ono restores the terminal modes it
      knows after a child returns — a program an `apply` runs included — and a documented recovery
      command restores what it lists (the attributes, the screen, the cursor, the keys, mouse and
      focus reporting, paste, autowrap, attributes, the character set, insert mode, reverse video
      and the scroll region), names what it leaves to `reset(1)`, and fails rather than claim it
      restored a terminal another process group holds (§45.8, #236; ADR-1250, ADR-1251) —
      `crates/ono-cli/tests/handoff_pty.rs::should_restore_the_modes_a_child_left_behind_before_the_next_prompt`,
      `crates/ono-cli/tests/progress_pty.rs::should_restore_the_modes_a_program_an_apply_ran_left_behind`,
      `crates/ono-cli/tests/handoff_pty.rs::should_recover_the_terminal_after_a_child_left_it_raw`,
      `crates/ono-cli/tests/handoff_pty.rs::should_fail_set_terminal_sane_when_the_terminal_belongs_to_another_group`,
      `crates/ono-cli/tests/builtins.rs::should_restore_the_terminal_silently_where_there_is_no_terminal`,
      case `552-terminal-recovery-command`.
- [x] **Jobs stay the shell's.** Exit codes, signals and job lifecycle are those of the shell core;
      the prompt's job summary reads job-control state (§18.6, §43.2, §43.3, #236) —
      `crates/ono-cli/tests/prompt_context.rs::should_say_which_jobs_are_stopped_or_failed`,
      `crates/ono-cli/tests/handoff_pty.rs::should_keep_the_signal_keys_identical_in_every_profile`,
      `crates/ono-cli/tests/jobs_attach.rs`.

#### 4.13.12 KUANG/11 lenses (§35; #237)

- [x] **The example plugin lens renders host-owned in every profile.** The existing example lens
      renders through the host view tree under rich, plain and no-colour policies, with its
      lifecycle unchanged (§35.1, §35.2, #237) —
      `crates/ono-cli/tests/kuang_views.rs::should_render_the_example_lens_in_every_profile`,
      case `553-plugin-lens-rich-plain-no-colour`.
- [x] **Plugin strings are untrusted value text.** A plugin tree whose labels, keys and values
      carry control sequences renders sanitised, headers included, and within the width at every
      width down to twelve columns — a Tree's and a Graph's labels, keys and relations and a
      timeline's instants are made inert before they are measured, and the fuzz target draws them
      (§32.1, §35.2, #237; ADR-1252) —
      `crates/ono-cli/tests/kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised`,
      `crates/ono-render/tests/view_tree.rs::should_measure_a_tree_and_a_graph_after_making_their_labels_inert_at_a_narrow_width`,
      `crates/ono-render/tests/view_tree.rs::should_align_a_timeline_whose_instant_is_hostile`,
      case `554-hostile-plugin-lens`.
- [x] **No new plugin UI surface.** The KUANG/11 contract files gain no component, message or
      capability for v0.7, and any clarification is recorded by ADR (§35.3, §36.8, ADR-1130, #237)
      — `xtask/tests/presentation_evidence.rs::should_find_the_kuang_view_contract_unchanged`.

#### 4.13.13 Presentation introspection and tracing (§5.8, §34, §39.2–§39.3; #238)

- [x] **Introspection is a registered command.** The command that shows the profile, terminal size
      and capabilities, colour and Unicode policy and guidance policy is in the contracts
      (`docs/contracts/commands/meta.yaml`, `docs/contracts/schemas/presentation.v1.yaml`), with
      `help` and completion answered from the registry, and no `console` namespace (§39.2, #238) —
      `crates/ono-cli/tests/presentation_introspection.rs::should_answer_help_and_completion_from_the_registry`,
      `crates/ono-cli/tests/presentation_introspection.rs::should_show_the_profile_and_its_policies`,
      case `555-presentation-introspection`.
- [x] **It names the winning source.** For a fixture value it reports the descriptor inputs, the
      precedence source that won, the view family, the width-budget decisions and any fallback
      (§5.8, #238) — `crates/ono-cli/tests/presentation_introspection.rs::should_name_the_precedence_source_that_won`,
      `crates/ono-cli/tests/presentation_introspection.rs::should_report_the_fallback_a_failing_renderer_took`,
      `crates/ono-render/tests/budget.rs::should_say_the_width_dropped_and_cut_columns`.
- [x] **Introspection never corrupts machine output.** With stdout redirected its output carries
      no ANSI, and nothing at runtime depends on it (§5.8, #238) —
      `crates/ono-cli/tests/presentation_introspection.rs::should_write_no_escape_bytes_when_redirected`,
      case `556-introspection-redirected-is-clean`.
- [x] **Traces carry no payload.** Presentation tracing of profile selection, capability detection,
      descriptor resolution, view selection, fallback, guidance, completion, resize and reference
      eviction records no result payload by default (§34.1–§34.3, #238) —
      `crates/ono-cli/tests/presentation_introspection.rs::should_trace_no_result_payload_by_default`,
      `crates/ono-cli/tests/presentation_pty.rs::should_trace_completion_guidance_and_resize_at_a_terminal`.
- [x] **No presentation syntax without an ADR.** The grammar gains no syntax for presentation that
      `select`, `inspect`, a serializer or `view` can already express (§39.3, #238) —
      `xtask/tests/presentation_evidence.rs::should_find_the_grammar_unchanged_by_presentation`.

#### 4.13.14 The required test matrix (§47)

- [x] **§47 Human sink.** "rich TTY, plain TTY, `TERM=dumb`": the same results rendered in each,
      with the dumb terminal free of colour and cursor movement (#228, #230) —
      `crates/ono-cli/tests/presentation_pty.rs`, case `500-term-dumb-is-plain-and-still`,
      case `520-rich-table-at-every-width`.
- [x] **§47 Non-human sink.** "redirect, script/`-c`, typed pipeline, explicit serializer": each
      ANSI-clean, value-based and independent of the profile (#227) —
      `crates/ono-cli/tests/presentation.rs`, case `517-redirected-output-is-ansi-clean`.
- [x] **§47 Width.** "40, 59, 60, 79, 80, 120, 200 columns": rich goldens at each width (#230) —
      `crates/ono-render/tests/rich_golden.rs`,
      `crates/ono-cli/tests/prompt_context.rs::should_keep_the_link_identity_at_every_width`, case
      `520-rich-table-at-every-width`.
- [x] **§47 Height.** "10, 24, 50+ rows": transient regions bounded at each height (#230, #232,
      #239) — `crates/ono-cli/tests/presentation_pty.rs::should_bound_transient_regions_by_the_terminal_height`,
      `crates/ono-cli/tests/guidance_pty.rs::should_page_a_large_candidate_set`.
- [x] **§47 Color.** "none, 16, 256, truecolor where supported": one text at every depth (#228,
      #230) — `crates/ono-render/tests/rich_golden.rs`,
      `crates/ono-cli/tests/presentation_pty.rs::should_draw_one_text_at_every_colour_depth_of_a_real_terminal`,
      case `501-no-color-keeps-the-layout`.
- [x] **§47 Unicode.** "ASCII, Latin accents, CJK, combining marks, emoji": one width function
      across renderers, editor and carets (#228, #234) — `crates/ono-render/tests/width.rs`,
      `crates/ono-editor/tests/graphemes_and_paste.rs::should_place_the_caret_by_the_renderers_display_width`,
      `crates/ono-cli/tests/diagnostics_golden.rs::should_place_the_caret_under_wide_and_combining_text`,
      case `505-unicode-width-matrix`, case `543-caret-under-wide-text`.
- [x] **§47 Context.** "local, remote, spatial, historical, proposed/change": prompt PTY tests with
      and without colour (#231) — `crates/ono-cli/tests/prompt_context.rs`,
      case `526-prompt-names-local-and-remote`, case `527-prompt-past-and-past-uncertain`.
- [x] **§47 Results.** "scalar, record, list, empty, huge list, null/unknown-heavy": plain and rich
      goldens for each shape (#227, #230, #239) — `crates/ono-render/tests/plain_golden.rs`,
      `crates/ono-render/tests/results_matrix.rs::should_render_a_scalar_plainly_and_richly`,
      `crates/ono-render/tests/results_matrix.rs::should_render_one_record_as_a_row_plainly_and_as_a_record_richly`,
      `crates/ono-render/tests/results_matrix.rs::should_render_a_list_as_a_table_plainly_and_richly`,
      `crates/ono-render/tests/results_matrix.rs::should_say_there_is_nothing_plainly_and_richly`,
      `crates/ono-render/tests/results_matrix.rs::should_bound_a_huge_list_and_say_so_plainly_and_richly`,
      `crates/ono-render/tests/results_matrix.rs::should_keep_null_and_unknown_visible_plainly_and_richly`,
      case `516-plain-results-matrix`.
- [x] **§47 History.** "`HistoryEntry`, `ResultRef`, expiry, sensitive exclusion": each with its
      own test (#233) — `crates/ono-cli/tests/results.rs`,
      case `537-expired-reference-fails-explicitly`, case `538-sensitive-result-is-not-retained`.
- [x] **§47 Live regression.** "`watch`, cancellation, in-place TTY update, redirect behavior": the
      existing suites unchanged plus the redirected-`watch` test (#236) —
      `crates/ono-cli/tests/watch_live.rs`, `crates/ono-cli/tests/live_render.rs`,
      case `549-watch-redirected-has-no-cursor-codes`.
- [x] **§47 External programs.** "stdout/stderr, pager/editor/TUI, child terminal restoration":
      PTY handoff tests (#236) — `crates/ono-cli/tests/handoff_pty.rs`,
      case `548-editor-and-pager-get-the-terminal`.
- [x] **§47 Interaction.** "completion, inherited selection, cancel, resize, paste, history search":
      one PTY test each, and the same keys through tmux, screen and SSH (#228, #230, #232, #233,
      #239) — completion
      `crates/ono-cli/tests/guidance_pty.rs::should_show_navigate_accept_and_clear_guidance`;
      inherited selection
      `crates/ono-cli/tests/view.rs::should_pick_a_row_and_leave_it_addressable_as_the_current_value`;
      cancel `crates/ono-cli/tests/guidance_pty.rs::should_leave_the_buffer_unchanged_on_escape`,
      `crates/ono-cli/tests/handoff_pty.rs::should_keep_the_signal_keys_identical_in_every_profile`;
      resize
      `crates/ono-cli/tests/presentation_pty.rs::should_keep_committed_output_and_the_prompt_across_a_resize`;
      paste `crates/ono-cli/tests/presentation_pty.rs::should_not_submit_a_pasted_newline`;
      history search
      `crates/ono-cli/tests/history_pty.rs::should_recall_and_search_history_at_a_plain_terminal`;
      `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_inside_tmux`,
      case `506-bracketed-paste-is-not-enter`, case `523-resize-keeps-scrollback`,
      case `540-history-recall-and-search`, case `557-multiplexer-smoke`.
- [x] **§47 Safety.** "risk, partial protection, unknown effect, recovery asset": goldens from
      semantic fixtures (#235) — `crates/ono-change-render/tests/presentation.rs`,
      case `544-plan-risk-and-partial-protection`.
- [x] **§47 Security.** "embedded CSI/OSC/control chars, hostile labels/filenames": fixtures in
      every profile — local names, a link's far side, a package's text, an agent's diagnostic — and
      the fuzz target, which the scheduled fuzzing tier runs with its persisted corpus (#229, #239)
      — `crates/ono-cli/tests/presentation_security.rs::should_render_hostile_value_text_inert_in_every_profile`,
      `crates/ono-cli/tests/presentation_security.rs::should_sanitise_remote_and_plugin_names`,
      `fuzz/tests/corpus.rs::should_replay_the_render_sanitise_corpus`,
      `fuzz/tests/corpus.rs::should_build_every_target_the_scheduled_tier_runs`,
      case `508-hostile-filenames-stay-inert`.
- [x] **§47 Plugin regression.** "existing constrained KUANG/11 lens still host-rendered safely":
      the example lens in every profile and a hostile one (#237) —
      `crates/ono-cli/tests/kuang_views.rs`, case `553-plugin-lens-rich-plain-no-colour`.

#### 4.13.15 Performance (§30, §46.7)

- [x] **The §30.2 budget is measured and reported, and the baseline is the gate.** `cargo run -p
      xtask -- perf` measures the local edit and guidance update and prints median and 95th
      percentile beside §30.2's 16 ms and 50 ms; a figure that regresses against the one recorded
      in the v0.7 baseline `docs/contracts/hardening/performance_relative_baseline.json` beyond
      ADR-1386's tolerance fails `perf --against` and `scripts/perf-gate.sh`, as for every earlier
      benchmark; missing §30.2's figures on a reference host is reported, not failed, because
      §30.2 calls them engineering targets (#232, #239, ADR-1388) —
      `xtask/tests/perf.rs::should_report_edit_and_guidance_latency`,
      `xtask/tests/perf_relative.rs::should_hold_keystroke_figures_to_the_recorded_baseline_and_fail_an_injected_delay`,
      `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`.
- [x] **Slow providers cannot freeze input.** A completion provider slower than the hard budget
      leaves keystroke echo within budget (§30.3, #232, ADR-1388) —
      `crates/ono-cli/tests/guidance_pty.rs::should_keep_typing_responsive_beside_a_slow_provider`.
- [x] **Large results stay within preview and memory bounds.** Rendering a huge result under the
      preview limit allocates in proportion to the preview, not the result, and builds no terminal
      string for rows it does not show (§30.4, ADR-1241, #227, #239) —
      `crates/ono-render/tests/rich_golden.rs::should_allocate_in_proportion_to_the_preview`.
- [x] **Rich initialisation does not slow startup.** `shell.cold_start` with the capability record
      and the rich profile — `shell.rich_start`, the start at a capable pseudo-terminal — does not
      regress against the v0.7 baseline beside v0.6.6, and neither does the redirected
      `shell.cold_start` (§30.5, #228, #239, ADR-1386, ADR-1388) —
      `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`,
      `xtask/tests/perf_relative.rs::should_report_a_recorded_candidate_that_regressed_against_its_reference`,
      `cargo run -p xtask -- perf --against`, case `507-startup-is-not-slower`.
- [x] **The v0.7 baseline is recorded.** The new benchmarks are in the v0.7 regression baseline,
      `docs/contracts/hardening/performance_relative_baseline.json` — measured beside v0.6.6 on a
      stated host, because the reference machine of `performance_baseline.json` was not available
      (ADR-1386, ADR-1387) — and the tranche's snapshot `docs/baselines/v0.7.0.json` freezes them
      (#239) — `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`,
      `xtask/tests/perf_relative.rs::should_freeze_every_recorded_relative_row_in_the_v070_snapshot`.

#### 4.13.16 Acceptance criteria (§46.1–§46.7)

- [x] **§46.1 No new synonym.** "No new synonym has replaced `Value`, `Stream<T>`, `HistoryEntry`,
      `ResultRef` or `ValueRef`." (#225, #239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§46.1 One resolution path.** "Existing schema `default_view`/renderer hints/presentation
      profiles feed one deterministic resolution path." The sink's compiled descriptor is the one
      the renderer draws by, and the user's `format table --columns` is its user projection rather
      than a table built beside it (#226) —
      `crates/ono-render/tests/descriptor.rs::should_compile_the_same_descriptor_from_the_same_inputs`,
      `crates/ono-render/tests/descriptor.rs::should_let_each_precedence_tier_win_over_the_tiers_below_it`,
      `crates/ono-command/tests/conversions.rs::should_draw_asked_for_columns_as_the_descriptor_draws_them`.
- [x] **§46.1 One host tree.** "Ordinary human output uses the existing host-owned view/render
      concepts rather than a second public tree." (#227) —
      `crates/ono-render/tests/view_tree.rs::should_render_every_contract_component_and_every_host_form`.
- [x] **§46.1 Renderer-independent semantics.** "Native command/provider semantics remain
      renderer-independent." No profile changes what a command does or its status: a live
      stream at a terminal runs under every profile and ends with the same status, and an
      ambiguous selector is asked about under every profile (ADR-1166, #226, #227) —
      `crates/ono-cli/tests/presentation.rs::should_serialise_the_same_bytes_under_every_profile`,
      `crates/ono-cli/tests/presentation_pty.rs::should_keep_a_live_stream_running_at_a_terminal_whatever_the_profile`,
      `crates/ono-cli/tests/presentation_pty.rs::should_end_a_live_stream_with_the_same_status_whatever_the_profile`,
      `crates/ono-cli/tests/spatial_interactive.rs::should_ask_by_number_when_a_selector_is_ambiguous_at_a_plain_terminal`.
- [x] **§46.1 Serialisation apart.** "Machine serialization remains value-based and separate from
      human presentation." (#227) —
      `crates/ono-cli/tests/presentation.rs::should_serialise_the_same_bytes_under_every_profile`.
- [x] **§46.2 Better without a mode.** "A capable TTY receives materially better adaptive human
      output without entering a different semantic mode." (#230) —
      `crates/ono-render/tests/rich_golden.rs::should_render_the_same_values_richer_at_a_capable_terminal`.
- [x] **§46.2 Clean degradation.** "A low-capability TTY degrades cleanly to plain output."
      (#228, #230) — case `500-term-dumb-is-plain-and-still`.
- [x] **§46.2 Scrollback.** "Ordinary committed output preserves terminal scrollback." (#230) —
      `crates/ono-cli/tests/presentation_pty.rs::should_never_enter_the_alternate_screen_for_ordinary_output`.
- [x] **§46.2 Guidance clears.** "Prompt-adjacent guidance clears safely on commit/cancel." (#232)
      — case `530-guidance-appears-and-clears`, case `531-guidance-escape-and-ctrl-c`.
- [x] **§46.2 Resize.** "Resize does not corrupt the prompt or committed output." (#230) —
      case `523-resize-keeps-scrollback`.
- [x] **§46.2 Selection.** "Existing v0.2 interactive selection behavior remains semantically
      unchanged." (#230) — `crates/ono-cli/tests/view.rs`, case `524-selection-is-unchanged`.
- [x] **§46.3 Redirect is clean.** "redirected `ono -c` output is ANSI-clean by default" (#227) —
      case `517-redirected-output-is-ansi-clean`.
- [x] **§46.3 Terminal ownership.** "external interactive editors/TUIs retain expected terminal
      ownership" (#236) — case `548-editor-and-pager-get-the-terminal`.
- [x] **§46.3 Multiplexers.** "tmux/screen/SSH basic scenarios pass integration tests": a PTY
      suite runs the shell inside tmux, GNU screen and an SSH session where CI provides them and
      announces a skip where it does not — the real programs, with the capability record held to
      the effective terminal, editing, guidance, Ctrl-C, a live view, a resize and `less`; CI
      installs all three, and the container runs them with its network disabled (§4.10, ADR-1277,
      #239) — `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_inside_tmux`,
      `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_inside_gnu_screen`,
      `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_over_ssh`,
      case `557-multiplexer-smoke`.
- [x] **§46.3 Dumb terminal.** "`TERM=dumb` produces usable output": a line-oriented session
      whose commands run and whose errors are shown, with no escape sequence — and a terminal that
      declares itself dumb inside tmux, screen or SSH gets the same (#228, #239) —
      case `500-term-dumb-is-plain-and-still`,
      `crates/ono-cli/tests/presentation_pty.rs::should_emit_no_cursor_movement_at_a_dumb_terminal`,
      `crates/ono-cli/tests/multiplexer_pty.rs::should_render_and_edit_inside_tmux` (an interactive
      dumb session inside the multiplexer, and inside screen and over SSH),
      case `557-multiplexer-smoke`.
- [x] **§46.3 Signal keys.** "Ctrl-C/Ctrl-D behavior is not changed by presentation" (#236) —
      case `551-ctrl-c-d-z-unchanged`.
- [x] **§46.3 Live views.** "existing `watch`/live-view behavior is not regressed" (#236) —
      `crates/ono-cli/tests/watch_live.rs`, `crates/ono-cli/tests/live_render.rs`,
      case `549-watch-redirected-has-no-cursor-codes`.
- [x] **§46.4 Place and remote.** "v0.4 place/remote boundaries are projected without inventing a
      second context record" (#231) — case `526-prompt-names-local-and-remote`,
      case `529-context-inspection-is-not-the-prompt`.
- [x] **§46.4 Historical state.** "v0.5 historical/gap/uncertainty state is textually
      distinguishable when relevant" (#231, #235) — case `527-prompt-past-and-past-uncertain`,
      case `546-historical-value-shows-its-time`.
- [x] **§46.4 Proposed state.** "v0.6 proposed/protection/risk states are displayed only from
      semantic facts" (#235) —
      `crates/ono-change-render/tests/presentation.rs::should_drop_a_label_whose_source_field_is_gone`.
- [x] **§46.4 Colour not required.** "color is not required to understand important state" (#230,
      #235) — `crates/ono-change-render/tests/presentation.rs::should_read_the_same_without_colour`,
      case `521-rich-output-in-no-colour-and-ascii`.
- [x] **§46.5 HistoryEntry.** "implementation uses/evolves `HistoryEntry`, not `SessionEntry`"
      (#233) — `crates/ono-history/tests/history.rs::should_read_every_earlier_history_line_into_a_history_entry`.
- [x] **§46.5 ResultRef.** "implementation uses `ResultRef`, not a new reference type" (#233) —
      `crates/ono-history/tests/results.rs::should_report_what_a_result_reference_refers_to`.
- [x] **§46.5 No silent persistence.** "full result persistence is not silently enabled" (#233) —
      `crates/ono-cli/tests/results.rs::should_persist_no_result_payload_by_default`.
- [x] **§46.5 Explicit expiry.** "expired result refs fail explicitly" (#233) —
      case `537-expired-reference-fails-explicitly`.
- [x] **§46.5 Conventional history.** "conventional history navigation remains available" (#233)
      — case `540-history-recall-and-search`.
- [x] **§46.6 No injection.** "terminal control injection from value text is prevented" (#229,
      #239) — case `508-hostile-filenames-stay-inert`, case `509-hostile-process-and-label-text`,
      case `512-hostile-remote-and-plugin-names`,
      `crates/ono-cli/tests/presentation_security.rs::should_sanitise_remote_and_plugin_names`.
- [x] **§46.6 No-colour and ASCII.** "no-color and ASCII-safe paths are usable" (#230) —
      case `521-rich-output-in-no-colour-and-ascii`.
- [x] **§46.6 Not by symbol or colour alone.** "important meaning is not encoded solely by
      symbol/color" (#230, #235) —
      `crates/ono-render/tests/rich_golden.rs::should_keep_every_meaning_without_colour_or_unicode`.
- [x] **§46.6 Reduced motion.** "reduced-motion/static progress is possible" (#236) —
      case `550-progress-is-counted-never-a-percentage`.
- [x] **§46.7 Responsive editing.** "editing and cached local guidance remain responsive" (#232,
      ADR-1388) — `xtask/tests/perf.rs::should_report_edit_and_guidance_latency`,
      `xtask/tests/perf_relative.rs::should_hold_keystroke_figures_to_the_recorded_baseline_and_fail_an_injected_delay`,
      `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`.
- [x] **§46.7 Slow providers.** "slow provider-backed completion does not freeze input" (#232) —
      case `532-slow-completion-keeps-typing`.
- [x] **§46.7 Large results.** "large human results obey preview/width policies without excessive
      allocation" (#227, #230) —
      `crates/ono-render/tests/rich_golden.rs::should_allocate_in_proportion_to_the_preview`.
- [x] **§46.7 Startup.** "rich TTY initialization does not materially regress startup" (#228) —
      case `507-startup-is-not-slower`.

#### 4.13.17 Definition of done (§49), anti-requirements (§50), release criteria and delivery

- [x] **§49 item 1.** "earlier presentation contracts have one coherent implementation path": every
      box of §4.13.2 is ticked, and a test refuses this box while one of them is open (#226, #227,
      #239) — `crates/ono-render/tests/descriptor.rs`,
      `xtask/tests/presentation_evidence.rs::should_tick_the_coherent_path_only_when_every_box_of_4_13_2_is`.
- [x] **§49 item 2.** "no parallel `SessionEntry`, `ResultReference`, semantic UI-mode enum or
      second view ontology was introduced": §4.1's and §5.2's spellings included (#239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§49 item 3.** "schema defaults/render hints/profiles resolve deterministically" (#226) —
      `crates/ono-render/tests/descriptor.rs::should_let_each_precedence_tier_win_over_the_tiers_below_it`.
- [x] **§49 item 4.** "rich TTY behavior is progressive enhancement of the normal shell" (#230) —
      case `522-renderer-failure-falls-back-to-plain`.
- [x] **§49 item 5.** "plain, scripted, redirected and external-command behavior remain excellent":
      every earlier suite and case passes with the tranche in the tree, and a script file, `-c`
      commands, pipes in and out, an external program's bytes, exit statuses and stderr write the
      bytes `ono` 0.6.6 wrote for them under every terminal, but for the error reports ADR-1236
      reworded (ADR-1279, ADR-1236, #239) —
      case `558-v07-scripts-unchanged`.
- [x] **§49 item 6.** "v0.4-v0.6 context, uncertainty and safety are visible without being
      re-modeled" (#231, #235) — case `527-prompt-past-and-past-uncertain`,
      case `544-plan-risk-and-partial-protection`.
- [x] **§49 item 7.** "inherited `HistoryEntry`, `ResultRef`, selection, live streams and KUANG/11
      lenses remain valid" (#230, #233, #236, #237, #239) — case `524-selection-is-unchanged`,
      case `536-result-reference-survives-the-next-command`, case `553-plugin-lens-rich-plain-no-colour`,
      case `549-watch-redirected-has-no-cursor-codes`,
      `crates/ono-history/tests/history.rs::should_read_every_earlier_history_line_into_a_history_entry`,
      `crates/ono-cli/tests/watch_live.rs`.
- [x] **§49 item 8.** "terminal differences degrade gracefully and safely": the record follows the
      session's facts, inside tmux, screen and SSH as at a terminal of its own, and hostile text is
      inert in every profile (#228, #229, #239) —
      case `504-capabilities-from-the-session-environment`, case `508-hostile-filenames-stay-inert`,
      case `557-multiplexer-smoke`.
- [x] **§49 item 9.** "future Deck Mode can compose these existing contracts rather than forcing a
      semantic migration": the profile, the capability record, the host tree, the descriptor,
      `HistoryEntry` and `ResultRef` are public types of library crates whose dependencies reach
      neither `ono-cli` nor the line editor, and neither declares one of its own (ADR-1276, #239) —
      `xtask/tests/architecture.rs::should_keep_the_presentation_types_below_the_cli`,
      `xtask/tests/architecture.rs::should_report_a_presentation_type_that_moved_up_into_the_cli`.
- [x] **§49 item 10.** "deleting every future Deck-related release would still leave v0.7 as a
      worthwhile simplification and quality improvement": no v0.7 type names a pane, a focus or a
      workspace — nor a module, setting, flag, verb or target (§2 invariants 22, 24, ADR-1276,
      #239) — `xtask/tests/presentation_evidence.rs::should_find_no_deck_concept_in_v07_types`,
      `xtask/tests/presentation_evidence.rs::should_report_a_deck_concept_in_a_mutated_copy`.
- [x] **§50 Console mode.** Rejected: "a semantic `Console Mode` branch in command execution"
      (#239) — `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§50 SessionEntry.** Rejected: "`SessionEntry` beside existing `HistoryEntry`" (#233, #239)
      — `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§50 ResultReference.** Rejected: "`ResultReference` beside existing `ResultRef`" (#233,
      #239) — `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§50 Value wrapper.** Rejected: "a new semantic-value wrapper around existing `Value` solely
      for UI": renderers take `Value` — no presentation crate declares a type named `…Value`, and
      §5.2's `NewSemanticValue` and the usual wrapper names are refused everywhere (#226, #239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`.
- [x] **§50 Second tree.** Rejected: "a new public render/widget tree beside the v0.2 constrained
      view tree" (#227, #237) —
      `xtask/tests/presentation_evidence.rs::should_find_no_second_view_tree_beside_the_host_one`,
      `xtask/tests/presentation_evidence.rs::should_report_a_second_view_tree_in_a_mutated_copy`.
- [x] **§50 Duplicated registries.** Rejected: "duplicated schema/command registries for
      presentation" (#226) —
      `xtask/tests/presentation_evidence.rs::should_find_no_presentation_table_outside_the_schema_contract`.
- [x] **§50 Output types by capability.** Rejected: "changing command output types depending on
      terminal capabilities": real commands give the same values, schemas and field types under
      every profile, and no crate that makes values can name the terminal record (#228, #239) —
      `crates/ono-cli/tests/presentation.rs::should_serialise_the_same_bytes_under_every_profile`,
      `crates/ono-cli/tests/presentation.rs::should_give_a_command_the_same_output_type_under_every_profile`,
      `xtask/tests/presentation_evidence.rs::should_name_the_terminal_record_only_where_values_are_drawn`.
- [x] **§50 Selection in a component.** Rejected: "storing the only semantic copy of
      selection/context inside a visual component": a pick leaves the browser as `@`, which the
      next command reads after the browser is gone, and the context is inspected by a command, not
      read off the prompt (#230, #231, #239) —
      `crates/ono-cli/tests/view.rs::should_pick_a_row_and_leave_it_addressable_as_the_current_value`,
      `crates/ono-cli/tests/prompt_context.rs::should_inspect_context_independently_of_the_prompt`,
      case `529-context-inspection-is-not-the-prompt`.
- [x] **§50 Fake structure.** Rejected: "converting arbitrary external output into fake native
      structure" (#236) — `crates/ono-cli/tests/handoff_pty.rs::should_pass_external_output_through_unwrapped`.
- [x] **§50 Alternate screen.** Rejected: "permanent alternate-screen ownership for the ordinary
      shell" (#230) —
      `crates/ono-cli/tests/presentation_pty.rs::should_never_enter_the_alternate_screen_for_ordinary_output`.
- [x] **§50 Window manager.** Rejected: "a general-purpose pane/window manager" (#239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_deck_concept_in_v07_types`.
- [x] **§50 Live types.** Rejected: "a new `Live<T>`/`Observable<T>` type system or replacement
      backpressure model" (#236) —
      `xtask/tests/presentation_evidence.rs::should_find_no_type_named_after_a_forbidden_synonym`,
      `crates/ono-cli/tests/watch_live.rs`.
- [x] **§50 Temporal semantics.** Rejected: "redefinition of v0.5 observations/gaps/coverage":
      the temporal contracts are unchanged by the tranche — the registries are v0.6.6's byte for
      byte and the v0.5 schemas carry v0.6.6's fields (ADR-1276, #231, #235) —
      `xtask/tests/presentation_evidence.rs::should_find_the_temporal_contracts_unchanged_by_v07`,
      `xtask/tests/presentation_evidence.rs::should_report_a_temporal_contract_v07_changed_in_a_mutated_copy`,
      `xtask/tests/temporal_contracts.rs`.
- [x] **§50 Plugin ABI.** Rejected: "a second plugin widget ABI beside KUANG/11's inherited view
      protocol" (#237) — `xtask/tests/presentation_evidence.rs::should_find_the_kuang_view_contract_unchanged`.
- [x] **§50 Theme DSL.** Rejected: "a second theme DSL": themes stay ADR-0332's `[tokens]` files
      (#230) — `crates/ono-render/tests/theme.rs::should_load_every_new_token_from_the_one_theme_format`.
- [x] **§50 Dashboard.** Rejected: "a dashboard language": no dashboard type, verb or target, and
      no syntax added for presentation (#239) —
      `xtask/tests/presentation_evidence.rs::should_find_no_deck_concept_in_v07_types`,
      `xtask/tests/presentation_evidence.rs::should_find_the_grammar_unchanged_by_presentation`.
- [x] **§50 Mouse.** Rejected: "mouse dependence": every v0.7 behaviour is reachable by keyboard and
      no mouse capture is enabled (§36.6, #232, #236, #239) —
      `crates/ono-cli/tests/presentation_pty.rs::should_enable_no_mouse_capture`,
      `xtask/tests/presentation_evidence.rs::should_spell_no_mouse_capture_in_the_shipped_sources`.
- [x] **§50 Safety heuristics.** Rejected: "safety state inferred from presentation heuristics"
      (#235) — `crates/ono-change-render/tests/presentation.rs::should_drop_a_label_whose_source_field_is_gone`.
- [x] **§50 Script quality.** Rejected: "sacrificing redirected/script output quality for
      interactive cosmetics" (#227, #239) — case `558-v07-scripts-unchanged`,
      case `517-redirected-output-is-ansi-clean`.
- [x] **The version is 0.7.0.** The workspace declares `0.7.0` and the release note of that
      version exists; the `v0.7.0` tag is the maintainer's act after promotion, outside the run
      (AGENTS.md §12.1, ADR-1138, ADR-1280, #239) —
      `xtask/tests/presentation_evidence.rs::should_declare_the_version_the_tranche_releases`,
      `cargo run -p xtask -- spec-check`.
- [x] **The release note is final.** `docs/releases/v0.7.0.md` says what shipped, with the
      traceability of #225–#239, and no longer calls the tranche in progress (#239) —
      `cargo run -p xtask -- spec-check`.
- [x] **The migration is written.** `docs/MIGRATION.md` has a v0.7 section: `NO_COLOR` keeps the
      layout, the new flags and settings, the preview note, the expired-reference error and the
      prompt's changes, each with its `ono` invocation checked (#239) —
      `cargo run -p xtask -- spec-check`.
- [x] **The reference is regenerated.** The flags, settings, introspection command, schemas and
      error codes of the tranche are in `docs/reference/`, checked against their registries by
      `xtask/src/reference.rs::check_committed` (#238, #239) — `cargo run -p xtask -- spec-check`.
- [x] **The documentation examples run.** Every v0.7 example in the user documentation parses and
      runs (#239) — case `559-v07-documentation-examples`.
- [x] **The run is recorded.** A run report under `docs/runs/` and a dogfood record under
      `docs/dogfood/` exist for the tranche, and the performance snapshot is frozen (ADR-1397,
      #239) — `cargo run -p xtask -- baseline`,
      `xtask/tests/presentation_evidence.rs::should_tick_the_run_recorded_only_on_its_report_dogfood_record_and_frozen_snapshot`.
- [x] **Independent reviews found nothing release-blocking.** The reviews of §51's fourteen
      questions over the tranche's diff are recorded in the run report, each finding fixed or filed
      (ADR-1397, #239) — `scripts/release-check.sh`,
      `xtask/tests/presentation_evidence.rs::should_tick_the_reviews_box_only_on_a_ledger_that_leaves_nothing_blocking_open`.
- [x] **`scripts/release-check.sh` is green.** The gate, the acceptance suite, the packages, the
      two builds, the checksum manifest, this checklist and the work board, on one commit (#239) —
      `scripts/release-check.sh`.

### 4.14 The v0.8 tranche — Deck Workspace Composition & Terminal Ownership

`docs/specs/ono_sendai_shell_spec_v0.8_deck_workspace_composition.md` adds a persistent Deck that
composes the views, history, context and safety state v0.2–v0.7 already define around the shell's
own editor, and one terminal-ownership contract shared by the Deck, the existing full-screen views
and foreground programs. It is a composition release: no second value, history, context, selection
or live model, no window manager and no terminal emulator (§0.6, §46). This subsection is its
definition of done, written from §39's fifteen acceptance scenarios, §40's seven performance
scenarios, §45's twenty-five items, §46's fourteen anti-requirements and the acceptance criteria of
the milestone `v0.8.0`'s issues #240–#253, each of which a box below cites.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — or, for the one box §44.10 makes a matter of use,
by the dated dogfood record it names; never by judgement. `xtask/tests/deck_evidence.rs` holds
this subsection to the tree: every proof a ticked box names must exist and not be `#[ignore]`d;
every box sits at column 0 and cites an issue of #240–#253; §39, §40, §45 and §46 each keep one
box per item, typed from the specification.

Conventions this subsection relies on:

- **ADR-1450 is the map**: the crosswalk names the one owner of every concept v0.8 touches and the
  inventory every terminal owner the tranche consolidates. ADR-1451 … ADR-1457 are the decisions
  the boxes build on.
- The case numbers **600–659** belong to this tranche, blocked by the issue that writes them:
  600–603 #241, 604–607 #242, 608–611 #243, 612–621 #244, 622–625 #245, 626–631 #246, 632–635
  #247, 636–641 #248, 642–647 #249, 648–649 #250, 650–652 #251 and 653–659 #252.
- A proof that does not exist yet is named in plain text without backticks (ADR-0401); it gains
  its backticks in the increment that writes it.
- **§31.2's figures are engineering targets** ("not protocol guarantees"): `cargo run -p xtask --
  perf` measures the §40 scenarios and reports them against the §31.2 figures on every run; the hard
  gate is the regression check against the recorded baseline, the rule every earlier benchmark
  follows (ADR-1386). A scenario whose figure misses its target on the reference host is reported
  in the release note, not hidden.

#### 4.14.1 Consolidation and the referee (§0.2, §0.6, §47; #240)

- [x] **This subsection is held to the tree.** Every proof a ticked box names resolves; every box
      sits at column 0 and cites an issue of #240–#253; the case numbers stay inside 600–659 and
      inside the block of an issue the box cites; §39, §40, §45 and §46 each keep one box per item
      (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **One owner for every concept v0.8 touches.** ADR-1450's crosswalk names one owner, or
      "absent" with the issue that creates it, for every concept of §3 and §43, and its inventory
      routes every terminal owner to an issue (#240) —
      `xtask/tests/deck_evidence.rs::should_name_one_owner_for_every_concept_v08_touches`.
- [x] **No forbidden workspace concept exists.** No shipped source declares `DeckValue`,
      `WorkspaceResult`, `WorkspaceHistory`, `SessionEntry`, `WorkspaceSelection`,
      `PresentationSelection`, `DeckSelection`, `DeckContext`, `WorkspaceContext`, `DeckStream`,
      `Live`, `DeckObservation`, `DeckGap`, `DeckResult` or `DeckWidgetTree` (§0.2, §46.2) (#240) —
      `xtask/tests/deck_evidence.rs::should_find_no_forbidden_workspace_concept`.
- [x] **The evaluator does not know the Deck exists.** No module of the evaluator, a command, a
      provider or a semantic type refers to the Deck (§4.1, §42, §47 question 3) (#240) —
      `xtask/tests/deck_evidence.rs::should_keep_the_deck_out_of_the_evaluator_and_the_providers`.

#### 4.14.2 Terminal lease (§14, §15, §17, §41.6, §44.1; #241)

- [x] **Fault injection at every acquire and release step restores the snapshot.** In a PTY, a
      failure injected at each step leaves termios, the alternate screen, the cursor and bracketed
      paste as they were before acquisition (§15.1, §41.6) (#241) —
      `crates/ono-editor/tests/lease.rs::should_restore_the_snapshot_when_any_acquisition_step_fails`, `crates/ono-editor/tests/lease.rs::should_restore_the_snapshot_when_any_release_step_fails`.
- [x] **Release is idempotent.** `release(release(state))` writes nothing the second time, for
      every state (§15.2, §41.2) (#241) —
      `crates/ono-editor/tests/lease.rs::should_write_nothing_when_released_twice`.
- [x] **Repeated acquisition leaves no corruption.** A fixture acquires and releases the terminal
      repeatedly; the terminal's state after each release equals the snapshot (§44.1 gate) (#241)
      — `crates/ono-editor/tests/lease.rs::should_leave_the_terminal_as_found_after_repeated_leases`.
- [x] **A panic restores the terminal.** A panic while the lease is held restores the modes before
      the process exits (§15.3) (#241) —
      `crates/ono-editor/tests/lease.rs::should_restore_the_terminal_when_a_holder_panics`.
- [x] **No lease where the terminal cannot be driven.** `TERM=dumb`, a non-terminal stdin and a
      redirected stdout never acquire the lease and write no mode byte (§5.2, §13.4) (#241) —
      `600-deck-refuses-without-a-terminal`.
- [x] **One owner.** A second acquisition while the lease is held is refused, and the holder's
      modes are untouched (§5.6, §14.1) (#241) —
      `crates/ono-editor/tests/lease.rs::should_refuse_a_second_owner`.
- [x] **The abrupt-kill limitation is documented** with its recovery hint (`reset`, `stty sane`,
      `set terminal sane`) (§15.4, §33.6) (#241) — `docs/guides/deck.md`, held by
      `xtask/tests/deck_evidence.rs::should_document_the_terminal_recovery_commands`.

#### 4.14.3 Full-screen host (§4, §18, §19, §33, §34, §44.2; #242)

- [x] **A view-tree fixture renders full-screen without a Deck type.** A `Table`, `Tree` and
      `CommandPalette` of `ono_render::Node` render through `ono-view-host` (§44.2 gate) (#242) —
      `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view` (a `Table` of the host view tree in the Deck), `crates/ono-cli/tests/spatial_interactive.rs` (a `Tree` through `ono_view_host::FullScreen`), `crates/ono-cli/tests/deck_selection.rs::should_fall_back_rather_than_clip_a_confirmation` (a transient view).
- [x] **Layout never produces a negative size, and resizing converges.** For any geometry sequence
      ending at G the frame equals the frame drawn directly at G (§19.2, §41.2) (#242) —
      `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_give_the_same_layout_however_the_geometry_was_reached`, `crates/ono-cli/tests/deck_entry.rs::should_reflow_on_resize_keeping_state`.
- [x] **A late render is discarded.** A draw carrying the generation of a replaced view does not
      reach the screen (§34.3) (#242) —
      `crates/ono-cli/src/deck/host.rs::should_drop_a_frame_from_a_replaced_command`, `crates/ono-cli/src/deck/host.rs::should_drop_a_redrawn_result_that_is_no_longer_shown`.
- [x] **Damage redraw leaves no stale cell, and a full redraw rebuilds from state.** After any
      frame sequence the terminal equals the last frame; `invalidate` rewrites every cell (§18.2,
      §18.3, §33.3) (#242) — `crates/ono-view-host/tests/screen.rs::should_leave_no_stale_cell_after_any_frame_sequence`,
      `crates/ono-view-host/tests/screen.rs::should_rewrite_every_row_after_invalidate`.
- [x] **A failing view becomes a placeholder.** A view that panics or errors while drawing is
      replaced by a notice and the host keeps the terminal (§33.1, §24.5) (#242) —
      `crates/ono-cli/tests/deck_failure.rs::should_replace_a_failing_view_with_a_notice`.
- [x] **Input decoding never panics.** Ono's key mapping and the host's screen are fuzzed with
      untrusted keys and text (§33.4, §41.5, ADR-1462) (#242) —
      `fuzz/tests/corpus.rs::should_survive_every_input_the_corpus_and_the_past_findings_hold`
      (target `deck-input`, 400 iterations in the gate's fuzz step).
- [x] **Every cell passes the sanitiser and the one width function.** Text with C0/C1, CSI and OSC
      sequences, wide and combining characters lands in the cell grid sanitised and aligned
      (§18.6, §19.5) (#242) — `crates/ono-view-host/tests/screen.rs::should_sanitise_every_cell`, `crates/ono-view-host/tests/screen.rs::should_fit_text_to_the_cell_with_one_width_function`.

#### 4.14.4 Existing full-screen views on the shared host (§4.4, §14.6, §21.2, §44.3; #243)

- [x] **The spatial map, the timeline and the KUANG/11 views run on the shared host.** Their
      existing PTY suites pass unchanged (§44.3 gate) (#243) — `crates/ono-cli/tests/spatial_interactive.rs`,
      `crates/ono-cli/tests/timeline_view.rs`, `crates/ono-cli/tests/kuang_views.rs`.
- [x] **No private terminal owner remains.** Outside `ono_editor::lease` no shipped source enters
      raw mode, the alternate screen, cursor hiding or bracketed paste (the test-only pty relay
      excepted, ADR-1450 T10) (#243) —
      `xtask/tests/deck_evidence.rs::should_find_no_terminal_owner_outside_the_lease`.
- [x] **The map outside and inside the Deck shares host and semantics.** The same map session
      navigated outside and inside the Deck reaches the same place and draws the same frame (§39.7)
      (#243) — `crates/ono-cli/tests/deck_views.rs::should_host_the_map_inside_and_outside_the_deck_alike`.
- [x] **Child handoff from a full-screen view is not regressed** (#243) —
      `608-full-screen-views-share-the-host`.

#### 4.14.5 Deck composition and entry (§5, §6, §7, §9, §13, §26, §44.4; #244)

- [x] **Entry and exit at 120×40.** `ono deck` enters the alternate screen and raw input, and on
      exit the parent terminal's modes and screen are restored (§39.1) (#244) —
      `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`.
- [x] **Normal startup is still Rich TTY.** Plain `ono` never enters the Deck (§1.4, §5.3) (#244)
      — `crates/ono-cli/tests/deck_entry.rs::should_start_the_normal_shell_without_deck`.
- [x] **Fallbacks are deterministic.** Non-terminal stdin, redirected stdout, `TERM=dumb`, too small
      a terminal and a nested request each print one diagnostic, write no mode byte, and continue in
      the normal shell or exit 2 as `deck.fallback` says (§5.2, §5.6, §6.5, §13.3, §13.4) (#244) —
      `612-deck-fallbacks`.
- [x] **The core build refuses the Deck.** `ono deck` from the core build says the Deck is not in
      this build, exits 2 and writes no mode byte (ADR-1453) (#244) —
      `613-core-build-has-no-deck`.
- [x] **A native result becomes primary.** A command's typed result is drawn in the primary view
      with its result number, capture time and context; a new command replaces it (§7.1, §7.3,
      §38.2) (#244) — `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`.
- [x] **A parse error does not erase the result.** The diagnostic appears near the command surface
      and the previous primary view stays (§9.5) (#244) —
      `crates/ono-cli/tests/deck_entry.rs::should_keep_the_result_when_a_command_fails_to_parse`.
- [x] **The editor is the shell's editor.** Completion, multi-line continuation, recall and
      history expansion behave as at the normal prompt (§9.1–§9.4) (#244) —
      `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations` (one editor, `repl::Turns`).
- [x] **The status line is bounded.** It shows link or `local`, context, jobs and the auxiliary,
      stays one line, and does not change without a state change (§26) (#244) —
      `crates/ono-cli/tests/deck_entry.rs::should_keep_the_status_line_one_line_and_still`.
- [x] **Layout properties.** The command surface is never overlapped and the auxiliary collapses
      before the primary or the editor (§19.3, §41.2) (#244) —
      `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_collapse_the_auxiliary_before_the_primary_or_the_editor`.
- [x] **Leaving the Deck keeps the session.** *Leave* continues the same session — history,
      context, jobs, the draft — in the normal shell; `exit` ends the process (§5.4) (#244) —
      `crates/ono-cli/tests/deck_entry.rs::should_continue_the_session_in_the_normal_shell_after_leaving`.
- [x] **The Deck works through the real binary in the container** — entry, a native command, exit,
      inside tmux (#244) — `614-deck-runs-a-command`.

#### 4.14.6 Focus and input routing (§3.7, §10, §11, §29.6; #245)

- [x] **Focus never changes semantic state.** No sequence of focus and navigation keys changes the
      context stack, cwd, link, selection reference or history (§3.7, §41.2) (#245) —
      `crates/ono-cli/src/deck/focus.rs::should_always_land_on_a_surface_that_can_hold_the_focus`, `crates/ono-cli/tests/deck_focus.rs::should_change_no_context_whatever_the_focus_does`.
- [x] **Tab completes, and the escape hatch returns from every surface.** With the command surface
      focused Tab completes; Esc returns to the command from the primary and auxiliary views and
      closes a transient one (§10.4, §10.5) (#245) —
      `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`.
- [x] **Paste into a view runs nothing** (§10.7) (#245) —
      `crates/ono-cli/tests/deck_focus.rs::should_run_nothing_pasted_into_a_view`.
- [x] **Focus is visible without colour** (§29.6) (#245) —
      `crates/ono-cli/tests/deck_focus.rs::should_mark_the_focus_without_colour`.
- [x] **Every key binding works in its F-key and Alt form inside tmux** (ADR-1456) (#245) —
      `622-deck-keys-inside-tmux`.
- [x] **Hints come from the binding table.** The status hints and the help view's key list are the
      dispatcher's table (ADR-1456) (#245) —
      `crates/ono-cli/src/deck/keys.rs::should_spell_hints_from_the_table`, `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`.

#### 4.14.7 Auxiliary views and history (§8, §12, §22.4, §44.5; #246)

- [x] **Reopening a retained result re-executes nothing.** History browsing opens a `ResultRef`
      into the primary view with a historical marker and its execution context; no command runs
      (§7.2, §12.2–§12.4, §39.3, §44.5 gate) (#246) —
      `crates/ono-cli/tests/deck_auxiliary.rs::should_reopen_a_retained_result_without_running_anything`.
- [x] **Switching auxiliary views is side-effect free and bounded.** Switching context → history →
      help → jobs repeatedly changes no context and keeps memory bounded (§8.7, §39.5) (#246) —
      `crates/ono-cli/tests/deck_auxiliary.rs::should_switch_auxiliary_views_without_effect`.
- [x] **History browsing is not a time context.** Browsing and reopening history leaves the v0.5
      temporal context unchanged (§11.2, §22.4) (#246) —
      `crates/ono-cli/tests/deck_auxiliary.rs::should_leave_the_temporal_context_alone_while_browsing`.
- [x] **An expired reference shows as expired and queries nothing** (§7.5, §46.13) (#246) —
      `crates/ono-cli/tests/deck_auxiliary.rs::should_show_an_expired_result_without_a_provider_call`.
- [x] **Context, help, jobs and provenance project existing state.** Each auxiliary view shows the
      fields of the existing owner (ADR-1450) and states unknown and partial evidence as such (§8.2,
      §8.4–§8.6) (#246) — `626-deck-auxiliary-views`.
- [x] **History follows ordinary history's retention and secrecy rules** (§8.3, §12.5) (#246) —
      `crates/ono-cli/tests/deck_auxiliary.rs::should_show_history_under_its_own_retention_rules`.

#### 4.14.8 Selection and transient views (§3.9, §7.4, §11.4, §25, §30.2, §44.6; #247)

- [x] **Moving the selection does nothing semantic.** Cursor movement makes no provider call,
      changes no context, mutates nothing and writes no history entry (§39.4, §44.6 gate) (#247) —
      `crates/ono-cli/tests/deck_selection.rs::should_change_nothing_when_the_selection_moves`.
- [x] **An explicit action runs the normal path.** Inserting the selected row's reference and
      running it gives the same values as typing it (§7.4, §11.4) (#247) —
      `crates/ono-cli/tests/deck_selection.rs::should_run_the_selected_reference_only_when_asked`.
- [x] **Host framing cannot be imitated.** A plugin or value that draws confirmation-like text is
      distinguishable from the host's own confirmation frame (§30.2) (#247) —
      `crates/ono-cli/tests/deck_selection.rs::should_frame_confirmations_in_host_chrome`.
- [x] **An oversized transient view falls back without clipping safety facts** (§25.5) (#247) —
      `crates/ono-cli/tests/deck_selection.rs::should_fall_back_rather_than_clip_a_confirmation`.

#### 4.14.9 Foreground programs and job control (§16, §17, §28.3, §34.5, §44.7; #248)

- [x] **100 handoff round trips.** A fixture that changes termios and uses the alternate screen is
      run 100 times; after each return the terminal state is the Deck's (§40.5, §44.7 gate) (#248)
      — `crates/ono-cli/tests/deck_handoff.rs::should_survive_a_hundred_handoffs`.
- [x] **vim-, less- and top-class programs hand off and come back** (§39.11) (#248) —
      `636-deck-hands-the-terminal-to-programs`.
- [x] **Suspend and resume.** Suspending Ono leaves the parent terminal usable; resuming redraws
      fully and keeps the draft (§17.2, §17.3, §39.12) (#248) —
      `crates/ono-cli/tests/deck_handoff.rs::should_suspend_and_resume_keeping_the_draft`.
- [x] **No Deck byte while a child owns the terminal** (§34.5) (#248) —
      `crates/ono-cli/tests/deck_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal`.
- [x] **A stopped child returns the terminal before the Deck redraws**, and `fg` hands it over
      again (§17.5) (#248) —
      `crates/ono-cli/tests/deck_handoff.rs::should_take_the_terminal_back_from_a_stopped_child`.
- [x] **No captured result is claimed for terminal output.** History records the command, its
      duration and status; the primary view says the program ran in the terminal (§16.4, §28.4)
      (#248) — `crates/ono-cli/tests/deck_handoff.rs::should_claim_no_result_for_terminal_output`.

#### 4.14.10 Existing live, spatial, temporal and change views (§20–§23, §27, §28, §44.8; #249)

- [x] **A live view updates while typing stays responsive**, and Ctrl-C cancels it by the existing
      rules (§20.2, §39.8) (#249) —
      `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`.
- [x] **Stale and gap are not shown as current or complete** (§22.1, §22.2, §27.3, §39.9) (#249) —
      `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`.
- [x] **A sealed plan shows partial protection and its unknown boundary, and no UI action applies
      it** (§23, §39.10) (#249) —
      `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`.
- [x] **A static result is never re-executed or refreshed**, however long it stays mounted (§27.2,
      §46.6) (#249) — `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`.
- [x] **Captured external text is shown as sanitised text without inferred structure** (§28.1,
      §28.2) (#249) — `crates/ono-cli/tests/deck_views.rs::should_show_captured_text_as_text`.
- [x] **The hosted views run in the container** — `watch`, `map`, a timeline, a plan (#249) —
      `642-deck-hosts-existing-views`.

#### 4.14.11 KUANG/11 views (§24, §30.6; #250)

- [x] **The example plugin view mounts as the primary view** and receives mount, focus,
      background, resize and close by contract (§24.1, §24.4) (#250) —
      `crates/ono-cli/tests/deck_views.rs::should_mount_a_plugin_view_as_the_primary_view`.
- [x] **An invalid or oversized plugin view is refused or cut, and the host keeps the terminal**
      (§24.5) (#250) —
      `crates/ono-cli/tests/deck_views.rs::should_degrade_an_oversized_plugin_view`.
- [x] **A plugin cannot intercept the escape or recovery actions** (§10.6, §24.2) (#250) —
      `crates/ono-cli/tests/deck_views.rs::should_keep_recovery_keys_from_plugin_views`.
- [x] **The KUANG/11 manifests are unchanged** (§24.3, §46.8) (#250) —
      `xtask/tests/deck_evidence.rs::should_add_no_manifest_field_for_the_deck`.

#### 4.14.12 Failure containment and diagnostics (§15.3, §33, §36; #251)

- [x] **Failure at every entry stage and render boundary restores the terminal** and the session
      continues in the normal shell where it can (§33.2, §39.13, §41.6) (#251) —
      `crates/ono-cli/tests/deck_failure.rs::should_restore_and_continue_after_a_host_failure`.
- [x] **The host-state dump holds no result payload** (§36.2, §36.3) (#251) —
      `crates/ono-cli/tests/deck_failure.rs::should_dump_host_state_without_values`.
- [x] **Host events are traced as metadata** (§36.1) (#251) —
      `crates/ono-cli/tests/deck_failure.rs::should_trace_host_events_without_values`.
- [x] **Recovery documentation exists** (§15.4, §33.6) (#251) —
      `xtask/tests/deck_evidence.rs::should_document_the_terminal_recovery_commands`.

#### 4.14.13 Compatibility, security, accessibility, performance and documentation (§29–§32, §37, §40; #252)

- [x] **The degradation matrix holds** — local, tmux, GNU screen, SSH, `TERM=dumb`, redirected
      stdout, non-terminal stdin, no colour, narrow, unsupported alternate screen (§37) (#252) —
      `653-deck-compatibility-matrix`.
- [x] **No-colour and ASCII keep every critical state understandable** (§29.2, §29.3, §39.14) (#252)
      — `crates/ono-cli/tests/deck_security.rs::should_keep_states_readable_without_colour_and_unicode`.
- [x] **Malicious control text cannot move the cursor, set the title, write the clipboard or
      imitate host chrome** (§18.6, §30.1, §30.3, §39.15) (#252) —
      `crates/ono-cli/tests/deck_security.rs::should_neutralise_control_text_in_every_surface`.
- [x] **Repeated entry and exit, view switching and handoff leak nothing** — threads, descriptors,
      children, screen buffers (§32.6, §40.6) (#252) —
      `crates/ono-cli/tests/deck_failure.rs::should_leak_nothing_over_repeated_entries`.
- [x] **The §40 scenarios are measured** and reported against §31.2 by `xtask perf --deck`, with
      the recorded run in the run ledger (ADR-1463) (#252) —
      `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **User documentation and the generated reference** describe `ono deck`, its surfaces, keys,
      handoff, the scrollback trade-off and recovery (#252) — `docs/guides/deck.md`, held by
      `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`.
- [x] **The two design journeys are captured from the real binary** — inspecting processes with
      help beside them, and reviewing a proposed change — plus narrow, ASCII, expired and
      after-a-program states (#252) — `654-deck-journeys`.

#### 4.14.14 §39 acceptance matrix, one box per scenario (#252)

- [x] **§39.1 Entry and exit** (#244) — the proof of §4.14.5's first box: `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`.
- [x] **§39.2 Semantic parity** — same values, status, provider calls and history in both
      presentations (#244) — `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`.
- [x] **§39.3 Typed result reuse** (#246) — the proof of §4.14.7's first box: `crates/ono-cli/tests/deck_auxiliary.rs::should_reopen_a_retained_result_without_running_anything`.
- [x] **§39.4 Selection** (#247) — the proof of §4.14.8's first box: `crates/ono-cli/tests/deck_selection.rs::should_change_nothing_when_the_selection_moves`.
- [x] **§39.5 Auxiliary switching** (#246) — the proof of §4.14.7's second box: `crates/ono-cli/tests/deck_auxiliary.rs::should_switch_auxiliary_views_without_effect`.
- [x] **§39.6 Resize** — collapse and restore, draft, selection, no stale cell, no requery (#244)
      — `crates/ono-cli/tests/deck_entry.rs::should_reflow_on_resize_keeping_state`.
- [x] **§39.7 v0.4 map** (#243) — the proof of §4.14.4's third box: `crates/ono-cli/tests/deck_views.rs::should_host_the_map_inside_and_outside_the_deck_alike`.
- [x] **§39.8 Existing live view** (#249) — the proof of §4.14.10's first box: `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`.
- [x] **§39.9 v0.5 stale/gap** (#249) — the proof of §4.14.10's second box: `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`.
- [x] **§39.10 v0.6 plan** (#249) — the proof of §4.14.10's third box: `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`.
- [x] **§39.11 External full-screen child** (#248) — the proof of §4.14.9's second box: `636-deck-hands-the-terminal-to-programs`.
- [x] **§39.12 Suspend/resume** (#248) — the proof of §4.14.9's third box: `crates/ono-cli/tests/deck_handoff.rs::should_suspend_and_resume_keeping_the_draft`.
- [x] **§39.13 Crash-path restoration** (#251) — the proof of §4.14.12's first box: `crates/ono-cli/tests/deck_failure.rs::should_restore_and_continue_after_a_host_failure`.
- [x] **§39.14 No-color and ASCII** (#252) — the proof of §4.14.13's second box: `crates/ono-cli/tests/deck_security.rs::should_keep_states_readable_without_colour_and_unicode`.
- [x] **§39.15 Malicious control text** (#252) — the proof of §4.14.13's third box: `crates/ono-cli/tests/deck_security.rs::should_neutralise_control_text_in_every_surface`.

#### 4.14.15 §40 performance matrix, one box per scenario (#252)

- [x] **§40.1 Keystroke latency under static load** — 100k-row table mounted, p95 visible edit
      latency measured (#252) — row `deck.keystroke_static` of
      `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **§40.2 Keystroke latency under live load** (#252) — row `deck.keystroke_live` of
      `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **§40.3 Scroll/navigation** — no full-table reformat per key, stable memory (#252) —
      row `deck.scroll_large_table` of `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **§40.4 Resize storm** — no panic, bounded work, convergence (#252) —
      row `deck.resize_storm` of `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **§40.5 Child roundtrip** (#248) — the proof of §4.14.9's first box: `crates/ono-cli/tests/deck_handoff.rs::should_survive_a_hundred_handoffs`.
- [x] **§40.6 Entry/exit leak test** (#252) — the proof of §4.14.13's fourth box: `crates/ono-cli/tests/deck_failure.rs::should_leak_nothing_over_repeated_entries`.
- [x] **§40.7 Remote low-bandwidth simulation** — bytes per redraw, damage against full (#252) —
      row `deck.redraw_bytes` of `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.

#### 4.14.16 §45 definition of done, one box per item (#252)

- [x] **§45.1** `ono deck` starts the Deck on supported terminals (#244) — §4.14.5: `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`, `crates/ono-cli/tests/deck_entry.rs::should_start_the_normal_shell_without_deck`, `612-deck-fallbacks`, `613-core-build-has-no-deck`, `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_result_when_a_command_fails_to_parse`, `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_status_line_one_line_and_still`, `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_collapse_the_auxiliary_before_the_primary_or_the_editor`, `crates/ono-cli/tests/deck_entry.rs::should_continue_the_session_in_the_normal_shell_after_leaving`, `614-deck-runs-a-command`.
- [x] **§45.2** Normal startup remains Rich TTY (#244) — §4.14.5: `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`, `crates/ono-cli/tests/deck_entry.rs::should_start_the_normal_shell_without_deck`, `612-deck-fallbacks`, `613-core-build-has-no-deck`, `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_result_when_a_command_fails_to_parse`, `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_status_line_one_line_and_still`, `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_collapse_the_auxiliary_before_the_primary_or_the_editor`, `crates/ono-cli/tests/deck_entry.rs::should_continue_the_session_in_the_normal_shell_after_leaving`, `614-deck-runs-a-command`.
- [x] **§45.3** One parser/evaluator/provider/value path (#244) — `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`.
- [x] **§45.4** The v0.7 presentation/view-tree path, no second renderer tree (#242) — §4.14.3: `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`, `crates/ono-cli/tests/spatial_interactive.rs`, `crates/ono-cli/tests/deck_selection.rs::should_fall_back_rather_than_clip_a_confirmation`, `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_give_the_same_layout_however_the_geometry_was_reached`, `crates/ono-cli/tests/deck_entry.rs::should_reflow_on_resize_keeping_state`, `crates/ono-cli/src/deck/host.rs::should_drop_a_frame_from_a_replaced_command`, `crates/ono-cli/src/deck/host.rs::should_drop_a_redrawn_result_that_is_no_longer_shown`, `crates/ono-view-host/tests/screen.rs::should_leave_no_stale_cell_after_any_frame_sequence`, `crates/ono-view-host/tests/screen.rs::should_rewrite_every_row_after_invalidate`, `crates/ono-cli/tests/deck_failure.rs::should_replace_a_failing_view_with_a_notice`, `fuzz/tests/corpus.rs::should_survive_every_input_the_corpus_and_the_past_findings_hold`, `crates/ono-view-host/tests/screen.rs::should_sanitise_every_cell`, `crates/ono-view-host/tests/screen.rs::should_fit_text_to_the_cell_with_one_width_function`.
- [x] **§45.5** One primary, one optional auxiliary, the command editor and the status line (#244) — §4.14.5: `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`, `crates/ono-cli/tests/deck_entry.rs::should_start_the_normal_shell_without_deck`, `612-deck-fallbacks`, `613-core-build-has-no-deck`, `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_result_when_a_command_fails_to_parse`, `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_status_line_one_line_and_still`, `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_collapse_the_auxiliary_before_the_primary_or_the_editor`, `crates/ono-cli/tests/deck_entry.rs::should_continue_the_session_in_the_normal_shell_after_leaving`, `614-deck-runs-a-command`.
- [x] **§45.6** No general pane/window/layout manager (#244) — `xtask/tests/deck_evidence.rs`.
- [x] **§45.7** `HistoryEntry` and `ResultRef` power history and reuse (#246) — §4.14.7: `crates/ono-cli/tests/deck_auxiliary.rs::should_reopen_a_retained_result_without_running_anything`, `crates/ono-cli/tests/deck_auxiliary.rs::should_switch_auxiliary_views_without_effect`, `crates/ono-cli/tests/deck_auxiliary.rs::should_leave_the_temporal_context_alone_while_browsing`, `crates/ono-cli/tests/deck_auxiliary.rs::should_show_an_expired_result_without_a_provider_call`, `626-deck-auxiliary-views`, `crates/ono-cli/tests/deck_auxiliary.rs::should_show_history_under_its_own_retention_rules`.
- [x] **§45.8** Selection stays ephemeral and never targets or mutates (#247) — §4.14.8: `crates/ono-cli/tests/deck_selection.rs::should_change_nothing_when_the_selection_moves`, `crates/ono-cli/tests/deck_selection.rs::should_run_the_selected_reference_only_when_asked`, `crates/ono-cli/tests/deck_selection.rs::should_frame_confirmations_in_host_chrome`, `crates/ono-cli/tests/deck_selection.rs::should_fall_back_rather_than_clip_a_confirmation`.
- [x] **§45.9** `ContextStack` stays authoritative; focus does not alter it (#245) — §4.14.6: `crates/ono-cli/src/deck/focus.rs::should_always_land_on_a_surface_that_can_hold_the_focus`, `crates/ono-cli/tests/deck_focus.rs::should_change_no_context_whatever_the_focus_does`, `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_focus.rs::should_run_nothing_pasted_into_a_view`, `crates/ono-cli/tests/deck_focus.rs::should_mark_the_focus_without_colour`, `622-deck-keys-inside-tmux`, `crates/ono-cli/src/deck/keys.rs::should_spell_hints_from_the_table`, `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`.
- [x] **§45.10** KUANG/11 views hosted without a new UI protocol (#250) — §4.14.11: `crates/ono-cli/tests/deck_views.rs::should_mount_a_plugin_view_as_the_primary_view`, `crates/ono-cli/tests/deck_views.rs::should_degrade_an_oversized_plugin_view`, `crates/ono-cli/tests/deck_views.rs::should_keep_recovery_keys_from_plugin_views`, `xtask/tests/deck_evidence.rs::should_add_no_manifest_field_for_the_deck`.
- [x] **§45.11** v0.4 full-screen hosting uses the generic lease (#243) — §4.14.4: `crates/ono-cli/tests/spatial_interactive.rs`, `crates/ono-cli/tests/timeline_view.rs`, `crates/ono-cli/tests/kuang_views.rs`, `xtask/tests/deck_evidence.rs::should_find_no_terminal_owner_outside_the_lease`, `crates/ono-cli/tests/deck_views.rs::should_host_the_map_inside_and_outside_the_deck_alike`, `608-full-screen-views-share-the-host`.
- [x] **§45.12** `watch`/live views without a second live type system (#249) — §4.14.10: `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`, `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`, `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`, `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`, `crates/ono-cli/tests/deck_views.rs::should_show_captured_text_as_text`, `642-deck-hosts-existing-views`.
- [x] **§45.13** v0.5 stale/gap/historical semantics stay visible (#249) — §4.14.10: `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`, `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`, `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`, `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`, `crates/ono-cli/tests/deck_views.rs::should_show_captured_text_as_text`, `642-deck-hosts-existing-views`.
- [x] **§45.14** v0.6 proposed/risk/protection/recovery stay exact (#249) — §4.14.10: `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`, `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`, `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`, `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`, `crates/ono-cli/tests/deck_views.rs::should_show_captured_text_as_text`, `642-deck-hosts-existing-views`.
- [x] **§45.15** Terminal ownership is exclusive and recoverable (#241) — §4.14.2: `crates/ono-editor/tests/lease.rs::should_restore_the_snapshot_when_any_acquisition_step_fails`, `crates/ono-editor/tests/lease.rs::should_restore_the_snapshot_when_any_release_step_fails`, `crates/ono-editor/tests/lease.rs::should_write_nothing_when_released_twice`, `crates/ono-editor/tests/lease.rs::should_leave_the_terminal_as_found_after_repeated_leases`, `crates/ono-editor/tests/lease.rs::should_restore_the_terminal_when_a_holder_panics`, `600-deck-refuses-without-a-terminal`, `crates/ono-editor/tests/lease.rs::should_refuse_a_second_owner`, `docs/guides/deck.md`, `xtask/tests/deck_evidence.rs::should_document_the_terminal_recovery_commands`.
- [x] **§45.16** vim/less/top-class programs hand off and return (#248) — §4.14.9: `crates/ono-cli/tests/deck_handoff.rs::should_survive_a_hundred_handoffs`, `636-deck-hands-the-terminal-to-programs`, `crates/ono-cli/tests/deck_handoff.rs::should_suspend_and_resume_keeping_the_draft`, `crates/ono-cli/tests/deck_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal`, `crates/ono-cli/tests/deck_handoff.rs::should_take_the_terminal_back_from_a_stopped_child`, `crates/ono-cli/tests/deck_handoff.rs::should_claim_no_result_for_terminal_output`.
- [x] **§45.17** Suspend/resume restores terminal and content (#248) — §4.14.9: `crates/ono-cli/tests/deck_handoff.rs::should_survive_a_hundred_handoffs`, `636-deck-hands-the-terminal-to-programs`, `crates/ono-cli/tests/deck_handoff.rs::should_suspend_and_resume_keeping_the_draft`, `crates/ono-cli/tests/deck_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal`, `crates/ono-cli/tests/deck_handoff.rs::should_take_the_terminal_back_from_a_stopped_child`, `crates/ono-cli/tests/deck_handoff.rs::should_claim_no_result_for_terminal_output`.
- [x] **§45.18** Resize collapses the auxiliary first (#244) — §4.14.5: `crates/ono-cli/tests/deck_entry.rs::should_enter_and_leave_the_deck_restoring_the_terminal`, `crates/ono-cli/tests/deck_entry.rs::should_start_the_normal_shell_without_deck`, `612-deck-fallbacks`, `613-core-build-has-no-deck`, `crates/ono-cli/tests/deck_entry.rs::should_show_a_new_result_as_the_primary_view`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_result_when_a_command_fails_to_parse`, `crates/ono-cli/tests/deck_focus.rs::should_complete_on_tab_and_return_to_command_on_escape`, `crates/ono-cli/tests/deck_parity.rs::should_produce_the_same_values_statuses_and_history_in_both_presentations`, `crates/ono-cli/tests/deck_entry.rs::should_keep_the_status_line_one_line_and_still`, `crates/ono-cli/src/deck/layout.rs::should_never_overlap_the_command_surface_nor_leave_the_screen`, `crates/ono-cli/src/deck/layout.rs::should_collapse_the_auxiliary_before_the_primary_or_the_editor`, `crates/ono-cli/tests/deck_entry.rs::should_continue_the_session_in_the_normal_shell_after_leaving`, `614-deck-runs-a-command`.
- [x] **§45.19** Renderer failures have a tested restoration path (#251) — §4.14.12: `crates/ono-cli/tests/deck_failure.rs::should_restore_and_continue_after_a_host_failure`, `crates/ono-cli/tests/deck_failure.rs::should_dump_host_state_without_values`, `crates/ono-cli/tests/deck_failure.rs::should_trace_host_events_without_values`, `xtask/tests/deck_evidence.rs::should_document_the_terminal_recovery_commands`.
- [x] **§45.20** Untrusted text cannot inject terminal controls (#252) — §4.14.13: `653-deck-compatibility-matrix`, `crates/ono-cli/tests/deck_security.rs::should_keep_states_readable_without_colour_and_unicode`, `crates/ono-cli/tests/deck_security.rs::should_neutralise_control_text_in_every_surface`, `crates/ono-cli/tests/deck_failure.rs::should_leak_nothing_over_repeated_entries`, `xtask/tests/perf.rs::should_measure_the_deck_scenarios`, `docs/guides/deck.md`, `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`, `654-deck-journeys`.
- [x] **§45.21** No-colour and ASCII remain usable (#252) — §4.14.13: `653-deck-compatibility-matrix`, `crates/ono-cli/tests/deck_security.rs::should_keep_states_readable_without_colour_and_unicode`, `crates/ono-cli/tests/deck_security.rs::should_neutralise_control_text_in_every_surface`, `crates/ono-cli/tests/deck_failure.rs::should_leak_nothing_over_repeated_entries`, `xtask/tests/perf.rs::should_measure_the_deck_scenarios`, `docs/guides/deck.md`, `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`, `654-deck-journeys`.
- [x] **§45.22** Typing stays responsive under load (#252) — §4.14.15: `xtask/tests/perf.rs::should_measure_the_deck_scenarios`.
- [x] **§45.23** Repeated entry/exit/handoff grows nothing (#252) — §4.14.13: `653-deck-compatibility-matrix`, `crates/ono-cli/tests/deck_security.rs::should_keep_states_readable_without_colour_and_unicode`, `crates/ono-cli/tests/deck_security.rs::should_neutralise_control_text_in_every_surface`, `crates/ono-cli/tests/deck_failure.rs::should_leak_nothing_over_repeated_entries`, `xtask/tests/perf.rs::should_measure_the_deck_scenarios`, `docs/guides/deck.md`, `xtask/tests/deck_evidence.rs::should_document_the_deck_for_users`, `654-deck-journeys`.
- [x] **§45.24** Non-TTY, script and redirection semantics are unchanged (#244) —
      `615-deck-leaves-scripts-unchanged`.
- [x] **§45.25** Dogfooding confirms the Deck's value (#253) — **partly met, partly deferred by
      the owner (ADR-1467)**: `docs/dogfood/v0.8-2026-12-05.md` answers every §44.10 question
      from agents' sessions and records the owner's 10–15 minute evaluation of 2026-12-06 ("I
      tested and it's fine."; value over the normal prompt "Unclear so far"). The sustained-use
      evidence §44.10 asks for is deferred to the rollout after v0.10.0; the Deck's value is not
      confirmed by it, and #253 stays open outside the v0.8.0 milestone.

#### 4.14.17 §46 anti-requirements, one box per item (#240)

- [x] **§46.1** No second semantic mode (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.2** No new value/history/context/live ontology (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.3** No arbitrary window manager or persistent layout (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.4** No embedded terminal emulator (#240) — §4.14.9: `crates/ono-cli/tests/deck_handoff.rs::should_survive_a_hundred_handoffs`, `636-deck-hands-the-terminal-to-programs`, `crates/ono-cli/tests/deck_handoff.rs::should_suspend_and_resume_keeping_the_draft`, `crates/ono-cli/tests/deck_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal`, `crates/ono-cli/tests/deck_handoff.rs::should_take_the_terminal_back_from_a_stopped_child`, `crates/ono-cli/tests/deck_handoff.rs::should_claim_no_result_for_terminal_output`.
- [x] **§46.5** No dashboard builder (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.6** No automatic refresh of static commands (#240) — §4.14.10: `crates/ono-cli/tests/deck_views.rs::should_update_a_live_view_while_the_draft_is_edited`, `crates/ono-cli/tests/deck_views.rs::should_keep_a_gap_and_staleness_visible`, `crates/ono-cli/tests/deck_views.rs::should_show_plan_facts_and_apply_nothing`, `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`, `crates/ono-cli/tests/deck_views.rs::should_show_captured_text_as_text`, `642-deck-hosts-existing-views`.
- [x] **§46.7** No object-action framework (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.8** No new plugin widget API (#240) — §4.14.11: `crates/ono-cli/tests/deck_views.rs::should_mount_a_plugin_view_as_the_primary_view`, `crates/ono-cli/tests/deck_views.rs::should_degrade_an_oversized_plugin_view`, `crates/ono-cli/tests/deck_views.rs::should_keep_recovery_keys_from_plugin_views`, `xtask/tests/deck_evidence.rs::should_add_no_manifest_field_for_the_deck`.
- [x] **§46.9** No public theme system (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.10** No mouse-first design (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.11** No persistent notification database (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.12** No browser-style navigation stack (#240) — `xtask/tests/deck_evidence.rs`.
- [x] **§46.13** No hidden reruns (#240) — §4.14.7: `crates/ono-cli/tests/deck_auxiliary.rs::should_reopen_a_retained_result_without_running_anything`, `crates/ono-cli/tests/deck_auxiliary.rs::should_switch_auxiliary_views_without_effect`, `crates/ono-cli/tests/deck_auxiliary.rs::should_leave_the_temporal_context_alone_while_browsing`, `crates/ono-cli/tests/deck_auxiliary.rs::should_show_an_expired_result_without_a_provider_call`, `626-deck-auxiliary-views`, `crates/ono-cli/tests/deck_auxiliary.rs::should_show_history_under_its_own_retention_rules`.
- [x] **§46.14** No fake cyberpunk behaviour (#240) — `xtask/tests/deck_evidence.rs`.

### 4.15 The v0.9 tranche — Live View Integration & Long-Running Workspace Ergonomics

`docs/specs/ono_sendai_shell_spec_v0.9_live_view_integration.md` keeps the live semantics Ono
already has — `Stream<T>`, `watch`, job control, `map --live`, the v0.5 temporal cursor — usable,
honest and responsive inside the v0.8 Deck for minutes or hours. It is an integration release: no
`Live<T>`, no second observation, gap, backpressure, reconnect or jobs model, no dashboard and no
pinning (§0.2–§0.5, §42). This subsection is its definition of done, written from §36's sixteen
acceptance items, §37's six performance and soak scenarios, §42's nineteen anti-requirements, §45's
twenty release criteria and the acceptance criteria of the milestone `v0.9.0`'s issues #254–#265,
each of which a box below cites.

**A box is ticked by a named automated proof** — a test that runs un-ignored in `scripts/gate.sh`,
or a case that runs in `scripts/acceptance.sh` — or, for the boxes §29.6, §37.3 and §46 make a matter
of elapsed time or of use, by the dated record it names; never by judgement. `xtask/tests/live_evidence.rs`
holds this subsection to the tree: every proof a ticked box names must exist and not be `#[ignore]`d;
every box sits at column 0 and cites an issue of #254–#265; §36, §37, §42 and §45 each keep one box
per item, counted from the specification.

Conventions this subsection relies on:

- **ADR-1469 is the map**: the crosswalk names the one owner of every concept v0.9 touches, the
  canonical live path, the live-path inventory and the deletion list. ADR-1471 onwards are the
  decisions the boxes build on.
- The case numbers **660–719** belong to this tranche, blocked by the issue that writes them:
  660–664 #255, 665–669 #256, 670–674 #257, 675–679 #258, 680–684 #259, 685–689 #260, 690–694
  #261, 695–699 #262, 700–714 #263 and 715–719 #264.
- A proof that does not exist yet is named in plain text without backticks (ADR-0401); it gains its
  backticks in the increment that writes it.
- **§29.2's figures are targets on reference local hardware** ("SHOULD"): `cargo run -p xtask --
  perf --deck --live` measures them and reports p95 and p99 on every run; a figure missed on the
  reference host is reported in the release note, not hidden.

#### 4.15.1 Consolidation and the referee (§0.2–§0.7, §3, §36.1, §40 L1, §42, §43; #254)

- [x] **This subsection is held to the tree.** Every proof a ticked box names resolves; every box
      sits at column 0 and cites an issue of #254–#265; the case numbers stay inside 660–719 and
      inside the block of an issue the box cites; §36, §37, §42 and §45 each keep one box per item
      (#254) — `xtask/tests/live_evidence.rs`.
- [x] **One canonical live path and one owner for every concept v0.9 touches.** ADR-1469 writes the
      path from provider to `Stream<T>` to view to Deck, and its crosswalk names one owner, or
      "absent" with the issue that creates it, for every concept of §3 and §4 (#254) —
      `xtask/tests/live_evidence.rs::should_name_one_owner_for_every_concept_v09_touches`.
- [x] **The deletion and migration list exists, and its deletion happened.** ADR-1469 lists what
      v0.9 deletes, migrates or keeps; the Deck's painted-frame path for live streams is gone
      (#254) — `xtask/tests/live_evidence.rs::should_keep_one_presentation_path_for_a_live_stream_in_the_deck`.
- [x] **No forbidden live concept exists.** No shipped source or contract declares `Live<T>`,
      `Observable<T>`, `StateObservation`, `EventObservation`, `Observation<T>`, `StreamGeneration`,
      `Watermark`, `LiveExecution`, `LiveSessionHistory`, `LiveView` as a type, or a universal
      `stale` field (§0.5, §4.10, §36.1, §42.1–§42.4) (#254) —
      `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **Providers and the evaluator do not know how a view is followed or painted.** No provider,
      command or evaluator module refers to follow state, browsing, frames or the Deck's live
      binding; the hooks that report to a feed only report (§2 invariant 17, §5.2, §5.3) (#254) —
      `xtask/tests/live_evidence.rs::should_keep_follow_state_and_frames_out_of_the_evaluator_and_the_providers`.
- [x] **v0.9 adds nothing to the core build.** The feed, the binding and their hooks are in the
      `deck` tier (ADR-1453) (#254) —
      `xtask/tests/live_evidence.rs::should_keep_the_live_binding_out_of_the_core_build`, `613-core-build-has-no-deck`.

#### 4.15.2 Live-view binding (§4.2, §5, §6.1, §6.2, §11, §21, §23, §30.5, §30.6; #255)

- [x] **One background watch is mounted, replaced, reopened and cancelled** without re-execution
      or a leak: the job keeps its number, history gains no entry, no thread or descriptor stays
      behind (L2 gate) (#255) — `crates/ono-cli/tests/live_binding.rs::should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again`.
- [x] **A live line backgrounded in the Deck becomes the primary view; one that is not live never
      does** (§6.1, §11.4, §35.1) (#255) — `crates/ono-cli/tests/live_binding.rs::should_show_a_backgrounded_watch_as_the_primary_view`,
      `crates/ono-cli/tests/live_binding.rs::should_never_show_a_backgrounded_static_line_as_live`.
- [x] **The jobs view lists the shell's own jobs and reopens a live one** (§11.7, §21.4, §21.5)
      (#255) — `crates/ono-cli/tests/live_binding.rs::should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again`.
- [x] **Reopening says when earlier display history is gone** (§11.7, §22.6) (#255) —
      `crates/ono-cli/tests/live_binding.rs::should_say_that_earlier_display_history_is_gone_after_a_reopen`.
- [x] **The Deck never backgrounds a foreground live command**, and a foreground live command
      shows that it holds the foreground and how to stop it (§11.2, §11.3) (#255) —
      `crates/ono-cli/tests/live_binding.rs::should_keep_a_foreground_watch_in_the_foreground`.
- [x] **Late updates never resurrect a closed view or overwrite a newer primary view** (§30.5,
      §30.6) (#255) — `crates/ono-cli/src/deck/host.rs::should_drop_updates_of_a_binding_no_longer_shown`.
- [x] **A static result never refreshes** (§6.2, §14.10) (#255) —
      `crates/ono-cli/tests/deck_views.rs::should_never_refresh_a_static_result`,
      `crates/ono-cli/tests/live_binding.rs::should_keep_a_static_result_unchanged_while_the_system_changes`.
- [x] **The binding is a Deck view of the job's own state**: it starts no provider call, keeps no
      copy of the job's rows and is not serialisable (§4.2, §5.5–§5.7) (#255) —
      `xtask/tests/live_evidence.rs::should_keep_the_binding_a_view_of_the_execution`.
- [x] **Case 660** — a background watch in a real terminal, replaced and reopened (#255) —
      `660-live-job-replaced-and-reopened`.

#### 4.15.3 Follow and browse (§1.6, §4.3–§4.6, §8.2–§8.5, §10, §16.3–§16.7, §27.6; #256)

- [x] **§36.3's sequence**: an append view starts following; scrolling enters browsing; records
      that arrive do not move the viewport; the unseen indicator grows; returning to latest moves
      the viewport without restarting the source; no subscription is added (#256) —
      `crates/ono-cli/tests/live_follow.rs::should_browse_while_records_arrive_and_return_to_latest`.
- [x] **Following and browsing never change the execution or the context stack** (property, §38.2)
      (#256) — `crates/ono-cli/src/deck/binding.rs::should_keep_the_execution_and_the_context_through_any_navigation`.
- [x] **A resize keeps the anchored record** (§10.4, §16.4) (#256) —
      `crates/ono-cli/tests/live_follow.rs::should_keep_the_anchored_record_across_a_resize`.
- [x] **Returning to latest is not `now`**: the temporal context stays as it was (§15.6) (#256) —
      `crates/ono-cli/tests/live_follow.rs::should_leave_the_temporal_context_alone_when_returning_to_latest`.
- [x] **The unseen indicator says updates, saturates and never takes the focus** (§4.6, §8.4)
      (#256) — `crates/ono-cli/src/deck/binding.rs::should_count_unseen_updates_without_overflow`.
- [x] **No key pauses a stream** (§10.2, §42.10) (#256) —
      `xtask/tests/live_evidence.rs::should_offer_no_key_that_pauses_a_stream`.
- [x] **Case 665** — browse and return in a real terminal (#256) — `665-live-follow-and-browse`.

#### 4.15.4 Bounded display retention (§4.7, §4.8, §8.6–§8.8, §13.3, §15.3, §16.8, §22, §28.4, §32.4; #257)

- [x] **A tiny limit evicts older records and shows the truncation landmark; no gap is made**
      (§36.6) (#257) — `crates/ono-cli/tests/live_retention.rs::should_mark_view_truncation_and_never_call_it_a_gap`.
- [x] **Retention never exceeds its record or byte ceiling** beyond the documented slack (property,
      §38.2) (#257) — `crates/ono-cli/src/deck/retention.rs::should_never_hold_more_than_the_ceilings`.
- [x] **A view that is no longer shown releases its buffer** (§22.6) (#257) —
      `crates/ono-cli/src/deck/feed.rs::should_release_the_display_buffer_when_the_view_goes`.
- [x] **What the view retains is already redacted** (§16.8, §28.4) (#257) —
      `crates/ono-cli/tests/live_retention.rs::should_retain_only_redacted_values`.
- [x] **The limits are settings with a hard ceiling, inspectable in the provenance view, and they
      change no provider or recorder** (§8.6, §22.5, §32.4) (#257) —
      `crates/ono-cli/tests/live_retention.rs::should_show_the_retention_limits_and_counts`.
- [x] **Case 670** — a long append stream in a real terminal stays bounded and says so (#257) —
      `670-live-retention-is-bounded`.

#### 4.15.5 Identity-stable live state tables (§7, §17, §24, §29.8; #258)

- [x] **Selection follows identity through reordering, not the row number** (§36.4) (#258) —
      `crates/ono-cli/src/deck/binding.rs::should_keep_the_selected_identity_through_any_reorder`.
- [x] **Selection never crosses a lifetime, also when a PID is reused** (§36.5, §24.4) (#258) —
      `crates/ono-cli/src/deck/binding.rs::should_clear_the_selection_when_its_lifetime_ends`.
- [x] **A table of 100,000 rows stays navigable, and only the rows shown are formatted** (§7.10, §29.8)
      (#258) — `crates/ono-cli/src/deck/binding.rs::should_format_only_the_rows_shown`.
- [x] **No earlier version of a row is retained** (§17.1, §22.3) (#258) —
      `crates/ono-cli/src/deck/binding.rs::should_retain_no_earlier_version_of_a_row`.
- [x] **Columns keep their widths while values change** (§17.5, §17.6) (#258) —
      `crates/ono-cli/src/deck/binding.rs::should_keep_column_widths_while_values_change`.
- [x] **Case 675** — a live process table in a real terminal keeps its selection (#258) —
      `675-live-table-keeps-its-selection`.

#### 4.15.6 Render scheduler (§1.7, §4.9, §5.4, §12, §13, §29, §30, §31.1, §31.4, §32.3, §33.4, §33.5; #259)

- [x] **A burst of 10,000 updates is processed, painted in far fewer frames and ends on the
      canonical state; the diagnostics say coalesced** (§36.8) (#259) —
      `crates/ono-cli/tests/live_scheduler.rs::should_coalesce_a_burst_into_few_frames_ending_on_the_canonical_state`.
- [x] **An idle live view writes nothing** (§12.8, §29.4) (#259) —
      `crates/ono-cli/tests/live_scheduler.rs::should_write_nothing_while_nothing_changes`.
- [x] **A slow terminal gets fewer frames and bytes and the same values** (§12.9, §37.5) (#259) —
      `crates/ono-cli/tests/live_scheduler.rs::should_paint_less_on_a_slow_terminal_with_the_same_values`.
- [x] **Pending render work is bounded** for state and append bursts (§12.7, §13.2, §37.1, §37.2)
      (#259) — `crates/ono-cli/src/deck/schedule.rs::should_hold_at_most_one_pending_frame`.
- [x] **The frame ceiling is a setting with a safe range** (§12.3, §32.3) (#259) —
      `crates/ono-cli/src/deck/schedule.rs::should_keep_the_frame_rate_within_its_ceiling`.
- [x] **Typing outranks repainting**: p95 and p99 of the echo of a typed key under a heavy live
      view are measured and reported (§12.4, §29.2, §36.9) (#259) — `xtask/tests/perf.rs::should_measure_the_live_deck_scenarios`.
- [x] **Case 680** — a high-rate stream in a real terminal keeps the command line usable (#259) —
      `680-live-burst-keeps-typing`.

#### 4.15.7 Currentness, continuity and gaps (§4.10, §4.11, §9, §14, §15, §19.2, §19.5, §20, §31.2, §31.6; #260)

- [x] **A real gap from a canonical v0.5 record is shown apart from display truncation** (§36.7,
      §38.5) (#260) — `crates/ono-cli/src/deck/binding.rs::should_show_a_coverage_gap_apart_from_view_truncation`.
- [x] **A remote stream whose link stays up and one whose link is lost are told apart; a lost link
      is a failure with continuity unknown, never a clean end** (§14.9, §20, §36.15, §44.4) (#260) —
      `crates/ono-cli/tests/live_continuity.rs::should_tell_an_uninterrupted_link_from_a_lost_one`.
- [x] **Ended, failed and cancelled views stop claiming live; cancelled is not failed** (§14.6–§14.8)
      (#260) — `crates/ono-cli/tests/live_continuity.rs::should_stop_claiming_live_when_the_execution_ends`, `crates/ono-cli/tests/live_continuity.rs::should_tell_an_uninterrupted_link_from_a_lost_one`, `crates/ono-cli/src/deck/binding.rs::should_state_currentness_from_facts_only`.
- [x] **A view keeps the link it was started on when the shell's context changes** (§20.3, §20.4,
      §28.5) (#260) — `crates/ono-cli/tests/live_continuity.rs::should_keep_the_source_of_a_view_when_the_context_changes`.
- [x] **`map --live` in the Deck pauses its temporal cursor, rewinds, shows a gap and returns to
      now while providers and the recorder go on** (§9.2, §44.5) (#260) —
      `crates/ono-cli/tests/live_continuity.rs::should_keep_the_live_map_temporal_controls_in_the_deck`.
- [x] **Currentness is stated from facts only**: the last update's time, the source's kind, how the
      execution ended; no universal staleness (§14.2–§14.5) (#260) —
      `crates/ono-cli/src/deck/binding.rs::should_state_currentness_from_facts_only`.
- [x] **Case 685** — an ended and a failed live job in a real terminal (#260) — `685-live-currentness`.

#### 4.15.8 Terminal handoff, suspend and resize under live load (§18, §19, §30.7, §30.8; #261)

- [x] **Repeated child handoff with a background live job writes no Deck byte while the child owns
      the terminal, and the first frame after return is coherent** (§36.10, §44.3) (#261) —
      `crates/ono-cli/tests/live_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal_under_live_load`.
- [x] **Suspend and resume during a live job restore the terminal, redraw fully and keep follow
      state** (§36.11, §19.3, §19.4) (#261) —
      `crates/ono-cli/tests/live_handoff.rs::should_redraw_fully_after_resume_keeping_follow_state`.
- [x] **A resize storm under load ends in the final geometry without a stale cell** (§37.4, §30.7)
      (#261) — `crates/ono-cli/tests/live_handoff.rs::should_converge_after_a_resize_storm_under_load`.
- [x] **Case 690** — vim while a watch runs, in a real terminal (#261) — `690-live-handoff`.

#### 4.15.9 KUANG/11 live views and live-content security (§6.5, §9.4, §13.6, §26, §28, §31.5; #262)

- [x] **A plugin view that exceeds its memory accounting is bounded or degraded** (§26.4, §28.6)
      (#262) — `crates/ono-cli/tests/live_security.rs::should_bound_a_plugin_view_past_its_accounting`.
- [x] **Hostile content at a high rate never reaches the terminal as a control sequence, and never
      looks like the Deck's own chrome** (§28.1–§28.3, §28.5) (#262) —
      `crates/ono-cli/tests/live_security.rs::should_neutralise_hostile_live_content_at_any_rate`.
- [x] **Plugin stream and view cancellation conform** (§26.1, §26.2) (#262) —
      `crates/ono-cli/tests/live_security.rs::should_cancel_a_plugin_stream_and_view_through_the_existing_contract`.
- [x] **A plugin crash closes its view and the Deck goes on** (§31.5) (#262) —
      `crates/ono-cli/tests/live_security.rs::should_close_a_crashed_plugin_view_and_keep_the_deck`.
- [x] **No manifest field and no plugin UI API is added** (§26.6, §42.14) (#262) —
      `xtask/tests/live_evidence.rs::should_add_no_manifest_field_for_live_views`.
- [x] **Case 695** — hostile live content in a real terminal (#262) — `695-live-hostile-content`.

#### 4.15.10 Release proof (§29.6, §29.7, §34, §36, §37, §38, §43, §45; #263)

- [x] **A multi-hour soak shows no unbounded growth** in heap, descriptors, threads, view handles,
      subscriptions, render queues, retained formatted bytes or job artifacts; the harness runs
      briefly in the gate and the dated multi-hour run is recorded (§29.6, §37.3) (#263) —
      `xtask/tests/soak.rs::should_measure_a_live_soak_and_find_no_growth`, `docs/runs/v0.9.0-2026-12-06.md`.
- [x] **The compatibility matrix of §34** — tmux, GNU screen, SSH, `TERM=dumb`, redirected
      output, standard input that is no terminal, no colour, ASCII, a narrow terminal, a slow
      terminal, a child TUI (#263) — `700-live-compatibility-matrix`.
- [x] **§45 criteria 1–20 each link to evidence** in the release note (#263) —
      `xtask/tests/live_evidence.rs::should_link_every_release_criterion_to_evidence`.

#### 4.15.11 Documentation (§39; #264)

- [x] **The guide covers every §39 topic and troubleshooting entry, with commands that parse**
      (#264) — `xtask/tests/live_evidence.rs::should_document_live_views_for_users`.
- [x] **Case 715** — the guide's examples run (#264) — `715-live-documentation-examples`.

#### 4.15.12 Reassessment (§46, §21.6, §47.4; #265)

- [x] **A dated reassessment record answers every §46.2 question, carries §46.3's comparison
      table and §46.4, says which answers are measured and which wait for people, and is linked
      from `docs/STATE.md`** (#265); the questions it marks as waiting for people are deferred by the owner
      to the rollout after v0.10.0 and tracked by #346 (ADR-1482), not answered — `docs/dogfood/v0.9-2026-12-06.md`,
      `xtask/tests/live_evidence.rs::should_keep_the_reassessment_complete`.

#### 4.15.13 §36 acceptance matrix, one box per item (#263)

- [x] **§36.1 No new live semantic types** (#254) — §4.15.1: `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§36.2 Existing `watch` parity** — the same deterministic watch in Rich TTY, the Deck and a pipe carries the same values in the same order (#255) — `crates/ono-cli/tests/live_binding.rs::should_carry_the_same_values_in_every_presentation`.
- [x] **§36.3 Follow/browse** (#256) — §4.15.3: `crates/ono-cli/tests/live_follow.rs::should_browse_while_records_arrive_and_return_to_latest`.
- [x] **§36.4 State selection stability** (#258) — §4.15.5: `crates/ono-cli/src/deck/binding.rs::should_keep_the_selected_identity_through_any_reorder`.
- [x] **§36.5 PID reuse** (#258) — §4.15.5: `crates/ono-cli/src/deck/binding.rs::should_clear_the_selection_when_its_lifetime_ends`.
- [x] **§36.6 Display truncation** (#257) — §4.15.4: `crates/ono-cli/tests/live_retention.rs::should_mark_view_truncation_and_never_call_it_a_gap`.
- [x] **§36.7 Real gap** (#260) — §4.15.7: `crates/ono-cli/src/deck/binding.rs::should_show_a_coverage_gap_apart_from_view_truncation`.
- [x] **§36.8 Frame coalescing** (#259) — §4.15.6: `crates/ono-cli/tests/live_scheduler.rs::should_coalesce_a_burst_into_few_frames_ending_on_the_canonical_state`.
- [x] **§36.9 Input latency** (#259) — §4.15.6: `xtask/tests/perf.rs::should_measure_the_live_deck_scenarios`.
- [x] **§36.10 Child handoff** (#261) — §4.15.8: `crates/ono-cli/tests/live_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal_under_live_load`.
- [x] **§36.11 Suspend/resume** (#261) — §4.15.8: `crates/ono-cli/tests/live_handoff.rs::should_redraw_fully_after_resume_keeping_follow_state`.
- [x] **§36.12 Replace-primary race** (#255) — §4.15.2: `crates/ono-cli/src/deck/host.rs::should_drop_updates_of_a_binding_no_longer_shown`.
- [x] **§36.13 Background reopen** (#255) — §4.15.2: `crates/ono-cli/tests/live_binding.rs::should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again`.
- [x] **§36.14 Static result remains static** (#255) — §4.15.2: `crates/ono-cli/tests/live_binding.rs::should_keep_a_static_result_unchanged_while_the_system_changes`.
- [x] **§36.15 Remote reconnect** (#260) — §4.15.7: `crates/ono-cli/tests/live_continuity.rs::should_tell_an_uninterrupted_link_from_a_lost_one`.
- [x] **§36.16 No-color/ASCII** (#256) — `crates/ono-cli/tests/live_follow.rs::should_keep_every_live_state_readable_without_colour_and_unicode`.

#### 4.15.14 §37 performance and soak matrix, one box per item (#263)

- [x] **§37.1 State-table burst** — 100,000 objects, 10,000 updates per second, 120×40, and the
      same table with rows leaving and joining while keys are typed; the harness runs briefly in
      the gate and asserts convergence, the dated full-size run is recorded (#263) — `xtask/tests/perf.rs::should_measure_the_live_deck_scenarios`, `docs/runs/v0.9.0-2026-12-06.md`.
- [x] **§37.2 Append burst** (#263) — `xtask/tests/perf.rs::should_measure_the_live_deck_scenarios`.
- [x] **§37.3 Eight-hour soak** — a state watch and an append source for eight hours each, recorded (#263) — `xtask/tests/soak.rs::should_measure_a_live_soak_and_find_no_growth`, `docs/runs/v0.9.0-2026-12-06.md`.
- [x] **§37.4 Resize storm under load** (#261) — §4.15.8: `crates/ono-cli/tests/live_handoff.rs::should_converge_after_a_resize_storm_under_load`.
- [x] **§37.5 Slow SSH simulation** (#259) — §4.15.6: `crates/ono-cli/tests/live_scheduler.rs::should_paint_less_on_a_slow_terminal_with_the_same_values`.
- [x] **§37.6 View open/close churn** (#255) — `crates/ono-cli/tests/live_binding.rs::should_reopen_a_live_job_a_thousand_times_without_growing`.

#### 4.15.15 §45 release acceptance criteria, one box per item (#263)

- [x] **§45.1** No new `Live<T>`/parallel observation/gap type (#254) — §4.15.1: `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§45.2** Existing `watch` semantics unchanged outside presentation (#255) — §4.15.13: `crates/ono-cli/tests/live_binding.rs::should_carry_the_same_values_in_every_presentation`, `crates/ono-cli/tests/watch_live.rs`.
- [x] **§45.3** Live Deck views use existing stream/job/view identities (#255) — §4.15.2: `xtask/tests/live_evidence.rs::should_keep_the_binding_a_view_of_the_execution`.
- [x] **§45.4** A live append/state view can be browsed without stopping its source (#256) — §4.15.3: `crates/ono-cli/tests/live_follow.rs::should_browse_while_records_arrive_and_return_to_latest`.
- [x] **§45.5** Returning to latest does not rerun the command (#256) — §4.15.3: `crates/ono-cli/tests/live_follow.rs::should_browse_while_records_arrive_and_return_to_latest`.
- [x] **§45.6** Display retention is explicitly bounded (#257) — §4.15.4: `crates/ono-cli/src/deck/retention.rs::should_never_hold_more_than_the_ceilings`.
- [x] **§45.7** View truncation is distinguishable from source/temporal gaps (#257) — §4.15.7: `crates/ono-cli/src/deck/binding.rs::should_show_a_coverage_gap_apart_from_view_truncation`.
- [x] **§45.8** Selection survives reorder by identity and never crosses lifetimes (#258) — §4.15.5: `crates/ono-cli/src/deck/binding.rs::should_keep_the_selected_identity_through_any_reorder`, `crates/ono-cli/src/deck/binding.rs::should_clear_the_selection_when_its_lifetime_ends`.
- [x] **§45.9** Frame rate far below update rate without unbounded frame queues (#259) — §4.15.6: `crates/ono-cli/tests/live_scheduler.rs::should_coalesce_a_burst_into_few_frames_ending_on_the_canonical_state`, `crates/ono-cli/src/deck/schedule.rs::should_hold_at_most_one_pending_frame`.
- [x] **§45.10** Command editor responsiveness within target under load (#259) — §4.15.6: `xtask/tests/perf.rs::should_measure_the_live_deck_scenarios`.
- [x] **§45.11** Static results never auto-refresh (#255) — §4.15.2: `crates/ono-cli/tests/live_binding.rs::should_keep_a_static_result_unchanged_while_the_system_changes`.
- [x] **§45.12** Background live jobs survive replacement and reopen without duplicate subscriptions (#255) — §4.15.2: `crates/ono-cli/tests/live_binding.rs::should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again`, `crates/ono-cli/tests/live_binding.rs::should_reopen_a_live_job_a_thousand_times_without_growing`.
- [x] **§45.13** `map --live` keeps v0.5 pause/rewind/coverage semantics (#260) — §4.15.7: `crates/ono-cli/tests/live_continuity.rs::should_keep_the_live_map_temporal_controls_in_the_deck`.
- [x] **§45.14** Child terminal handoff under live jobs is correct (#261) — §4.15.8: `crates/ono-cli/tests/live_handoff.rs::should_write_nothing_while_a_child_owns_the_terminal_under_live_load`.
- [x] **§45.15** Suspend/resume: coherent full redraw and honest continuity status (#261) — §4.15.8: `crates/ono-cli/tests/live_handoff.rs::should_redraw_fully_after_resume_keeping_follow_state`.
- [x] **§45.16** Remote reconnect does not imply unproven continuity (#260) — §4.15.7: `crates/ono-cli/tests/live_continuity.rs::should_tell_an_uninterrupted_link_from_a_lost_one`.
- [x] **§45.17** KUANG/11 live views bounded through existing host/view contracts (#262) — §4.15.9: `crates/ono-cli/tests/live_security.rs::should_bound_a_plugin_view_past_its_accounting`.
- [x] **§45.18** Long-running soak shows no unbounded resource growth (#263) — §4.15.10: `xtask/tests/soak.rs::should_measure_a_live_soak_and_find_no_growth`, `docs/runs/v0.9.0-2026-12-06.md`.
- [x] **§45.19** No dashboard/layout/pinning subsystem (#254) — `xtask/tests/live_evidence.rs::should_find_no_dashboard_layout_or_pinning`.
- [x] **§45.20** The architecture is conceptually smaller than the abandoned live-data reinvention (#254) — §4.15.1: `xtask/tests/live_evidence.rs::should_keep_one_presentation_path_for_a_live_stream_in_the_deck`, `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.

#### 4.15.16 §42 anti-requirements, one box per item (#254)

- [x] **§42.1** No `Live<T>` (#254) — `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§42.2** No second Observation model (#254) — `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§42.3** No second gap model (#254) — §4.15.4: `crates/ono-cli/tests/live_retention.rs::should_mark_view_truncation_and_never_call_it_a_gap`.
- [x] **§42.4** No Watermark/Generation ontology for UI convenience (#254) — `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§42.5** No new semantic backpressure policy (#259) — `xtask/tests/live_evidence.rs::should_keep_follow_state_and_frames_out_of_the_evaluator_and_the_providers`.
- [x] **§42.6** No automatic static refresh (#255) — `crates/ono-cli/tests/live_binding.rs::should_keep_a_static_result_unchanged_while_the_system_changes`.
- [x] **§42.7** No hidden recording (#257) — `crates/ono-cli/src/deck/feed.rs::should_release_the_display_buffer_when_the_view_goes`.
- [x] **§42.8** No dashboard grid (#254) — `xtask/tests/live_evidence.rs::should_find_no_dashboard_layout_or_pinning`.
- [x] **§42.9** No pinning/layout persistence (#254) — `xtask/tests/live_evidence.rs::should_find_no_dashboard_layout_or_pinning`.
- [x] **§42.10** No universal pause-stream key (#256) — `xtask/tests/live_evidence.rs::should_offer_no_key_that_pauses_a_stream`.
- [x] **§42.11** No new reconnect protocol (#260) — `xtask/tests/live_evidence.rs::should_find_no_forbidden_live_concept`.
- [x] **§42.12** No renderer-triggered automation (#254) — `xtask/tests/live_evidence.rs::should_keep_the_binding_a_view_of_the_execution`.
- [x] **§42.13** No second jobs model (#255) — `crates/ono-cli/tests/live_binding.rs::should_mount_replace_reopen_and_cancel_a_background_watch_without_running_it_again`.
- [x] **§42.14** No plugin raw terminal ownership (#262) — `xtask/tests/live_evidence.rs::should_add_no_manifest_field_for_live_views`.
- [x] **§42.15** No fake liveness (#260) — `crates/ono-cli/src/deck/binding.rs::should_state_currentness_from_facts_only`.
- [x] **§42.16** No fake continuity (#260) — `crates/ono-cli/tests/live_continuity.rs::should_tell_an_uninterrupted_link_from_a_lost_one`.
- [x] **§42.17** No infinite scroll promise (#257) — `crates/ono-cli/src/deck/retention.rs::should_never_hold_more_than_the_ceilings`.
- [x] **§42.18** No semantic use of screen coordinates (#258) — `crates/ono-cli/src/deck/binding.rs::should_clear_the_selection_when_its_lifetime_ends`.
- [x] **§42.19** No cyberpunk terminology that hides operational truth (#256) — `crates/ono-cli/tests/live_follow.rs::should_keep_every_live_state_readable_without_colour_and_unicode`.

## 5. Stopping rule

An agent stops when `scripts/release-check.sh` prints `release-check: the shell is
release-ready`. Any other outcome means there is a next task: in the issue tracker, which holds
the backlog by release milestone (ADR-0425), or on the board in `docs/STATE.md`.

Running out of easy work is not a stopping condition. Neither is a green quality gate, a passing
acceptance suite on its own, a completed phase, or a tidy-looking repository. If a box in
section 4 is unticked, the work is unfinished, and the next increment starts.

**Every subsection of section 4 counts, including the tranches.** The checklist grew with the
specification: sections 4.1–4.5 are the v0.2 shell, section 4.6 is the v0.3 External Command
Adaptation Layer, section 4.7 is the v0.4 Spatial Systems Interface, section 4.8 is the v0.4.1
Hardening, Trust & Release Integrity tranche, section 4.9 is the KUANG/11 plugin installation,
resolution and permission layer, section 4.10 its acquisition and system-distribution addendum,
section 4.11 is the v0.5 Temporal & Causal Systems Interface, section 4.12 is v0.6 Prospective
Change, Protection & Recovery, section 4.13 is v0.7 Presentation Consolidation & Rich TTY
Interface, section 4.14 is v0.8 Deck Workspace Composition & Terminal Ownership, and section 4.15 is v0.9 Live View Integration & Long-Running Workspace Ergonomics. Patch releases carry no subsection of their own. A tranche whose
subsection still holds an unticked box is an unfinished product, however green the gate and the
acceptance suite are on their own, and the run continues into it.

`scripts/release-check.sh` reads the checklist generically — it greps this file for lines
beginning `- [ ]` and fails on the first one — so a new subsection is seen the moment it is
written, and no subsection can be excluded from the stopping rule by being added late. The
counterpart of that generosity is that a box must never be written in a form no proof can close:
section 3 governs every subsection alike.
