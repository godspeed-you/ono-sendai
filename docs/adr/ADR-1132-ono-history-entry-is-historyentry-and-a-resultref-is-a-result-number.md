# ADR-1132: `ono_history::Entry` is `HistoryEntry`, and a `ResultRef` is a stable result number

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariants 1, 14, 15, §3.9, §3.10, §16.1–§16.6, §17.1–§17.5, §31.1, §31.2,
  §39.3, §42.3, §45.7, §46.5; v0.2 §6.4, §20.1, §20.2; v0.4.1 §24.3; v0.8 §7.5, §12.4
- Issues: #225 (Phase A decision D5, collisions C5, C6, C7); implemented by #233
- Decided by: agent (autonomous)

## Context

v0.2 §20.1 defines `HistoryEntry { id, timestamp, command_text, cwd, context: ContextSnapshot,
exit_status, duration, result_ref: ResultRef?, mutations }`. The tree's record is
`ono_history::Entry` (`crates/ono-history/src/entry.rs:18`) with `at`, `command`, `status`,
`duration_ms`, `session`, `adapters`, `plans`, `package`, and without the context snapshot, the
result reference and the mutation summary; its own doc comment says they "arrive with the context
stack in phase E", which never happened. The KUANG/11 `history.query` record in
`docs/contracts/kuang/protocol.v1.yaml` uses the same repository spellings. No
`ono.history-entry/1` schema exists, and the history file carries no format version.

There is no `ResultRef` type. `ono_history::ResultHistory` (`crates/ono-history/src/results.rs:154`)
keeps recent results in positional slots; `@-N` (ADR-0009, ADR-0023, ADR-0033;
`docs/contracts/grammar.ebnf` `current_value`) means "N back", so it changes meaning after every
command and cannot tell "evicted" from "never existed". Past retention it fails as a pipeline
source with `resolve.target_not_found` and the help "nothing has produced any yet"
(`crates/ono-cli/src/eval/expression.rs:146-160`), and inside a stage it answers `null`
(`crates/ono-command/src/expr.rs:233`). v0.7 §17.3 says expired references MUST fail explicitly,
and v0.8 §12.4 prints `result @42` as a stable handle — colliding with `@42`, which already means
item 42 of the current result.

## Decision

1. **`ono_history::Entry` is v0.2's `HistoryEntry`.** It is renamed `HistoryEntry` in Rust (a
   `refactor`) so the canonical name exists in code. Persisted field spellings stay as they are —
   the repository spelling is authoritative (v0.7 §3.1) — and the KUANG/11 `history.query` record
   is the same record on the wire.
2. **The missing v0.2 fields are added additively and versioned with forward migration** (§16.2,
   §42.3): a context snapshot *projection* (link or host, place, temporal marker — derived from the
   existing context sources, never a new context record, §3.8), the result reference of item 3, and
   a mutation summary; each only when the increment that adds it shows the need. The history file
   gains a format version, and an `ono.history-entry/1` schema is added in the repository spelling.
   A corrupt optional entry never prevents startup.
3. **`ResultRef` is the stable identity of a retained result**: a monotonic per-session result
   number, recorded on the history entry that produced it, owned by `ono-history` as the evolution of
   `ResultHistory`. The positional API is retired, not kept beside it. A reference can say which
   result it is, its schema identity, whether it is still materialised, whether it has expired, and
   its secrecy or retention restriction (§17.2).
4. **`@-N` stays as relative sugar**, resolved to a `ResultRef` at evaluation. A reference that has
   expired, was evicted or was never retained fails with an explicit new error in a free ADR-0006
   family — never `null`, never a re-execution (§17.3, §45.7). That is a `fix` against v0.4.1 §24.3
   and v0.7 §17.3, with its own reproducing test, in both the pipeline-source and the in-stage path.
5. **No new syntax in v0.7.** ADR-0009 and ADR-0033 close v0.2 §6.4's open question, and §39.3
   requires an ADR before any is added. The human display form of a `ResultRef` must not reuse `@N`,
   which means item N; the increment that first displays one chooses the spelling in its ADR.
6. **Retention stays bounded and policy-controlled** (§16.5, §31.1): full results are never
   persisted by default; sensitive exclusion uses the history `Policy` (ADR-1134).

## Consequences

- #233 renames, versions, adds the reference and the error, and adds the schema; v0.8's history
  view and `result` handle find a record they can browse and an identity that does not drift.
- Eviction can be tested as a property: an identifier is never reused for different data (§31.2).
- `ono_history::Cursor` and `History::search_before`, which only tests call, are either the
  editor's recall or are removed — one implementation (ADR-1127, appendix part f).

## Alternatives considered

- **Implement `HistoryEntry` with v0.2's spellings.** Rejected: §3.1 makes the repository contract
  authoritative, and the wire record is already published to KUANG/11 packages.
- **`@-N` itself as the `ResultRef`.** Rejected: an index past the ring cannot be told from one that
  never existed, so §17.3's explicit expiry is impossible.
- **A `ResultRef` beside `ResultHistory`'s positional API.** Rejected: two handles for one result is
  the duplicate §2 invariant 15 forbids.
