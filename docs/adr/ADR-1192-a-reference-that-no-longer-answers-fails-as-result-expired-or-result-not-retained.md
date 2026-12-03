# ADR-1192: A reference that no longer answers fails as `result.expired` or `result.not_retained`

- Status: accepted — amended by ADR-1199 (decision 6: an item of an expired current result fails as `result.expired`)
- Date: 2026-11-30
- Spec refs: v0.7 §17.3, §17.5, §45.7, §46.5; v0.4.1 §24.3; v0.2 §6.4, §20.2
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (decision 4), ADR-1191, ADR-0006 (the closed, additive taxonomy)
- Amends: ADR-0023 ("`@`, `@-1` and `@3` … refer to retained results by position" — `@-N` is now
  resolved to a `ResultRef` at evaluation; `@N` and `@` are unchanged)

## Context

v0.7 §17.3: "Expired references MUST fail explicitly. They MUST NOT silently rerun the producing
command." §45.7: "Return an explicit existing/result-ref-specific expiry error". Before this record
`@-N` past retention failed two different wrong ways (ADR-1127, appendix part g):

- as a pipeline source, `resolve.target_not_found` with the help "nothing has produced any yet"
  (`crates/ono-cli/src/eval/expression.rs`), which is false for an evicted result;
- inside a stage, `null` (`crates/ono-command/src/expr.rs`), which v0.7 §2 invariant 11 forbids —
  an unknown that is not unknown but gone — and which let `where @-9 == null` quietly pass.

No existing code says "this result was retained and is gone". ADR-0006 families E00–E19 are taken;
E20 is the lowest free one.

## Decision

1. **Two codes in a new family `result`, contract-first** (`docs/contracts/errors.yaml`,
   `ono_core::ErrorCode`):
   - `Ono-Sendai-E2001 result.expired` (kind `resolution`) — the reference names a result that was
     retained and has been evicted or aged out (ADR-1191's `Unavailable::Expired`);
   - `Ono-Sendai-E2002 result.not_retained` (kind `resolution`) — no retained result answers: the
     session never produced one that far back, or it was withheld as sensitive (ADR-1193).
   Two codes rather than one, because a script can act on the difference: an expired result is
   worth re-running deliberately, a never-produced one is a mistake in the script.
2. **The message names the reference in its human spelling** (`result 3`, ADR-1196) and what it
   was where that is remembered (`12 Process values`); the metadata carries `reference` (the
   number), `written` (`@-2`), `reason` (`count`, `bytes`, `age`, `forgotten`, `never_produced`,
   `withheld`), `setting` (the limit that expired it) and the summary's `type` and `count` — never a
   value.
3. **Both paths raise them.** The pipeline-source path maps `ResultHistory::resolve`'s answer
   directly. A stage's scope carries, for each `@-N` its bound expressions actually name, either the
   shared values or the error; `ono_command::evaluate` raises the error where it once answered
   `null`, and a `@-N` the scope carries no answer for is `result.not_retained`.
4. **Resolving only the references a stage names** is how the stage learns which error to raise —
   and it ends the cost ADR-1127 recorded at `bind.rs`, where every stage copied every retained
   result into its scope. The values handed out are the history's own `Arc<[Value]>`, so a scope
   costs a reference count per `@-N` it names.
5. **Nothing re-runs, nothing is asked of a provider.** `resolve` reads only the history.
6. `@N` (item N of the current result) and bare `@` keep their meanings and their
   `resolve.target_not_found` (ADR-0033, ADR-0050); they are not result references.

## Consequences

- `crates/ono-cli/tests/results.rs` proves both paths: an evicted result whose producing command
  logs every run and whose provider's file is gone fails `result.expired`, with no second run and
  no `io.not_found`; a reference beyond what the session produced fails `result.not_retained` as a
  source and inside `where`; three reuses run the producer no further times (§16.6).
- `docs/contracts/language.yaml`'s `@-N` entry says how it fails, and the generated
  `docs/reference/` follows.
- `session::DEEPEST_REFERENCE`, the compile-time bound the old copying loop needed, is gone.

## Alternatives considered

- **Reuse `resolve.target_not_found`.** Rejected: §45.7 asks for a result-ref-specific error, and
  "not found" is what made eviction look like absence.
- **One code with a reason field.** Workable, but `try`/`catch` and `where` over errors match on
  the name (ADR-0006); the two answers call for different actions.
- **Keep `null` inside a stage.** Rejected: §2 invariant 11 and §17.3.
