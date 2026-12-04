# ADR-1412: A plugin-chosen wait is bounded by the call deadline, and unloading waits at most the grace period

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §31.8, §31.14, §31.15, §31.34; ADR-0959; `protocol.v1.yaml` `streams.next`
- Decided by: agent (autonomous)

## Context

`streams.next` carries a `deadline` the plugin chooses: how long the host waits for the first
value of a host stream. The supervisor converted a number with `Duration::from_secs_f64`, which
panics on a value a `Duration` cannot hold (`1e300`), and accepted any ISO span (`PT876000H`,
a century) without a bound. The wait happens inline in the instance's actor, which answers
nothing else meanwhile — not invocations, not probes, not a shutdown. `LoadedPlugin::shutdown`
then waits for the actor's reply with no bound, and so did its callers in the shell, `unload
plugin` (`session_provider.rs`) and the replacement of an instance on reload (`plugins.rs`): a
plugin could panic its own actor (the instance died without a quarantine record) or hang the
shell (#327). Other waits on the way out of the shell are bounded by `shutdown::GRACE`
(ADR-0959).

## Decision

1. **Bounded conversion.** A numeric duration is converted with `Duration::try_from_secs_f64`; a
   value no `Duration` can hold is treated like any other value that is not a duration.
2. **Bounded wait.** The wait of `streams.next` is the plugin's deadline, held to the contract's
   `call_deadline_ms` (`next_deadline`): a plugin may always ask to wait less, never longer, and
   a missing or unusable deadline means the call deadline, as before. The actor is therefore
   never held by one `streams.next` for longer than any other call may hold it.
3. **Bounded shutdown wait.** `LoadedPlugin::shutdown_within(reason, bound)` delivers the
   shutdown from a task of its own and waits for it at most `bound`, answering whether it
   finished. A caller that stops waiting does not withdraw the request: it stays queued and the
   actor carries it out — terminating the child — as soon as the call it is serving ends.
   `unload plugin` and the shutdown of a replaced instance use it with `shutdown::GRACE`.
   `LoadedPlugin::shutdown` keeps its meaning (wait until done) for the test host and for
   callers that need the instance gone before they continue.

## Consequences

- `streams.next` can no longer panic the actor or hold it past the call deadline; with the
  default contract a stream read waits at most 5 s per call, and a plugin that wants to wait
  longer calls again. The SDK example package passes `"deadline": 2000` as seconds (the wire
  unit is seconds), so its connect and listen commands now wait 5 s instead of 2000 s for a peer.
- `unload plugin` returns within the shell's grace period even when the instance is serving a
  long call or an unanswered consent question; the instance itself ends when that call does —
  at most one call deadline for the read, then the shutdown drain of `call_deadline_ms`.
- Not covered here: `kuang_host.rs` also calls `shutdown(ShutdownReason::Unload)` on a package it
  loads only to read its contributions; no invocation runs there, so nothing holds the actor,
  but the wait is still unbounded and belongs to the workstream that owns that file.
- Tests: `supervisor.rs` units
  `should_bound_every_streams_next_deadline_by_the_call_deadline_without_panicking`
  (`1e300`, `f64::MAX`, an hour, `PT876000H`, wrapped and bare) and
  `should_keep_a_shorter_streams_next_deadline_and_use_the_call_deadline_for_none`;
  `crates/ono-cli/tests/plugin_shutdown.rs` —
  `should_stop_waiting_for_a_shutdown_at_its_bound_and_still_end_the_instance_once_it_is_free`,
  which holds the actor with an unanswered consent question (deterministic, no timer race),
  asserts the bounded wait gives up, then that the queued shutdown is carried out once the
  question is answered.
- No end-to-end test drives a plugin-chosen `streams.next` deadline: no fixture package sends
  one it was told to, and the SDK's example package is outside this change. A command or a
  misbehaviour mode that sends a chosen deadline would let an acceptance-level test prove both
  halves together.

## Alternatives considered

- Refusing an over-long deadline with `runtime.schema_violation` — a plugin asking to wait long
  is not misbehaving; holding it to the host's bound answers it the same way a short wait does.
- Making the actor interruptible during a read (selecting on its message queue while it waits) —
  removes the hold entirely, but changes the actor's one-thing-at-a-time model that ordering of
  replies, credits and audit depends on; the clamp makes the hold as short as any other call.
- Bounding `LoadedPlugin::shutdown` itself — would change what every existing caller and the
  test host rely on ("after `shutdown` the instance is gone").
