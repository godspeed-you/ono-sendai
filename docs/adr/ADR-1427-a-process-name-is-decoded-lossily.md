# ADR-1427: A process's name is decoded lossily; its identity never depends on it

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §12.2, §23.1; ADR-0015 T13
- Decided by: agent (autonomous)

## Context

`/proc/<pid>/stat` and `/proc/<pid>/status` are ASCII except for the command name, which the
kernel writes as the bytes the process chose (`PR_SET_NAME`, `/proc/self/comm`). The Linux process
provider read both with `read_to_string`, so a name that is not UTF-8 made the whole file
unreadable: the process vanished from `get process`, and `kill`/`stop` refused it because its
identity could not be confirmed (#330). Any local user can name their own process this way and
hide it from an administrator using ono.

## Decision

Both files are read as bytes and decoded lossily (`procfs::read_lossy`): bytes that are not UTF-8
become U+FFFD in the name, and the numeric fields, which are ASCII, are unaffected — a lossy
decoding never produces `)`, so the name's delimiters stay where the kernel put them. A process's
identity is its pid and start time (§23.1), so confirming it before a signal does not read the
name at all.

## Consequences

- The process is listed, selectable by pid, and can be signalled; its `name` shows U+FFFD where
  its bytes were not UTF-8. Spec §12.2's "never lost" is about values, and a name with replaced
  bytes is still told apart from others by the pid beside it. Offering the raw name as bytes would
  change the schema's `name` type, which a fix does not do.
- `cgroup` is still read as UTF-8; a control group whose path is not UTF-8 reports a read error in
  the process's `cgroup`, `service` and `container` fields, without hiding the process. Recorded in
  `docs/STATE.md` as found, outside #330.
- Test: `crates/ono-provider-linux/tests/process.rs::should_list_select_and_signal_a_process_whose_name_is_not_utf8`.
