# ADR-1401: Recovery race tests meet the provider at a rendezvous, not a timer

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.6 §43.5, §15.4, Appendix C.6; AGENTS.md §11
- Decided by: agent (autonomous)

## Context

ADR-1400 closes the window between a recovery provider's check of a path and its use (#316, #319,
#320). The exit criteria ask for tests that prove the property: a restore that meets a tree changed
after its check refuses with a structured error and changes nothing outside the restored tree, and
a capture that meets an object changed between its check and its read refuses and archives nothing
from outside the object. AGENTS.md §11 asks for deterministic tests; a test that swaps a directory
in a loop while a restore runs, hoping to land in the window, is neither deterministic nor a proof
when it passes.

A deterministic test needs the provider to stop at the point between check and use and let the
test change the tree. Where the provider already waits on something the test controls, that is the
rendezvous; where it does not, something has to be added.

## Decision

1. **File provider restore: the stored copy is the rendezvous.** The restore reads a file's stored
   copy with an ordinary blocking open after it has checked (v0.7.0) or walked to (ADR-1400) the
   destination, and before it writes anything. The test replaces the one stored copy of a
   protected tree with a named pipe, runs the restore on a scoped thread, and opens the write end
   with `O_NONBLOCK` until the open stops answering `ENXIO` — which happens exactly when the
   restore holds the read end. It then changes the tree, writes the copy's bytes and closes the
   pipe. No production code knows about the test. If the store is ever hardened to refuse a blob
   that is not a regular file, these tests fail on the error code and move to another rendezvous;
   they cannot pass vacuously.
2. **Capture and the Btrfs copy: a test-only rendezvous.** Neither waits on anything between its
   check and its use: a capture states and reads regular files, and the Btrfs copy states the
   destination, creates and writes. Each crate gets a `#[cfg(test)]` module `rendezvous` — a
   thread-local action keyed by path that runs once — and one `#[cfg(test)]` call at the point
   between check and use: in `capture::scan` after an object is stated and before it is opened to
   be read or listed; in `SystemFiles::copy` after the destination has been walked and before
   anything is created in it. The call is compiled only into the crate's own unit-test build; the
   library every other crate and the shipped binary link has no hook. The tests sit in a
   `#[cfg(test)] mod tests` beside the code and call the public `scan` and `SystemFiles::copy`, so
   they assert outcomes at the crate's boundary, not internals.
3. **What "nothing outside changed" means.** A sentinel directory outside the tree is stated
   before and after: its own mode and, for every entry, name, mode and bytes. The two answers must
   be equal. A restore test also checks that the refused replacement left no copy behind where it
   was written.
4. **The static half is tested statically.** Where the hostile state needs no timing — a snapshot
   path that leads through a symlink to a directory outside the snapshot — the test arranges it
   before the call (`crates/ono-recovery-btrfs/tests/atomic_copy.rs`).

## Consequences

- Tests (all run unprivileged in a scratch directory under `target/`, no skip):
  - `ono-recovery-files --test restore`:
    `should_refuse_and_change_nothing_outside_the_tree_when_a_directory_becomes_a_symlink_mid_restore`,
    `should_refuse_and_remove_nothing_outside_the_tree_when_an_exact_tree_restore_meets_a_swapped_directory`;
  - `ono-recovery-files --lib capture::tests` (#319);
  - `ono-recovery-btrfs --lib files::tests` and `ono-recovery-btrfs --test atomic_copy` (#320).
- The restore tests fail on v0.7.0 as written. The seam tests need the rendezvous call: placing it
  at the same point in the v0.7.0 code (after the `lstat` of an object in `scan`, after
  `refuse_symlinked_path` in `SystemFiles::copy`) shows them failing there.
- The hostile write of a staging file being replaced between its creation and its metadata has no
  rendezvous in either version and is not tested directly. ADR-1400 removes the operation that
  window would affect: mode, owner and attributes are set on the descriptor that created the file.

## Alternatives considered

- Sleep-and-swap loops. Nondeterministic; a pass proves nothing.
- `fanotify` permission events, which make an `open` wait for a listener. Deterministic and
  seam-free, but they need `CAP_SYS_ADMIN`, so the tests would be skipped exactly where they run
  unprivileged in the gate.
- File leases (`F_SETLEASE`), which also block an `open`. Filesystem-dependent, signal-driven, and
  not available through the safe API these crates are limited to.
- A public hook or an injectable observer on `scan` / `FileStore`. A public seam solely for tests,
  which AGENTS.md §11 rules out.
