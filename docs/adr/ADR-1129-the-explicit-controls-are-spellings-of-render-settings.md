# ADR-1129: The explicit controls are spellings of render settings, in the catalogue that exists

- Status: accepted — amended by ADR-1147 (decision 2: `NO_COLOR` counts when present and not empty)
- Date: 2026-11-30
- Spec refs: v0.7 §4.6, §9.4, §15.5, §15.6, §21.3, §28.1–§28.4, §29.3, §39.1; v0.2 §30; v0.4 §39.4
- Issues: #225 (Phase A decision D2, collisions C10, C11, C17, C18); implemented by #228, #227, #232
- Decided by: agent (autonomous)

## Context

v0.7 §4.6 requires stable equivalents of `--plain`, `--no-color` and `--color=auto|always|never`;
§28.2 lists the configuration that SHOULD be expressible — `render.tty`, `render.color`,
`render.unicode`, `render.density`, `render.max_preview_rows`, `completion.guidance`,
`render.progress` — and §28.1 forbids a `console.*` namespace. §28.4 wants CLI, environment and
configuration precedence to be deterministic and inspectable.

The tree has a typed catalogue (`ono_cli::settings::CATALOGUE`, `crates/ono-cli/src/settings.rs:195`;
ADR-0094) with five layers — default, system, user, environment (`ONO_*`), invocation (ADR-0010) —
and `get config` reports which layer set a value. It already has `render.table.max_rows` (default
1000, 0 for all) and `spatial.reduced_motion`; it has no `completion.*` key, because the completion
budgets became `limits.completion_*` (ADR-0456). `NO_COLOR` bypasses the layers entirely. No flag of
§4.6 exists. Width policy is ADR-0073's per-column readability test and ADR-0979's "`COLUMNS` is the
width of every view".

## Decision

1. **The flags are invocation-layer spellings of settings.** `--plain` sets `render.tty=plain`,
   `--no-color` sets `render.color=never`, `--color=X` sets `render.color=X`, and an optional
   `--rich` sets `render.tty=rich`. No `--console` exists (§4.6, §39.1).
2. **`NO_COLOR`, with any value, is read as an environment-layer `render.color=never`**, and
   `get config` shows that provenance. Invocation outranks environment, so `--color=always` wins
   over `NO_COLOR`; that is stated in the reference, not left to be discovered.
3. **New keys join the existing catalogue and `config-setting.v1`:** `render.tty`
   (`auto | rich | plain`), `render.color` (`auto | always | never`), `render.unicode`
   (`auto | on | off`, where `auto` is ADR-0166's rule: Unicode when the locale promises UTF-8 and
   the terminal is not dumb), `render.density` (`compact | normal`), `render.progress`
   (`auto | on | off`), `render.reduced_motion` (the general home; `spatial.reduced_motion` keeps
   working as the spatial override) and `completion.guidance` (`on | off`). A setting never claims
   a terminal capability the record of ADR-1128 lacks.
4. **There is no `render.max_preview_rows`.** v0.7 §28.2's preview control *is*
   `render.table.max_rows`: one figure, one home (ADR-0456). Its overflow note must say the
   omission is display-only (§15.6), which is #227's to deliver.
5. **Budgets stay in `limits.*`; there is no `console.*`; there is no `keymap.*` domain** unless
   guidance needs rebinding, and then it follows `spatial.map.keys`'s `<action>=<key>` form. Guidance
   keys live in `ono-editor`'s existing binding table (§21.3).
6. **ADR-0073 and ADR-0979 remain the centralised width policy** that §9.4 asks for. Any 80/60
   column tiers are `render.density` defaults layered on top of them, never a mode.

## Consequences

- #228 adds the flags to `crates/ono-cli/src/invocation.rs` and the keys to the catalogue, and
  proves CLI > environment > configuration precedence, `NO_COLOR` included; the generated reference
  carries them.
- A user who wants the old "`NO_COLOR` means plain" behaviour sets `render.tty=plain` as well;
  `docs/MIGRATION.md`'s v0.7 section says so.

## Alternatives considered

- **A separate `render.max_preview_rows`.** Rejected: two figures for one bound, which ADR-0456
  exists to prevent. If a separate preview bound is ever needed, ADR-0933's retired-name pattern is
  the route.
- **`completion.soft_budget` and friends back under `completion.*`.** Rejected: ADR-0456 gave every
  limit one home.
- **Keeping `NO_COLOR` outside the layers.** Rejected: §28.4 asks that precedence be inspectable,
  and a variable no layer reports is not.

## Why this is not a spec deviation

§28.2 asks that the configuration "be able to express **equivalents of**" its list, and
"exact syntax MUST follow Ono's established configuration format"; `render.table.max_rows` is the
established equivalent of `render.max_preview_rows`, so reading one as the other is the conformance
§28.2 allows rather than a departure from it.
