# ADR-1451: One terminal lease owns the terminal's modes; job control keeps the foreground group

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §2 (invariants 8, 9), §3.8, §5.6, §13.1, §14, §15, §17, §34.5, §41.1, §41.6, §43.3, §44.1; v0.7 §41.3; ADR-1189, ADR-1450
- Decided by: agent (autonomous)

## Context

Seven components take the terminal today (ADR-1450, T1–T6, T11), each through the RAII guards of
`ono_editor::terminal` (`RawMode`, `AlternateScreen`, `BracketedPaste`) or by writing mode bytes
itself. Nesting a guard is unsafe — an inner drop turns raw mode off for the outer owner, which is
why the timeline's `drive` exists — and termios is saved in four places. No owner is recorded, so
nothing can refuse a second acquisition (§5.6), deny writes while a child holds the terminal
(§34.5), restore on a panic (§15.3) or know what to put back after `SIGCONT` (§17.3).

## Decision

1. **The lease is `ono_editor::lease`**, in the crate that already holds the guards and the mode
   bytes, so the core profile, whose editor needs it, gains no crate. It owns the presentation
   modes and nothing else: input mode (raw), alternate screen, cursor visibility, bracketed paste,
   and redraw ownership. Mouse mode is never enabled by any view (ADR-1450), so the lease only
   resets it after a child (ADR-1189).
2. **The foreground process group stays with job control.** `ono_process::Terminal::{give_to,
   reclaim}` remain the only `tcsetpgrp` calls (§17.1: v0.8 does not redefine job control). The
   lease is told around them: a grant of the terminal to a job is the lease transition
   `owned → handed off`, its reclaim `handed off → reacquiring → owned` (§14.4), through a hook
   `ono_process` calls before every `give_to` and after every `reclaim` (ADR-1455).
3. **States.** `Unowned → Acquiring → Owned(mode) → HandingOff → ChildOwned → Reacquiring → Owned →
   Releasing → Unowned`, where `mode` is `Inline` (the line editor, `view`, the picker: raw input,
   no alternate screen) or `FullScreen` (the host: raw input, alternate screen, hidden cursor).
   Every error transition goes to `Releasing` (§14.4).
4. **Acquisition records each step it applied** and unwinds exactly those, in reverse, when a later
   step fails (§15.1). Release is idempotent: a second release, and a release of an unowned lease,
   write nothing (§15.2, §41.2 `release(release(state))`).
5. **One owner per process.** Acquiring while the lease is held is refused with a typed error, never
   nested (§5.6). The timeline opened from the map is not a second acquisition: it draws under the
   map's lease, as `drive` already does.
6. **The original state is snapshotted once**, at the first acquisition of the session (termios
   through `tcgetattr` on the terminal), and is the state every release returns to (§14.3); the
   crossterm-internal save and `shutdown::STARTUP_ATTRIBUTES` read the same snapshot.
7. **Panic and fatal signals.** A process-wide panic hook, installed with the first acquisition,
   performs the release before the previous hook runs; it takes no lock that the panicking thread
   may hold (the state is an atomic word, the bytes are constants) (§15.3). `SIGHUP`/`SIGTERM` keep
   `shutdown::on_termination`, which calls the same release.
8. **Suspend and resume.** `SIGCONT` sets a flag the owner reads; the owner re-applies the modes
   of its current state and redraws (§17.3). Suspending the shell itself is ADR-1459's.
9. **Preconditions are the v0.7 capability record's** (`TerminalCapabilities`, §13.1): no
   independent probe. `TERM=dumb`, a stdin or stdout that is not a terminal never acquire.
10. **Fault injection** for §41.6 is a test hook: with `sink::allow_test_hooks` in force (the
    `ONO_TEST_*` precedent), `ONO_TEST_LEASE_FAULT=<step>` fails the named acquisition or release
    step, so a PTY test can prove the unwind against the snapshot.

## Consequences

- The guards stop being public: T1–T6 acquire through the lease, and #243's gate is that no
  component outside the lease writes the mode bytes (checked by `xtask/tests/deck_evidence.rs`).
- A nested acquisition that used to "work" by accident now fails loudly in tests.
- The pty relay (T10) keeps its private raw mode; it is test-only and ADR-1450 records it.

## Alternatives considered

- A new crate `ono-terminal` (spec §42's name). Rejected for now: it would move the editor's
  terminal module and its tests for a name, and §42 calls the crate names non-normative; the
  responsibility is separated as a module.
- Moving `tcsetpgrp` into the lease. Rejected: §17.1 keeps job control authoritative, and the
  executor's ordering (hand over before `SIGCONT`, block `SIGTTOU`) is already correct.
