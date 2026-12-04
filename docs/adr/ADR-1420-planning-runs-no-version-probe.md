# ADR-1420: Planning runs no version probe; only a line about to run is probed

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §15.3; v0.3 §1.6, §1.22, §1.46, §1.59; ADR-0056, ADR-0939, ADR-0942
- Decided by: agent (autonomous)
- Supersedes: ADR-0056 point 8 ("`explain` may probe")

## Context

Planning a pipeline negotiates an output adapter for each external stage (spec v0.3 §1.6). An
adapter that supports some versions only learns the executable's version by running it with the
declared probe argv (§1.46). Planning is not only what the evaluator does before running a line:
`explain` plans (spec §15.3: it runs nothing), completion after `|` plans the stages before the
cursor to offer the fields an adapted program produces (§1.59), and a meta command plans its
subject. Adapters are matched by the executable's basename, so a file in the current directory
named like an adapted tool — `./git`, `vendor/bin/ps` — was run, as the user and with the user's
environment, when they pressed Tab or asked `explain` (#324). ADR-0056 item 8 assumed the probe is
"a different program than the subject"; it is the subject.

## Decision

- `ono_adapter::Registry::negotiate_without_running` answers what `negotiate` would, without
  running anything: a version an earlier run already probed for that executable identity is used;
  a version nobody probed is not checked, and a structured answer then carries the limit *"the
  version of <path> is checked when the command runs, against <range>: planning runs nothing"*.
  It is never assumed compatible or incompatible.
- `ono_command::PlanContext` gains `may_run_version_probes`. Only the evaluator sets it, for the
  line it is about to run, where probing is part of running it; `explain`, completion and the meta
  command leave it false. Execution negotiates as before (`eval/native/external.rs`, the remote
  agent), so a shadowed or out-of-range executable is still refused when the command runs (§1.46).

## Consequences

- `explain` and completion execute no program, whatever the line names. `explain` of an adapted
  command whose version nobody has probed shows "adapted by … with limits: … checked when the
  command runs"; after the command has run once, the cached version is used and the line is as
  before.
- Acceptance case 073 asserted the old behaviour — `explain` with a shadowing `lsblk` reporting
  "found undetected", which it could only know by running the shadow. The case now asserts the
  shadow is not run by `explain`, that `explain` says the version is checked at run time, and that
  running the command is refused by the adapter layer. The contract changed, so the case changed
  with it (AGENTS.md §7, §14).
- The probe that runs at execution still has no time bound (§1.46: "declared and bounded"); a
  probe that never exits hangs the command the user ran. Recorded in `docs/STATE.md` as found.
- Tests: `crates/ono-cli/tests/explain_runs_nothing.rs::should_run_nothing_a_local_program_named_like_an_adapted_tool_is_when_explaining_it`;
  `crates/ono-cli/tests/completion.rs::should_run_nothing_a_local_program_named_like_an_adapted_tool_is_when_completing_after_it` (PTY).

## Alternatives considered

- Probing only executables owned by root and writable by nobody else — the advisory's second
  direction. It still runs a program while the user only plans, and `explain`'s promise is that it
  runs nothing at all.
- Assuming compatibility while planning — would show an adapted plan the run may refuse, without
  saying so.

## Amendment (2026-12-04, Phase B review)

The Decision above names the remote agent among the places that negotiate "as before", because
they execute. One of its requests does not: inside a link frame `explain` sends the agent an
explain-only adapt request (spec v0.3 §1.54: the remote negotiates its own adapters), and the agent
answered it with `negotiate`, so the version probe ran on the agent's host for a line nobody ran.

- The agent answers an explain-only adapt request with `negotiate_without_running`; only a request
  that runs the command negotiates with probing. `explain` inside a link frame runs nothing on
  either host, and its answer carries the same "checked when the command runs" limit as a local one
  when no earlier run probed the executable.
- Test: `crates/ono-cli/tests/explain_runs_nothing.rs::should_run_nothing_a_program_named_like_an_adapted_tool_is_on_the_far_side_when_explaining_it_inside_a_link_frame`
  (local transport, whose agent runs on the test's host).
