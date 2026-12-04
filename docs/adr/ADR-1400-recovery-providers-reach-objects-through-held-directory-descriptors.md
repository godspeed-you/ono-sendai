# ADR-1400: Recovery providers reach protected objects through held directory descriptors

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.6 §43.5, §15.1, §15.4, §14.4, §13.5, Appendix C.6, Appendix C.7
- Decided by: agent (autonomous)

## Context

§43.5: *"Paths, symlinks and identities MUST be revalidated using safe filesystem APIs. Protection
of one object followed by mutation of a replaced symlink target is unacceptable."*

The file recovery provider (`ono-recovery-files`) and the Btrfs provider's selective file restore
(`ono-recovery-btrfs`, `SystemFiles::copy`) revalidated with `lstat` and then acted by path:
capture read a file's bytes and listed directories by name after stating them; restore created the
staging file, set its mode and attributes, renamed it into place and, for an exact-tree restore,
listed and removed extra files by name after its checks; the Btrfs copy checked every ancestor of
the destination for a symlink once and then created, wrote and renamed by name, and read the
snapshot side by name with every ancestor followed. Each use resolved the name again. A user who
can write a directory inside the tree can change what a name resolves to between the check and the
use, so that a privileged capture archives bytes from outside the protected object, or a
privileged restore changes or removes objects outside the restored tree (#316, #319, #320). The
Btrfs module even documented the remaining window.

A check followed by a use by name cannot be made safe by checking harder; the use has to stop
resolving names.

## Decision

**A recovery provider never resolves a path inside the protected or restored tree twice.** It
reaches every object by a walk that starts at a directory it holds open and opens one name at a
time relative to the descriptor before it, and every later operation on that object is relative to
what the walk holds.

1. **The walk.** Each component is opened with `openat(parent, name, O_PATH | O_DIRECTORY |
   O_NOFOLLOW)`. A symlink stops the walk (`ELOOP` / `ENOTDIR`) and is never resolved; `..`, `.`
   or a root component in a relative path from a manifest is refused as malformed. Per-component
   `O_NOFOLLOW` is used rather than `openat2(RESOLVE_NO_SYMLINKS)`: each step names exactly one
   component, so the two refuse the same thing, and `openat` needs neither Linux 5.6 nor a seccomp
   profile that admits `openat2` (container runtimes commonly answer it with `ENOSYS`). `O_PATH`
   needs search permission only, so a walk reaches exactly what a path lookup reached.
2. **Where the walk starts.**
   - File provider restore: the directory that holds the archive root, opened with its own last
     component unfollowed and compared — device, inode and birth time — with the identity the
     manifest recorded at protection (`Manifest::root_parent`). That comparison is the existing
     §43.5 check, now made on the descriptor every later step uses.
   - File provider capture: the same directory, resolved as named, because §15.1's guarantee is
     about the root and what lies beneath it, and discovery already accepts a root whose parent
     path is reached through a symlink (such an asset then fails validation, as before).
   - Btrfs selective restore: `/` (the current directory for a relative path), for the source in
     the snapshot and for the live destination, because the action carries absolute paths and no
     archive root. The destination side refused a symlink in any ancestor before; the source side
     now refuses one too, where it used to follow it.
3. **Identity before use.** Capture states each object from an `O_PATH | O_NOFOLLOW` handle
   relative to its held parent (the record), then opens it to read — a directory to list it, a
   regular file for its bytes, with `O_NOFOLLOW | O_NONBLOCK | O_NOCTTY` — and refuses with
   `change.target_changed` unless device, inode and file type of the opened descriptor equal the
   record. The bytes, the listing and the extended attributes come from that descriptor. A
   symlink's target is read with `readlinkat` on its handle. The Btrfs copy does the same on the
   snapshot side.
4. **Changes on the descriptor or relative to the held parent.** Restore creates the replacement
   with `openat(O_CREAT | O_EXCL | O_NOFOLLOW)` in the held parent, sets mode, owner and extended
   attributes with `fchmod`, `fchown` and `fsetxattr` on that descriptor, creates a missing
   directory with `mkdirat` (mode `0700` until its recorded mode is set on its own descriptor),
   creates a symlink with `symlinkat`, renames with `renameat` inside the held parent, and an
   exact-tree restore lists each directory from a descriptor the walk opened and removes extras
   with `unlinkat`, recursively relative to held descriptors. A symlink's owner is set with
   `fchownat(AT_SYMLINK_NOFOLLOW)` relative to the held parent. Its extended attributes — no
   descriptor of a symlink carries them — go through `/proc/self/fd/<held parent>/<name>` with the
   `l*xattr` calls, which reach the name inside the held directory and do not follow it.
5. **Confirmation before the rename.** A held directory cannot be swapped, but it can be renamed
   away and something else put under its name. Before a replacement is renamed into place the walk
   is repeated; if it no longer arrives at the held directory (device and inode), the copy is
   removed from where it was written and the restore refuses with `change.target_changed` (file
   provider) or the provider's existing §43.5 refusal (Btrfs). Nothing outside the tree has been
   touched either way, because everything happened inside the held directory.
6. **Where it lives.** Each provider carries its own small walk: `crates/ono-recovery-files/src/beneath.rs`
   and private functions in `crates/ono-recovery-btrfs/src/files.rs`. The two crates do not depend
   on each other and share only `ono-core`, `ono-value` and `ono-change-core`; the file provider's
   walk is rooted in a manifest and its recorded identities, the Btrfs one in absolute paths, and
   the common part is about sixty lines. A dependency between sibling providers, a new crate, or
   filesystem helpers in `ono-change-core` would each cost more than the duplication.
   `ono-recovery-btrfs` gains `rustix` with the `fs` feature (already in `Cargo.lock` at 1.1.6).
   Both crates keep `#![forbid(unsafe_code)]`.
7. **Measuring is not reading.** A `ScanMode::Measure` walk (discovery) records no extended
   attributes; it states, counts and lists, and opens no regular file. A `ScanMode::Capture` walk
   records them from the descriptors above.

## Consequences

- No step of a capture or restore resolves a name inside the tree a second time; a symlink placed
  anywhere in it after a check is either refused by the open that meets it or never reached.
- Refusals reuse existing codes: `change.target_changed` (file provider capture and restore),
  `change.target_unresolved`, `recovery.apply_failed`, and `ProviderInconclusive` with the §43.5
  help for the Btrfs copy, which already used it for a symlinked destination. A manifest entry
  naming a path outside its root is `change.plan_store_corrupt`, as for any other malformed
  manifest. No contract registry changes.
- A directory the restoring process may search but not open for reading (mode without `r` for it)
  is restored without its mode, owner and attributes, each named as an Appendix C.7 gap; before,
  they were set by path. A privileged restore is unaffected.
- Symlink attributes need `/proc` mounted. Without it, capture records none for a symlink and
  restore names each as a gap, the same visible outcome as a filesystem without attributes.
- Discovery no longer refuses an object whose extended attributes exceed 64 KiB; creation still
  does, before anything is archived.
- The Btrfs selective restore refuses a snapshot path that leads through a symlink.
- Tests: ADR-1401.

## Alternatives considered

- `openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)` from the root in one call. Equivalent for this
  use, but not available on every kernel and seccomp profile the shell runs under, and a fallback
  would be the per-component walk anyway.
- Re-checking more often (an `lstat` immediately before each use). Narrows the window, does not
  close it.
- `O_TMPFILE` plus `linkat` for the replacement. Removes the staging name, but linking needs `/proc`
  or `CAP_DAC_READ_SEARCH`, and the staging name inside a held directory is already harmless.
- Reopening through `/proc/self/fd/<handle>` instead of comparing identities. Exact, but makes
  every capture depend on `/proc`; the identity comparison does not.
- A shared crate for the walk. Rejected in Decision 6.

## Amendment (2026-12-04, Phase B review)

The "staging name inside a held directory is already harmless" above holds for a regular file,
whose mode, owner and attributes are set on the descriptor the restore created. It does not hold
for a symlink: a symlink has no descriptor that carries an owner or an attribute, so the restore set
both through the staging name, which anybody who may write the directory that holds the object can
replace. What a privileged restore set could then land on a file outside the tree (#316). The read
side had the same shape: capture read a symlink's attributes through its name, and a name replaced
after the walk stated the link archived another file's attributes as the link's.

- A symlink is restored inside a private directory. The restore makes a directory beside the
  object (`mkdirat`, mode 0700, a name with the provider's `.ono-recovery.` prefix and a random
  part), opens it `O_DIRECTORY | O_NOFOLLOW`, and refuses it unless what opened is a directory owned
  by the effective user that grants nothing to group or others. The link is created in it, its
  owner set with `fchownat(AT_SYMLINK_NOFOLLOW)` and its attributes through
  `/proc/self/fd/<private>/link` there, where nobody but that user can replace the name. After the
  same `still_reaches` re-walk every other commit makes, `renameat` moves it from the private
  directory over the object in the held directory. The private directory is then removed relative
  to the held directory, only while its name there still is the directory the restore holds; one
  that is gone or was replaced is left alone. An exact-tree restore never counts the prefix as an
  extra (unchanged).
- Capture compares the name with the stated symlink (device, inode, file type, stated through an
  `O_PATH | O_NOFOLLOW` handle) immediately before and after reading its attributes, and refuses
  with `change.target_changed`, archiving nothing, when either comparison fails. A name swapped away
  and back while the attributes are read is not detected; it discloses at most another file's
  attributes to the archive of a process that could already read them by path, and changes nothing.
- A metadata gap for a symlink now names the object rather than its staging name.
- Tests: `restore::tests::should_change_nothing_about_a_file_outside_the_tree_when_the_new_link_is_swapped_before_its_owner_and_attributes_are_set`
  and `capture::tests::should_refuse_and_archive_nothing_when_a_symlink_is_swapped_for_another_file_before_its_attributes_are_read`
  (`crates/ono-recovery-files`, at the ADR-1401 rendezvous).
