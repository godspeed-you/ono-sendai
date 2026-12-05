# ADR-1465: Where the Deck departs from ADR-1454, ADR-1455 and ADR-1456, and what it bounds

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §5.6, §9.5, §11.1, §20.2, §28.2, §31.1, §32.1; ADR-1453 … ADR-1456, ADR-1461
- Decided by: agent (autonomous)

## Context

The independent architecture review of the candidate compared each ADR's decisions with the code
and found points where the code does something else, some deliberately and some not recorded
anywhere. Accepted ADRs are not rewritten (AGENTS.md §8); this one states the rules that now hold,
and the earlier ADRs' status lines point here.

## Decision

1. **Nesting (amends ADR-1454 decision 4).** The Deck sets `ONO_DECK` to its own process id, not
   `1`. `ono deck` refuses as nested only when that process is one of its ancestors; a value that
   is no process id counts as inside. A tmux or screen server started from a Deck inherits the
   variable but not the ancestry, so its panes can start a Deck of their own.
2. **Errors and progress (amends ADR-1455 decision 3).** There is no reporter hook: a structured
   error reaches the Deck as the text the reporter writes to standard error, which the capture
   carries into the diagnostics strip under the command line (inset, marked `!!` without colour).
   A progress line is shown there as its latest state: a carriage return inside a captured line
   starts the line again, as on a terminal. Errors keep their structure where it is observable —
   in the command's status and in history — and the text is the same as at the prompt.
3. **Input while a command runs (supersedes ADR-1455 decision 6).** ADR-1461 decision 2 holds: one
   line typed while a command runs waits and runs after it; a second is refused with a notice.
4. **Wide tables (supersedes ADR-1456 decision 4's Left/Right).** The result view has no
   horizontal scrolling. A table wider than the result view drops its least important columns and
   says which (`hidden at this width`, v0.7 §15.4), and Enter shows every field of the selected row;
   Left and Right are not bound in a view.
5. **Captured output is bounded (§31.1, §32.1).** What a native command or a job writes while the
   Deck owns the terminal waits for the host in at most 256 KiB per stream; a writer faster than
   the host loses what does not fit, and the text says how many bytes were not kept. A captured
   line is cut at 4 KiB and says so; the text view keeps the last 5,000 lines. Nothing that writes
   is ever blocked by the Deck. Output that arrives while a full-screen view is mounted is kept and
   does not close the view.
6. **The core build (ADR-1453's consequence).** `xtask/tests/deck_evidence.rs::should_keep_the_deck_out_of_the_core_build`
   is the check ADR-1453 promised: the `core` feature enables nothing, and only the deck, spatial
   and KUANG/11 tiers enable `ono-view-host`, the lease's fault injection or the job-control
   hand-over hook. The core binary stays under its budget (case `613-core-build-has-no-deck`, the
   CI core job).

## Consequences

- ADR-1454, ADR-1455 and ADR-1456 carry a status line naming this ADR for the decisions above.
- Tests: `crates/ono-cli/src/deck/entry.rs` (ancestry), `deck_views.rs::should_keep_the_last_state_of_a_line_a_program_redraws`,
  `deck_failure.rs::should_stay_bounded_under_a_flood_of_output`,
  `deck_views.rs::should_keep_a_mounted_view_open_when_a_job_prints`, the core check above.

## Alternatives considered

- A reporter hook that hands the host structured errors. Rejected for v0.8: the reporter writes the
  same text at the prompt, the Deck shows it as text, and a second path would be one more place
  where the two presentations could differ.
- Horizontal scrolling of the drawn lines. Rejected: it shows half a column and hides which
  columns exist; the v0.7 table already decides what fits and names what it left out.
