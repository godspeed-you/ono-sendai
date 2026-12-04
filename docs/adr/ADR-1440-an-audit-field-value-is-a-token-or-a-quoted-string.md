# ADR-1440: An audit field value is a token or a quoted string

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.4.1 §14.1, §14.2; v0.7 §32.1
- Decided by: agent (autonomous)

## Context

A listening agent writes each audit event as one line of space-separated `key=value` fields
(`AuditEvent::render`, `crates/ono-protocol/src/audit.rs`). Some values are text another party
chose: the target or operation a remote peer asked for reaches `requested_capability`, and the
label an operator gave a key reaches `peer_label`. They were written unescaped, so a value holding
a space and an `=` read back as extra fields — an authenticated peer could make its own refused
request read as an allowed request by another peer (#333). The agent's standard-error sink already
passes the line through `ono_render::sanitise` (review SEC-6), which keeps a newline or a terminal
control from acting, but not a space or an `=`, and not for any other sink.

## Decision

`render` writes every string value through one rule:

- a value made only of ASCII letters, digits and `-._:/@+,[]` is written bare — every event name,
  connection id, fingerprint, address, version, capability name and timestamp the agent produces
  is such a token, so the lines operators and acceptance cases grep for keep their shape
  (`requested_capability=link.list`);
- any other value, and a value that is exactly `-` (which means *empty*), is written in double
  quotes, with `"` and `\` escaped by a backslash and every character outside printable ASCII
  written as `\u{<hex>}`.

A line therefore always splits into exactly §14.2's ten fields, in order, whatever a peer or an
operator put into one of them.

## Consequences

- A reader that splits on spaces still works for every line whose values are tokens; a reader of
  a line with a quoted value has to honour the quotes. `requested_capability=get process` becomes
  `requested_capability="get process"`, which is the one visible change in ordinary lines.
- Non-ASCII text in a label is written escaped. An audit trail is read for who did what, and an
  unambiguous byte-for-byte form is worth more there than a pretty one.
- The stderr sink's sanitisation stays; it now meets a line that is already ASCII.
- Test: `crates/ono-remote/tests/audit.rs::should_keep_a_peer_chosen_target_inside_its_own_field_when_it_holds_spaces_and_equals_signs`.

## Alternatives considered

- Validating target and operation names against the vocabulary before they are recorded — the
  other fix direction #333 names. It protects `requested_capability` only, and a refused request
  for a name outside the vocabulary is exactly the event an operator needs recorded as the peer
  sent it. Validation of what is *stored* (labels, host names) is #332's separate concern.
- Writing each event as a JSON object. Unambiguous, but it changes every line every operator and
  case reads, for a defect a quoting rule closes.
