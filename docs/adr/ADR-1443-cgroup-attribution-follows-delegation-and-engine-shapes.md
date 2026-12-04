# ADR-1443: A cgroup path names a system unit above a delegation and a container only in an engine's shape

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §23.1; ADR-0983
- Decided by: agent (autonomous)

## Context

A process record states the systemd service and the container that claim it, read from
`/proc/<pid>/cgroup` (`crates/ono-provider-linux/src/procfs.rs`). The unit was the innermost path
component ending in `.service`, the container the innermost component carrying a run of exactly
sixty-four lowercase hex digits. systemd delegates the subtree below `user@<uid>.service` to that
user, who may create control groups of any name there — `…/user@1000.service/app.slice/sshd.service`,
or a directory named with sixty-four hex digits. Such a process was attributed to the system unit
`sshd.service`, or to a container, and selectors, relations and plans built on the attribution
showed or acted on the wrong process (#334). The line was also split on its *last* colon, so a
user-created name containing `:` could put a path of its choosing after it.

## Decision

- A line is split on its first two colons only; the path is everything after the controllers.
- The service is the **outermost** `.service` component on the path. The system manager knows the
  unit it delegated, not what was created below it, so a process anywhere below
  `user@1000.service` (or below any unit with `Delegate=`) belongs to that unit.
- A container is named only where an engine puts its id: `docker-<id>.scope`, `libpod-<id>.scope`,
  `cri-containerd-<id>.scope`, `crio-<id>.scope`, `/docker/<id>`, `/libpod_parent/libpod-<id>`,
  and `/kubepods/…/pod<uid>/<id>`, where `<id>` is exactly sixty-four lowercase hex digits. The
  innermost such component wins.

## Consequences

- A process in a user's own service is now attributed to `user@<uid>.service` rather than to the
  user unit's name, which the system service provider could not resolve anyway, or resolved to
  the wrong unit.
- **Residual:** a user can still name a control group inside their own delegation after an engine
  shape (`…/user@1000.service/docker-<id>.scope`), and the process is attributed to that id.
  Rootless Podman puts its containers in exactly that place, so refusing the shape below a
  delegation would lose every rootless container. The record's `uid` still shows whose process it
  is. Recorded as a limitation of #334 in the release note.
- Tests: `procfs.rs` units `should_name_the_delegating_unit_when_a_service_is_nested_below_a_delegation`
  and `should_name_a_container_only_in_an_engines_own_shape`;
  `crates/ono-provider-linux/tests/process.rs::should_not_attribute_a_process_to_a_system_unit_or_a_container_a_delegated_cgroup_is_named_after`;
  the existing `should_name_the_container_a_process_runs_in_when_its_cgroup_carries_the_engines_id`
  keeps passing unchanged.

## Alternatives considered

- Ignoring everything below `user@*.service` — loses rootless containers and a user's own
  manager unit.
- Asking systemd over D-Bus which unit owns a PID (`GetUnitByPID`) — authoritative, but a D-Bus
  round trip per process in a listing, and absent in containers without a system bus.

## Amendment (2026-12-04, Phase B review): the bridge, and nothing below a user's delegation

The review found two things the decision above left open.

1. **A second reader with the old rule.** The spatial bridge (`ono-spatial-index`, `bridge.rs`
   `container_id_in`) composes a `container.contains_process` edge, at `strong` confidence, from a
   process record's cgroup path whenever the record's `container` is null — which is exactly what
   the provider now answers for a look-alike path. The bridge still accepted any component ending
   in sixty-four hex digits, so the decision above was undone one layer up.
2. **The residual was not harmless.** `ono-change-impact`'s whole-role rule counts
   `container.contains_process` as role membership (§28.3). A user who names a control group of
   their own after a container's id adds a member nobody targets, so a plan that stops every real
   member of the container no longer reads as one that leaves the role without a serving member,
   and the `risk.bulk.whole-role` CRITICAL finding — the one that requires acknowledgement before
   apply — is not raised.

**Decision.**

- The bridge applies the provider's rule: a container is named only in an engine's own shape
  (`docker-<id>.scope`, `libpod-<id>.scope`, `cri-containerd-<id>.scope`, `crio-<id>.scope`,
  `/docker/<id>`, `/libpod_parent/libpod-<id>`, `/kubepods/…/pod<uid>/<id>`), the innermost such
  component winning. Neither crate depends on the other and none of their shared dependencies is
  a place for Linux cgroup layout, so each carries the rule; both are tested against one table,
  `ono_testkit::cgroup::container_attribution_cases`, so they cannot drift apart.
- **Nothing below a user's delegation names a container**, in both places: path components from
  the first `user@<uid>.service` inwards are not considered. An engine's scope *above* a
  delegation (a user session inside a container) still names its container.

This replaces the Consequences item "Residual: a user can still name a control group inside their
own delegation after an engine shape … and the process is attributed to that id": that is no
longer so.

**Consequences.**

- **Rootless containers lose their `container` field** on process records, and the bridge composes
  no membership for them: rootless Podman (and rootless Docker) put their containers below
  `user@<uid>.service`, where an engine's scope cannot be told from one the user named. `get
  container` still lists them through the engine's API, and the process record's `cgroup` and `uid`
  still say where the process runs and whose it is. No test or acceptance case relied on rootless
  attribution. `ono.process/1` and `ono.process-detail/1` say so in the `container` field's doc.
- **Harm analysis of what remains.** A user's control groups can still be named after anything,
  and what follows from that is now: no privilege escalation (attribution grants nothing; every
  action on a process is authorized against the process itself and confirmed by pid and start
  time); no access to any resource (attribution reads nothing and opens nothing); no cross-user
  disclosure (a record shows what `/proc` already shows to whoever may read it); no authorization
  decision on a forged container identity (no grant, capability or confirmation keys on a
  process's container; `--service` selectors resolve through the outermost unit, which a user
  cannot forge either); no action against another container or workload (a membership the user
  could forge before attached only the user's own process to a container, and is no longer
  composed). The path by which a forged membership could suppress the whole-role CRITICAL finding
  is closed by this amendment.
- Where a container's processes all share one control group, that cgroup alone already proved the
  role, so the suppression needed a container whose processes sit in several control groups (a
  service manager inside the container); the regression test uses that layout.
- Tests: `procfs.rs` unit `should_name_a_container_exactly_where_the_spatial_bridge_does`;
  `bridge.rs` unit `should_name_a_container_exactly_where_the_process_provider_does`;
  `crates/ono-spatial-index/tests/relations.rs::should_compose_no_container_membership_from_a_cgroup_a_user_named`;
  `crates/ono-change-impact/tests/risk.rs::should_still_treat_a_whole_container_as_critical_when_a_user_process_claims_its_cgroup`.
