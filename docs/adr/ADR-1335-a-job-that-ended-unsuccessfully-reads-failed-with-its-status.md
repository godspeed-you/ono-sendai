# ADR-1335: A job that ended unsuccessfully reads `failed`, with its status, wherever it is shown

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §18.6, §26.2, §14.1, §29.4; v0.2 §18.4
- Issues: FINAL-PUX S4 (the final performance and UX review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1187 (the prompt's word and the job table's now agree)

## Context

ADR-1187 counts a job that ended with a failure nobody has collected as `(1 failed)` in the
prompt. `jobs`, `get job` and its default view said `done` for that job and showed no status;
only `get job | to json` revealed `exit_status: 1`. A person could not find which job failed
from any default view, and an empty Enter did not even refresh the count: the prompt loop
asked the job table only after a command.

## Decision

1. A job that ended unsuccessfully is `failed` in `ono.job/1` — the enum already held the word —
   with its exit status, or a null status where a signal ended it.
2. `jobs` says `failed (status N)` or `failed (signal N)` for it, and `done` only for a success.
3. The default view of `ono.job/1` shows `exit_status` beside `state`.
4. An empty Enter asks the job table before the next prompt, as a command does.

## Consequences

- `should_say_which_job_failed_and_with_what_status` (`crates/ono-cli/tests/processes.rs`) and
  `should_refresh_the_jobs_in_the_prompt_on_an_empty_enter`
  (`crates/ono-cli/tests/presentation_pty.rs`) hold it.
- A script that filtered `state == "done"` to find every ended job now also needs `"failed"`;
  `docs/reference/schemas.md` is regenerated with the new default view.
