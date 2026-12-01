# ADR-1235: A value held under a secret-named field is sensitive

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §17.4, §31.1, §32.4, §32.5; v0.2 §17.5, §20.2
- Issues: #233 (review finding T-REV S13)
- Decided by: agent (autonomous)
- Builds on: ADR-1134 (no new secrecy model: the history `Policy` decides), ADR-1193 (redact by
  default, withhold on request), ADR-1207 (a secret-named variable's value is a secret)

## Context

ADR-1193 made "sensitive" mean what the history `Policy` redacts, applied to the text of every
string a retained value holds. The text alone misses the commonest structured secret: a value held
under a name that says what it is. `$env | select AWS_SECRET_ACCESS_KEY` retains
`{AWS_SECRET_ACCESS_KEY: "wJalr…"}`; the value matches no pattern, so under
`history.exclude_sensitive_results` the result was retained, no notice was given, and `@-1` reused
the secret. The walk (`map_text`) never saw record field names or map keys.

## Decision

1. **The policy decides, as before, and it is asked one more question**: a string held under a
   record field or map key — directly or through a list — is sensitive when the policy would redact
   it assigned to that name on a command line (`AWS_SECRET_ACCESS_KEY=…`, `db_password=…`). It is
   the same rule ADR-1207 applies to a variable's value, so command history, structured history
   and result retention agree on what a secret is, and a user-configured pattern widens all three.
2. Under `Redact` (the default) such a value is replaced by `<redacted>` in the retained copy and
   the reference reports `Secrecy::Redacted`; under `Exclude` the result is withheld, the notice is
   given, and `@-N` fails `result.not_retained` — ADR-1193 unchanged otherwise.
3. **Scope.** The names themselves are kept (a field name is structure, not a secret). `Bytes` are
   opaque and not inspected; a `Path` is a location, never a credential the policy names; an
   `Error` is a message the shell or a provider wrote about a failure. None is walked, as before.
   The rule applies where history policy sees values — retention of results — and not to what a
   command prints, which is the command (v0.7 §32.4 keeps rich views to what plain views redact).

## Consequences

- `ono_value::Value::map_text_named` walks text with the name it stands under.
- Proofs: `crates/ono-history/tests/results.rs::should_treat_a_value_held_under_a_secret_named_field_as_sensitive`
  (both modes), the reviewer's reproduction in
  `crates/ono-cli/tests/results.rs::should_withhold_a_secret_held_under_a_secret_named_field`, and
  case `538-sensitive-result-is-not-retained`.

## Alternatives considered

- **A schema-level `secret` field flag.** Rejected by ADR-1134: a new secrecy model is not
  presentation, and no schema declares one today.
- **Treat every field whose name contains `key`.** Rejected: `primary_key`, `keyboard`; the policy's
  own words (password, token, secret, api key, credential) are the ones that fire.
