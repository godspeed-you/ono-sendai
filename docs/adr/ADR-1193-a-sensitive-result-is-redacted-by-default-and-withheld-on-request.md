# ADR-1193: A sensitive result is redacted by default and withheld on request

- Status: accepted — amended by ADR-1207 (decision 3: every field of a history entry passes the policy the command text passes)
- Date: 2026-11-30
- Spec refs: v0.7 §17.2, §17.4, §31.1, §32.5, §34.3; v0.2 §17.5, §20.2
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1134 (decisions 1, 3, 4: no new secrecy model; a `ResultRef`'s sensitive exclusion
  uses the history `Policy`), ADR-0262, ADR-1191

## Context

v0.7 §17.4: "Sensitive values MAY be excluded from reusable result retention." §31.1 lists
"result sensitivity" among the retention limits, and §32.5 requires structured history to apply
"the same or stronger secret-handling rules as legacy command history". ADR-1134 fixes the
mechanism — the history `Policy`'s pattern redaction (ADR-0262), no `Secret` type, no field-level
flag — and leaves the policy's *configuration* to #233: until now the session hard-wired
`Policy::default()` for retention, with no way to ask that a result holding a secret not be kept
at all.

## Decision

1. **`history.exclude_sensitive_results`**, a bool setting declared in the settings catalogue:
   - `false` (default) — ADR-0262 unchanged: a retained value has every secret the history policy
     names replaced by `<redacted>`, and its reference reports `Secrecy::Redacted`;
   - `true` — a result any of whose retained values holds such a secret is not retained at all.
     It still receives a reference (the result happened, and numbers are never reissued,
     ADR-1191), its reference reports `Secrecy::Withheld`, `@-N` to it fails
     `result.not_retained` with the reason `withheld` (ADR-1192), and the retention notice says so
     on standard error at the time.
   A bool rather than a two-word string, because the catalogue types a bool and refuses anything
   else, where a string setting would accept a misspelling silently.
2. **"Sensitive" means what the history `Policy` redacts** — the same patterns that keep a secret
   out of the command history (ADR-0262, ADR-1134 decision 1). Command history and result retention
   share one policy, so neither can keep what the other removed (§32.5).
3. **The structured history entry carries no payload at all** (ADR-1194): its result summary is a
   type, a count and a truncation flag, so nothing a result held — secret or not — reaches the
   history file. That is strictly stronger than the legacy rule, which redacts the command line and
   keeps it.
4. **The retention notice and the expiry errors name no value** (§34.3): they say *that* a result
   was withheld and why, never what it held.

## Consequences

- `crates/ono-history/tests/results.rs::should_redact_or_withhold_a_sensitive_result_as_the_policy_says`
  proves both modes in the library; `crates/ono-cli/tests/results.rs::should_keep_a_sensitive_value_out_of_retention`
  proves the setting end to end, and case `538-sensitive-result-is-not-retained` in the container.
- A user who wants a stricter or wider definition of "sensitive" needs configurable redaction
  patterns, which this record does not add: the patterns stay ADR-0262's defaults.

## Alternatives considered

- **Exclude by default.** Rejected: §17.4 says "MAY", ADR-0262's redaction already keeps the secret
  out, and excluding by default would make every result that mentions `--password=` unreusable
  without the user having asked.
- **A per-field sensitivity marker.** Rejected by ADR-1134: a new secrecy model is not
  presentation.
