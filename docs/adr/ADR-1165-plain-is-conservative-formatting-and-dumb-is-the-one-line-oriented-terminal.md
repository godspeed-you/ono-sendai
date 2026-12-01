# ADR-1165: Plain is conservative formatting; a dumb or unnamed terminal is the one line-oriented terminal

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariants 3, 4), §4.4, §4.6, §4.7, §4.8, §16.4, §20.2, §20.5, §43.1,
  §44.5, §46.3
- Issues: #228
- Supersedes: ADR-1144 in part (decision 1's "`--plain` (`render.tty = plain`) … answer no" for the
  line editor, and "(or `render.tty = rich`)"; decision 2 for `--plain`); ADR-1141 in part
  (decision 1's "An **absent** `TERM` is not evidence either way … so it keeps v0.6's behaviour
  (capable) at the least colour depth, sixteen")
- Decided by: agent (autonomous)

## Context

The independent architecture review of the v0.7 foundation (F1-ARC S4, S5, S6) found three
places where the profile of ADR-1141/ADR-1144 does not match v0.7:

- **`--plain` removed the line editor.** ADR-1144 sent every profile without cursor movement to
  the terminal's own line discipline, and `--plain` was one of them: no history recall or search,
  no completion, and Ctrl-C could not abandon a statement continued with `..` — the cooked
  terminal flushed the physical line, the shell noted the interrupt, `read_line` retried, and the
  accumulated statement survived to be run by Ctrl-D. v0.7 §4.4: "Plain TTY presentation is the
  same interactive shell with conservative human formatting." §16.4 keeps conventional history
  "available according to existing shell behavior"; §46.3 requires that "Ctrl-C/Ctrl-D behavior is
  not changed by presentation"; §44.5 that power users are not punished.
- **An explicit override beat `TERM=dumb`.** `--color=always` and `render.tty = rich` coloured and
  drove a dumb terminal. §4.8: "For `TERM=dumb`, Ono MUST use a plain, line-oriented presentation
  and MUST NOT emit color or cursor movement." ADR-1144 allowed the `rich` override without a spec
  deviation.
- **An absent `TERM` was read as a capable terminal** — sixteen colours, cursor addressing,
  bracketed paste and the cursor-position query. §20.2: "If a capability is not known, Ono SHOULD
  choose the safer fallback." ADR-1141's evidence was that `docker run`, `script(1)` and `su -`
  leave a real terminal without `TERM`; the review checked it: `docker run -t` sets `TERM=xterm`,
  `su -` keeps `TERM`, `script(1)` inherits the caller's. What remains without `TERM` is a process
  started by something that did not describe the terminal — the case §20.2 is written for.

## Decision

1. **`render.tty = plain` (`--plain`) is a formatting choice.** It removes colour, rich decoration
   and transient guidance from what Ono shows, and every view that would repaint its *output* in
   place takes its line-oriented projection (ADR-1166). It does not change the editor: at a
   terminal that can be driven, the line editor — history recall and search, completion, Ctrl-C
   abandoning the statement — stays, painted without colour. The profile answers the two
   questions apart: `TerminalProfile::cursor_movement()` (output may be repainted in place: rich
   styling at a stdout terminal) and the new `TerminalProfile::line_editing()` (the line editor may
   drive the input line: standard input and output are a terminal that is not dumb, whatever
   `render.tty` says). Bracketed paste belongs to the editor and follows `line_editing()`.
2. **A dumb terminal wins over every override.** At a terminal that is dumb, `render.tty = rich`
   (`--rich`) and `render.color = always` (`--color=always`) colour nothing and move nothing on
   that terminal. `--color=always` keeps colouring a stream that is *not* that terminal — a pipe —
   which is what it is for (`ono --color=always -c … | less -R`). `render.tty = rich` therefore means
   "rich wherever the terminal can be driven", the same as `auto` today.
3. **An absent `TERM` is an unknown terminal**, read as `TERM=unknown` is: dumb, no colour, no
   cursor addressing, no bracketed paste, no cursor-position query, ASCII. Whoever starts Ono at a
   real terminal and wants it driven names it, as every terminal emulator, `ssh -t`, `docker run
   -t`, tmux and screen do.
4. **The line-oriented session is the dumb terminal's** (ADR-1144 decision 2, now only there and
   at a redirected standard output), and Ctrl-C abandons the statement being read: the pending
   `..` continuation is discarded and a fresh prompt is written, as the editor does.

## Consequences

- `--plain` at a capable terminal: no SGR colour anywhere, the editor's own cursor movement on the
  input line only, history and completion as at a rich terminal.
- Test changed with this ADR, in its commit:
  `crates/ono-cli/tests/presentation_pty.rs::should_keep_an_interactive_session_line_oriented_when_plain_is_asked_for`
  asserted that `--plain` wrote no escape sequence at all, the line editor's included; it becomes
  `should_keep_the_line_editor_without_colour_when_plain_is_asked_for` (history recall works, no
  colour is written). `crates/ono-render/tests/capabilities.rs::should_choose_the_safer_value_for_an_unknown_capability`
  asserted the capable reading of an absent `TERM`; it now asserts the safer one.
- New proofs: `presentation_pty.rs::should_abandon_a_continued_statement_on_ctrl_c_at_a_dumb_terminal`,
  `presentation_pty.rs::should_emit_no_colour_or_cursor_movement_at_a_dumb_terminal_whatever_is_forced`,
  `presentation_pty.rs::should_treat_a_terminal_without_term_as_unknown`,
  `capabilities.rs::should_let_a_dumb_terminal_win_over_every_override`.
- A PTY test or acceptance case that wants a capable terminal states `TERM` (case 150 already did).

## Alternatives considered

- **Keep `--plain` line-oriented and add the editor's history to it.** That rebuilds the editor
  on the line discipline; the editor already is the conservative implementation, it only needs to
  be painted without colour.
- **Let an explicit `--color=always` win at `TERM=dumb`, recorded as a spec deviation.** §4.8 is a
  MUST, and a person who really has a capable terminal fixes `TERM` rather than overriding it per
  command.
- **Absent `TERM`: no colour and no queries, but cursor addressing kept.** A terminal whose kind
  nobody stated cannot be promised cursor addressing either; half a guess is still a guess.
