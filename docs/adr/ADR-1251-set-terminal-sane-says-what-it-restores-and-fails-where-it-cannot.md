# ADR-1251: `set terminal sane` says what it restores, and fails where it cannot

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §4.8, §41.3, §45.8
- Issues: #236 (review R-REV item 5)
- Decided by: agent (autonomous)
- Amends: ADR-1190

## Context

The contract (`meta.yaml`) and the checklist said `set terminal sane` "restores the rest". It wrote
`?1049l ?2004l ?7h SGR0` beyond ADR-1189's after-child set: not the G0 character set (`ESC ( B`)
or shift-in (SI) — the classic corruption a `cat` of a binary leaves — not the scroll region,
insert mode or reverse video. And it answered 0 when it had silently skipped the attributes
because the shell was not the terminal's foreground process group.

## Decision

1. Beyond ADR-1189's set, it writes: the main screen, bracketed paste off, autowrap on, attributes
   reset, `ESC ( B` and SI, insert mode off (`CSI 4 l`), reverse video off (`CSI ? 5 l`), and the
   scroll region reset inside a cursor save and restore (`ESC 7 CSI r ESC 8`), so the cursor stays
   where it was. It does not reset tab stops, the G1–G3 designations or the palette, and does not
   clear the screen: that is `reset(1)`, which Ono does not hide.
2. Where standard input is a terminal whose foreground process group is not the shell's, it writes
   nothing and fails with `io.busy` ("the terminal belongs to another process group, so nothing
   was restored"). With no terminal at all it still writes nothing and succeeds — there is nothing
   to restore — and at a dumb terminal it restores the attributes and writes no byte (ADR-1190).
3. The contract's note lists exactly this.

## Consequences

- Proofs: `crates/ono-cli/tests/handoff_pty.rs::should_recover_the_terminal_after_a_child_left_it_raw`
  (every switch above) and `should_fail_set_terminal_sane_when_the_terminal_belongs_to_another_group`
  (a shell started in the background of a job-control shell); acceptance case 552.
