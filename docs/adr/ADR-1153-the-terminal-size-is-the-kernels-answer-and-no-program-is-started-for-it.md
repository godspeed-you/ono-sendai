# ADR-1153: The terminal's size is the kernel's answer, and no program is started for it

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §30.5, §20.1; v0.5 §32.3 (the temporal query budgets case 274 holds); v0.2 §34
- Issues: #228
- Canonical earlier contracts: ADR-1141 (the capability record, read at every profile), issue #6
  (a view re-reads the size so a missed resize is still seen)
- Decided by: agent (autonomous)

## Context

Acceptance case 274 (`timeline small`, a v0.5 budget of 100 ms over the whole process) failed
twice in the container on the merged v0.7 tree at about 119 ms, and the same workload was slower
than v0.6.6 on the development host. The cause, measured on comparable release builds of v0.6.6
(`9f1ec7cc`) and of `57d927d5`:

- ADR-1141's capability layer reads the terminal's size at every `profile()` and
  `capabilities()` read — the sink, the reporter, the row limit, the live views — so a resize is
  never missed. It asked through `ono_editor::window_size`, which called crossterm's `size()`.
- crossterm's `size()` tries `ioctl(TIOCGWINSZ)` on `/dev/tty`, else on standard output, and when
  both fail — **no controlling terminal and standard output not a terminal**, which is every
  container case, every service and every `setsid` — it runs `tput cols` and `tput lines`.
- Under `setsid` with output redirected, `ono --no-config -c true` started one `tput` pair, and
  `start recorder; timeline --since 15m | count` nine; v0.6.6 started none. strace counted 12 and
  108 `execve` attempts for `tput` (six `PATH` directories each), against 0 for v0.6.6.

The container runs every case exactly that way, so each of case 274's queries paid for a dozen
or more process starts.

## Decision

1. **The size is asked of the kernel and of nothing else.** `ono_editor::window_size` uses
   crossterm's `terminal::window_size` — `ioctl(TIOCGWINSZ)` on the controlling terminal, else on
   standard output — and answers `None` where neither is a terminal. No program is ever started
   to measure a terminal: where the kernel knows no window there is no window, and the record's
   rule for an unknown size applies (`ASSUMED_WIDTH`, no height), as it already did for a
   pseudo-terminal opened without a size.
2. **The per-read measurement stays.** One `open` and one `ioctl` cost microseconds, and reading
   the size where it is used is what keeps a resized terminal from being drawn at its old width
   (issue #6, ADR-1141); a cache would need its own invalidation on `SIGWINCH` to be as correct.
   The full-screen views keep `terminal_size`, which only runs at a terminal, where the `ioctl`
   answers.

## Consequences

- No observable output changes: redirected output was already laid out at `COLUMNS` or
  `ASSUMED_WIDTH` and never at a measured size (ADR-0979), and `tput` without a terminal only ever
  answered its terminfo default.
- Test: `crates/ono-cli/tests/presentation.rs::should_start_no_program_to_measure_a_terminal_when_none_is_attached`
  (a stand-in `tput` first on `PATH`, the shell under `setsid`; it ran five times before).
- Measured, release builds, interleaved, 21 runs each, no controlling terminal, a 1 007-event
  ledger (case 274's small one), load average 9 on the 2-core development host — v0.6.6 /
  `57d927d5` / this change: `-c true` 12.5 / 16.1 / 12.2 ms; `timeline --since 15m | count`
  114.0 / 150.9 / 110.9 ms; `changes --since 1h` 89.4 / 114.0 / 86.4 ms; `find event` 96.8 /
  123.5 / 92.6 ms; `why process 1` 141.8 / 171.9 / 143.5 ms (medians).

## Alternatives considered

- Measuring once per session and on `SIGWINCH` — also removes the forks, and adds a cache and a
  signal path to the capability layer for a cost that the `ioctl` alone does not have.
- Skipping the measurement when no standard stream is a terminal — still forks where standard
  input is a terminal and there is no controlling terminal, and leaves crossterm's fallback one
  call away for the next caller.
