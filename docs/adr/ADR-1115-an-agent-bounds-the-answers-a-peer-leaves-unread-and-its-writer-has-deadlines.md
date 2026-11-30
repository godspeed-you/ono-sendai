# ADR-1115: An agent bounds the answers a peer leaves unread, and its writer has deadlines

- Status: accepted
- Date: 2026-11-25
- Spec refs: v0.4.1 §12.1, §12.3, §12.5, §12.6, §14.1, §18.5; spec §18.5; ADR-0015 T7, ADR-1095
- Issues: #308 (reviews PRF-2, ARC-13, SEC-1, SEC-2)
- Decided by: agent (autonomous)

## Context

`connection.rs` queues every outbound frame on an unbounded channel and argues that credit bounds
it: no data frame leaves before its consumer granted room. That argument covers data. It does not
cover what an agent writes without credit because its peer asked: the `end` that answers a probe
(ADR-1095, new in v0.6.6, announced to every authorized connection) and the refusal of a stream
beyond `max_streams`. A peer that sends probes and never reads makes the agent queue one frame per
probe for ever — the security review reproduced 2 million unread probes growing an agent to
467 MB.

The same review found the writer itself unbounded in time. A peer that stops reading leaves the
writer blocked in `write_all`; when the session ends — the caller hangs up, a revocation drops it
(§12.5), the serving loop returns and its registry slot is released (§12.1) — the writer task
still owns the socket and the queue, outside every ceiling. That part predates v0.6.6
(`git show 42cf37d6:crates/ono-protocol/src/connection.rs`: the same unbounded queue and the same
`write_all` with no deadline); the probe made it cheap to exploit.

## Decision

**An allowance of unread answers.** Frames no credit governs are queued through
`FrameSink::send_uncredited`, which counts them until the writer has written them. At most
`MAX_UNCREDITED_FRAMES` (1024) may wait at once. The 1025th is refused; the agent ends the
connection with `ProtocolError::UnreadAnswers` — `remote.protocol_mismatch` (E0602), the code the
link's other enforced bounds (`CreditExceeded`, `TooManyStreams`, oversized frames) already carry,
not retryable — and records `connection.limit_denied` with that code, the audit kind §14.1's
trail already has for a connection ended at a limit. That error is the agent's own and the
record its trail's: nothing is written to the peer, which is not reading what it is sent anyway
(review R2R-9). No new error code, no new audit kind. The
probe's answer and both frames of a stream refusal count; credited data and the client's control
frames (cancel, credit) do not — they are bounded by credit and by the peer's own window, and a
full queue must never block a cancel (§18.5). An honest peer reads what it asks for and never
comes near the allowance: a probe pass is one probe per link.

**Two deadlines on the writer.** While the session lives, one write that makes no progress for
`WRITE_DEADLINE` (30 s) ends the connection: an honest reader drains the socket continuously (the
client's reader task forwards every frame as it arrives), so a write stalled that long is a peer
that is not reading. Once the session has ended (`FrameSink::hangup`, which every end of a
serving loop and every dropped `Link` calls), whatever is still queued gets at most the handshake
timeout to leave — the one figure §12.2 already gives an unresponsive peer, configured by
`limits.remote_handshake_timeout_ms` — and then the socket is dropped and the rest is never
written. So a non-reading peer holds its socket at most that long past its registry slot or its
revocation.

## Consequences

- Memory per connection for frames nobody granted credit for is bounded by 1024 small frames;
  the queue for credited data stays bounded by credit, as before.
- A revoked or ended session releases its socket within the handshake timeout whatever the peer
  does. The "writer task has no write deadline after `serve` returns" entry of the run's notes is
  closed by this decision.
- A link whose network stalls for more than 30 s mid-write is ended rather than waited on; the
  holder re-dials (agent-held links back off and reconnect, ADR-1097).
- Tests: `crates/ono-protocol/tests/probe.rs::should_end_the_connection_of_a_peer_that_asks_for_probes_and_never_reads_the_answers`
  (a 1 KiB socket, 1280 unread probes: the agent ends the connection with the bound and the audit
  record; on the old code the serving task never ended),
  `…::should_let_go_of_a_peer_that_stops_reading_once_the_session_has_ended` (400 unread answers
  behind a 1 KiB socket, the caller hangs up: past the deadline the peer reads again and receives
  less than it asked for, because the writer let the socket go; on the old code it received all
  6,400 bytes). `docs/contracts/hardening/security_boundaries.yaml` lists the `Message::Probe`
  dispatch path with the allowance as its guard.

## Alternatives considered

- **A bounded writer channel for everything.** A full queue would block a cancel behind the data
  it cancels (the reason the module gave for leaving the queue unbounded), and would make credited
  producers wait twice.
- **Rate-limiting probes.** Bounds the rate, not the queue: a peer that never reads still grows
  it, only slower.
- **A new error code (`remote.peer_not_reading`).** The brief forbids a new taxonomy where the
  link's enforced bounds already have one; the message names the bound.
- **A configurable allowance.** No operator has a reason to tune it; an honest peer uses a
  handful. A figure in the code, named here, is the smaller surface.

## Amendment (v0.6.6 remediation, review R2R-2)

The decision claimed credit bounds every credited frame, and it did not, in two ways the review
found or that follow from it:

- **A finished stream's frames outlived its slot.** Each new stream gets a fresh window; one that
  fails at once spends it on its `failure`, sends its `end` without credit, and gave its
  `max_streams` slot back when its task returned — while both frames still waited. A peer that
  opens short streams and reads a few KiB now and then grew the agent without bound (reproduced:
  100,000 streams, RSS 33 → 85 MB, nothing ended the connection). A cancelled stream did the same:
  `cancel` freed the slot at once.
- **Credit is the peer's word.** A peer that grants credit and reads nothing made the agent
  produce and queue everything it granted.

Now the bound is structural. A stream keeps its slot until the writer has taken its last frame
off the queue — its `end` holds the slot, a `cancel` cancels without freeing it — and every frame
a stream queues holds one unit of that stream's window until the writer takes it, so a producer
never has more than its window waiting whatever credit arrives. Queued frames per connection are
therefore at most `max_streams × (window + 1)` plus `MAX_UNCREDITED_FRAMES`. A peer that opens
streams beyond its slots meets the stream refusal, which counts against the allowance, and past it
the connection ends as a probe flood does: E0602, `connection.limit_denied`. An honest client
reads what it asks for, so its slots come back as its answers leave.

Tests: `crates/ono-protocol/tests/outbound.rs` —
`should_end_the_connection_of_a_peer_that_opens_many_short_streams_and_reads_nothing` (3,328
failing streams behind a 1 KiB socket: E0602 and the audit record; red before, the serving task
never ended), `should_serve_a_client_that_opens_and_finishes_many_streams_and_reads_them` (4,000
streams, 200 at a time, all answered, the link alive), and
`should_not_queue_more_than_a_window_for_a_peer_that_grants_credit_without_reading` (100 grants of
1,000 to an endless stream nobody reads: at most a window and a socket's worth produced; red
before, 100,024). Against the stdio agent, the reviewer's `slowread.py` (100,000 unknown-target
streams, 4 KiB read every 5 s) now ends at E0602 within five seconds after 1,611 streams.

## Amendment (v0.6.6 remediation, review R2R-3)

The write deadline ended only the writer task. The serving loop went on reading and running
requests whose answers went nowhere while its registry slot stayed held, and on the client the
`Link` stayed alive with its streams waiting for ever, so an agent-held link never re-dialled.
Now the writer says why it gave up while the session lived — nothing accepted for the deadline
(`Stalled`), or a write that failed (`Failed`) — and the session ends with it: the serving loop
returns `remote.unreachable` (with `timeout_ms` for a stall), recorded as
`connection.limit_denied` for a stall and `connection.disconnected` for a failure, which releases its
slot; a link fails as a link whose reader failed does — every open stream gets the failure,
`closed()` fires, `is_alive()` is false. A writer that ends because its owner hung up is not a
failure and ends nothing further.

Tests (paused time): `crates/ono-protocol/tests/outbound.rs::should_end_the_session_when_its_peer_reads_nothing_for_the_write_deadline`
and `…::should_fail_the_link_when_its_transport_stops_accepting_what_it_writes` (a transport
whose writes, flushes and shutdowns stay pending), both red before.

## Amendment (v0.6.6 remediation, review R2R-4)

The decision gave whatever was still queued "at most the handshake timeout to leave" once the
session ended, revocation included; so a revoked client that stopped reading kept its socket for
the handshake timeout past its revocation decision (reproduced: ~10.6 s), not §12.5's 5 s, and
queued values could still reach a peer whose grant had been withdrawn. Now the two ends differ:

- A session whose serving loop **returned** — the caller hung up, the transport failed, a bound
  ended it — hangs up as before: what it queued gets the handshake timeout to leave.
- A session **ended from outside** — its future dropped by the listener on revocation, or by a
  shutdown — abandons the queue: the writer stops at once, writes nothing more and drops the
  socket. A revoked peer is owed nothing after the revocation is decided.

So a revoked client's socket is closed when the sweep decides (within its 1 s interval), whatever
the peer reads. Test: `crates/ono-remote/tests/limits.rs::should_close_the_socket_of_a_revoked_client_that_stopped_reading_within_five_seconds`
(real TLS; a client with the widest window that reads nothing after the handshake, 64 endless
streams; after the store drops it, the agent's end of the connection leaves `ESTABLISHED` in the
kernel's TCP table within 5 s — red before, still established after 5 s).

## Amendment (v0.6.6 remediation, review R2R-6)

The decision said a write that "makes no progress" for `WRITE_DEADLINE` ends the connection; the
code set one deadline around a whole frame's write and flush, so a legitimate 1 MiB frame over a
link slower than about 35 KB/s was cut while its bytes still moved. Now the frame is written in
the pieces the transport accepts, and the deadline runs from the last moment it accepted any: a
frame is cut only when nothing has been accepted for the deadline. The flush that follows is
bounded the same way from the last accepted bytes; for TLS that is at most the record buffer the
TLS layer holds. Test: `crates/ono-protocol/tests/outbound.rs::should_not_cut_a_frame_that_keeps_moving_however_long_it_takes_in_total`
(paused time; a transport that accepts one byte every 3 s carries a ~45 s frame whole — red
before, the frame was cut at 30 s); the stall tests of R2R-3 prove a transport that accepts
nothing is still cut.

## Amendment (v0.6.6 remediation, review R2R-7)

v0.4.1 §12.4 centralizes stream and credit limits in one `Limits` contract and has them printed.
The allowance and the write deadline were constants beside the writer. They are now fields of
`ono_protocol::Limits` (`max_uncredited_frames`, `write_deadline`), whose setters clamp like every
other (1 … 1024 frames; 100 ms … 30 s), and the listening agent's start-up summary prints both
("maximum unread answers per connection 1024", "write deadline 30s") before the handshake
timeout. They are not operator settings: none of `Limits`' stream and credit bounds is a
`limits.*` key (frame payload, value depth, streams and credit are fixed the same way), so making
these two settable would be a pattern of their own. Instead `limits.yaml` gains a `fixed_bounds`
list — every bound the code enforces and no operator sets, with its figure — and
`remote_limits.yaml` a `stream_bounds` list that points at those rows as the ceilings point at
theirs. `STORE_LOCK_WAIT`, `MAX_REFUSAL_MESSAGE`, `MAX_REPORTED_HOSTS` and the new
`MAX_LINGERING_REFUSALS` are rows of `fixed_bounds` too. Test:
`crates/ono-remote/tests/limits.rs::should_register_every_fixed_protocol_bound_with_the_figure_the_code_enforces`;
`crates/ono-cli/tests/agent_startup.rs` asserts the two printed lines. The alternative recorded
above ("a configurable allowance") stays rejected; "a figure in the code" now has its registry row.

## Amendment (v0.6.6 remediation, review R3-1)

The R2R-2 amendment made a `cancel` cancel without freeing the stream's slot. The client frees its
own slot the moment it sends the cancel, so the two ends counted differently: a client that
opened and cancelled streams faster than their producers stopped and their last frames left met
`remote.protocol_mismatch` "the link already has 256 streams open" for a stream inside its own
count, each refusal counted against the unread-answer allowance, and past it the connection ended
with E0602 — where v0.6.5 served every request (reproduced against the stdio agent: 300 cancelled
`get process` streams then one wanted query → refused; a burst of 1,500 → the agent exited).

Now a stream holds one of two kinds of place:

- **Open.** From its start until it is cancelled or the writer has taken its `end`: at most
  `max_streams`, and the only count admission looks at. A cancel gives this place back at once,
  exactly as the client's count does, so a client never meets the refusal for a stream inside its
  own `max_streams`; only a peer that opens more than that without cancelling does.
- **Draining.** From the cancel until its producer has stopped and the writer has taken its
  `end`: at most `max_streams`. When none is free the serving loop waits for one before it reads
  the next frame — backpressure, not a refusal: the peer is read more slowly, never cut for it.
  The data frames of a cancelled stream — values, events, failures, outcomes, link tables — are
  let go unwritten as the writer reaches them (the client drops every frame of a stream it
  cancelled, `link.rs` `spawn_reader`); its `end` is still written, as in v0.6.5, so every stream
  is closed on the wire. For a peer that reads, a draining place comes back as soon as the
  producer has stopped and the writer has got past what was queued before the cancel.

**The invariant.** At most `2 × max_streams × (window + 1)` stream frames are queued, plus
`max_uncredited_frames` frames no credit governs — 2 × 256 × 33 + 1,024 = **17,920 frames** at the
default `Limits` — and at most `2 × max_streams` producers run, each started by one request read
from the peer. A peer that opens and cancels while reading nothing holds every draining place
behind the frame its writer cannot write, the loop stops reading it, and the write deadline ends
the connection (`connection.limit_denied`); short failing streams it does not cancel still meet the
refusal and the allowance (E0602) as before; credit granted without reading still makes a producer
queue at most its window.

**Numbers in that invariant (review R3-4).** The bound is in frames, each up to
`max_frame_payload` (1 MiB): it bounds the count of things queued, and so their bytes only as
frames × the frame limit. The write deadline is on progress (R2R-6) with no overall bound: a peer
that accepts a byte every 29 s holds the writer for as long as it does — within the bound above —
and the `flush` after a frame's bytes is bounded only from the last bytes the transport accepted.

Tests: `crates/ono-protocol/tests/outbound.rs` —
`should_admit_and_answer_a_prompt_reader_that_cancels_streams_in_bulk` and
`should_admit_and_answer_a_slow_reader_that_cancels_streams_in_bulk` (paused time; 1,024 streams
opened and cancelled at once, whose producers stop only 100 ms after the cancel, then one wanted
stream: answered, link alive — red before, refused with "the link already has 256 streams open",
and for the slow reader the connection was ended), and
`should_bound_what_a_peer_that_opens_and_cancels_and_reads_nothing_makes_the_agent_hold` (a
non-reader with one stream it keeps and 20,000 open-and-cancel pairs behind a 1 KiB socket: the
agent reads at most what its draining places and two buffers hold, then the connection is ended
and recorded; with the wait for a draining place removed it read all 40,003 frames).
`should_not_queue_more_than_a_window_for_a_peer_that_grants_credit_without_reading` now also
asserts the producer filled its window, so it cannot pass with a producer that never ran (R3-7);
with the per-frame window accounting removed it fails (100,024 values produced).
