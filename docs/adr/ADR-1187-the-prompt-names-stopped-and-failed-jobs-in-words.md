# ADR-1187: The prompt's job summary names stopped and failed jobs in words

- Status: accepted — amended by ADR-1335 (the job table says `failed` with its status, as the prompt counts it)
- Date: 2026-12-01
- Spec refs: v0.7 §2 (invariants 12, 13), §10.3, §18.6, §29.4, §43.2, §43.3; v0.2 §18
- Issues: #236
- Canonical earlier contracts: ADR-1136 decision 2 and ADR-1200 (`+N` counts every job the shell
  holds, a program's and a native pipeline's), ADR-0956 (a program stopped with Ctrl-Z is a stopped
  job), ADR-0958 (foregrounding changes the attachment, not the result)
- Decided by: agent (autonomous)

## Context

v0.7 §18.6: "The prompt MAY show a compact active/failed job summary derived from existing
job-control state. Detailed job lifecycle and signal behavior remain governed by the shell core."
#231 made the prompt count every held job as `+N` (ADR-1200). A count alone does not tell a job
that is running from one that has ended with a failure nobody has collected, or from one that
Ctrl-Z stopped and that waits for `fg` or `bg`; both are what a person needs to act on, and the
first is what §18.6 names. The job table already knows both: a program job's `JobState` is
`Stopped` or `Exited(status)`, and a native job's handle has a status once it ended.

## Decision

1. The summary stays one prompt segment led by `+N`, the number of jobs the shell holds.
2. Where any held job is **stopped**, or has **ended with a status other than success and is not
   yet collected**, the counts follow in words inside parentheses: ` +3 (1 stopped, 1 failed)`,
   ` +1 (1 failed)`. Running jobs and jobs that ended successfully are only counted. Words, not a
   symbol or a colour, carry the meaning (§29.4, invariant 12); the theme's warning token is
   decoration over them.
3. The whole summary is one droppable unit under width pressure, as `+N` was (§10.3 order,
   ADR-1200): it never pushes out the location, the link identity or the historical marker.
4. Nothing about the jobs changes: the summary reads the job table, the same one `jobs` prints;
   collecting, foregrounding and signalling stay the shell core's (§43.2, §43.3).

## Consequences

- Proof: `crates/ono-cli/tests/prompt_context.rs::should_say_which_jobs_are_stopped_or_failed`,
  beside `should_count_every_job_in_the_prompt`, which is unchanged.

## Alternatives considered

- **A symbol per state (`+3!1`).** Not readable without knowing the convention, and §29.4 forbids
  meaning carried by a symbol alone.
- **Count only running jobs.** A finished job the shell still holds is a job `jobs` lists; the
  count and `jobs` would disagree.
- **Leave stopped jobs unmarked.** A stopped program does nothing until it is continued, which is
  as much a thing to act on as a failure.
