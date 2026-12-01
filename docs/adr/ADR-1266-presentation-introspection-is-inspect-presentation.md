# ADR-1266: Presentation introspection is `inspect presentation`, one `ono.presentation/1` record

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §1.3, §4.1, §5.5, §5.8, §27.3, §39.2, §39.3, §43.1, §44.4
- Issues: #238
- Canonical earlier contracts: v0.2 §9.1 (`inspect` — "detailed field/value/provenance view"),
  v0.4.1 §54.3 and ADR-0456 (`inspect limits`, the precedent of an `inspect <target>` diagnostic
  surface answered by the shell), ADR-1128 and ADR-1141 (the terminal capability record and the
  TTY presentation profile), ADR-1131, ADR-1156 and ADR-1157 (the descriptor and its four tiers),
  ADR-1171 (the rich projection's width tiers), ADR-1167 and ADR-1173 (the renderer fallback),
  ADR-1202 (the guidance policy)
- Decided by: agent (autonomous)

## Context

v0.7 §5.8 asks for a diagnostic mode exposing the effective TTY/plain policy, the detected terminal
capabilities, the descriptor inputs and the winning precedence source, the selected view family,
the width-budget decisions and the fallback decisions, which "MUST NOT corrupt machine output or
become required runtime state". §39.2 asks for the profile, terminal size and capabilities, colour
and Unicode policy, guidance policy and the descriptor and view choice for a value "through the
existing command vocabulary", in a spelling that "MUST follow the established command registry
rather than add an isolated `console` namespace". §39.3 requires an ADR before any syntax added
only for presentation; §43.1 makes an explicit query of presentation state metadata only. ADR-1127
records the row as absent. The spelling is open.

## Decision

1. **The spelling is `inspect presentation`**: the verb `inspect` ("expose a detailed
   representation and its provenance", `verbs.yaml`) on a new target `presentation`
   (`ono.target.presentation`), registered contract first as `ono.presentation.inspect` in
   `docs/contracts/commands/meta.yaml` with the schema `ono.presentation/1`. It follows `inspect
   limits` (v0.4.1 §54.3), the shell's other diagnostic of its own state. `help`, completion and
   the generated reference read it from the registry. No `console` word, namespace, setting or
   mode appears (§1.3, §39.2, §44.4).
2. **A value is given the way every value is: through the pipeline.** `inspect presentation` alone
   answers the profile; `<pipeline> | inspect presentation` describes the values that arrive. No
   argument syntax is added, and the generic `inspect` is unchanged (§39.3, ADR-1269). One option,
   `--view <family>`, states the user's own request for one of the built-in views of v0.2 §13.6
   (`table`, `list`, `record`, `tree`, `raw`, `hex`), because a person's `format`/`view` request
   ends a pipeline and cannot reach the stage after it; any other word is `type.mismatch` naming
   the six.
3. **One record, flat.** Every field of `ono.presentation/1` is a word, a number, a flag or a list
   of field names, so `select`, `where` and the serializers read it like any record. The profile
   half: `styling`, `stdout`, `stderr`, the three stream facts and `interactive`, `dumb`, `width`,
   `height`, `width_tier`, `color` and `color_setting`, `unicode` and `unicode_setting`,
   `tty_setting`, `cursor_movement`, `bracketed_paste`, `hyperlinks`, `density`, `guidance` and
   `guidance_setting`, `progress`. The value half, null when no value was given: `values`,
   `schema`, `shape`; the descriptor inputs `requested_view`, `hint`, `schema_view`; the answers
   `view` and `view_source`, `fields` and `fields_source`, `identity_fields`; then what drawing
   them at standard output decides — `drawn_as`, `layout`, `kept`, `dropped_for_tier`,
   `dropped_for_width`, `cut` and `fallback` (ADR-1267).
4. **The precedence source is named in §5.5's words**: `user_projection`, `command_hint`,
   `schema`, `fallback`. `fallback` is the descriptor's shape tier (`Tier::Shape`, ADR-1156) — §5.5
   calls it the "generic type-based fallback".
5. **It describes the session's standard output**, the destination the TTY presentation profile is
   derived for (ADR-1141), whatever this record itself is written to: `inspect presentation > f`
   records how the terminal is drawn, not how the file is. The record's own rendering goes through
   the ordinary sink and serializers, so redirected it carries no escape byte (§27.3), and its
   schema names `default_view.view: record`, so at a terminal it is one labelled record.
6. **Metadata only (§43.1, §5.8).** It reads the published profile and compiles the descriptor the
   sink compiles; nothing it computes is stored, nothing reads it back, and no command behaves
   differently because it ran. Its own fallback probe draws the values once and shows the lines to
   nobody (ADR-1267).
7. **Bound in `ono-cli`.** The profile is the session's, published by `ono-cli`'s `terminal`
   module, so the implementation is registered there beside the other shell-dispatched commands and
   named in `xtask/src/bindings.rs`'s `BOUND_ELSEWHERE`. It is registered in every build profile:
   presentation is core.

## Consequences

- `inspect presentation | select view_source` answers "who decided" in a script without parsing
  text; `get process | select pid name | inspect presentation` shows the user's projection winning
  the fields, `[1, 2] | inspect presentation` the fallback, and an `ono.presentation/1` piped into
  another `inspect presentation` the schema tier (its own `default_view.view`).
- The user's focus — the key of a trailing `sort` (ADR-1172) — is decided where a pipeline ends at
  the sink, which a stage in the middle of a pipeline cannot see; the record describes the values
  without it, and says nothing about focus. Recorded on `docs/STATE.md`.
- Proofs: `crates/ono-cli/tests/presentation_introspection.rs`, cases 555 and 556.

## Alternatives considered

- **`explain presentation`.** `explain` plans a command without running it (`ono.meta.explain`);
  the profile is state, not a plan, and the values must be produced to be described.
- **`get presentation`.** `get` enumerates objects of a target; there is one profile, and the
  answer is a detailed view of decisions — what `inspect` means.
- **`... | inspect --presentation`.** A flag on the generic `inspect` would make one command answer
  two schemas depending on an option, and the registry could no longer type its output.
- **`get config render.`** Shows the settings, not the decisions derived from them and the terminal.
- **A `console` namespace or `--console` mode.** Forbidden by §1.3, §39.1 and §39.2.
