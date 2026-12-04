# ADR-1437: What a package adds to the audit trail is bounded, and so is the trail on disk

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §31.33, §31.37; v0.4.1 §12 (resource boundedness)
- Decided by: agent (autonomous)

## Context

Any loaded package, without a grant, may call `audit.log` (a record in its log) and `audit.event`
(a record in the host's audit trail, ADR-0589). Both were kept without bound in the shell's memory,
an `audit.event` record carried the package's whole event — up to a frame, about 1 MiB of JSON —
and the trail is appended to `~/.local/state/ono/kuang/audit.jsonl`, which every session start read
whole and nothing rotated (#325).

## Decision

- One instance may add at most 1,000 records with `audit.log` and 1,000 with `audit.event`; the
  next is refused with `resource.item_limit`. A record larger than 16 KiB as JSON is refused with
  `resource.byte_limit`. A refused record is not kept anywhere.
- `audit.jsonl` is moved aside as `audit.jsonl.1`, replacing the previous one, when an append
  would take it past 16 MiB; a session start reads at most the last 16 MiB of the current file,
  from its first whole line.

The broker's own records — a capability check, a denial — are not counted: the host writes one per
brokered call, so they grow with what the package is allowed to attempt, not with what it chooses
to write, and a ring buffer that dropped them before they reached the disk would lose exactly the
records the trail exists for.

## Consequences

- A package can no longer grow the shell's heap or the user's disk through its own audit records.
  1,000 records per instance is far above what a package writes about the security-relevant things
  the broker cannot see.
- `get audit` shows the current file and this session's records; after a rotation, the previous
  generation is in `audit.jsonl.1`, readable as JSON lines.
- Test: `crates/ono-cli/tests/plugin_commands.rs::should_refuse_a_packages_audit_records_past_the_instances_bound_and_keep_the_trail_on_disk_bounded`.
