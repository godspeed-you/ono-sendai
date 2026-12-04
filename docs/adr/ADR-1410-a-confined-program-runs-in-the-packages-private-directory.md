# ADR-1410: A confined program runs in the package's private directory, and an unsafe one is refused

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §31.10, §31.20, §31.31; v0.4.1 §2.3, §16.1, §16.3; ADR-0283
- Decided by: agent (autonomous)

## Context

A program a package runs through `process.exec` starts under the confinement of a native
instance (`sandbox::spawn`), and that confinement sets its working directory *and* its `HOME` to
the directory the caller names (`sandbox.rs` `apply`). For `process.exec` the shell named a
directory under the shared temporary directory, built from the package id alone, and created it
with `create_dir_all`, accepting whatever already stood there: a directory of another user, one
anyone could write, or a symbolic link (#317). Programs read their configuration from `HOME` and
from their working directory, so whoever prepared that directory decided part of what the
program did, as the user who ran it.

An ordinary native instance already runs in the package's private directory under the state
root, `~/.local/state/ono/kuang/<package-id>/work` (spec §31.31, ADR-0283), handed to the
supervisor as `LoadConfig::private_dir` and turned into the working directory by
`sandbox::working_directory`. That directory was created the same way — default mode, no check of
what already existed.

## Decision

1. **One place.** `process.exec` runs its program in the same directory the package's instance
   runs in: `working_directory(Some(<private root>), …)`, the private root being the one the
   shell already hands the loader (`kuang_host::Host::private_dir`). `ShellHost` carries it
   (`with_private_dir`); without a state root there is no private directory, and `process.exec`
   answers `provider.unavailable` rather than falling back to a shared place.
2. **One rule**, `sandbox::private_directory`, applied wherever the host uses *its own* private
   directory — before an instance with a private root is spawned, and before every
   `process.exec`:
   - a directory that does not exist is created with mode `0700` in the `mkdir` that creates it,
     together with any missing parent;
   - an existing one is used only when `lstat` says it is a directory (not a symbolic link),
     owned by the effective uid of the shell, and without group or other write permission;
   - anything else is refused, naming the directory and the reason. Nothing is tightened,
     emptied or moved: a directory someone else could write may hold what they put there, so
     making it private and then using it would still use their files.
3. **Refusals.** An instance whose directory is refused is not spawned; the error is the
   `plugin.confinement_failed` refusal every other mandatory control produces, naming
   `working_directory` in its `control` metadata (v0.4.1 §16.3, §67.3). A refused
   `process.exec` answers `io.permission_denied`, which `protocol.v1.yaml` already lists for it.
4. **Not checked:** the artifact's own directory, which serves as the working directory when the
   session has no state root (ADR-0283). It is not the host's directory, it is where the package
   was installed (often a system or build directory writable by a group), and the host cannot
   vouch for it; `process.exec` never uses it.

## Consequences

- No program a package runs, and no instance with a state root, ever starts in or calls home a
  directory another user owns, could write, or redirects through a link.
- **Upgrade note.** Earlier versions created `~/.local/state/ono/kuang/<id>/work` with the
  default mode. Under a umask of `0002` — the default for users with a private group on Debian
  and Ubuntu — that is `0775`, which this rule refuses: such a package no longer loads until the
  directory is removed (the host makes a new private one) or set to `0700`. The refusal says so.
  The release note and `docs/MIGRATION.md` must carry this.
- Only the directory itself is checked, not its ancestors. The ancestors are the user's own state
  root; a user whose `~/.local/state` is writable by others has a larger problem than this rule
  can fix, and checking every ancestor would refuse legitimate setups where part of the path is a
  symbolic link to another disk.
- The program and the instance now share one directory. A native instance could already write
  anything its user can, so sharing gives it nothing new; a component (WASM) instance has no
  filesystem of its own and reaches the directory only through a granted `filesystem.*` scope.
- Tests: `crates/ono-kuang-supervisor/tests/confinement.rs` —
  `should_create_a_missing_private_directory_that_only_its_owner_can_enter`,
  `should_refuse_an_existing_directory_that_anyone_but_its_owner_can_write`,
  `should_refuse_a_symbolic_link_even_to_a_private_directory`,
  `should_refuse_a_directory_that_belongs_to_another_user` (the root directory as an
  unprivileged user; a directory given to uid 65534 as root),
  `should_not_start_a_package_whose_private_directory_others_can_write`;
  `crates/ono-cli/tests/host_domains.rs` —
  `should_run_a_program_in_the_packages_private_directory_rather_than_a_shared_temporary_one`
  (a prepared, world-writable directory at the old place is never used, and the program still
  runs), `should_refuse_to_run_a_program_when_the_private_directory_has_become_writable_by_others`.

## Alternatives considered

- A fresh `mkdtemp` directory per call — private by construction, but a new `HOME` on every call
  loses what a helper keeps between runs (a login helper's token cache), and every call would
  leave a directory behind or need a cleanup the shell does not own.
- Tightening an existing directory to `0700` (as the recovery store and the ledger do for their
  own directories) — those stores hold only what Ono wrote; a working directory is exactly where
  someone else's files would be, and tightening keeps them.
- Opening the directory once and handing the child the descriptor (`fchdir`) — closes the race on
  the working directory, but `HOME` is a path every program resolves again, so the guarantee
  would rest on the parents anyway.
- Checking the artifact's directory too — refuses packages installed in group-writable or
  system-owned directories that never ran a program there, for no gain the private root does not
  already give.

## Amendment (2026-12-04, before release): the user's own private group may write it

As first written, the rule refused every existing `work` directory with a group write bit. Every
earlier release created `~/.local/state/ono/kuang/<id>/work` with the default mode, and under a
umask of `002` — Debian's and Ubuntu's default for a user with a private group — that is `0775`:
every installed plugin would have been refused after the upgrade until the user repaired each
directory by hand. A group write bit is a risk only when somebody else is in the group. The
directory is now refused when **others** may write it, or when the **group** may and the group is
not the user's own private group — named like the user, the user's primary group, listing nobody
else, and the directory carrying no access ACL — the rule `compiled::private_group` already
applies to the compiled artifact store (ADR-0915). A directory this release creates is still
`0700`. Tests: `should_refuse_an_existing_directory_that_anyone_but_its_owner_can_write` (modes
`0777` and `0702` always; `0775` and `0770` where the user has no private group) and
`should_use_a_directory_only_its_owners_private_group_may_also_write`.
