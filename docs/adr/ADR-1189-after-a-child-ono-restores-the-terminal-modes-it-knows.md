# ADR-1189: After a child, Ono restores the terminal modes it knows

- Status: accepted — amended by ADR-1250 (a program an opaque `apply` action runs counts as having had the terminal); amended by ADR-1308 (autowrap on and attributes reset as well)
- Date: 2026-12-01
- Spec refs: v0.7 §2 (invariants 8, 10), §4.8, §19.1, §19.4, §19.5, §33.4, §36.6, §41.1, §41.3,
  §43.1, §43.4, §45.8; v0.2 §18, §21
- Issues: #236
- Canonical earlier contracts: ADR-0013 (raw mode is dropped before a command runs), ADR-1145
  (bracketed paste is held only while a line is read, and a signal death releases the modes the
  guards hold), ADR-1146 (a child is told only the terminal it has),
  ADR-1165 (`line_editing`: a terminal that can be driven)
- Decided by: agent (autonomous)

## Context

v0.7 §41.3: "Before an interactive child owns the terminal, Ono MUST clear/suspend transient prompt
decorations and restore the terminal state expected by the child. On return, Ono MUST restore its
editor/presentation terminal state safely." §45.8: "Ono SHOULD restore known terminal modes on
return and provide a documented recovery command if restoration cannot be automatic."

Before this record only the termios attributes were put back after a foreground child
(`ono_process::Terminal::reclaim`). A child that dies without cleaning up — a TUI killed with
SIGKILL, a program that crashes in raw mode — also leaves its terminal *modes* behind: the cursor
hidden, mouse reporting on (every click then arrives at the prompt as escape bytes), application
cursor keys and keypad, and possibly the alternate screen. Ono cannot see what a child wrote: its
bytes go to the terminal, not through Ono (§19.1).

## Decision

1. **Before a child.** The line editor's frame is finished and its transient regions — the
   completion listing and the guidance surface — are cleared at commit, before any command runs
   (ADR-1202); raw mode and bracketed paste are released (ADR-0013, ADR-1145); a progress line is
   erased (ADR-1186). The child finds the terminal as any other shell leaves it.
2. **After a foreground child, automatically.** When a program has had the terminal during a
   statement and the terminal can be driven (`line_editing`: standard input and output are a
   terminal that is not dumb), Ono writes, before the next prompt, the switches for the modes that
   are safe to reset whatever the child did: cursor visible (`?25h`), normal cursor keys and
   numeric keypad (`?1l`, `ESC >`), mouse reporting off (`?1000l ?1002l ?1003l ?1006l`) and focus
   reporting off (`?1004l`). Each is idempotent: writing it to a terminal already in that mode
   changes nothing. termios is restored as before. At a dumb terminal nothing is written (§4.8).
3. **What is not automatic, and why.** Leaving the alternate screen is not idempotent — on many
   terminals `?1049l` outside the alternate screen restores a saved cursor position and moves the
   prompt — and Ono cannot know whether the child left it. Attributes (`SGR 0`) a child left on
   are the child's output (§19.1). What cannot be automatic is the documented recovery command's
   (ADR-1190).
4. **A child's alternate screen is never history.** What a full-screen child draws is its own
   output to the terminal; Ono does not capture it, and the `HistoryEntry` of the statement carries
   the command and its status, never a screen (§19.5).

## Consequences

- Proofs: `crates/ono-cli/tests/handoff_pty.rs::should_restore_the_modes_a_child_left_behind_before_the_next_prompt`
  and `::should_write_no_mode_switch_after_a_child_at_a_dumb_terminal`. The handoff of an editor
  and a pager, the history of a full-screen program and the signal keys are proven in the same
  suite by the increments that add them.

## Alternatives considered

- **Leave the alternate screen after every child.** Not idempotent (decision 3).
- **Track the child's output to see which modes it set.** Ono does not stand between a child and
  its terminal (§19.1), and v0.7 adds no terminal emulator (§36.9).
