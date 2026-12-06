# ADR-1479: A subscription refused after it was accepted is polled

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.2 §18.2; v0.9 §14.9, §20.2; ADR-0024, ADR-0034, ADR-1476
- Decided by: agent (autonomous)

## Context

`watch` asks a provider to subscribe and polls when the provider refuses (§18.2, ADR-0034). A local
provider refuses at once: `subscribe` answers an error. A remote provider cannot: the client
answers `Ok` with a stream, and the agent's refusal — its target, such as `process`, cannot be
watched for changes — arrives in that stream after the watch has taken its snapshot. Until v0.8 the
stream then simply ended, and the watch ended with status 0 after its snapshot: a remote
`watch process` showed one state and stopped. ADR-1476 made a subscription that ends without being
cancelled end with the failure it saw, so the same line now failed with `provider.unsupported` —
honest about the ending, still not the `watch` §18.2 promises (found by the run's architecture
review; the guide's headline example failed on a link).

## Decision

1. A subscription that ends with `provider.unsupported` before it reported any change is the same
   answer as a provider's immediate refusal: the watch goes on by polling, at its interval.
2. It goes on from the state its snapshot already showed: the poll loop starts with that state as
   known, so the next poll emits only what changed since — no second snapshot.
3. Every other failure of a subscription still ends the watch as ADR-1476 says (a lost link, a
   failed source, a refusal after changes were reported).
4. The snapshot events were emitted while the watch was subscribing and say `source: subscription`;
   the events after the refusal say `source: poll`. The Deck's source line follows the latest event
   (`by polling`). A consumer that needs the cadence reads it from the change events.

## Consequences

- A remote `watch process` works as it does locally: snapshot, then polled changes.
- `crates/ono-command/tests/watch.rs::should_poll_when_a_subscription_is_refused_after_it_was_accepted`
  (a fixture provider that accepts and then refuses; RED: the watch ended after its three
  snapshots) and `crates/ono-cli/tests/live_continuity.rs::should_poll_a_remote_target_its_agent_cannot_subscribe_to`
  (over a local link, a process started after the snapshot arrives as `added`, `poll`, exit 0).

## Alternatives considered

- Make the client wait for the agent's first answer before returning from `subscribe`. Rejected:
  `subscribe` is synchronous in the provider API, and a subscription that is accepted and quiet
  would block the watch until its first change.
- Restart the watch from a fresh poll. Rejected: the snapshot would be emitted twice, and a
  `watch … | to jsonl` consumer would read every object twice.
