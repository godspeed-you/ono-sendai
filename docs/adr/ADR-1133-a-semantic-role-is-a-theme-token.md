# ADR-1133: A semantic role is a theme token, and only true gaps get a new one

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 12, §7.4, §9.2, §9.3, §14.6, §23.3, §29.1, §29.4, §36.7, §44.2;
  v0.2 §4.3, §44; v0.6 §19.2, §33.3
- Issues: #225 (Phase A decision D6, collision C12); implemented by #226 (the mapping) and #230
  (drawing)
- Decided by: agent (autonomous)

## Context

v0.7 §7.4 lists representative roles — `NORMAL`, `MUTED`, `EMPHASIS`, `IDENTITY`, `SUCCESS`,
`WARNING`, `ERROR`, `RISK`, `UNKNOWN`, `PROVENANCE`, `COMMAND`, `CODE` — and says "If equivalent
semantic theme tokens already exist in the implementation, v0.7 MUST reuse them"; §9.3 and §36.7
forbid a second theme system. The tree has `ono_render::Token`, twenty-four `ui.*` tokens
(`crates/ono-render/src/theme.rs:41-66`): v0.2 §44's twenty-two plus `ui.value.path` and
`ui.value.timestamp`, which no ADR records, under a doc comment that says every token is "spelled
as spec §44 spells it". ADR-0332 gives each token a marker; ADR-0558 decides where markers appear.

v0.6's words collide: `protected` is a plan state and a protection level, and `unknown` is a risk
class, a protection level, a confidence class, an impact class and a verification outcome, ranked
differently in each (`docs/contracts/change/*.yaml`).

## Decision

1. **No parallel role enum.** Each §7.4 role maps to a `ui.*` token:

   | Role | Token |
   |---|---|
   | NORMAL | `ui.fg` |
   | MUTED | `ui.dim` |
   | PROVENANCE | `ui.dim` (v0.2 §4.3: "dim: metadata, provenance") |
   | EMPHASIS | `ui.accent` |
   | SUCCESS | `ui.success` |
   | WARNING | `ui.warning` |
   | ERROR | `ui.danger`, with `ui.error.code` and `ui.error.hint` for a diagnostic's parts |
   | IDENTITY | new `ui.identity` |
   | RISK | new `ui.risk` |
   | UNKNOWN | new `ui.unknown` — a semantic unknown, distinct from `ui.value.null` |
   | COMMAND, CODE | new `ui.command` / `ui.code`, added only if #226 or #232 needs them |

2. **Only true gaps get new tokens**, in `ono_render::Token`, spelled `ui.*`, each with a marker
   that obeys ADR-0332's rules (at most four characters, no control character, distinct where the
   meaning differs) and ADR-0558's placement as amended by ADR-1128.
3. **`ui.value.path` and `ui.value.timestamp` are recorded here** as the two tokens the tree added
   beyond v0.2 §44's list; the doc comment that calls all of them §44 spellings is corrected by the
   increment that adds the next token.
4. **A v0.6 word maps to a role by (contract, id), never by the bare word**: `risk.yaml`'s `high` is
   `RISK`; `plans.yaml`'s protection level `partially-protected` is `WARNING` with its text label;
   `unknown` maps per contract. The rendered text stays the v0.6 word upper-cased (§14.6, v0.6 §33.3),
   so colour is never the only signal (§2 invariant 12).
5. Domain code names roles, never colours (§7.4); a theme stays a `[tokens]` table (ADR-0332), so
   no second theme language exists.

## Consequences

- #226 maps annotations to roles through the descriptor; #230 draws them with a no-colour and an
  ASCII-safe path; #235 renders risk and protection through `ui.risk`/`ui.warning` with text labels.
- Every built-in theme gains the new tokens and their markers in the increment that adds them.

## Alternatives considered

- **A `SemanticRole` enum mapped onto tokens.** Rejected: two names per meaning, which §36.7 calls a
  second theme language in all but name.
- **Map `RISK` onto `ui.danger`.** Rejected: danger already means destructive action and critical
  error, and a moderate risk painted as danger is the alarm fatigue §11.5 warns against.
