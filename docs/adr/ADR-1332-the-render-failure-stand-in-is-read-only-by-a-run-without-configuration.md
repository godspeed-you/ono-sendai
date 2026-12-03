# ADR-1332: The render-failure stand-in is read only by a run that reads no configuration

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §5.6, §45.2, §43.2, §2 invariant 12
- Issues: FINAL-SEC N2 (the final security review of v0.7 at `9025ffe7`)
- Decided by: agent (autonomous)
- Amends: ADR-1173 ("every build reads it")

## Context

ADR-1173 lets every build read `ONO_TEST_RENDER_FAILURE`, because the acceptance referee runs
the release binary and proves the fallback chain of §5.6 with it (case 522). The final security
review found the cost: inherited by an ordinary session, `=always` hides every view — `plan
remove file f` showed only "the result could not be rendered", the plan's risk and protection
with it, and `remove file` removed the file behind the same line. Status and data were intact,
but a safety view was gone.

## Decision

The stand-in is read only by a run started with `--no-config`: the harness's invocation, which
reads no configuration file and which no login shell, configured session or script runner uses
by default. Any other run ignores the variable, in every build. Every case and test that proves
the fallback passes `--no-config`; case 522 always did.

## Consequences

- An environment that carries the variable — a hostile profile, a leaked CI variable — cannot hide
  a view of an ordinary session.
- `should_not_let_an_inherited_render_failure_hide_a_plan` (`crates/ono-cli/tests/presentation.rs`)
  holds both halves. The three fallback tests that set the variable without `--no-config` now
  pass it; the trace test, whose history `--no-config` no longer narrows to one result, evicts
  the first of seventeen instead.

## Alternatives considered

- Reading it in debug builds only — rejected: the referee runs the release binary (ADR-1173).
- A one-time warning when it is set — rejected as the only measure: a warning does not bring the
  hidden view back.
