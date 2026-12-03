# ADR-1388: The v0.7 performance boxes closed on proofs shown to fail

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §30.2, §30.3, §30.5, §46.7; v0.4.1 §32.4, §66.8, §66.9
- Issues: #228, #232, #239
- Decided by: agent (autonomous)
- Follows: ADR-1316 and ADR-1356 (a box is ticked only on a proof that runs in the gate, passes,
  and was seen to fail), ADR-1386 (the relative gate), ADR-1387 (the recorded v0.7 baseline)

## Context

Six boxes of `docs/ACCEPTANCE.md` §4.13 waited for a performance measurement: the four of
§4.13.15 but "Large results", §4.13.3's "Capability detection is cheap and bounded" (whose last
clause is the startup gate) and §4.13.16's "§46.7 Responsive editing". FINAL-TST S1 and S2 had
opened them because nothing could fail on a slow editor or a slow start: the keystroke test
asserted only sample counts and words, and case 507's bound is relative to the same build.

## Decision

1. **Each box is ticked on the proofs it names, and each proof was seen to fail.** Mutations were
   made on this branch, run, and reverted; the logs are in `.ono-v070-run/logs/` under the names
   given.

   | Box | Proof | Shown to fail by |
   |---|---|---|
   | The §30.2 budget is measured and reported, and the baseline is the gate | `perf_relative.rs::should_hold_keystroke_figures_to_the_recorded_baseline_and_fail_an_injected_delay`, `::should_record_the_v07_baseline_against_v066_on_a_stated_host`, `perf.rs::should_report_edit_and_guidance_latency`; `perf --against` | `ono_editor::Editor::frame` waiting 1 ms: both keystroke rows `Regressed` against the record (edit 1.161 ms against 0.005 ms recorded, 0.506 ms allowed), exit 3 — while §30.2's report still read "met" (`perf-gate-shown-to-fail-editor-frame-sleep-1ms-run19.log`); the injected 3 ms delay of the test |
   | Slow providers cannot freeze input | `guidance_pty.rs::should_keep_typing_responsive_beside_a_slow_provider` (all features, so in the gate) | a keystroke that finds a provider read running waiting three hard budgets: a key echoed in 185 ms against 0.39 ms unhurried plus the 150 ms budget (`slow-provider-shown-to-fail-mutation-recv-wait.log`; passes reverted) |
   | Rich initialisation does not slow startup | `perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`, `::should_report_a_recorded_candidate_that_regressed_against_its_reference`; `perf --against`; case 507 | the capability record waiting 5 ms only when standard output is a terminal, built as a release candidate: `shell.rich_start` `Regressed` (14.354 against 9.134 ms), the redirected `shell.cold_start` held, exit 3 (`perf-gate-shown-to-fail-rich-detect-sleep-5ms-run20.log`); a candidate started through a 5 ms delay regressed both start rows (`…-delayed-5ms-run16.log`); the recorded file with the rich start pushed past the tolerance is reported by the test |
   | The v0.7 baseline is recorded | `::should_record_the_v07_baseline_against_v066_on_a_stated_host`, `::should_freeze_every_recorded_relative_row_in_the_v070_snapshot` | both red before the file and the snapshot existed (the first run of the suite, before `05aca1ad`); a copy without a row, and a snapshot without one, are reported |
   | Capability detection is cheap and bounded | `presentation_pty.rs::should_ask_the_terminal_at_most_once_with_a_bounded_wait`, `presentation.rs::should_start_no_program_to_measure_a_terminal_when_none_is_attached`, the record test, case 507 | the prompt asking at every prompt (`*cursor_reports &= …` removed): "asked 4 times"; the window size read through crossterm's `size()`, which falls back to `tput`: "started programs: cols lines …" (`capability-detection-shown-to-fail-mutations.log`); the rich-start mutation above for the startup clause |
   | §46.7 Responsive editing | as the §30.2 box | as the §30.2 box |

2. **What runs where.** The proofs named are tests of the gate (`cargo test`) and
   `cargo xtask spec-check` (`perf::relative::check` holds the recorded file on every run). The
   measurement itself is a release step: `scripts/perf-gate.sh` builds this tree and the previous
   release (the newest `v*` tag, exported and built in `target/perf-reference/`, or
   `ONO_PERF_REFERENCE`) and runs `perf --against`; `scripts/release-check.sh` runs it after the
   checksum manifest, and anything but exit 0 fails the release. A later change that slows the
   editor is therefore caught by the release check, not by `cargo test`: timing two release
   binaries for two and a half minutes on a quiet-enough host is not a per-commit check. Its first
   run built v0.6.6 from the tag (10.5 min) and this tree (5.5 min) and held all twelve rows, exit
   0, at load 6.43 (`perf-gate-script-from-tag-c01803bf-run2.log`) — the same verdict against a
   reference built here as against the release binary the record was made with.
3. **A candidate that answers less is no verdict.** Reviewing the gate for a way to pass that is
   not a pass found one: a candidate that exited before it answered, or a terminal session that
   never drew its prompt, measured as faster. Such a row is now `Comparison::Incomplete` and not
   adjudicated (`c01803bf`,
   `xtask/tests/perf_relative.rs::should_not_read_a_candidate_that_answers_nothing_as_a_faster_one`,
   red on a stand-in that exits at once before the fix).
4. **Box texts.** The bodies of the five boxes that named `performance_baseline.json` or "the
   baseline" now name the v0.7 baseline and the relative gate; §4.13's conventions paragraph says
   why. No title changed.

## Consequences

- §4.13 has nine open boxes; `docs/releases/v0.7.0.md` lists them.
- `scripts/release-check.sh` fails on another host until that host has recorded its keystroke rows
  (`perf --against … --write-relative`), because a keystroke row is adjudicated only on the
  machine it was recorded on (ADR-1386 decision 4) and a row not adjudicated fails (ADR-0909).

## Alternatives considered

- **Run `perf --against` in `scripts/gate.sh`.** Rejected: it needs two release builds and minutes
  of a host's attention per increment, and the gate runs on every one.
- **Tick on the recorded file alone.** Rejected: a file is evidence of one build; the release check
  re-measures the build being released.
