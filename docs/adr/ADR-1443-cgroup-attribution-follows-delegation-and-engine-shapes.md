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
