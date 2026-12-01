# ADR-1226: The prompt reads only small regular checkout files, without blocking

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.2 §4.2, §34; v0.7 §10.2, §30.2; v0.4.1 §43.1
- Issues: #231 (review finding T-REV S1)
- Decided by: agent (autonomous)
- Builds on: ADR-0250 (the branch is read from `.git/HEAD`, never from `git`)

## Context

The `vcs` prompt segment reads `.git` (a `gitdir:` pointer in a worktree) and `HEAD` in the
working directory and every ancestor, before every prompt. It used `read_to_string` with no type
check and no size limit. An untrusted checkout or tarball decides what those paths are: the review
reproduced `mkfifo trap/.git; cd trap` hanging the shell — no prompt came back and typed lines
never ran — and a `HEAD` symlinked to `/dev/zero` reads without end. Both are the class of issue
#311: I/O on the prompt path that the shell cannot bound.

## Decision

1. A checkout file is read only when it is a **regular file of at most 4 KiB**: it is opened with
   `O_NONBLOCK` (so opening a FIFO cannot wait for a writer), its type and size are checked on the
   open descriptor (so nothing can be swapped in between the check and the read), and the read
   itself stops one byte past the limit. Anything else — a FIFO, a device, a socket, a larger
   file — is no checkout, and the segment is absent.
2. A symlinked `HEAD` that resolves to a regular file is still read, as git itself allows.
3. No per-directory cache is added: the bounded reads are two `open`/`fstat`/`read` calls of a
   few bytes per prompt, the same cost as before for a real checkout, and a cache would need an
   invalidation rule (a `git switch` in another terminal) that the prompt cannot observe cheaply.

## Consequences

- `crates/ono-cli/tests/prompt.rs::should_keep_prompting_when_a_checkouts_files_cannot_be_read_without_blocking`
  proves both reproductions at a pseudo-terminal: the prompt comes back after `cd` into a
  directory whose `.git` is a FIFO, and one whose `HEAD` is `/dev/zero` shows no branch.
- A real `HEAD` larger than 4 KiB does not exist; a `gitdir:` pointer to a path longer than that
  is not shown, which costs a branch name in a prompt and nothing else.

## Alternatives considered

- **A worker thread with a deadline.** Rejected: it bounds the wait but leaves a thread blocked on
  every FIFO the user walks past, and still reads `/dev/zero` until the deadline.
- **Fork `git`.** Rejected by ADR-0250: a process per prompt.
