# ADR-1441: A label, host name or key algorithm in a store is one word

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.4.1 §9.3, §9.7, §9.8
- Decided by: agent (autonomous)

## Context

`authorized_clients` holds one client per line, `<fingerprint> observe=… [actions=…] [label=…]`,
split on whitespace and then on `=`; `trusted_hosts` holds one pin per line,
`<host> <algorithm> <fingerprint>`, split on whitespace, with `#` opening a comment. The `--label`
of `add client-key` and `set client-key`, and the host name and algorithm of a pin, were written
into those lines as given. A label holding a space and `actions=…` read back as an action grant; a
newline in a label or host name added a whole entry; a plain space made the authorization store
unparsable, which refuses every client (#332).

## Decision

Both stores' writers (`update_store` for `authorized_clients`, `TrustStore`'s update for
`trusted_hosts`) refuse, before anything is written, any entry the update adds or alters whose
label, host name or algorithm

- is empty,
- contains whitespace (any Unicode white space) or a control character,
- contains `=`, or
- begins with `#`.

The refusal is `type.mismatch` (`Ono-Sendai-E0201`) with `field` in its metadata, and the store is
unchanged. The rule lives in one function, `store_file::one_field`, which both writers call.

Entries already in a store are not re-checked: a store an earlier release wrote with such a value
can still be updated, and `set client-key --label` can replace the value.

## Consequences

- The check is at the store boundary, so every caller — the CLI, an agent's operator tooling, a
  future command — gets it without repeating it.
- Labels are single words. A label with a space was never readable anyway (the store refused to
  parse), so nothing that worked stops working.
- Tests: `crates/ono-cli/tests/client_keys.rs::should_refuse_a_label_that_would_not_read_back_as_one_field_and_leave_the_store_unchanged`,
  `crates/ono-protocol/tests/store_writers.rs::should_refuse_a_host_or_algorithm_that_would_not_read_back_as_one_field_of_its_line`.

## Alternatives considered

- Quoting values in the store, as ADR-1440 does for audit lines. The store is a file people edit
  by hand (§9.3), and a quoting rule they have to follow to edit it is worse than a label that
  is one word.
- Validating only in the CLI. Leaves the library writers open to the next caller.
- A new error code. `type.mismatch` already means "a value did not have the type the operation
  requires", and a one-word label is that type.

## Amendment (2026-12-04, Phase B review): a value is checked when the update changes it

"Entries already in a store are not re-checked" held only for entries an update did not touch. An
entry the update altered in any field was checked whole, so a store 0.7.0 wrote with a label such
as `env=prod` (or an empty `label=`) refused `set client-key <fingerprint> --allow …` — the command
ADR-1416 tells an operator to run after upgrading — because the grant copied the entry with its
label.

**Decision.** A value is held to the one-field rule when the update changed it, compared with the
store as it was before the update under the same key:

- `authorized_clients`: a label is checked unless the entry with the same fingerprint already
  carried exactly that label.
- `trusted_hosts`: a host name is checked unless the store already held a pin for that host; an
  algorithm is checked unless that host was already recorded under it.

A new entry, a new label, a new host and a new algorithm are checked as before. Tests:
`crates/ono-cli/tests/client_keys.rs::should_grant_an_entry_whose_label_an_earlier_release_wrote_and_still_refuse_a_new_bad_label`,
`crates/ono-protocol/tests/store_writers.rs::should_repin_a_host_an_earlier_release_stored_and_still_refuse_a_new_one_of_that_shape`.
