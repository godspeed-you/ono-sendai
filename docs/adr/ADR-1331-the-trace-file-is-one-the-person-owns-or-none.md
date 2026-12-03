# ADR-1331: The trace file is a regular file the person owns, or none

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §34.1, §34.3, §5.8
- Issues: FINAL-SEC N1 (the final security review of v0.7 at `9025ffe7`), #238
- Decided by: agent (autonomous)
- Amends: ADR-1268 (how the trace file is opened)

## Context

ADR-1268 says the file `ONO_PRESENTATION_TRACE` names is "opened … with mode 0600". It was
opened with `create(true).append(true).mode(0o600)`: the mode applies only to a file the open
creates, and the open follows symlinks. With the variable naming a symlink to an existing 0644
file, the trace lines went into the target, which stayed 0644. The variable is inherited by
every `ono` a session starts, so each of them appends too.

## Decision

The trace file is opened without following a symlink (`O_NOFOLLOW`) and without waiting on a
FIFO or a device (`O_NONBLOCK`); what was opened is traced into only when it is a regular file
the effective user owns, and it is made 0600 (`fchmod` on the open descriptor) before the first
line goes in. Anything else is not traced into, silently, as a file that cannot be opened was
not traced into before (§5.8: nothing depends on the trace).

## Consequences

- `ono-core` depends on `nix` (`fs`, `user`) on Unix, which the core build already links through
  `ono-process`.
- `should_follow_no_symlink_and_keep_the_trace_file_private`
  (`crates/ono-cli/tests/presentation_introspection.rs`) holds the symlink, the existing 0644
  file and the FIFO.
