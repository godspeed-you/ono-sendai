# ADR-1425: `read file` is bounded by one value's byte budget and refuses devices

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.4.1 §22.2, Appendix A; spec §12.1
- Decided by: agent (autonomous)

## Context

`read file` (the Linux file provider's `read_content`) read each named file whole into memory with
no bound and no file-type check, and only then became one value. A character device without end
(`/dev/zero`) made the reader allocate until it was killed; a device whose `open` acts (a tape, a
terminal) acted. Over a remote link the agent did this on a peer's request (#322).

## Decision

- **A character device, a block device and a socket are refused** with `provider.unsupported`,
  checked on the name before it is opened and again on the descriptor after, so a name swapped
  in between is refused before a byte is read. Opening uses `O_NOCTTY`.
- **The content of one file is bounded** by `READ_MAX_BYTES`, the default byte budget of one global
  operation (`ono_value::MATERIALIZE_MAX_BYTES`, 128 MiB, v0.4.1 §22.2): the content becomes one
  value, and one value must not exceed what a whole operation may hold. A regular file whose size
  is already past it is refused without reading; every read stops one byte past it, so a file that
  grows or whose size is not reported (`/proc`) is refused rather than held whole. The refusal is
  `resource.byte_limit` with `limit_bytes`. The bound is a fixed row in
  `docs/contracts/hardening/limits.yaml` (`file.read_max_bytes`).
- **A FIFO is read**, bounded like a file. A script that waits on a FIFO with `read file` is
  documented behaviour (the job suites in `crates/ono-cli/tests/jobs_directory.rs` and acceptance
  case 392 gate on one), and refusing it would break that.

## Consequences

- The FIFO case is a deviation from the advisory's suggested exit test, which refused FIFOs too:
  its memory is bounded, but a reader can still wait on one. A remote peer reaches `read file` only
  with an explicit grant after #318 (file content leaves the observe grant), so a waiting FIFO is
  no longer something an observe-only client can cause.
- The configured `limits.materialize_bytes` does not move the bound: the provider does not see the
  session's configuration. Reading a file larger than 128 MiB into one value is refused even where
  an operator raised the budget; `tail file` and `get file` remain.
- Test: `crates/ono-provider-linux/tests/file.rs::should_refuse_to_read_a_device_or_a_file_larger_than_one_value_may_hold`.

## Alternatives considered

- The frame payload (1 MiB) as the bound: it limits only the remote path and would refuse
  ordinary local reads of a few megabytes.
- Streaming the content as chunks: a change of the command's output contract, not a fix.
