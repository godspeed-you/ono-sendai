# ADR-1216: The rows of ADR-1127's crosswalk and inventory that #236 closes

- Status: accepted — amended by ADR-1313 (the "in-place repaint" row: six writers, one per phase, not two owners)
- Date: 2026-12-01
- Spec refs: v0.7 §48.1, §48.2; v0.7 §7.9, §18, §19, §41.3, §45.8
- Issues: #236
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1186 … ADR-1190

## Context

ADR-1127 routes three crosswalk rows (progress, child terminal handoff, live in-place updates), six
inventory rows of part a (A1–A6), the "in-place repaint" row of part f and two defects of part g to
#236. Each is closed by the increment that delivers it and said so here, as ADR-1162 and ADR-1198
did for #226, #227 and #233.

## Decision

The rows stand as follows after #236:

| ADR-1127 row | Was | Now | Proof |
|---|---|---|---|
| crosswalk progress (§7.9, §18.3) | absent as a live fact; Appendix E.4's summary after the outcome | **delivered**: the executor reports the counts of its own loops (`ApplyRequest::reporting_progress`), drawn as the host `Progress` node, transient, never a percentage (ADR-1186) | `crates/ono-cli/tests/progress_pty.rs` |
| crosswalk child terminal handoff (§19.4, §41.3) | partial: only termios restored; no recovery command | **complete**: the safe modes are restored after every program that had the terminal (ADR-1189); `set terminal sane` restores the rest (ADR-1190) | `crates/ono-cli/tests/handoff_pty.rs` |
| crosswalk live in-place updates (§18.4) | partial: three copies of one repaint | **one owner**: `live::Region`, handed out by the profile (ADR-1188); `fg` appends where it may not repaint | `crates/ono-cli/tests/live_render.rs`, the watch and job suites unchanged |
| A1 `view.rs` `ESC[nA ESC[0J` | O | **closed**: drawn by the region; the theme and `NO_COLOR` half was #228's | `crates/ono-cli/tests/view.rs` |
| A2 `live.rs` | O | **closed**: the region is the one writer of the sequence | `crates/ono-cli/tests/watch_live.rs` |
| A3 `context_jobs.rs` | O | **closed**: drawn by the region | `crates/ono-cli/tests/jobs_attach.rs` |
| A4–A6 the spatial picker's `\r ESC[J`, `ESC[nA \r` | O | **legitimate**: the picker is a question asked in raw mode, not a live update. It opens only where the profile's `interactive_views()` holds, composes each frame in one sanitising function (`picker_screen`) and returns to the top of its own drawing, a protocol the region does not have; where output may not be repainted it asks by number (ADR-1166) | `crates/ono-cli/tests/spatial_interactive.rs` |
| part f "in-place repaint" | five sites | **two owners**: `live::Region` for output that is repainted, and the editor's `Renderer` for the line being typed (ADR-1158); the picker as above | as above |
| part g: `view` cannot be left with Ctrl-C, writes `\n` in raw mode | defect | **closed**: Ctrl-C leaves with 130 and nothing picked; the region returns the carriage in raw mode | `crates/ono-cli/tests/view.rs::should_leave_the_view_on_ctrl_c_with_the_interrupt_status_and_no_pick`, `::should_draw_every_line_of_the_view_from_the_first_column` |
| part g: only termios is restored after a child; no recovery command | defect | **closed** (ADR-1189, ADR-1190) | `crates/ono-cli/tests/handoff_pty.rs::should_recover_the_terminal_after_a_child_left_it_raw` |
| crosswalk jobs in prompt (§18.6) | partial after #231: a count | **complete**: stopped and failed jobs named in words (ADR-1187) | `crates/ono-cli/tests/prompt_context.rs::should_say_which_jobs_are_stopped_or_failed` |

## Consequences

- ADR-1127's table is not edited (accepted ADRs are history); this record is where a reader finds
  the rows' state after #236.

## Alternatives considered

- **Route the spatial picker through the region too.** Its frame returns the cursor to its top so
  the next key redraws in place, and it is drawn in raw mode; folding that into the region would
  give the region a second protocol for one caller, which is the duplication this row was about.
