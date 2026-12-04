# ADR-1344: What was waiting when a paste ended is the paste's, and a key after it is a key

- Status: accepted — amended by ADR-1391 (no key ends the tail of a paste; only the end of what was waiting does)
- Date: 2026-12-03
- Spec refs: v0.7 §20.5, §44.5, §21.1
- Issues: DELTA-REV SF2 and SF3 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Supersedes: ADR-1333 (what arrives in the burst of a paste is the paste's)
- Amends: ADR-1145 (a paste ends where the terminal's data ends, not where an end sequence
  inside it says)

## Context

A paste-end sequence inside pasted data cannot be told from the real one: tmux's
`paste-buffer -p` passes ESC through, and the terminal's parser ends the paste there. ADR-1333
made every key within 50 ms of a paste, or of each other, the paste's. The delta review found two
faults in it:

- **SF2.** Only plain keys were absorbed. In raw mode a line feed is Ctrl-J, which the keymap
  binds to Accept, so a forged end followed by LF — `paste-buffer -p -r` keeps LF — ended the
  window and ran both lines.
- **SF3.** The window took keys that were typed: an editor's "send to terminal", vim-slime and any
  program that pastes and then presses Enter with its next write had that Enter turned into a
  pasted newline, and the statement waited for a second Enter. §20.5 asks to *distinguish* a
  paste from typed input; a window that grows while keys keep coming does the opposite.

## Decision

1. **What the terminal already holds when a paste's end is read is the paste's.** The reader
   looks once more with the shortest look it has — one millisecond, which hands over the events
   already parsed and the bytes already readable, and waits for nothing that is not yet written —
   and goes on looking while something is there. The rest of a write that carried a forged end
   is there, because it arrived with the paste.
2. **Inside that tail, CR, LF, Ctrl-J and Ctrl-M are pasted newlines**, a character is text, Tab a
   tab and a further paste is appended. Any other key or a resize ends the tail and is read next,
   as it would have been.
3. **A key written after the paste is a key.** An Enter sent by the next write submits the pasted
   statement under the normal commit rules (§20.5), as it did before ADR-1333.

## Consequences

- `should_not_run_what_follows_a_forged_paste_end_and_a_line_feed` (LF, CR and CRLF) and
  `should_run_a_paste_when_enter_follows_it_in_a_separate_write`
  (`crates/ono-cli/tests/presentation_pty.rs`) hold it at a pseudo-terminal;
  `should_hold_what_follows_a_forged_paste_end_inside_tmux_whatever_its_line_ends`
  (`paste-buffer -p -r` and `-p`), `should_hold_a_multiline_paste_inside_tmux_until_enter_runs_it`
  and `should_submit_a_paste_inside_tmux_on_an_enter_sent_after_it`
  (`crates/ono-cli/tests/multiplexer_pty.rs`) hold it with the real tmux. The two submit tests
  allow a loaded machine a few attempts: a shell that has not yet read the paste when the Enter
  arrives finds the Enter waiting, which is the safe reading.
- Showing a paste no longer waits 50 ms.
- **The limit.** A program that writes the paste and its Enter in **one** write — tmux's
  `paste-buffer -p \; send-keys Enter` in one command, an editor that sends `ESC[200~…ESC[201~\r`
  as one string — is held until a second Enter. At the bytes the shell reads, that write is the
  same as a paste whose data ends in a forged end and a newline: the only difference is the
  terminal's real end sequence after it, which the terminal reader discards as an unknown key
  without telling the shell. The shell takes the reading that runs nothing a person has not seen.

## Alternatives considered

- Keeping the 50 ms window and adding Ctrl-J to it — rejected: it fixes SF2 and keeps SF3.
- Asking for nothing more after the end (`poll` with a zero timeout) — the terminal reader
  answers a zero timeout without looking at the terminal, so the rest of the forged write was
  not seen; that is why ADR-1333 rejected it. The one-millisecond look is the "look, but do not
  wait" the reader can do.
- Recognising the terminal's real end sequence after a forged one — rejected for now: the
  terminal reader drops it before the shell sees an event, and reading the terminal's bytes
  beside that reader is a second parser of the input.
