# ADR-1428: The mount table is read as bytes, and a mount point keeps its bytes

- Status: accepted
- Date: 2026-12-04
- Spec refs: spec §12.2; v0.6 Appendix B.1
- Decided by: agent (autonomous)

## Context

`/proc/self/mountinfo` escapes only space, tab, newline and backslash; every other byte of a
mount point is written raw. Three readers — the Linux storage provider, the change-protection
persistence domain and the Btrfs recovery provider's mount table — read the file with
`read_to_string`, so one mount point that is not UTF-8, which any user who can mount through FUSE
can create, made the whole table unreadable for every user: `get mount` failed, and change plans
needing a persistence domain and the Btrfs mount lookup were refused (#331). The storage
provider's unescaping also turned an escaped byte ≥ 0x80 into a Latin-1 character instead of that
byte.

## Decision

- `ono_provider_linux::decoders::parse_mountinfo_bytes` decodes the table as bytes, line by line.
  A mount point and a root are unescaped into bytes and become `PathBuf`s with exactly those
  bytes; the device, type, source and options are ASCII in practice and decoded lossily.
  `parse_mountinfo(&str)` remains, as a call of the byte decoder, for the recorded fixtures that
  are text.
- The storage provider and `MountTable::from_proc` (change protection, with a new
  `MountTable::from_bytes`) read the file as bytes and use the byte decoder.
- The Btrfs table keeps its `Arc<str>` fields and decodes the file lossily before parsing: it keeps
  only `btrfs` lines, which no unprivileged user can mount, so a lossily decoded line there names
  nothing an attacker controls, and the rest of the table is read.
- `unescape` (also used for `fstab`) decodes the escaped bytes together, so an escaped multi-byte
  UTF-8 sequence is that character and a lone byte ≥ 0x80 is U+FFFD rather than a Latin-1 letter.

## Consequences

- One unusual mount point no longer denies the mount table to everyone; that mount point is
  reported with its own bytes.
- Test: `crates/ono-provider-linux/tests/storage.rs::should_keep_reading_the_mount_table_when_one_mount_point_is_not_utf8`;
  every existing storage, domain and Btrfs mount test keeps its text fixtures unchanged.

## Alternatives considered

- Skipping a line that is not UTF-8 — the mount would vanish from `get mount`, the defect of
  #330 in another place.
