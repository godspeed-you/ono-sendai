# ADR-1290: A resize redraws a frame of more than one row, and leaves a bare prompt for the next key

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §9.6, §10.5, §45.4, §46.2
- Issues: #232 (T-REV S8), #230 (R-REV item 12)
- Decided by: agent (autonomous)
- Amends: ADR-1233 decision 2

## Context

Two decisions made on parallel branches met in the merge of `implementation` into
`implementation-v070-rfix`:

- ADR-1233 (interaction remediation) made a resize an input of its own and drew the frame again
  at once for the new size, so a guidance region sized for a taller window could not scroll its
  rows, and the edited line, into the scrollback (§10.5).
- R-REV item 12 (rich remediation) made `presentation_pty.rs::should_keep_committed_output_and_the_prompt_across_a_resize`
  and case 523 prove that a burst of twenty-one resizes while the prompt waits writes nothing at
  all: §45.4 coalesces a resize storm, and a prompt waiting on the keyboard lays nothing out until
  something needs the width.

On the merged tree the burst drew the bare prompt again for every size that differed from the
last one, and the R-REV test failed.

## Decision

1. A resize draws the frame again at once only when the last frame held more than one row — a
   guidance region, a completion listing, a wrapped or multiline line. Those rows are what a
   smaller window would scroll into the scrollback, which is what ADR-1233 prevents.
2. A frame of one row — the bare prompt and a short line — is left as the terminal shows it. The
   next key draws it, for the size the terminal has then (ADR-1233 decision 1: the size is read
   before every frame).
3. Decisions 1 and 3 of ADR-1233 stand: the size is read per frame, and nothing is reflowed by the
   shell.

## Consequences

- `presentation_pty.rs::should_keep_committed_output_and_the_prompt_across_a_resize` and case 523
  (no byte during a burst at a bare prompt) and `guidance_pty.rs::should_leave_no_guidance_row_in_scrollback_when_the_terminal_shrinks_under_it`
  (an open region redrawn for the shrunken window) hold together.
- A bare prompt wider than a window narrowed under it shows as the terminal leaves it until the
  next key; the key's frame is drawn from the start of the line, at the new width.

## Alternatives considered

- **Redraw every resize and drop the R-REV test.** Rejected: it deletes a proof of §45.4, and the
  redraw of a single row changes nothing a smaller window would push into the scrollback.
- **Debounce the burst and redraw once after it.** Rejected: a timer in the editor's input loop for
  a frame that needs no redraw; the region, which does need it, is redrawn per resize at a cost
  ADR-1233 already accepted.
