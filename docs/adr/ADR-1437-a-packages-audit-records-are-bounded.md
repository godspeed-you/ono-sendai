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

## Amendment (2026-12-04, Phase B review)

The Decision left the broker's own records unbounded, on the reasoning that they grow with what
a package is allowed to attempt. They grow with what it attempts, allowed or not: a refused scoped
`capabilities.check` and a refused `filesystem.read` are each a record, as many as the package
cares to make, and each carried what the package asked about whole — a check's scope, a read's path
in the target, the message and the error's details, up to a frame. And moving the file aside
replaced the one previous generation, so whatever pushed the current file past its bound also
pushed the earlier trail out; one append could also exceed the bound by itself.

- **Bounded parts.** Every record the broker writes keeps at most 1 KiB of JSON of each part a
  package chose: `scope`, `target`, each value of the error's `metadata` (a larger one is replaced
  by `{"truncated": true, "bytes": <its size>, "head": <its first 256 bytes>}`), and the error's
  `message`, its `help` and the record's `action` (a longer text keeps its head and says its
  length). Code, name, capability, plugin, invocation and time are the host's and unchanged. A
  record written with `audit.event` keeps its event whole as before, within the 16 KiB the
  Decision already refuses past.
- **A bounded trail, never silently.** One instance's trail keeps its newest 10,000 records. When
  it lets older ones go it counts them, and its snapshot begins with a host-written record
  (`invocation: host`, `capability: audit`, `action: audit.dropped`, `target: {"dropped": N,
  "kept": 10000}`, the time of the last drop). Its identity carries the count, so a trail persisted
  at every pipeline writes one such line each time the count grows. Records dropped before a
  pipeline boundary persisted them are therefore gone from disk too, and the trail says how many.
- **Generations.** `audit.jsonl` is moved aside as `audit.jsonl.1` and each earlier generation one
  step older, up to `audit.jsonl.3`; the oldest beyond that goes. An append is written line by
  line into the current file and rotates before the line that would take it past 16 MiB, so no
  generation exceeds the bound however much one append carries. The session keeps the ids of
  events it wrote only while those events are still live, so that set is bounded with the trails.
- Not changed: two sessions rotating the same file at once may interleave renames (each rename is
  atomic; a generation can be skipped). A package can still, over enough pipelines, push the
  oldest generation out; what it cannot do is do that unseen, since its own records and the
  drop counts are what fill them.
- Tests: `crates/ono-kuang-supervisor/src/trail.rs::tests::should_keep_no_record_larger_than_its_bound_whatever_the_package_sent`,
  `…::should_bound_an_instances_trail_and_record_how_many_records_it_dropped`;
  `crates/ono-kuang-sdk/tests/conformance.rs::should_keep_the_trail_and_its_records_bounded_when_a_package_floods_it_with_refused_checks`,
  `…::should_keep_a_refused_reads_record_bounded_however_long_the_path_it_asked_for`;
  `crates/ono-cli/src/kuang_host.rs::tests::should_never_write_more_than_the_bound_into_one_generation_of_the_trail`;
  `crates/ono-cli/tests/plugin_commands.rs::should_keep_earlier_generations_of_the_trail_when_the_current_one_is_moved_aside`.
  The example package's `check` command takes an optional `scope` and `count` for the conformance
  case; without them it behaves as before.

## Amendment (2026-12-04, Phase B): an unchanged trail is not read again

The bound on what a session reads (16 MiB) left the cost of reading it: the host reads and parses
the trail before every pipeline, so a package that fills the trail toward its bound — 1,000 records
of up to 16 KiB per instance — made every later pipeline of every later session pay for it (about
0.28 s per pipeline in a debug build at 16 MB). The host now remembers the file's identity, length
and modification time when it reads or appends it, and reads it again only when another writer has
changed it. Measured with the Phase B harness (a script that floods one package's trail, debug build,
200 pipelines): 58.0 s with a 16 MB trail before, 1.09 s after, 0.84 s with an empty trail.
