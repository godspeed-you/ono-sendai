# ADR-1198: The rows of ADR-1127's crosswalk and inventory that #233 closes

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §48.1, §48.2; v0.7 §3.9, §3.10, §16, §17, §31, §42, §45.6, §45.7
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1132, ADR-1191 … ADR-1197

## Context

ADR-1127 routes two crosswalk rows, one inventory row (part f) and three defects (part g) to #233.
Each is closed by the increment that delivers it and said so here, as ADR-1162 did for #226 and
#227.

## Decision

The rows stand as follows after #233:

| ADR-1127 row | Was | Now | Proof |
|---|---|---|---|
| crosswalk `HistoryEntry` | partial: `ono_history::Entry`, no schema, no context, result reference or mutations | **canonical**: `ono_history::HistoryEntry`, format 2 adds `context`, `result_ref`, `result_summary`, `mutations`; `ono.history-entry/1` (ADR-1194) | `crates/ono-history/tests/history.rs::should_read_every_earlier_history_line_into_a_history_entry` |
| crosswalk `ResultRef` | absent as an identity | **canonical**: `ono_history::ResultRef`, a result number issued once; `ResultHistory` resolves, inspects and expires it (ADR-1191) | `crates/ono-history/tests/results.rs::should_report_what_a_result_reference_refers_to` |
| part f: history recall and reverse search | two implementations | **one**: the editor's; `Cursor`, `Direction` and `search_before` removed (ADR-1197) | `crates/ono-cli/tests/history_pty.rs::should_recall_and_search_history_at_a_plain_terminal` |
| part g: `@-N` past retention — `resolve.target_not_found` or `null` | defect | **closed**: `result.expired` / `result.not_retained` in both paths (ADR-1192) | `crates/ono-cli/tests/results.rs::should_fail_an_expired_reference_without_running_anything` |
| part g: history open and flush failures are silent | defect | **closed**: warnings, and `history.strict_durability` (ADR-1195) | `crates/ono-cli/tests/history.rs::should_start_and_warn_with_a_corrupt_history_entry` |
| part g: no format version; the history policy is not configurable | defect | **format: closed** (ADR-1194). **Policy: partly** — `history.exclude_sensitive_results` (ADR-1193) and `history.strict_durability` (ADR-1195) are configurable; the redaction *patterns* and the entry limit remain the built-in defaults of ADR-0262 and `Policy::default()` | as above |

The remaining half of the last row — user-configurable redaction patterns and entry limit — is not
needed by any #233 criterion and is reported for triage rather than built here (§2 invariant 23).

## Consequences

- ADR-1127's table is not edited (accepted ADRs are history); this record is where a reader finds
  the rows' state after #233.

## Alternatives considered

- **Edit ADR-1127's rows in place.** Rejected: AGENTS.md §8 never rewrites an accepted ADR.
