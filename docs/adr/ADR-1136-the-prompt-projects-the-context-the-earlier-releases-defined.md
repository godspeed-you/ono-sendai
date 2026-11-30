# ADR-1136: The prompt projects the context earlier releases defined, and invents none

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §3.6, §3.8, §10.2, §10.3, §11.1–§11.6, §18.6, §24.1, §24.3, §44.1; v0.2 §4.2;
  v0.4 §21.1–§21.3; v0.5 §4.6, §8.6; v0.6 (no prompt context)
- Issues: #225 (Phase A decision D9, collisions C15, C16); implemented by #231
- Decided by: agent (autonomous)

## Context

Four specifications draw the prompt four ways: v0.2 §4.2 `local://~ >` with jobs as `+2`, v0.4 §21.1
`local/compute:// >`, v0.5 §4.6 `… @12:07:14 [PAST] >`, and v0.7 §10.2
`prod-db-03:/srv/app [PAST] [2 jobs] >`, whose "exact visual syntax is non-normative". ADR-0175 fixed
the composition the tree draws (`ono_cli::repl::prompt_of`, `crates/ono-cli/src/repl.rs:736`): link
or host, place, ` root`, `://`, object frame or short cwd, VCS branch, the temporal clock and marker,
`+N` jobs, and `#` or `>`. The v0.5 marker comes from
`ono_temporal_core::TemporalContext::prompt_marker()` (`crates/ono-temporal-core/src/context.rs:83-91`):
`[PAST]` only when the composed coverage headline is complete, `[PAST?]` otherwise.

v0.7 §11.4 says the prompt SHOULD identify "a v0.6 plan or proposed-state context", and §11.2 forbids
inventing prompt tokens. v0.6 defines no session-level plan or proposed context: proposed state is
reached per command (`plan`, `map --plan`, `timeline --plan`), and the only session-held plan is the
process-global "last plan" that change commands take as their implicit `@` (ADR-0803).

The published temporal coordinate degrades to `TemporalContext::Present` on a poisoned lock
(`crates/ono-cli/src/temporal/session.rs:400-409`), on the reasoning that "no historical claim" is
the safe direction. For the prompt it is the unsafe one: a session standing in the past would be
shown as present, which is the error §11.1 exists to prevent.

## Decision

1. **ADR-0175's composition, with the v0.5 marker taken verbatim from
   `TemporalContext::prompt_marker()`, remains canonical.** The v0.7 §10.2 example is illustrative.
   No renderer recomputes the marker, and `[PAST?]` is never collapsed into `[PAST]` (§11.3); the
   HUD's own fallbacks (`crates/ono-temporal-render/src/hud.rs:32`, `:79-84`) are held to the same
   rule by #231 and #235.
2. **Jobs keep v0.2's `+N`**, counting every job the shell holds — native background pipelines
   included.
3. **The prompt shows no plan or proposed context**, because v0.6 defines none to project (§3.8: the
   context line is derived from existing sources). Plan, risk and protection visibility comes from
   results (#235) and from guidance on mutating commands (#232). A later release that defines a
   session plan context adds its marker with it.
4. **Privilege keeps the ` root` segment and the `#` terminator** of v0.2 and ADR-0175.
5. **The temporal snapshot reader fails toward visible uncertainty**: a poisoned lock reads as
   historical with unknown coverage — `[PAST?]` — never as the present. The prompt is the one reader
   for which "present" is the dangerous default.
6. **Under width pressure the prompt drops in §10.3's order**: decoration first, then the jobs and
   VCS segments; a non-local link identity and an exceptional-context marker go last. `get context`
   and the other inspection commands return the semantic context, never the formatted prompt (§3.8).

## Consequences

- #231 implements the budget, the poison rule and the jobs count, with PTY tests over local, remote,
  spatial, `[PAST]`, `[PAST?]` and change contexts; the change context's test shows that no plan
  marker appears.
- The doc comment on `coordinate()` is corrected by #231's increment, which changes the behaviour.

## Alternatives considered

- **A `[PLAN]` marker while a last plan exists.** Rejected: the last plan is a convenience for the
  next change command's `@`, not a context the session stands in; marking it would invent a context
  v0.6 does not define, which §11.2 forbids.
- **v0.7's `[2 jobs]`.** Rejected: v0.2's `+N` is the earlier owner and §10.2 calls its own syntax
  non-normative.

## Why this is not a spec deviation

§11.4 is conditional — "If an operation is scoped to a v0.6 plan or proposed-state context" — and a
SHOULD. v0.6 defines no such scope for a session, so the condition never holds and nothing is left
unprojected; §11.2's prominence rule for "proposed-state context" is vacuous for the same reason.
Should a later specification define a plan context, this decision is revisited with it.
