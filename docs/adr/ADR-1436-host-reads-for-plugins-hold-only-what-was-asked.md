# ADR-1436: Host-side reads for a plugin hold only what was asked for

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §31.74 (quotas); v0.4.1 §12 (resource boundedness)
- Decided by: agent (autonomous)

## Context

Two host services read on a plugin's behalf, in the shell's own memory. `filesystem.read`
(`crates/ono-kuang-supervisor/src/supervisor.rs`) read the whole file, then applied the offset and
the 64 KiB per-call ceiling, with no file-type check: a plugin with a broad `paths` scope could make
the shell read `/dev/zero` until it was killed, or block the instance's actor on a FIFO with no
writer. `process.exec` (`crates/ono-cli/src/kuang_services.rs`) read the program's output with
`lines()`, which holds a line of any length: a program that never ends a line filled the shell
(#328).

## Decision

- `filesystem.read` opens the path without blocking and without claiming a terminal, and refuses
  with `provider.unsupported` anything the open descriptor says is not a regular file — a FIFO, a
  device, a socket, a directory — before reading. It then positions at the offset and reads at most
  `min(length, 64 KiB)` bytes through a bounded reader, in the blocking pool, never the whole file.
- `process.exec` reads each output stream line by line holding at most 64 KiB of a line; a longer
  line is delivered in pieces of 64 KiB, in order, as `tail file` does with its own bound
  (ADR-1426). Bytes that are not UTF-8 are replaced; before, the first such byte ended the stream
  silently.

## Consequences

- A FIFO is not readable through the broker, unlike `read file` at the prompt (ADR-1425): a plugin
  read is answered by the instance's actor, which answers nothing else while it waits, and a
  package that needs a stream has `process.exec`.
- A directory read is now `provider.unsupported` rather than the I/O error it used to surface as.
- Tests: `crates/ono-cli/tests/plugin_commands.rs::should_refuse_a_brokered_read_of_a_device_or_a_fifo_and_read_only_the_bytes_asked_for`,
  `crates/ono-cli/tests/host_domains.rs::should_deliver_a_programs_endless_line_in_bounded_pieces`.

## Amendment (2026-12-04, Phase B): a `streams.next` answer is bounded in bytes too

The first run of `should_deliver_a_programs_endless_line_in_bounded_pieces` hung: the program's
output was NUL bytes, which JSON writes as `\u0000`, six bytes each, so each 64 KiB piece became
about 393 KB, and `streams.next` packed up to `max` of them into one answer — more than the 1 MiB
frame, which the plugin then never received. The old code hung on the same output with one
unbounded line. The answer is now bounded as well: values are taken while their encoding stays
within half the negotiated frame (room for the envelope), always at least one, and the rest wait
for the next call. A single value larger than a frame — impossible for `process.exec` output after
this ADR — is still a pre-existing defect of every inbound stream, recorded in `docs/STATE.md`.
