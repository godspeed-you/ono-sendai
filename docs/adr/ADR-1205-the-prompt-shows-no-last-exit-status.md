# ADR-1205: The prompt shows no last exit status

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §3.8, §10.2, §10.3, §11.1, §18.6, §44.1, §44.2; v0.2 §4.2
- Issues: #231
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-1136 (the prompt projects the context earlier releases
  defined), ADR-0175 (the composition), ADR-0019 (`$?` / `$status` name the last status)

## Context

The Phase A audit found that the prompt never shows the last command's exit status and asked #231
to decide. v0.7 §10.3 lists "exceptional job/error state" fourth among what the prompt SHOULD
prioritise, and §18.6 lets it show "a compact active/failed job summary". Neither v0.2 §4.2's prompt
nor ADR-0175's composition has a status segment, and ADR-1136 fixed that composition as canonical.

## Decision

1. **No exit-status segment.** The status of the last statement is not context the next command
   runs in — it does not change where, when or as whom anything runs (§11.1) — and every failure
   is already reported where it happened, as a structured error on standard error (v0.2 §16).
   A permanent status number is the "dashboard" §10.3 and §44.1 warn against, and §44.2 keeps a
   routine line quiet.
2. **The error state the prompt carries is the jobs'**: `+N` counts every job the shell holds
   (ADR-1200), and a background job that failed while nobody watched is named at the next prompt
   by the existing report (`Session::report_failed_jobs`, review R8) — the "exceptional job/error
   state" of §10.3 item 4, reported once rather than painted on every line.
3. `$?` and `$status` (ADR-0019) remain the way to read the last status, as data.

## Consequences

- Nothing changes in the prompt; `crates/ono-cli/tests/prompt_context.rs` holds the segments
  that are shown.

## Alternatives considered

- **A ` !N` segment after a failure.** Rejected for the reasons above; a theme may still colour a
  failure where it is reported.
