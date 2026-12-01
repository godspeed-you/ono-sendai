# ADR-1144: A terminal that cannot be driven gets a line-oriented session

- Status: superseded by ADR-1165 and ADR-1166 (in part: `--plain` and `render.tty = rich` in decisions 1 and 2; the refused live stream and the unopened picker of decision 4); and by ADR-1176 (in part: decision 4's `spatial.map.mode = fullscreen` override at a terminal that cannot be driven)
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 9, §4.3, §4.4, §4.8, §10.4, §18.5, §29.5; v0.2 §4.6
- Issues: #228
- Canonical earlier contracts: ADR-0013 (raw mode only while reading), ADR-0861, ADR-1141
- Follows: ADR-1128
- Decided by: agent (autonomous)

## Context

v0.7 §4.8: "For `TERM=dumb`, Ono MUST use a plain, line-oriented presentation and MUST NOT emit
color or cursor movement." The interactive loop asked the cursor position only when `TERM` was
not `dumb`, but its editor still repainted every keystroke with `MoveToPreviousLine`,
`MoveToColumn` and `Clear` — at a dumb terminal, under `NO_COLOR`, and with stdout redirected to
a file while stdin was a terminal (`ono > file`), which wrote cursor motion into the file
(audit `interaction.md` Risk 5). `view`, live tables, `fg` and the spatial picker repainted with
`ESC [ n A ESC [ 0 J` on the same conditions.

## Decision

1. Whether the cursor may be moved is one question, `TerminalProfile::cursor_movement()`: rich
   styling at a stdout terminal that is not dumb (or `render.tty = rich`). `TERM=dumb`/empty/
   `unknown`, `--plain` (`render.tty = plain`) and a redirected stdout all answer no.
2. **Without cursor movement the interactive loop reads lines, not keys.** It writes the prompt
   as plain text (to stdout where stdout is the terminal, to stderr where stdout is a file, so a
   redirected session's file holds only answers), lets the terminal's own line discipline echo and
   edit, and reads until the statement is complete (`..` continuation, the parser's
   `is_complete`). No raw mode, no repaint, no cursor-position query, no bracketed paste.
3. The profile is read again at every prompt, so `set config render.tty plain` takes effect on the
   next line.
4. Every in-place repaint asks the same question: `view` falls back to the plain rendering, a live
   unbounded stream is refused with `stream.unbounded_operation` and its hint as off a terminal,
   `fg` prints the table once, and the spatial picker is not opened (the selector's refusal lists
   the candidates instead). Full-screen views keep their `spatial.map.mode = fullscreen` override.

## Consequences

- A dumb terminal and a redirected session receive no escape sequence from Ono at all.
- Completion, history recall and highlighting are not available without cursor movement — the
  price of a terminal that cannot be driven, and the same as `bash` at `TERM=dumb`.
- Tests: `crates/ono-cli/tests/presentation_pty.rs` (`TERM=dumb`, `--plain`, stdout
  redirected from a terminal, `NO_COLOR` and `--plain` notes inside a pipeline, colour into a
  pipe only on `--color=always`).

## Alternatives considered

- Keeping the editor and stripping its sequences — the editor's model is a repainted frame; a
  frame without cursor control cannot be repainted.
- Refusing to start at a dumb terminal — the user still needs a shell there.
