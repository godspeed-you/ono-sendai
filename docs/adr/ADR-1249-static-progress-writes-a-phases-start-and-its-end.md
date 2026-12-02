# ADR-1249: Static progress writes a phase's start and its end

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §18.3, §29.3, §46.6
- Issues: #236 (review R-REV item 2)
- Decided by: agent (autonomous)
- Amends: ADR-1186 (the static form)

## Context

§18.3 allows "a bounded transient progress line/region", and §29.3 asks for a static alternative
to motion. ADR-1186's static form — reduced motion, or `render.progress = on` where the terminal
cannot be driven — wrote one permanent line per change of the count: an apply of N actions left
about 2N lines in scrollback, so the static form was not bounded.

## Decision

The static form writes a line when a phase begins (`Applying  0/12`) and when it ends
(`Applying  12/12`), and nothing in between: at most two lines per phase, whatever the number of
actions. A phase that ends without its last count (a failure stops it) has written its start
only; the result says what happened. The in-place form is unchanged.

## Consequences

- An apply leaves at most six static lines — preparation, application and verification — however
  large the plan. Proof: `crates/ono-cli/tests/progress_pty.rs::should_write_a_bounded_number_of_static_lines_however_many_actions_there_are`
  (three actions: `Applying  0/3` and `Applying  3/3`, never `1/3` or `2/3`), and
  `should_write_progress_once_per_step_without_redrawing_under_reduced_motion`.

## Alternatives considered

- **One line per action.** Rejected: unbounded, which is the finding.
- **A line every N seconds.** Rejected: a clock in scrollback is motion by another name, and the
  count of done steps is what the person reads.
