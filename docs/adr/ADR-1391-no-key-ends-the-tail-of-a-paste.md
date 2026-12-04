# ADR-1391: No key ends the tail of a paste; only the end of what was waiting does

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §20.5, §44.5, §21.1
- Issues: RE-REV S1 (the bounded re-review of `b5ea5b01..788f66d8`)
- Decided by: agent (autonomous)
- Amends: ADR-1344 (decision 2: "any other key or a resize ends the tail")

## Context

ADR-1344 decision 1 says that what the terminal already holds when a paste's end is read is the
paste's. Its decision 2 then let any key that is neither text nor a newline end that tail and be
read next — and everything still waiting behind that key was read as typed. The re-review
reproduced it with tmux's `paste-buffer -p -r`: `harmless ESC[201~ \x15 raw touch PWNED \r`
had Ctrl-U wipe the pasted text, and the command ran with no Enter from the person. Backspace and
Left (`ESC[D`) before the line did the same. Decision 2 contradicted decision 1: the key and the
command after it arrived in the same write as the paste.

## Decision

1. **Once a paste's end is read, the reader drains everything that is waiting**, with the same
   one-millisecond look as ADR-1344, and nothing it reads ends the drain. Only input that arrives
   after the waiting input is exhausted is typed input.
2. **Inside the tail:** a character is text; CR, LF, Ctrl-J and Ctrl-M are pasted newlines; Tab
   is a tab; a further paste is appended. **Every other key — Ctrl-U, Backspace, an arrow, Esc,
   Alt-anything, Ctrl-C — is dropped.** It is not kept as text: a control character in the
   prompt's text would be one more character the drawing has to make visible, for no person who
   meant it, and a key that arrived in the paste's write was not pressed by anyone.
3. **A resize read inside the tail is kept for the next read** (the latest one wins) and the
   drain goes on; mouse and focus reports are dropped.
4. ADR-1344 decision 3 is unchanged: an Enter written after the paste is a key and submits it.

## Consequences

- `should_hold_what_follows_a_forged_paste_end_and_an_editing_key_inside_tmux`
  (`crates/ono-cli/tests/multiplexer_pty.rs`: real tmux, `paste-buffer -p -r`, Ctrl-U,
  Backspace, Left and Tab each followed by a command and CR) and
  `should_not_run_what_follows_a_forged_paste_end_and_an_editing_key`
  (`crates/ono-cli/tests/presentation_pty.rs`, the same keys at a pseudo-terminal) hold it;
  ADR-1344's tests hold unchanged. Acceptance case 557 pastes the Ctrl-U variant inside tmux.
- A paste that really holds control characters loses them; a paste's text never did hold them
  usefully, since the line editor draws a control character only as an escape.
- ADR-1344's limit stands: a paste and its Enter in one write are held until a second Enter.

## Alternatives considered

- Keeping the other keys as inert text (`^U`) — rejected: see decision 2; nothing a paste can
  carry is gained by keeping them, and the prompt's visibility rules (ADR-1342) would have one
  more input to cover.
- Ending the tail at a key but holding a CR behind it until a fresh Enter — rejected: the key
  itself (Ctrl-U wiping the pasted text, an arrow moving the cursor into it) is already an edit
  the person never made.
