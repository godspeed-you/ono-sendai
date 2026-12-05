# ADR-1459: What a program printed stays readable, and the Deck suspends like a job

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §16.3, §16.4, §17.2, §17.3, §17.5, §28.3, §39.11, §39.12; ADR-1451, ADR-1455
- Decided by: agent (autonomous)

## Context

Every program the Deck runs with the terminal (ADR-1455 decision 4) writes to the terminal's main
screen, which the Deck's alternate screen covers again the moment the program ends. For `vim` or
`top` that is right: they leave nothing behind on purpose. For `ls`, `git status` or `cat`, the
most common commands, it hides the answer behind a key (F4). The first dogfood pass of the vertical
slice showed exactly that. §16.4 forbids claiming a captured result for that output, and §28.5 an
emulated terminal pane; neither forbids letting the person read the real terminal before the Deck
returns.

§17.2 asks the Deck to suspend like a job when the user suspends Ono, and §17.3 to come back with a
full redraw on `SIGCONT`. Ono ignores `SIGTSTP` as every interactive shell does, and the Deck's raw
input turns Ctrl-Z into a key.

## Decision

1. **Wait when a program printed.** Before a job gets the terminal the host asks the terminal where
   the main screen's cursor stands (`ESC [ 6 n`); after the shell takes it back it asks again. If
   the cursor moved, the program wrote to the main screen, and the host writes
   `-- press any key to go back to the Deck --` there and waits for one key before it takes the
   screen back. A program that restores the screen it found — `vim`, `less`, `top`, anything on the
   alternate screen — leaves the cursor where it was and returns without a key. A terminal that
   does not answer the question never waits.
2. **The primary view says what happened** — the program, its status and its time — and F4 shows
   the main screen again; no result is claimed for it (§16.4).
3. **Ctrl-Z suspends the Deck** when the command line has the focus and no command runs: the host
   steps aside as for a job (the lease handed off, the standard streams back), and the process
   stops itself with `SIGSTOP`, so the parent shell's job control has it. Where Ono is the session
   leader — a login shell, with no shell above it to resume it — Ctrl-Z is refused with a notice.
   Ctrl-Z while a command runs is ignored, as at the normal prompt.
4. **`SIGCONT` restores** (§17.3): a continued Deck — after its own Ctrl-Z or a `SIGSTOP` from
   elsewhere — re-reads the terminal's size, re-applies every mode of its lease and redraws in full,
   keeping the draft, the focus and the slots.

## Consequences

- PTY tests cover a program that prints (one key returns), a full-screen program (no key), Ctrl-Z
  with the parent's attributes checked while stopped, and a `SIGSTOP`/`SIGCONT` pair from outside.
- The cursor question costs one round trip before and after a program; it is bounded by crossterm's
  wait and asked only while the Deck owns no screen.

## Alternatives considered

- Always wait after a program (the `mc` and `lf` habit). Rejected: one more key after every `vim`.
- Never wait (the slice's first behaviour). Rejected: the most common commands looked as if they
  printed nothing.
- Capture short programs through a pty. Rejected: a terminal emulator (§28.5, §46.4).
