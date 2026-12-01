# ADR-1166: A live stream and a picker at a terminal that is not driven keep their outcome

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariants 3, 4), §4.8, §5.6, §18.3, §43.1, §43.2, §46.1, §46.3; v0.2 §4.6,
  §18.3; v0.4 §27.2, §29.3
- Issues: #228
- Supersedes: ADR-1144 in part (decision 4: "a live unbounded stream is refused with
  `stream.unbounded_operation` and its hint as off a terminal", "the spatial picker is not opened
  (the selector's refusal lists the candidates instead)")
- Canonical earlier contracts: ADR-0024 (in-place rendering is a presentation; "a live view
  degrades to a plain event stream with no special case"), ADR-0034, ADR-0954
- Decided by: agent (autonomous)

## Context

ADR-1144 decision 4 made every in-place repaint ask `cursor_movement()`. Two of them did more
than repaint: a live unbounded stream at the end of a line was **refused** (exit 1,
`stream.unbounded_operation`, "a live stream needs a representation when nobody is watching it")
and an ambiguous spatial selector was **refused** instead of asking. So `--plain`,
`render.tty = plain`, `TERM=dumb` or an unknown `TERM` turned `watch process` at a real terminal
from a view that runs until interrupted into a failure (F1-ARC B1). v0.7 §2 invariants 3/4 and
§43.1 forbid commands branching on the presentation profile; §43.2 forbids presentation
overwriting the exit code; §5.6 asks for the simpler safe projection; §46.3 requires that
"existing `watch`/live-view behavior is not regressed". Before v0.7 the refusal's condition was
"standard output is not a terminal", and nothing else.

## Decision

1. **Where the values go decides the outcome; the profile decides only the drawing.** A live
   unbounded stream at the end of a line is refused exactly where it was before v0.7: when it is
   captured or standard output is not a terminal (ADR-0954). At a terminal it runs until it ends
   or is interrupted, whatever the profile.
2. **At a terminal whose output may not be repainted, a live stream is appended, not redrawn.**
   The frame rule of ADR-0024 stays — at most one frame per interval, none when nothing changed,
   coalesced by object identity — but each frame is written *below* the last one as plain lines:
   the rows that were added or changed since the previous frame, as a plain table with its
   header, and one line `removed <identity>` per row that left. No cursor movement, no region
   clear, no colour where the profile has none. The scrollback is the history of the stream, as
   `top -b` writes it.
3. **An ambiguous selector at a terminal whose output may not be repainted asks by number.**
   The candidates are listed once, numbered from 1, each with the row the picker shows, and the
   shell reads one line: a number in range chooses that candidate, anything else (an empty line,
   Ctrl-D) keeps the selector unresolved and its refusal follows, as Esc does in the picker. A
   script or a redirected session still never sees a question (v0.4 §29.3).

## Consequences

- `watch process` under `--plain`, `TERM=dumb` or no `TERM` keeps running and is ended by Ctrl-C
  with the same status as at a rich terminal; `enter <ambiguous>` asks the same question in both.
- Proofs: `crates/ono-cli/tests/presentation_pty.rs::should_keep_a_live_stream_running_at_a_terminal_whatever_the_profile`,
  `crates/ono-cli/tests/presentation_pty.rs::should_end_a_live_stream_with_the_same_status_whatever_the_profile`
  and `crates/ono-cli/tests/spatial_interactive.rs::should_ask_by_number_when_a_selector_is_ambiguous_at_a_plain_terminal`.
- `docs/ACCEPTANCE.md` §4.13.16 "§46.1 Renderer-independent semantics" names these proofs
  beside the serialiser one.

## Alternatives considered

- **Repaint the whole table each frame, appended.** A busy `watch process` would print a full
  screen four times a second; only what changed carries information.
- **Fall back to the serialised event stream (`to jsonl`).** That is the machine representation
  ADR-0954 offers a pipe; a person at a plain terminal asked for a human one.
- **Keep the refusal and call it a spec deviation.** The refusal has no reason left once a plain
  projection exists, and §5.6 asks for that projection.
