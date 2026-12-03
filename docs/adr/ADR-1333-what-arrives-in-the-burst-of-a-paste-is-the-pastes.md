# ADR-1333: What arrives in the burst of a paste is the paste's

- Status: superseded by ADR-1344 (what was waiting when a paste ended is the paste's, and a key after it is a key)
- Date: 2026-12-03
- Spec refs: v0.7 §20.5, §44.5
- Issues: FINAL-SEC N3 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1145 (a paste ends where its burst ends, not only where the terminal says)

## Context

Bracketed paste (ADR-1145) makes a pasted newline wait for Enter. The terminal marks the end of a
paste with `ESC[201~`, and the shell cannot tell that sequence inside the pasted data from the
real one. Modern emulators strip ESC from what they paste; tmux's `paste-buffer -p` does not. A
paste holding `ESC[201~` and a newline ended early, and the rest arrived as typed keys: its
newline was Enter, and `raw touch PWNED` ran.

## Decision

The keys that follow a paste within 50 ms of it, or of each other, are the paste's: a character
is text, Enter a pasted newline, Tab a tab, and a further paste is appended. Anything else — a
movement key, a control combination, a resize — ends the burst and is read next, as it would
have been. The rest of one write arrives within a few milliseconds; a person's own next key
does not arrive within 50 ms of a paste.

## Consequences

- A forged end inside a paste leaves the rest of the paste in the editor, held like any pasted
  newline, until the person presses Enter or abandons it: `should_not_run_what_follows_a_forged_paste_end_inside_a_paste`
  (`crates/ono-cli/tests/presentation_pty.rs`).
- Showing a paste waits up to 50 ms for the rest of its burst.

## Alternatives considered

- Only the keys already waiting when the paste is read — rejected: the rest of the burst was not
  yet readable at that moment in the reproduction.
- Refusing a paste that holds an end sequence — impossible: the shell never sees it, the
  terminal's own parser ends the paste there.
