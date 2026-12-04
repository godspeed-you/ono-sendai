# ADR-1386: The v0.7 performance gate is relative to v0.6.6, sampled alternately on one host

- Status: accepted — amended by ADR-1392 (only a previous release that answered is adjudicated), ADR-1393 (the gate builds offline)
- Date: 2026-12-03
- Spec refs: v0.7 §30.1, §30.2, §30.5, §46.7; v0.4.1 §32.3, §32.4, §37.2, §37.3, §37.4
- Issues: #232, #228, #239
- Decided by: agent (autonomous)
- Amends: ADR-1204 decision 4 (the keystroke rows were reported and not recorded)
- Canonical earlier contracts: ADR-0489/ADR-0490 (a figure names its environment; a second
  environment is a second baseline), ADR-0909 (load allowance, exit statuses), ADR-0989 (the
  absolute baseline measured whole on the reference machine), ADR-1204 and ADR-1234 (the keystroke
  harness), `docs/ACCEPTANCE.md` §4.13.15's preamble (§30.2's figures are reported, the baseline is
  the gate)

## Context

§4.13.15 makes the regression baseline the v0.7 performance gate. The baseline,
`docs/contracts/hardening/performance_baseline.json`, was measured for 0.6.4 on
`ryzen-3900x-ubuntu-2604` — eight cores of a Ryzen 9 3900X at load 1.42 (ADR-0989). The v0.7 run
has one host: an i7-6600U, two cores and four threads, 19 GiB, a ZFS root, whose load average
stands at about 6 with nothing of this run on it (a monitoring agent, checkmk, ZFS `arc_prune`).
Read against the reference baseline, every figure of this host is `ForeignEnvironment` — and,
were it labelled as the reference, `LoadedEnvironment`: the allowance is 1.42 plus a quarter per
core. Both refusals are correct (ADR-0489, ADR-0909). Re-measuring the absolute baseline here
and filing it under the reference's name would be a figure nobody measured on that machine.

What one host can decide honestly is narrower and is the question §30.5 and §46.7 ask: is v0.7
slower than v0.6.6? If the two release binaries are sampled alternately, whatever else the host
does in a given second falls on both, and the ratio of their medians is a property of the two
builds rather than of the afternoon. v0.4.1 §32.4 names exactly this arrangement for a shared
machine: "CI MAY use percentage thresholds rather than exact wall-clock values on shared runners".

## Decision

1. **`cargo run --release -p xtask -- perf --against <v0.6.6 ono>`** is the v0.7 gate. It samples
   the reference binary and the candidate (`target/release/ono`, or `--candidate <path>`)
   alternately — one sample of each per iteration, the order swapped every iteration — 31
   iterations a side by default (§37.4's twenty, and odd, so a median is a sample), inside a
   scratch home with no configuration, with Profile S's population held for the whole run. It
   exits as every comparison of the harness does: 0 all held, 3 one regressed, 4 one could not be
   adjudicated (ADR-0909).
2. **The rows.** Measured on both binaries:
   - the seven Profile S rows of `BENCHMARKS` (`shell.cold_start`, `spatial.look` cold and cache
     hit, `spatial.map_first_frame`, `spatial.selector_miss`, `process.enumeration`,
     `service.enumeration`), each started by `-c` with its output redirected;
   - `shell.rich_start` (cold): `ono -c 'echo ready'` at a 24×100 pseudo-terminal with
     `TERM=xterm-256color` and no `NO_COLOR` — the start that builds the capability record from a
     real terminal and resolves the rich profile (§30.5); first value is `ready` on the screen;
   - `editor.echo` (warm): `echo responsive` typed twice into an interactive session at that
     terminal, each key timed until the screen's cursor line shows it (§30.1, §30.2 as a person
     sees it, terminal write included);
   - `editor.enter_to_prompt` (warm): the Enter of the session's second command, until its output
     is on the screen and the next prompt is drawn — history kept, so Enter pays for recording.
   The starts are sampled in a loop of their own, apart from the sessions: a start that follows a
   session's exit was slower on one side in two runs of the first harness (median 12.9 against
   9.5 ms, 14.5 against 10.5 ms) and on neither once they were separated.
   Measured on the candidate only, in-process (ADR-1204, ADR-1234): `editor.edit_update` and
   `editor.guidance_update`. v0.6.6 has no guidance and no such harness, so these are held to the
   figure recorded on the same host (decision 4).
3. **The tolerance of a two-binary row is ten per cent plus two milliseconds** of the reference's
   median, on the median time to first value and the median time to completion. The 95th
   percentiles are recorded and printed, not gated: on this host they belong to the scheduler as
   much as to the shell. Two A/A runs of v0.6.6 against itself (31 iterations a side, load 6.2–7.3)
   moved no median of a row above a millisecond by more than 4.8 % (first value; 4.3 % to
   completion where it was recorded), and the 70 µs echo by 7.7 % — 6 µs. The slack is what keeps a
   few hundred microseconds of scheduler noise on an 8 ms start from reading as a 5 % regression;
   the percentage keeps a 400 ms enumeration's allowance proportional. §30.5's word is
   "materially".
4. **The tolerance of a keystroke row is twenty-five per cent plus half a millisecond** of the
   recorded median. Six release runs on this host moved neither median by more than a microsecond
   (edit 5–6 µs, guidance 37–38 µs); one gate run under a load spike read 9 and 62 µs. Half a
   millisecond a key is a thirty-second of §30.2's 16 ms median and fails. A keystroke row is
   adjudicated only on the machine it was recorded on — same processor, threads and memory — and
   is `ForeignEnvironment` elsewhere.
5. **The host is named, read from the machine.** `HostEnvironment::detect` states §37.2's facts —
   processor, threads, memory, kernel, distribution, toolchain, release flags — and an id built from
   them (`i7-6600u-4t-ubuntu-2404`). Every record of a relative run carries that id, never the
   reference environment's.
6. **The recorded v0.7 baseline is a second file,
   `docs/contracts/hardening/performance_relative_baseline.json`**, as the environment registry's
   own comment prescribes for a second environment ("a second file beside this one plus a second
   baseline"). It holds both sides of every two-binary row as §32.3 records, the candidate-only
   keystroke rows, the host, the reference's version and commit, and both tolerances; it is written
   only by `--write-relative` from a release `ono` and a release xtask. `cargo xtask spec-check`
   (`perf::relative::check`) holds it on every gate run: it parses, states the host, holds every
   declared row at §37.4's iterations, states the tolerances the harness applies, and **every
   two-binary row holds** — a v0.7 recorded slower than v0.6.6 beyond the tolerance fails the gate.
   `cargo xtask baseline --write` names its rows in the tranche snapshot
   `docs/baselines/v0.7.0.json`, and `baseline::check` reports a recorded row no snapshot names.
7. **The absolute baseline is not touched.** Its rows, its §33.2 targets and v0.5's temporal
   targets stay the reference machine's 0.6.4 figures; `perf --compare` against it remains the
   absolute check on the reference machine. §30.2's 16/50 ms remain reported, not gated
   (§4.13.15's preamble).

## Spec deviation

- Section: v0.4.1 §32.4
- Text: "release qualification MUST run on a named reference environment with stable absolute
  targets."
- Instead: v0.7's performance qualification is relative — v0.7 against v0.6.6's release binary,
  sampled alternately on a named host (decision 5) and held to the tolerances of decisions 3 and 4.
  The absolute targets of v0.4.1 §33.2 and v0.5 §32 are not re-qualified for v0.7; their last
  qualification is 0.6.4's on the reference machine (ADR-0989).
- Why: the reference machine is not available to this run, and the only host that is reads a load
  of six at rest — above every allowance the absolute comparison has. An absolute figure from it
  would be refused by the harness, and a verdict forced out of it would be about the host. v0.7
  changes presentation, not the spatial or temporal paths those targets measure, and the relative
  rows include every Profile S path they share.

## Consequences

- The gate can fail and was seen to (ADR-1387 has the runs): a candidate started through a 5 ms
  delay regressed `shell.cold_start` and `shell.rich_start`; a candidate whose capability record
  waits 5 ms only at a terminal regressed `shell.rich_start` alone; an editor whose frame waits
  1 ms regressed both keystroke rows while §30.2's report still read "met".
- Tests: `xtask/tests/perf_relative.rs` —
  `::should_hold_a_candidate_inside_the_tolerance_and_fail_one_pushed_above_it`,
  `::should_report_a_candidate_slowed_by_an_injected_delay_as_a_regression_when_interleaved`,
  `::should_measure_rich_start_echo_and_enter_at_a_terminal_for_both_binaries`,
  `::should_hold_keystroke_figures_to_the_recorded_baseline_and_fail_an_injected_delay`,
  `::should_state_both_tolerances_as_a_percentage_with_a_slack`.
- The slack is wide for a sub-millisecond row: v0.7's echo is 15–20 % slower than v0.6.6's (about
  10 µs a key) and its Enter 3–14 % (0.1–0.4 ms), and both hold. Both are recorded and reported, not
  hidden; neither is a delay a person can perceive.
- The relative gate needs the previous release's binary. A later tranche gates against v0.7's the
  same way and records its own file; the keystroke rows recorded here hold only on this host.
- The absolute figures of the terminal rows move between runs on both sides at once (the rich
  start's medians read 9.1–9.5 ms in most runs and 14.9 ms in one), for a reason in the host or the
  harness that was not isolated; the ratio is what is gated, and it did not move.

## Alternatives considered

- **Re-measure the absolute baseline on this host and name it the reference.** Rejected: the host
  is not quiet, the harness refuses every figure above its load allowance, and replacing the
  reference's 0.6.4 rows with a laptop's would lose the only absolute record there is.
- **Add this host's rows to `performance_baseline.json`.** Rejected: one baseline is one
  environment (ADR-0489); a mixed file reads one machine's figure as a verdict about another.
- **Gate on p95.** Rejected for now: 31 samples on a host at load 6 give a p95 that moved by up
  to 40 % between the two A/A runs; the medians did not.
- **No slack, percentage only.** Rejected: an 8 ms start at ten per cent allows 0.8 ms, inside the
  A/A noise of a single slow fork.
