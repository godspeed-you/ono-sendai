# ADR-1308: A child's attributes and autowrap are reset before the next prompt

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §45.8, §41.3
- Issues: dogfood finding DF-23 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Amends: ADR-1189 (the modes reset after a child)
- Builds on: ADR-1189, ADR-1190

## Context

`printf '\033[?25l\033[?1000h\033[?1h\033[?7l\033[7m'` as a program: v0.7 restored the cursor, mouse
reporting and the keypad (ADR-1189), but the prompt's first token was drawn in reverse video and
autowrap stayed off until `set terminal sane`.

## Decision

The modes put back before the next prompt after a program had the terminal (ADR-1189) add autowrap
on (`ESC[?7h`), and — where output may be coloured — the attributes reset (`ESC[0m`). Both are
idempotent and safe whatever the program did. Where colour is off (`--plain`, `NO_COLOR`,
`--color=never`) no SGR sequence is written at all, as v0.7 §29.1 and the `--plain` proof of
`presentation_pty.rs` hold; autowrap is still restored there. The alternate screen is still not left
where nobody entered it.

## Consequences

- `crates/ono-cli/tests/handoff_pty.rs::should_reset_attributes_and_autowrap_a_child_left_behind_before_the_next_prompt`.

## Alternatives considered

- **Leave them to `set terminal sane`.** Rejected: a prompt in reverse video is the first thing a
  person sees, and the reset costs nothing.
