# ADR-1464: A program run from the Deck gets a clear main screen, and a refused take-back ends the Deck

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §14.4, §16.3, §16.4, §17.3, §41.6; ADR-1451, ADR-1459
- Decided by: agent (autonomous)

## Context

ADR-1459 decides when the Deck waits for a key after a program: when the main screen's cursor
stands elsewhere after the program than before it. Dogfooding found the gap in that rule: once the
main screen is full, a program's output scrolls it and the cursor ends on the row it started on,
so the Deck went straight back and the output was never seen. The independent lifecycle review
found that a refused re-acquisition after F4, Ctrl-Z or a continue was ignored, so the Deck went on
drawing on a terminal it did not hold.

## Decision

1. Before a program gets the terminal, the Deck scrolls what the main screen shows up into the
   terminal's scrollback — from the last row, one line feed per row in use — and puts the cursor at
   the top-left corner. A program then starts on a clear screen, as after `clear`, the earlier
   output stays in the scrollback, and any output moves the cursor, so ADR-1459's rule holds on a
   full screen too.
2. A program that leaves its last screen on the main screen — `ls`, and `top`, which draws on the
   main screen rather than the alternate one — is followed by `-- press any key to go back to the
   Deck --`; one that restores the screen it found — `vim`, `less` — returns straight to the Deck.
   The guide says so in those words.
3. F4 shows the main screen until any key (it read a whole line before), and its prompt line is
   erased again, as the key wait after a program erases its own.
4. When the terminal cannot be taken back after F4, Ctrl-Z or a continue, the Deck ends as on any
   other host failure: the terminal restored, a one-line note, the session in the normal shell.
   `ONO_TEST_LEASE_FAULT=reacquire:<step>` injects a fault into a re-acquisition only, so the test
   can reach that path after the Deck has opened.

## Consequences

- The terminal's scrollback holds each program's output in order, as with an ordinary shell.
- Tests: `deck_handoff.rs::should_wait_for_a_key_after_output_on_a_full_main_screen`,
  `deck_failure.rs::should_end_the_deck_when_the_terminal_cannot_be_taken_back`; acceptance case
  636 expects `top` to wait for a key.

## Alternatives considered

- Asking the terminal for its contents to see whether output appeared. Rejected: there is no
  portable query for screen contents.
- Always waiting for a key. Rejected: after `vim` or `less` the key is pure friction.
