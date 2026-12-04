# ADR-1426: `tail file` holds a bounded window and a bounded line

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §18.2; v0.4.1 §22.2; ADR-0083, ADR-0241
- Decided by: agent (autonomous)

## Context

`tail file` read the whole file for its initial window, held an unterminated appended line
without bound, and found each line by scanning the held buffer from its start and draining it per
line, so a burst of short lines cost time quadratic in the burst. Anyone who can append to a file a
user follows — a shared log — could make the shell's memory grow with one long line, or its CPU
with a flood (#329).

## Decision

- **Window.** The existing lines are read backwards from the end in 64 KiB chunks, until the
  window holds one line end more than the lines it keeps, or the start of the file, or
  `READ_MAX_BYTES` (128 MiB, ADR-1425). A file that cannot seek (a FIFO) is read forwards keeping
  only the last `READ_MAX_BYTES`. A line the window starts inside is not shown.
- **One line is at most `TAIL_LINE_MAX_BYTES` (1 MiB) per value.** A longer line, whether it was
  in the window or appended later, is delivered as consecutive values of at most 1 MiB; an
  unterminated line is delivered a bound's worth at a time as it reaches the bound, so no more
  than that is ever held of it. No byte is dropped. 1 MiB is also the protocol's frame payload, so
  a larger line value could not cross a remote link.
- **Each read is scanned once.** Pending bytes hold no line end, so only newly read bytes are
  scanned, and the lines a read completes are removed from the buffer in one step after they are
  delivered.

## Consequences

- A consumer that wants whole lines longer than 1 MiB sees them in parts; the alternative was to
  hold them whole, which is the defect.
- `tail file --lines N` on a file whose last N lines exceed 128 MiB shows the lines that fit.
- Test: `crates/ono-provider-linux/tests/file.rs::should_hold_at_most_a_bounded_part_of_a_line_and_deliver_a_flood_of_lines_in_order`
  asserts the bound on every value and the order of a 20,000-line burst. The CPU half of #329 is a
  complexity property, not asserted against a clock (AGENTS.md §11); the perf gate's file rows
  measure it in Phase B.

## Alternatives considered

- Refusing an over-long line with `resource.byte_limit` — ends the follow, which lets whoever
  writes the log end the reader's tail.
- Dropping the over-long part — loses data silently (spec §12.2).
