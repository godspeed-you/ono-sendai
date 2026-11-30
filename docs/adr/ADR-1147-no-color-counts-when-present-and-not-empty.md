# ADR-1147: `NO_COLOR` counts when it is present and not empty

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §4.6, §28.4, §29.1
- Issues: #228
- Amends: ADR-1129 decision 2 and ADR-1142 decision 4 ("`NO_COLOR`, with any value")
- Decided by: agent (autonomous), on the orchestrator's reading of the convention

## Context

ADR-1129 and ADR-1142 read `NO_COLOR` with any value — the empty one included — as the
environment layer's `render.color = never`, which is what `Presentation::choose` did. The
convention the variable comes from (no-color.org) says otherwise: "Command-line software which adds
ANSI color to its output by default should check for a `NO_COLOR` environment variable that, when
present and not an empty string (regardless of its value), prevents the addition of ANSI color."
An exported empty `NO_COLOR` is a common way to *unset* it in a script that cannot unset.

## Decision

`NO_COLOR` sets `render.color = never` at the environment layer when it is present and its value
is not empty. An empty `NO_COLOR` sets nothing, and `get config render.color` shows the layer that
did set it. Everything else of ADR-1129 and ADR-1142 stands: `ONO_RENDER_COLOR` outranks it at the
same layer, the command line outranks both, and it is honoured under `--no-config`.

## Consequences

- Tests: `crates/ono-cli/tests/render_settings.rs`
  (`should_read_no_color_as_the_environment_layers_render_color_never`,
  `should_leave_colour_alone_when_no_color_is_set_but_empty`).

## Alternatives considered

- Any value, as v0.6 did — contradicts the convention a user who sets it relies on.
