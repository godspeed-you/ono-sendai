# ADR-1186: `apply` shows the counts it keeps as a transient progress line

- Status: accepted — amended by ADR-1313 (the progress line is one of six cursor writers, the only one on a second thread), ADR-1247 (no progress for a script unless it asks), ADR-1248 (only the foreground operation has a line) and ADR-1249 (the static form writes a phase's start and end)
- Date: 2026-12-01
- Spec refs: v0.7 §2 (invariants 7, 9, 17, 19), §7.9, §18.1, §18.3, §18.5, §19.4, §28.2, §29.3,
  §36.3, §38.7, §41.3, §46.6; v0.6 §4.5–§4.8, Appendix E.4
- Issues: #236
- Canonical earlier contracts: ADR-1130/ADR-1158 (the host-only `Progress` node of the view tree),
  ADR-1141/ADR-1165 (the capability record and the profile's `Progress`), ADR-1170 (the reserved
  `render.progress` and `render.reduced_motion`), v0.6 Appendix E.4's per-phase summary
  (`ono_change_render::apply_progress`)
- Supersedes: ADR-1170 for `render.progress` and `render.reduced_motion` (decision 3: the issue
  that wires a setting replaces "Reserved" with its effect)
- Decided by: agent (autonomous)

## Context

v0.7 §18.3: "If an operation exposes progress, the TTY renderer MAY update a bounded transient
progress line/region. Progress MUST remain subordinate to the operation's semantic result and
cancellation contract. The renderer MUST NOT synthesize a fake percentage when no total/progress
fact exists." §7.9 permits progress "only for execution/progress information already emitted by
the relevant existing command/job contracts" and forbids a new observable type for it; §38.7 shows
`apply @plan` transiently showing `Preparing protection  2/3  00:01.8`.

The Phase A audit (interaction §6) found no live progress anywhere. The one candidate is v0.6
`apply`, whose executor (`ono_change_executor::apply`) runs three loops whose lengths it knows
before it starts: the protection actions of PREPARE, the mutating actions of APPLY and the
verification contracts of VERIFY. It reports them only afterwards, as Appendix E.4's summary.
No other operation counts its steps: `watch` and the live views are unbounded streams (ADR-0024),
and a job has no step count.

The host view tree already has a host-only `Progress { label, done, total }` node (ADR-1130),
drawn as `copied: 3 of 10 (30%)` and used by nothing.

## Decision

1. **The exposure is the executor's own loops, as a callback.** `ApplyRequest::reporting_progress`
   (and `PrepareRequest::reporting_progress`) takes `&dyn Fn(PlanState, usize, usize)`: the phase
   as the existing `PlanState` (`preparing`, `applying`, `verifying`), the steps of that phase that
   have finished, and how many there are — reported before each step and once the phase's last step
   has finished. No type is added: no event, no observable, no stream (§7.9, §18.1, §36.3). The
   outcome of an apply is the same with or without a callback.
2. **The line is the `Progress` node, drawn as §38.7 spells it.** `Preparing protection  2/3
   00:01.8`: the label, the count `done/total`, and — on a line redrawn in place — the time since
   the operation began as `mm:ss.t`. A count without a total reads `2 done`. **No percentage is
   drawn, with or without a total**: §18.3 forbids one without a total, §38.7 shows none, and
   Appendix E.4 rejects one generic bar over the phases. The node gains `elapsed:
   Option<Duration>`; its text changes from `copied: 3 of 10 (30%)` to `copied  3/10`, and the
   view-tree test that asserted the old text changes with this ADR.
3. **Progress is a terminal surface on standard error.** The profile derives it from standard
   error, where the line is written beside the diagnostics: a standard error that is not a terminal
   — a file, a pipe, `ono -c` redirected — never gets progress, `render.progress = on` included
   (§18.5). At a terminal:
   - `Live` — redrawn in place (`\r`, the line, erase to the end of the row) about ten times a
     second so the clock moves — where the terminal may be driven richly (`render.tty` not `plain`,
     not dumb) and motion is wanted;
   - `Static` — the line written once per change as a plain line, no clock, no cursor movement —
     under `render.reduced_motion = true` (§29.3) or with `render.progress = on` at a plain or dumb
     terminal;
   - `Off` — `render.progress = off`, and `auto` at a plain or dumb terminal.
4. **Subordinate to the result.** The line is taken off the screen (`\r`, erase) when the apply
   returns, on every path, before Appendix E.4's summary and the values are written; it never
   enters the values, the exit status or a pipe. Cancellation is the apply's own.
5. **A program gets a clean terminal.** An opaque action runs its program on the shell's terminal;
   before it starts, the line is erased and stays down for the rest of the operation, because the
   program's output is now on the screen and a line redrawn over it would erase it (§19.4, §41.3).
6. **Only the executor's apply exposes progress in v0.7** — `apply`, a recovery plan applied with
   it, and `resume plan`, which runs the same apply. An operation that later counts its steps
   reports through the same line; nothing estimates a total it does not have.

## Consequences

- `render.progress` and `render.reduced_motion` lose "Reserved"; their descriptions state the
  effect, and the generated `docs/reference/configuration.md` follows.
- Proofs: `crates/ono-change-executor/tests/lifecycle.rs::should_report_each_phase_as_counted_steps_without_changing_the_outcome`;
  `crates/ono-render/tests/view_tree.rs::should_count_progress_with_and_without_a_total_and_never_show_a_percentage`;
  `crates/ono-render/tests/capabilities.rs::should_show_progress_only_at_a_standard_error_that_is_a_terminal`,
  `::should_show_progress_statically_where_the_terminal_cannot_be_driven_and_it_is_asked_for`;
  `crates/ono-cli/tests/progress_pty.rs` (in place and erased before the result, static under
  reduced motion, off, dumb, a pipe, and the line erased before an opaque program writes);
  case `550-progress-is-counted-never-a-percentage`.
- The progress writer is registered in `xtask/tests/presentation_evidence.rs` `TERMINAL_WRITERS`
  (ADR-1155).

## Alternatives considered

- **Count calls of the `execute` and `observe` closures in the CLI.** It covers APPLY and VERIFY
  but not PREPARE, whose provider calls happen inside the executor — and PREPARE is the phase §38.7
  shows.
- **A progress event type or channel.** §7.9 and §36.3 forbid a new observable type for a spinner
  or a progress row; a callback with the existing `PlanState` and two counts is the loop itself.
- **Keep the derived percentage where a total exists.** It is not invented, but §38.7 does not show
  one, and a single number across phases is what Appendix E.4 forbids.
- **Show progress only after a delay.** A line shown and erased within milliseconds costs nothing
  at a terminal, and a delay would make the static form under reduced motion depend on timing.
- **A spinner.** §29.3 allows one; §44.2 asks for quiet, and the running clock already says the
  operation is alive.
