# ADR-1195: History that cannot be read or written warns, and stops the shell only when asked

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §42.3, §45.6, §16.4; v0.2 §20.1
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (decision 2), ADR-1194

## Context

v0.7 §42.3: "A corrupt optional history entry MUST NOT prevent Ono from starting." §45.6: "Warn
non-fatally unless user policy requires strict history durability." `ono-history`'s own contract
says history failing "must never fail silently either, because a user who thinks their history is
being kept and finds it empty next week has lost real work" — and the shell ignored both failures:
`open_history` turned an open error into `None` and `run` discarded every `flush` error
(`crates/ono-cli/src/repl.rs`; ADR-1127, appendix part g). Unparseable lines were skipped without
a word.

## Decision

1. **Unreadable lines warn once, at startup**, on standard error:
   `ono: warning: 2 history entries in <path> could not be read and were skipped; the rest of the
   history is intact`. The shell starts, recall offers every entry that could be read, and the file
   is left as it is (nothing rewrites it to "repair" it — ADR-1194).
2. **A history that cannot be opened warns and the session runs without persistent history**:
   `ono: warning: cannot read history at <path>: <cause>; this session's commands will not be
   remembered`.
3. **A flush that fails warns, once per failure streak**: the first failure after a success is
   reported with the path and the cause, later failures stay quiet until a flush succeeds again —
   a broken disk must not bury every command under the same line. Commands keep running.
4. **`history.strict_durability`**, a bool setting, default `false`, is the "user policy" of §45.6.
   When `true`, a history that cannot be opened or a flush that fails is an error, not a warning,
   and the interactive shell leaves with status 74 (`EX_IOERR`) after reporting it: a user who asked
   that nothing run unrecorded is not left typing into a session that records nothing.
5. **The warnings are `Reporter` lines on standard error**, sanitised like every other (a path is
   attacker-influenced text, ADR-0015 T1), and they never reach standard output.

## Consequences

- `crates/ono-cli/tests/history.rs::should_start_and_warn_with_a_corrupt_history_entry` drives a
  pseudo-terminal over a history file with a torn line; `should_warn_and_keep_running_when_history_cannot_be_written`
  and `should_leave_when_strict_durability_cannot_be_kept` prove §45.6 both ways; case
  `539-corrupt-history-entry-warns` proves the first in the container.
- `History::open` now reports how many lines it skipped (`unreadable()`); the KUANG/11
  `history.query` service keeps reading what it can and answering, as before.

## Alternatives considered

- **Fail startup on a corrupt line.** Forbidden by §42.3.
- **Warn on every failed flush.** Rejected: one failure is information, a hundred identical lines
  are noise that hides the next real error.
- **Make durability strict by default.** Rejected: §45.6 makes non-fatal the default.
