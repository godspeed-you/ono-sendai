# ADR-1164: A dialogue line is sanitised whole, and a value never ends it

- Status: accepted — amended by ADR-1326 (one line of bytes is not one row on the screen: a value is collapsed and the line cut to the terminal)
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariant 20), §32.1; K11P §13.2, §14.2
- Issues: #229
- Canonical earlier contracts: ADR-1149 decision 3 ("a value never decides where a line ends"),
  ADR-1150 (no render path bypasses the boundary)
- Decided by: agent (autonomous)

## Context

The independent security review of the v0.7 foundation (F1-SEC B1) found that `report::say!`,
the macro every host-composed dialogue line goes through — the install and upgrade trust
dialogue, the just-in-time consent prompt, the permission details — formatted its text first and
split it on `\n` second, sanitising each piece. ESC and the other controls were escaped, but a
newline inside an *interpolated value* still became a real line break. A package manifest's free
`name` or the program and arguments a plugin hands to `process.exec` could therefore print lines
of their own inside a host-owned security prompt: a forged `Publisher trust: system-trusted` above
the real one, or a fake `needs to run: /usr/bin/true` right above "Allow this helper?". That breaks
ADR-1149 decision 3, and ADR-1150 had recorded the dialogue path as closed.

## Decision

1. **One `say!` is one line.** The composed text is passed through `ono_render::sanitise` whole,
   so a newline (or CR, or a line or paragraph separator, or a bidi control) a value carries is
   shown as its visible escape inside the line the host composed. The macro no longer splits.
2. **A dialogue of several lines is several `say!`s.** The one call that relied on a newline in
   its format string (`INSTALL PLAN` before the plan's YAML) says the heading and then each line
   of the YAML document on its own. `kuang_permissions::describe_descriptor` returns its lines
   rather than one joined string, and every caller says them one by one, so a descriptor title or
   purpose a package wrote stays inside its line.
3. The YAML of the plan's `details` keeps YAML's own structure: a multi-line string in it is a
   block scalar, indented under its key, never a line at the dialogue's margin. That indentation is
   the YAML serialiser's, and it is the reason this one host-composed block may be split on its
   own line breaks.

## Consequences

- No value reaches the start of a dialogue line. Tests:
  `crates/ono-cli/tests/permissions.rs::should_not_let_a_programs_name_forge_a_line_of_the_consent_prompt`
  (a newline in the program a plugin asks to run) and
  `crates/ono-cli/tests/permissions.rs::should_not_let_a_package_name_forge_a_line_of_the_install_dialogue`
  (a newline in a manifest's `name`), each through a pseudo-terminal.
- A caller who wants two lines must write two `say!`s, which is the explicit spelling of a line
  break the host chose.

## Alternatives considered

- **Sanitise each interpolated argument before formatting.** A `macro_rules!` macro cannot reach
  the arguments a format string captures inline (`{name}`), and most call sites use them; a rule
  that silently does not apply to the commonest spelling is not a boundary.
- **Split only on newlines of the format literal.** The literal is not available as text at run
  time after formatting, and the one call that needed it is clearer as two calls.
- **Validate the manifest `name` and the `process.exec` arguments.** Worth doing at the protocol
  boundary too, but the dialogue must hold for any text, including text a future field carries.
