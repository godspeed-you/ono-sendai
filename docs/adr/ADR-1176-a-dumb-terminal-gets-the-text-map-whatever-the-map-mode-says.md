# ADR-1176: A dumb terminal gets the text map, whatever the map mode says

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §4.8, §20.2, §43.4; v0.4 §23.2, §23.3, §47 (`spatial.map.mode`)
- Decided by: agent (autonomous)
- Supersedes: ADR-1144 decision 4's last sentence ("Full-screen views keep their
  `spatial.map.mode = fullscreen` override"), for a terminal that cannot be driven

## Context

`spatial.map.mode = fullscreen` opened the full-screen map — the alternate screen, raw mode,
cursor addressing — wherever the shell was interactive at a terminal, `TERM=dumb` included, because
ADR-1144 kept it as an explicit v0.4 request. v0.7 §4.8 is a MUST: "For `TERM=dumb`, Ono MUST use a
plain, line-oriented presentation and MUST NOT emit color or cursor movement", and ADR-1165 lets a
dumb terminal win over every `render.*` override. A setting cannot claim a capability the terminal
lacks (§20.2).

## Decision

`fullscreen` opens the full-screen map only where the terminal can be driven at all — the profile's
`line_editing()`: standard input and output are a terminal that is not dumb (ADR-1165). At a dumb
or unknown terminal the map is v0.4 §23.2's text map, which "every terminal MUST have". At a capable
terminal under `--plain` the explicit request still opens the full-screen map, as ADR-1144 kept it:
`--plain` is conservative formatting, and the user asked for this view by name.

## Consequences

- Proof: `crates/ono-cli/tests/presentation_pty.rs::should_open_no_full_screen_map_at_a_dumb_terminal_even_when_asked`
  (no `ESC[?1049h`, no escape at all, the session goes on).
- The `docs/STATE.md` entry for it is closed.

## Alternatives considered

- **Refuse the map with an error at a dumb terminal.** Rejected: the text map answers the question,
  and §43.1 keeps a command's outcome independent of the terminal.
- **Ignore `fullscreen` under `--plain` too.** Rejected: ADR-1165 keeps `--plain` a formatting
  choice, and the user named the view explicitly.
