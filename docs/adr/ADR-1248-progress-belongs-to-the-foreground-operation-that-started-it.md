# ADR-1248: Progress belongs to the foreground operation that started it

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §18.2, §18.3, §18.6, §19.4, §41.3
- Issues: #236 (review R-REV B2)
- Decided by: agent (autonomous)
- Amends: ADR-1186 (who has a progress line, and what a child suspends)

## Context

v0.7 §18.2 standardises how the prompt coexists with "foreground execution progress already
exposed by an operation". The review reproduced a background job's `apply` (`ap &`) drawing
`\rApplying 0/6 …\e[K` onto the line the user was typing, every 100 ms: `ProgressLine::start` read
only the profile, never whether the operation ran in the foreground, although native jobs run on
threads marked by `mark_background_thread`. And the line a child suspends was one global slot
(`ACTIVE`), so a foreground and a background apply at once would have confused which line a
program about to inherit the terminal takes down.

## Decision

1. An operation evaluated on a background job's thread (`ono_core::children::is_background_thread`)
   has **no progress line**: it reports into nothing, whatever the profile allows. A job brought to
   the foreground with `fg` keeps running where it ran and stays without one; its result is
   unchanged.
2. A progress line belongs to the operation that started it and to that thread: the lines up are
   held per thread, and `suspend_for_child` takes down the lines of the operations the calling
   thread runs — the operation that is about to hand the terminal to a program — and no other.

## Consequences

- Proof: `crates/ono-cli/tests/progress_pty.rs::should_never_draw_a_background_jobs_progress_over_the_line_being_edited`
  starts `apply … &` whose program sleeps two seconds, types at the prompt meanwhile, and finds no
  progress anywhere after the job started and the typed line intact.
- The prompt's job summary (ADR-1187) is the background job's only presence at the prompt.

## Alternatives considered

- **Draw a background job's progress above the prompt.** Rejected: that is a region over the
  editor, which v0.7 leaves to v0.8's Deck, and §18.6 asks only for a compact job summary.
