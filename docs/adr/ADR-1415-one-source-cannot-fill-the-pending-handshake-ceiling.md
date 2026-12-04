# ADR-1415: One source cannot fill the pending-handshake ceiling

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.4.1 §11.3, §12.1, §12.2, §12.6, §13.1, §14.1, Appendix A; ADR-1057
- Decided by: agent (autonomous)

## Context

A listening agent takes a pending-handshake slot at TCP accept, before the peer has proved anything,
and holds it until TLS and the Ono `Hello` complete or the handshake timeout (10 s) passes. v0.4.1
§12.2 fixes the ceiling at sixteen, and it is global. So one host that opens sixteen TCP
connections and sends nothing — and opens them again as they time out — keeps every authorized
client out: each client's connection is closed at accept, before TLS (#321). The staging note
"A peer that never completes TLS holds a pending-handshake slot for the whole handshake timeout"
(ADR-1057's R2R-5 amendment) recorded the same exhaustion; this decision closes it.

The agent cannot know who a peer is before TLS completes, so whatever bounds a peer at accept is
about where it connects from and how it behaves, not who it is.

## Decision

Two bounds below §12.2's ceiling, both fixed and applied in `ono-remote`'s listener before any
cryptography is spent:

1. **A source holds at most `MAX_PENDING_HANDSHAKES_PER_SOURCE` (4) pending handshakes**, and
   never more than `limits.remote_pending_handshakes`. A source is one IPv4 address, the IPv4
   address inside an IPv4-mapped IPv6 one (a dual-stack listener sees IPv4 peers that way), or one
   IPv6 /64 — one host owns a /64. A peer over the bound is closed at accept and recorded as a
   `connection.limit_denied` with `remote.connection_limit`, exactly as a peer over the global
   ceiling is; nothing is written to it (§13.1). The global ceiling is checked first and stays
   sixteen and configurable.
2. **A peer has `FIRST_BYTE_TIMEOUT` (2 s) after accept to send the first byte of its TLS
   handshake**, and never longer than the handshake timeout. The listener waits with
   `TcpStream::peek`, so the byte stays for TLS. A peer that sent nothing is closed then and
   recorded as a `connection.limit_denied` with `remote.handshake_timeout`; its slot is free eight
   seconds earlier than before. A byte, an end of stream or a socket error go on to TLS, which
   decides them as it did.

Both are rows of `docs/contracts/hardening/limits.yaml`'s `fixed_bounds`
(`remote.max_pending_handshakes_per_source`, `remote.first_byte_timeout_ms`), held to the code by
`crates/ono-remote/tests/limits.rs`, and described under `remote.pending_handshakes` in
`remote_limits.yaml`. Neither is configurable: four concurrent handshakes per address is room for a
client's retries and for several clients behind one address, whose handshakes each take
milliseconds, and a ClientHello follows a connect at once.

**Relation to the specification.** No sentence of §12 is departed from, so this record carries no
`Spec deviation` heading. §12.2's ceiling is still sixteen pending handshakes for the agent, and a
peer that does not complete TLS plus negotiation within the handshake timeout is still
disconnected — a silent one sooner. What changes is what one source observes: its fifth concurrent
pending connection is closed, where sixteen used to be accepted. §12.2 sets a ceiling for the
agent and promises no source a share of it. §11.3 forbids source addresses "substitut[ing] for
cryptographic client authentication"; the per-source bound grants nothing and is no trust decision
— every peer it admits still proves its key and is authorized by it (§12.3's per-client ceiling
stays keyed on the fingerprint).

## Consequences

- Exit test of #321: `crates/ono-remote/tests/limits.rs::should_let_an_authorized_client_in_while_another_source_holds_connections_open`
  — one loopback source opens sixteen connections, each stalled inside a TLS handshake it began,
  under a two-minute handshake timeout; an authorized client from another source links, and the
  first source is still holding exactly four. Before the fix the sixteen fill the global ceiling
  and the client is closed at accept.
- `should_close_a_peer_that_sends_nothing_long_before_the_handshake_timeout` proves the first-byte
  deadline: under a two-minute handshake timeout, a silent peer is closed within the suite's
  twenty-second wait, its slot is reusable and the audit names `remote.handshake_timeout`.
- `listener.rs`'s unit test proves the source grouping (IPv6 /64, IPv4-mapped, IPv4).
- Existing tests that opened many silent connections from 127.0.0.1 now give each peer a source of
  its own (`127.0.0.N`, all of which Linux routes to the loopback interface) and, where they are
  about the handshake timeout, a first TLS byte, so each still proves the rule it was written for:
  `should_refuse_a_seventeenth_pending_handshake`,
  `should_drop_a_handshake_that_has_not_completed_within_the_timeout`,
  `should_keep_accepting_after_one_connection_fails`,
  `should_not_let_unknown_keys_that_never_say_hello_lock_an_authorized_client_out`. The last
  completes TLS from a chosen source through `ono_remote::tls_connect_over`, the client handshake
  over a TCP stream the caller connected — `tls_connect` split in two, no new behaviour. It is the
  one seam the tests needed.
- Residual: an attacker with four or more sources — or many IPv6 /64s — can still fill the global
  ceiling, and a peer that sends one byte and stalls holds its slot for the handshake timeout. The
  levers stay `limits.remote_pending_handshakes` and `limits.remote_handshake_timeout_ms`, and
  network ACLs as §11.3 allows. The startup summary does not print the two fixed bounds.

## Alternatives considered

- **A configurable per-source bound** (`limits.remote_pending_handshakes_per_source`): a new
  configuration key, catalogue row and startup line for a figure no operator has a reason to
  change; a fixed bound can become a setting later without a change of behaviour.
- **Per-source keyed on the full IPv6 address**: one host owns a /64 and could rotate addresses
  inside it to open sixteen sources.
- **A coarser IPv6 prefix (/56, /48)**: lumps unrelated hosts of one provider together, which turns
  the bound into a way to lock a neighbour out.
- **Only the first-byte deadline**: a host reconnecting every two seconds still holds all sixteen
  slots, so it shortens the exhaustion without ending it.
- **Raising the global ceiling**: moves the number an attacker needs, and §12.2 fixes the default.
