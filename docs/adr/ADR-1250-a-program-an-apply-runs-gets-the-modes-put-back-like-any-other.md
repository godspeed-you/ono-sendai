# ADR-1250: A program an `apply` runs gets the modes put back like any other

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §19.4, §41.3, §45.8
- Issues: #236 (review R-REV item 4)
- Decided by: agent (autonomous)
- Amends: ADR-1189 (which programs count as having had the terminal)

## Context

ADR-1189 puts the safe modes back before the next prompt "after every program that had the
terminal", and `docs/contracts/commands/meta.yaml` says so. The trigger was the shell handing the
terminal over (`Terminal::give_to`). A program an opaque `apply` action runs is started with
`std::process::Command` in the shell's own process group: it shares the terminal in the
foreground without being handed it, so the flag was never set and a program that left mouse
reporting on or the cursor hidden kept the terminal that way at the next prompt.

## Decision

`ono_process::note_terminal_shared()` records that a program shared the terminal in the
foreground. The opaque action's runner calls it after its program exits, unless a background
job ran it (that program never had the foreground). The prompt then writes the safe modes of
ADR-1189 as it does after a handed-over program.

## Consequences

- Proof: `crates/ono-cli/tests/progress_pty.rs::should_restore_the_modes_a_program_an_apply_ran_left_behind`
  (a program that switches mouse reporting on; `\e[?1000l` and `\e[?25h` arrive before the next
  prompt).
- The contract's "after every program that had the terminal" is true for the programs `apply`
  runs as well.
