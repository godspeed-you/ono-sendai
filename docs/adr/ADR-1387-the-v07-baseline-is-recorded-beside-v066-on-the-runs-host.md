# ADR-1387: The v0.7 baseline is recorded beside v0.6.6 on the run's host

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §30.1–§30.5, §46.7; v0.4.1 §32.3, §32.4, §37.2–§37.4, §57 (H0)
- Issues: #232, #228, #239
- Decided by: agent (autonomous)
- Follows: ADR-1386 (the relative gate), ADR-0785 (one snapshot per tranche), ADR-0989 (the
  absolute baseline is measured whole, never edited)

## Context

§4.13.15's last box asks for the new benchmarks in the regression baseline and the tranche's
snapshot `docs/baselines/v0.7.0.json` freezing them. ADR-1386 put the v0.7 baseline in a file of
its own, because the host it can be measured on is not the reference machine. This record says how
it was measured, what it holds, and what was measured beside it and is reported rather than gated.

## Decision

1. **The recorded run.** `docs/contracts/hardening/performance_relative_baseline.json` was written
   by `target/release/xtask perf --against ono-066 --candidate ono-5eb21386 --write-relative` on
   2026-12-03: the v0.6.6 release binary (tag `v0.6.6`, `9f1ec7cc`) against v0.7's release binary
   built from `5eb21386`, both `lto = "thin"`, `codegen-units = 1`, stripped; the xtask a release
   build of the same tree. Host `i7-6600u-4t-ubuntu-2404` (i7-6600U, 2 cores / 4 threads,
   19.4 GiB, Linux 7.0.0-44, Ubuntu 24.04.5, rustc 1.95.0, ZFS root). Load average 6.24 at the
   start, 7.15 at the end — the host's rest state, with nothing else of this run on it. 31
   iterations a side, alternating; Profile S's population held throughout.
2. **What it holds**, median / p95 in milliseconds, peak RSS in MB, and the v0.7/v0.6.6 ratio of
   the first-value medians — recorded, and its range over the six runs of the final harness (two
   recording, four gate):

   | Row | v0.6.6 | v0.7 | to completion | peak RSS | ratio (range) |
   |---|---|---|---|---|---|
   | `shell.cold_start` cold | 7.664 / 8.148 | 7.619 / 8.038 | 9.401 → 9.383 | 9.9 → 10.1 | 0.994 (0.99–1.02) |
   | `spatial.look` cold | 96.794 / 133.414 | 96.135 / 133.761 | 98.312 → 99.963 | 15.4 → 15.7 | 0.993 (0.97–1.06) |
   | `spatial.look` cache hit | 1.695 / 2.958 | 1.657 / 2.185 | 103.782 → 99.345 | 15.9 → 16.3 | 0.978 (0.98–1.04) |
   | `spatial.map_first_frame` cold | 121.430 / 143.916 | 123.228 / 144.720 | 123.512 → 127.458 | 16.0 → 16.3 | 1.015 (0.97–1.02) |
   | `spatial.selector_miss` cold | 339.237 / 361.954 | 342.424 / 361.688 | 339.237 → 342.424 | 45.5 → 45.6 | 1.009 (1.01–1.03) |
   | `process.enumeration` cold | 100.360 / 111.027 | 104.889 / 111.700 | 104.644 → 109.111 | 22.2 → 22.6 | 1.045 (1.03–1.05) |
   | `service.enumeration` cold | 390.309 / 749.725 | 391.007 / 1,222.727 | 393.487 → 392.844 | 15.3 → 15.2 | 1.002 (1.00–1.05) |
   | `shell.rich_start` cold, at a terminal | 9.308 / 14.607 | 9.505 / 14.371 | 10.392 → 10.710 | 10.0 → 10.2 | 1.021 (1.00–1.02) |
   | `editor.echo` warm, at a terminal | 0.059 / 0.197 | 0.069 / 0.224 | — | 16.6 → 17.0 | 1.169 (1.15–1.20) |
   | `editor.enter_to_prompt` warm, at a terminal | 2.929 / 3.863 | 3.021 / 4.318 | — | 16.6 → 17.0 | 1.031 (1.03–1.14) |
   | `editor.edit_update`, in-process | — | 0.005 / 0.013 (995 keys) | | | §30.2: 16 / 50 |
   | `editor.guidance_update`, in-process | — | 0.038 / 0.379 (660 keys) | | | §30.2: 16 / 50 |

   Every two-binary row holds under ADR-1386's tolerance. What v0.7 costs is stated, not rounded
   away: `process.enumeration` (`get process | to json`) 3–5 % (about 4 ms), a typed key's echo
   15–20 % (about 10 µs), Enter to the next prompt 3–14 % (0.1–0.4 ms), the rich start up to 2 %
   (0.2 ms), and 0.1–0.4 MB of resident memory a process.
3. **The snapshot.** `cargo xtask baseline --write` captured `docs/baselines/v0.7.0.json` at
   `23644ef3`, the commit that brought the harness: it names every row of the absolute baseline and
   every row of the relative one, holds no figure, and `baseline::check` reports a recorded row it
   leaves out. Its `state` line is the generator's ("the v0.7.0 tranche complete"); boxes of §4.13
   were still open at capture, and the release commit re-captures the current tranche's file, as
   `baseline --write` allows for the tranche the workspace is on (ADR-0785).
4. **Measured beside it and reported, not gated** — with `adhoc.py` in the run's scratch directory
   (`.ono-v070-run/scratch/perf/`), the same two binaries, alternately, at load 5.3–6.2:
   - **Enter to the next prompt with history**, `true` typed at a 24×100 pseudo-terminal, three
     commands a session, 21 sessions a side, each build's own history format: an empty history
     file 0.710 / 0.897 ms (v0.6.6) and 0.790 / 1.223 ms (v0.7); **20,000 entries 488.4 / 985.2 ms
     and 1.594 / 1.873 ms** — v0.6.6 rewrites and syncs the whole 4.4 MB file on every command at
     the limit, v0.7 appends (`2ca03b46`); at 22,000 entries, where v0.7 compacts once every 2,000
     commands, 78.1 / 92.9 ms (21 sessions). Start to the first prompt: 126.0 / 125.9 ms empty,
     151.2 / 163.1 ms at 20,000 entries (v0.7's format-2 file is 5.2 MB against 4.4 MB).
   - **Results, 21 runs a side**: `get process` at a 40×120 terminal, first output 94.0 / 97.3 ms
     (median, v0.6.6 / v0.7), peak RSS 17.1 / 17.9 MB; to a file 92.9 / 95.7 ms, 17.1 / 17.6 MB.
     100,000 values (`cat big.csv | from csv`) at a terminal, first output 211.3 / 219.0 ms,
     complete 325.5 / 278.2 ms, peak RSS **96.4 / 74.5 MB** (the preview allocates for the preview,
     ADR-1241); redirected to a file, 277.8 / 386.1 ms and 96.4 / 125.3 MB — **not comparable work**:
     v0.6.6 cut the table at `render.table.max_rows` and wrote 1,002 lines (18,926 bytes), v0.7
     writes all 100,001 (2,289,025 bytes; ADR-1159). Like for like, `| to csv` to a file, both
     2,066,794 identical bytes: 284.5 / 278.2 ms, 74.3 / 74.5 MB.
   - **A completion provider that never answers** (`~/.ssh/config` a FIFO, the case-532 fixture),
     11 sessions a side, three keys each: echo with nothing pending 0.184 / 0.206 ms (median),
     beside the blocked provider after four Tabs 0.186 / 0.197 ms; no key of either build waited
     past 5 s.
   - The figures in decision 2's terminal rows are the harness's (a screen model in the reader);
     `adhoc.py`'s are a raw byte reader's, which is why its Enter reads 0.7 ms where the gate's
     reads 3 ms. Each compares two builds measured the same way, not the two ways with each other.

## Consequences

- `perf --against` on this host is held to this file's keystroke rows; another host records its
  own file (ADR-1386 decision 4).
- Logs and every run's records are under `.ono-v070-run/logs/` (`perf-*-run*.log` and `.json`),
  including two A/A runs, the two runs whose rich start regressed before the starts were separated
  from the sessions (ADR-1386 decision 2), and the runs that showed the gate fail (a delayed
  start, a capability record that waits at a terminal, an editor frame that waits).
- Tests: `xtask/tests/perf_relative.rs::should_record_the_v07_baseline_against_v066_on_a_stated_host`,
  `::should_report_a_recorded_candidate_that_regressed_against_its_reference`,
  `::should_freeze_every_recorded_relative_row_in_the_v070_snapshot`.

## Alternatives considered

- **Record the run with the best figures.** Rejected: the recorded run is the last one of the final
  harness that was asked to write; the four gate runs beside it are logged, and decision 2 gives
  their range.
- **Put the history, result and slow-provider figures in the gate.** Rejected for this tranche:
  the history fixture is written in each build's own format by a script, and the result rows
  differ in what they write (decision 4); they are reported with their conditions instead.
