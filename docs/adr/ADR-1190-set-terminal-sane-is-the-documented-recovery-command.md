# ADR-1190: `set terminal sane` is the documented recovery command

- Status: accepted — amended by ADR-1251 (what it restores, listed; `io.busy` where the terminal belongs to another group)
- Date: 2026-12-01
- Spec refs: v0.7 §2 (invariants 8, 10), §4.8, §19.1, §39.2, §43.1, §43.4, §45.8; v0.2 §7, §27,
  §40.1
- Issues: #236
- Canonical earlier contracts: ADR-0010 and ADR-0020 §9 (`set env` and `set config` are the shell's
  own state, answered by the `set` builtin), ADR-0011 (a native verb is resolved before `PATH`),
  ADR-0068 (every other `set` target is the registry's), ADR-1189 (what is restored automatically)
- Decided by: agent (autonomous)

## Context

v0.7 §45.8: "Ono SHOULD restore known terminal modes on return and provide a documented recovery
command if restoration cannot be automatic." ADR-1189 restores the attributes and the idempotent
modes after every program that had the terminal. It cannot leave an alternate screen a program
left behind — Ono cannot know whether one was entered, and leaving one that was not moves the
cursor on many terminals — and it cannot help a person whose terminal went wrong some other way.
The verb registry has no `reset`, and the target registry no `terminal`.

## Decision

1. **The spelling is `set terminal sane`.** The terminal's modes are the shell's own state, as the
   environment and the configuration are, so the command is a `set` builtin on a new target
   `terminal` (`ono.terminal.set`), registered contract first: `docs/contracts/commands/meta.yaml`,
   `ono.target.terminal` in `targets.yaml` and the capability `terminal.set`. `help`, completion
   and the generated reference read it from the registry. `sane` is the one state it accepts — the
   word `stty sane` made familiar — and anything else is a `type.mismatch` naming it.
2. **No new verb.** `reset` is the obvious word, but a native verb is resolved before `PATH`
   (ADR-0011) and would hide ncurses' `reset(1)`, which people type for exactly this, which ships
   in the acceptance image, and which keeps working in Ono (§19.1, §43.1). §40.1's verb review
   finds an existing verb whose meaning fits: `set` — "modify properties or configuration".
3. **What it does.** It restores the terminal attributes the shell started with, where the shell is
   the terminal's foreground group. Where the terminal can be driven (`line_editing`), it writes
   ADR-1189's switches plus the main screen (`?1049l`), bracketed paste off (`?2004l`; the editor
   switches it on again for the next line), autowrap on (`?7h`) and attributes reset (`SGR 0`). At
   a dumb terminal, or where nothing is a terminal, it writes no byte (§4.8, §2 invariant 9). It
   answers no value and succeeds.
4. **It claims nothing.** Every switch is one a terminal either understands or ignores; the command
   does not change `TERM`, the capability record or what a child is told (§43.4, ADR-1146). It is
   not a full reset (`RIS`): that clears the screen and on several terminals the scrollback, which
   invariant 8 keeps useful.

## Consequences

- Proofs: `crates/ono-cli/tests/handoff_pty.rs::should_recover_the_terminal_after_a_child_left_it_raw`,
  `crates/ono-cli/tests/builtins.rs::should_restore_the_terminal_silently_where_there_is_no_terminal`,
  `::should_refuse_a_terminal_state_other_than_sane`; case `552-terminal-recovery-command`.
- `set terminal sane` appears in `help set`, in completion after `set`, and in
  `docs/reference/commands/`.

## Alternatives considered

- **A `reset` verb.** Hides `reset(1)` (decision 2).
- **`set terminal` with no word.** Reads as setting the terminal to nothing; `sane` says what it is
  put back to, and leaves room for nothing else without a new decision.
- **A flag on an existing command.** No command is about the terminal; `get`'s introspection of it
  is #238's, and a mutation does not belong on a reader.
