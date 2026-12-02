# ADR-1281: a prompt frame is never erased from the screen's home position

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §4.10, §10.4, §36.10, §46.2, §46.3
- Issues: #239 (found while proving §46.3's tmux scenario; staged in `docs/STATE.md`)
- Canonical earlier contracts: ADR-1278 (a live region leaves the line that started it on the
  screen), ADR-1277 (tmux, screen and SSH are proved with the real programs)
- Decided by: agent (autonomous)

## Context

The line editor (`ono_editor::Renderer::draw`) began every frame by moving to the first column of
the frame's first row and erasing to the end of the screen (`ESC[1G`, `ESC[J`). When the prompt
stands on the screen's first row — after Ctrl-L, or in a fresh pane — that erase starts at the
screen's home position, and tmux (3.3 and later, `scroll-on-clear` on by default) treats an
erase-below from the home position as a clear of the whole screen and moves the screen into its
history. Every keystroke redraws the frame, so every keystroke left one copy of the prompt line in
tmux's history: fourteen keys, fourteen lines. v0.7 §10.4 asks that editing "render without
corrupting prior scrollback". The guidance region is drawn as part of the same frame and had the
same fault; the progress line erases with `ESC[K` only, which no terminal scrolls.

ADR-1278 cured the live view by keeping its region off the first row. A prompt cannot be kept off
it: Ctrl-L puts it there on purpose.

## Decision

A frame never erases from the screen's home position. It erases its first row as a line
(`ESC[2K`), then everything below from that row's second column (`ESC[2G`, `ESC[J`), and returns
to the first column before it paints. The second erase starts one column right of where the first
row's erase already covered, so together they clear exactly what `ESC[1G ESC[J` cleared, and the
erase-below never starts at row 0, column 0 — tmux scrolls nothing into its history. The bytes are
standard ECMA-48 sequences every terminal the shell supports already understands; no terminal is
asked what it is (§4.10).

Ctrl-L's own `ESC[2J` is unchanged: a clear is what the person asked for, and tmux keeping the
cleared screen in its history once is tmux's documented answer to it.

## Consequences

- Typing, editing and the guidance region at the first row under tmux add nothing to tmux's
  history. `crates/ono-cli/tests/multiplexer_pty.rs::
  should_keep_each_keystroke_out_of_tmux_history_when_the_prompt_is_on_the_first_row` holds it with
  the real tmux, and case `557-multiplexer-smoke` holds it through tmux, GNU screen and SSH in the
  container (`PROVED <mode>-history`).
- A terminal one column wide clamps `ESC[2G` to the first column, where the erase-below starts at
  home again; such a terminal cannot show a prompt either, and nothing is done for it.
- Any other region drawn over its own previous frame must keep to the same rule: erase from the
  home position only to clear the screen on purpose.

## Alternatives considered

- Save the cursor, step one row down, erase below, restore (`ESC 7`, `ESC[B`, `ESC[J`, `ESC 8`) —
  correct too, but it spends the terminal's single saved-cursor slot and depends on `ESC[B`
  stopping at the last row; the column step needs neither.
- Erase each row of the previous frame with `ESC[2K` — needs the previous frame's height kept
  across a resize and a wrapped line, which the renderer does not reliably know; a frame that
  grew taller than it remembers would leave stale rows.
- Paint first, then `ESC[K` after each line and `ESC[J` after the last — an erase at a line's
  pending-wrap position deletes the line's last character on xterm-like terminals.
- Turn tmux's `scroll-on-clear` off — not the shell's option to change; it belongs to the person's
  tmux configuration.
