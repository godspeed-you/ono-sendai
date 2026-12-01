# ADR-1194: `HistoryEntry` format 2 adds a context projection, its `ResultRef`, a summary and mutations

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 14, §3.9, §16.1–§16.5, §31.3, §42.1–§42.3, §46.5; v0.2 §20.1
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (decisions 1, 2), ADR-1191, ADR-1015 (package attribution), ADR-0262

## Context

ADR-1132 decides that `ono_history::HistoryEntry` gains v0.2 §20.1's missing fields additively and
versioned, that the history file gains a format version, and that an `ono.history-entry/1` schema
describes the record in the repository's spellings. It leaves the fields themselves to #233, "each
only when the increment that adds it shows the need" (§16.2).

A line of `history.jsonl` today is `{id, at, command, cwd?, status?, duration_ms?, session,
adapters?, plans?, package?}` with no version. Every line written since phase A is that shape.

## Decision

1. **A `format` key on every line.** Absent means format 1 — every line written before this
   record. New lines carry `"format": 2`. One key per line rather than a file header, because the
   file is append-only JSONL whose torn-write tolerance (spec §20.1, `ono-history`'s module doc)
   depends on every line standing alone.
2. **Format 2 adds four optional keys**, spelled as v0.2 §20.1 spells them:
   - `context` — a *projection* of the context the command ran in, never a new context record
     (v0.7 §3.8): `link` (the linked host, absent on the local one), `place` (the spatial place
     path the prompt shows, v0.4 §21.1), `at` (the historical instant the session read, absent in
     the present, v0.5 §4.6). Absent entirely when all three are.
   - `result_ref` — the number of the `ResultRef` the command's last retained result received
     (ADR-1191); with `session` it names the result for good.
   - `result_summary` — v0.7 §16.3's `ResultSummary`: `type`, `schema` where one is shared,
     `count`, and `truncated_for_history` (the v0.4.1 §24.3 marker). Never a value, never an
     escape sequence: it is built from the values' types and counts only.
   - `mutations` — v0.2 §20.1's mutation summary, one row per operation the command's result
     reported through `ono.action-result/1` records (spec §11.5, §28.8): `operation`, `targets`,
     `changed`, `failed`. Absent when the result carried none.
   The display preview's truncation (ADR-1159) is not recorded: it is a property of one terminal,
   not of the command.
3. **Forward migration is reading.** A format-1 line reads as a `HistoryEntry` with the new keys
   absent; nothing is rewritten for the sake of it. Whenever the file *is* rewritten (trimming to
   `Policy::max_entries`), every line is written in the current format. A line of a *newer* format
   is read as far as this build understands it, and keys it does not know are kept verbatim and
   written back unchanged — a downgrade never strips what a later build recorded.
4. **A corrupt optional key costs the key, not the entry.** `context`, `result_ref`,
   `result_summary` and `mutations` that do not parse are dropped and the command is kept; a line
   that does not parse at all is skipped as before, and now *counted* so the shell can warn
   (ADR-1195).
5. **No payload is persisted** (§16.5, §42.2): the history file never holds a result value, an
   adapted output, a completion candidate, an escape sequence or a prompt frame. Full retention
   stays in memory, bounded by ADR-1191.
6. **`docs/contracts/schemas/history-entry.v1.yaml` is `ono.history-entry/1`**, field for field the
   repository spelling, `format` included. It is the record on disk; the KUANG/11 `history.query`
   record is unchanged (a projection of it, ADR-1015).

## Consequences

- `crates/ono-history/tests/history.rs::should_read_every_earlier_history_line_into_a_history_entry`
  reads a format-1 fixture of every shape written since phase A;
  `should_migrate_an_unversioned_history_file` proves a rewrite carries every line forward;
  `should_keep_a_newer_format_s_keys_when_rewriting` proves a downgrade strips nothing.
- `crates/ono-cli/tests/results.rs::should_persist_no_result_payload_by_default` proves the file
  holds the summary and none of the values.
- `ono.history-entry/1` is a schema without a provider: it describes a file, and `spec-check`
  validates it like every other schema contract.

## Alternatives considered

- **A file header line with the version.** Rejected: one torn first line would make the whole file
  unreadable, which is the failure JSONL was chosen to avoid.
- **Rewrite the whole file on first open.** Rejected: a second shell appending at the same moment
  would lose its line, and reading old lines costs nothing.
- **Persist the retained values.** Rejected by §16.5 and §42.2.
