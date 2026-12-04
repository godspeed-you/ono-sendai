//! Walking what is about to change, and refusing what §15.2 excludes (spec v0.6 §15.1, §15.2).
//!
//! The walk never follows a symlink. A symlink is recorded as a symlink and never opened, which is
//! §15.1's *"symlinks as symlinks"* and §43.5's TOCTOU rule in the same decision: a provider that
//! followed a link would archive whatever the link pointed at when it looked, and a link swapped a
//! moment later would leave an asset holding the wrong object entirely.
//!
//! Nor does it resolve a path twice (ADR-1400). Every object is reached from the directory that
//! holds the root, one name at a time relative to a held descriptor and never through a symlink,
//! and is stated from a handle that does not open it. What is read — a file's bytes, a directory's
//! names, the extended attributes — is read from a descriptor opened relative to the same held
//! directory and compared with that statement first: device, inode and type. An object that
//! changed between the two is refused, and nothing is archived.
//!
//! The walk also stops at a mount boundary. A directory whose device number differs from the
//! root's is a separate filesystem, and copying across it would put objects into an archive whose
//! scope claims one persistence domain — the same truth Appendix G.2 asks providers to be tested
//! against, in the form a file copy meets it.

use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};

use ono_change_core::error::{asset_create_failed, target_changed};
use ono_change_core::{RecoveryExclusion, error::target_unresolved};
use ono_value::ErrorValue;

use crate::PROVIDER_ID;
use crate::beneath::{self, Failure, Holder, Reached, Tree};
use crate::identity::{FilesystemFacts, ObjectIdentity, ObjectKind, filesystem_of, lstat};
use crate::limits::{FileProtectionLimits, limit_exceeded};
use crate::manifest::{ArchiveEntry, Manifest, digest_of};

/// Whether a walk is measuring a candidate or copying the bytes (§5.5).
///
/// Discovery is read-only and only needs the sizes; creation needs the content. The same walk
/// answers both so that a candidate's cost and the archive that follows it cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    /// Measure the tree without reading file contents (§5.5's read-only discovery).
    Measure,
    /// Read the content, so the copy can be written (§4.5's PREPARE).
    Capture,
}

/// What one walk found (§15.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    manifest: Manifest,
    contents: Vec<(String, Vec<u8>)>,
    exclusions: Vec<RecoveryExclusion>,
    filesystem: FilesystemFacts,
    owners_beyond_process: bool,
}

impl Capture {
    /// The manifest describing everything the walk found.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The copied bytes, keyed by blob name. Empty for a [`ScanMode::Measure`] walk.
    #[must_use]
    pub fn contents(&self) -> &[(String, Vec<u8>)] {
        &self.contents
    }

    /// What the archive will not hold, stated on the candidate and on the asset (§11.1).
    #[must_use]
    pub fn exclusions(&self) -> &[RecoveryExclusion] {
        &self.exclusions
    }

    /// The filesystem the tree lives on (Appendix B).
    #[must_use]
    pub const fn filesystem(&self) -> &FilesystemFacts {
        &self.filesystem
    }

    /// Whether any object is owned by somebody this process cannot restore ownership for (§43.4).
    #[must_use]
    pub const fn owners_beyond_process(&self) -> bool {
        self.owners_beyond_process
    }

    /// The total size of the content.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.manifest.total_bytes()
    }

    /// How many objects the walk found, which is Appendix A.4's scope width.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.manifest.entries().len()
    }
}

/// Walks `root`, refusing everything §15.2 excludes and everything outside `limits`.
///
/// # Errors
///
/// - `change.target_unresolved` when the path cannot be stated.
/// - `change.target_changed` when an object, or a directory on the way to it, is not the one the
///   walk stated by the time it is read or listed (§43.5). Nothing is archived.
/// - `recovery.asset_create_failed` when the tree holds a socket, a FIFO or a device node, when it
///   crosses a mount boundary, or when it is larger than `limits` allows. Every one of those names
///   what it refused and archives nothing (§15.2, §62.1).
pub fn scan(
    root: &Path,
    limits: &FileProtectionLimits,
    mode: ScanMode,
    created_at_nanos: i128,
) -> Result<Capture, ErrorValue> {
    let scope = root.display().to_string();
    let parent = root.parent().unwrap_or(Path::new("/"));
    let root_parent = ObjectIdentity::read(parent)?;
    // `statfs` follows the path it is given, so a symlink is asked about through the directory
    // that holds it: §15.1 protects a symlink as a symlink, and a dangling one is still a link.
    let filesystem = if ObjectKind::of(&lstat(root)?) == ObjectKind::Symlink {
        filesystem_of(parent)?
    } else {
        filesystem_of(root)?
    };
    let tree = Tree::open(root, Holder::AsNamed).map_err(|failure| refusal(&scope, failure))?;
    let mut manifest = Manifest::new(root.to_path_buf(), root_parent, created_at_nanos);
    let mut contents = Vec::new();
    let mut exclusions = Vec::new();
    let mut owners_beyond_process = false;
    let effective_uid = rustix::process::geteuid().as_raw();
    let mut total_bytes = 0_u64;
    let mut count = 0_usize;
    let mut queue = VecDeque::from([PathBuf::new()]);

    while let Some(relative) = queue.pop_front() {
        let path = if relative.as_os_str().is_empty() {
            root.to_path_buf()
        } else {
            root.join(&relative)
        };
        let object = tree
            .reach(&relative)
            .map_err(|failure| refusal(&scope, failure))?;
        let handle = object
            .handle()
            .map_err(|failure| refusal(&scope, failure))?;
        let metadata = handle.metadata().map_err(|error| {
            target_unresolved(
                &path.display().to_string(),
                &format!("v0.6 §43.5: the path was stated without following it, and: {error}"),
            )
        })?;
        let kind = ObjectKind::of(&metadata);
        if let Some(reason) = kind.exclusion() {
            return Err(excluded_object(&scope, &path, kind, reason));
        }
        if metadata_device(&metadata) != filesystem.device() {
            return Err(crossed_mount(&scope, &path));
        }
        count += 1;
        let size = if kind == ObjectKind::Directory {
            0
        } else {
            metadata.len()
        };
        total_bytes = total_bytes.saturating_add(size);
        if let Err(kind) = limits.admits(count, total_bytes, size) {
            let measured = match kind {
                crate::limits::LimitKind::ObjectCount => count as u64,
                crate::limits::LimitKind::ObjectBytes => size,
                crate::limits::LimitKind::TotalBytes => total_bytes,
            };
            return Err(limit_exceeded(
                kind,
                &scope,
                &path.display().to_string(),
                limits.bound(kind),
                measured,
            ));
        }
        if metadata_uid(&metadata) != effective_uid {
            owners_beyond_process = true;
        }
        if kind == ObjectKind::RegularFile && metadata_nlink(&metadata) > 1 {
            exclusions.push(RecoveryExclusion::new(
                path.display().to_string(),
                "Appendix C.7: the file has more than one name, and restoring it writes one file \
                 rather than the hard-link relationship it took part in",
            ));
        }
        #[cfg(test)]
        crate::rendezvous::reached(&path);
        // A directory is opened to be listed and a regular file to be copied; both are refused
        // when what opens is not what was just stated. Nothing else is ever opened.
        let opened = match (kind, mode) {
            (ObjectKind::Directory, _) | (ObjectKind::RegularFile, ScanMode::Capture) => Some(
                object
                    .open_as(&metadata)
                    .map_err(|failure| refusal(&scope, failure))?,
            ),
            _ => None,
        };
        let read = Stated {
            path: &path,
            object: &object,
            handle: &handle,
            opened: opened.as_ref(),
            metadata: &metadata,
        };
        let entry = read_entry(&read, &relative, kind, count, mode, &mut contents)?;
        manifest = manifest.with_entry(entry);
        if let (ObjectKind::Directory, Some(directory)) = (kind, &opened) {
            for child in children_of(&path, directory)? {
                queue.push_back(relative.join(child));
            }
        }
    }

    Ok(Capture {
        manifest,
        contents,
        exclusions,
        filesystem,
        owners_beyond_process,
    })
}

/// One object as the walk holds it: where it is, the handle it was stated from, and the
/// descriptor it was opened to be read through, where it was.
struct Stated<'a> {
    path: &'a Path,
    object: &'a Reached,
    handle: &'a File,
    opened: Option<&'a File>,
    metadata: &'a std::fs::Metadata,
}

/// Reads everything about one object the manifest records.
fn read_entry(
    read: &Stated<'_>,
    relative: &Path,
    kind: ObjectKind,
    ordinal: usize,
    mode: ScanMode,
    contents: &mut Vec<(String, Vec<u8>)>,
) -> Result<ArchiveEntry, ErrorValue> {
    let path = read.path;
    let metadata = read.metadata;
    // Discovery measures; it reads no attribute values (ADR-1400). A capture reads them from the
    // descriptor it opened, or, for a symlink, which no descriptor carries them for, through the
    // held directory without following the link.
    let xattrs = match (mode, kind, read.opened) {
        (ScanMode::Measure, _, _) => Vec::new(),
        (ScanMode::Capture, ObjectKind::Symlink, _) => symlink_xattrs(read)?,
        (ScanMode::Capture, _, Some(opened)) => crate::xattr::read_all_open(opened, path)?,
        (ScanMode::Capture, _, None) => Vec::new(),
    };
    let entry = ArchiveEntry::new(
        relative.to_path_buf(),
        kind,
        metadata_mode(metadata),
        metadata_uid(metadata),
        metadata_gid(metadata),
        ObjectIdentity::of_open(read.handle, metadata),
    )
    .with_xattrs(xattrs);
    match kind {
        ObjectKind::Directory => Ok(entry),
        ObjectKind::Symlink => {
            let target = beneath::link_target(read.handle).map_err(|error| {
                target_unresolved(
                    &path.display().to_string(),
                    &format!("v0.6 §15.1: the symlink is protected as a symlink, and its target could not be read: {error}"),
                )
            })?;
            let bytes = {
                use std::os::unix::ffi::OsStrExt as _;
                digest_of(target.as_os_str().as_bytes())
            };
            Ok(entry
                .with_content(metadata.len(), bytes, None)
                .with_link_target(target))
        }
        _ => {
            let blob = format!("{ordinal:08}");
            let bytes = match (mode, read.opened) {
                (ScanMode::Capture, Some(mut file)) => {
                    use std::io::Read as _;
                    let mut bytes = Vec::new();
                    file.read_to_end(&mut bytes).map_err(|error| {
                        asset_create_failed(
                            PROVIDER_ID,
                            &path.display().to_string(),
                            &format!("the file could not be read into the recovery store: {error}"),
                        )
                    })?;
                    bytes
                }
                _ => Vec::new(),
            };
            let digest = match mode {
                ScanMode::Measure => String::new(),
                ScanMode::Capture => digest_of(&bytes),
            };
            let size = match mode {
                ScanMode::Measure => metadata.len(),
                ScanMode::Capture => bytes.len() as u64,
            };
            // A measuring walk names no blob: nothing was written, and an entry that pointed at a
            // copy which does not exist would be a manifest that lies about the store.
            if mode == ScanMode::Measure {
                return Ok(entry.with_content(size, digest, None));
            }
            contents.push((blob.clone(), bytes));
            Ok(entry.with_content(size, digest, Some(blob)))
        }
    }
}

/// The extended attributes of the symlink the walk stated (§43.5, ADR-1400).
///
/// No descriptor of a symlink carries its attributes, so they are read through its name in the
/// held directory — a name somebody who may write that directory can point at another file. The
/// name is compared with the stated link before and after the read, and an answer read while it
/// named anything else is refused rather than archived as the link's.
fn symlink_xattrs(read: &Stated<'_>) -> Result<Vec<(String, Vec<u8>)>, ErrorValue> {
    let replaced = || {
        target_changed(
            &read.path.display().to_string(),
            &format!(
                "v0.6 §43.5: `{}` is not the symlink the walk stated any more, so the extended \
                 attributes at its name are not the link's own and nothing was archived",
                read.path.display()
            ),
        )
    };
    if !read.object.still_names(read.metadata) {
        return Err(replaced());
    }
    let xattrs = crate::xattr::read_all_through(
        &read.object.through_descriptor(read.object.name()),
        read.path,
    )?;
    if !read.object.still_names(read.metadata) {
        return Err(replaced());
    }
    Ok(xattrs)
}

/// The names inside `directory`, sorted, so two walks of one tree produce one manifest. They are
/// read from the descriptor the walk opened, never from the path.
fn children_of(path: &Path, directory: &File) -> Result<Vec<PathBuf>, ErrorValue> {
    let names = beneath::names_in(directory).map_err(|error| {
        target_unresolved(
            &path.display().to_string(),
            &format!("the directory could not be listed: {error}"),
        )
    })?;
    Ok(names.into_iter().map(PathBuf::from).collect())
}

/// The refusal a walk that stopped, or an object that changed under it, produces (§43.5).
fn refusal(scope: &str, failure: Failure) -> ErrorValue {
    match failure {
        Failure::Missing { path, error } | Failure::Unreadable { path, error } => {
            target_unresolved(
                &path.display().to_string(),
                &format!("v0.6 §43.5: the path was stated without following it, and: {error}"),
            )
        }
        Failure::Replaced { path } => target_changed(
            &path.display().to_string(),
            &format!(
                "v0.6 §43.5: `{}` changed between the moment the walk stated it and the moment it \
                 was read: a directory on the way became a symlink or something else, or the \
                 object itself was replaced. A copy holds only the objects that were protected, \
                 so nothing of {scope} was archived",
                path.display()
            ),
        ),
        Failure::Malformed { path } => target_unresolved(
            &path.display().to_string(),
            "the path names no object inside a directory, so there is nothing to walk to",
        ),
    }
}

/// The refusal §15.2 gives a socket, a FIFO or a device node.
fn excluded_object(scope: &str, path: &Path, kind: ObjectKind, reason: &str) -> ErrorValue {
    asset_create_failed(
        PROVIDER_ID,
        scope,
        &format!(
            "v0.6 §15.2: `{}` is a {} and this provider does not archive one. {reason}. Nothing \
             was archived",
            path.display(),
            kind.as_str()
        ),
    )
    .with_metadata(
        "object",
        ono_value::Value::string(&path.display().to_string()),
    )
    .with_metadata("object_kind", ono_value::Value::string(kind.as_str()))
}

/// The refusal a tree spanning two filesystems gets (§11.2, Appendix G.2).
fn crossed_mount(scope: &str, path: &Path) -> ErrorValue {
    asset_create_failed(
        PROVIDER_ID,
        scope,
        &format!(
            "v0.6 §11.2: `{}` is on a different filesystem from the root of this scope, so one \
             archive cannot claim to hold both. Nothing was archived",
            path.display()
        ),
    )
    .with_metadata(
        "object",
        ono_value::Value::string(&path.display().to_string()),
    )
}

fn metadata_mode(metadata: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::MetadataExt as _;
    metadata.mode() & 0o7777
}

fn metadata_uid(metadata: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::MetadataExt as _;
    metadata.uid()
}

fn metadata_gid(metadata: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::MetadataExt as _;
    metadata.gid()
}

fn metadata_nlink(metadata: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    metadata.nlink()
}

fn metadata_device(metadata: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    metadata.dev()
}

#[cfg(test)]
mod tests {
    //! A capture that meets an object changed between its check and its read (#319, ADR-1401).
    //!
    //! Each test arranges the change at the rendezvous the walk passes after stating an object
    //! and before reading or listing it, which is exactly where a path re-resolved by name would
    //! find something else.
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::panic,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use std::os::unix::fs::symlink;
    use std::path::Path;

    use super::{ScanMode, scan};
    use crate::limits::FileProtectionLimits;
    use crate::rendezvous;

    fn captured(root: &Path) -> Result<super::Capture, ono_value::ErrorValue> {
        scan(root, &FileProtectionLimits::default(), ScanMode::Capture, 0)
    }

    #[test]
    fn should_refuse_and_archive_nothing_when_the_object_becomes_a_symlink_between_its_check_and_its_read()
     {
        let scratch = ono_testkit::scratch();
        let object = scratch.write("etc/secret.conf", "the protected object's own bytes\n");
        let outside = scratch.write(
            "outside/shadow",
            "BYTES FROM OUTSIDE THE PROTECTED OBJECT\n",
        );
        let aside = scratch.path().join("etc/secret.conf.orig");
        let swapped = object.clone();
        rendezvous::arrange(&object, move || {
            std::fs::rename(&swapped, &aside).expect("the object can be moved aside");
            symlink(&outside, &swapped).expect("a symlink can take its place");
        });

        let error = captured(&scratch.path().join("etc"))
            .expect_err("§43.5: an object that is not the one stated is not read");
        assert_eq!(
            error.code().name(),
            "change.target_changed",
            "a capture refuses with a structured error, and the refusal archives nothing — no \
             bytes from outside the protected object"
        );
    }

    #[test]
    fn should_refuse_and_archive_nothing_when_a_directory_becomes_a_symlink_between_its_check_and_its_listing()
     {
        let scratch = ono_testkit::scratch();
        scratch.write("etc/sub/own.conf", "the protected object's own bytes\n");
        let outside = scratch.path().join("outside");
        scratch.write(
            "outside/shadow",
            "BYTES FROM OUTSIDE THE PROTECTED OBJECT\n",
        );
        let directory = scratch.path().join("etc/sub");
        let aside = scratch.path().join("etc/sub.orig");
        let swapped = directory.clone();
        rendezvous::arrange(&directory, move || {
            std::fs::rename(&swapped, &aside).expect("the directory can be moved aside");
            symlink(&outside, &swapped).expect("a symlink can take its place");
        });

        let error = captured(&scratch.path().join("etc"))
            .expect_err("§43.5: a directory that is not the one stated is not listed");
        assert_eq!(error.code().name(), "change.target_changed");
    }

    #[test]
    fn should_refuse_and_archive_nothing_when_a_listed_directory_becomes_a_symlink_before_its_objects_are_read()
     {
        let scratch = ono_testkit::scratch();
        scratch.write("etc/sub/own.conf", "the protected object's own bytes\n");
        // `zz.conf` is walked after `sub` is listed and before `sub/own.conf` is read.
        let later = scratch.write("etc/zz.conf", "worker_processes 1;\n");
        let outside = scratch.path().join("outside");
        scratch.write(
            "outside/own.conf",
            "BYTES FROM OUTSIDE THE PROTECTED OBJECT\n",
        );
        let directory = scratch.path().join("etc/sub");
        let aside = scratch.path().join("etc/sub.orig");
        rendezvous::arrange(&later, move || {
            std::fs::rename(&directory, &aside).expect("the directory can be moved aside");
            symlink(&outside, &directory).expect("a symlink can take its place");
        });

        let error = captured(&scratch.path().join("etc")).expect_err(
            "§43.5: the walk to an object passes through no symlink, whenever it was put there",
        );
        assert_eq!(error.code().name(), "change.target_changed");
    }

    #[test]
    fn should_refuse_and_archive_nothing_when_a_symlink_is_swapped_for_another_file_before_its_attributes_are_read()
     {
        let scratch = ono_testkit::scratch();
        scratch.write("etc/nginx.conf", "worker_processes 1;\n");
        let link = scratch.path().join("etc/current");
        symlink("nginx.conf", &link).expect("the protected link can be made");
        let sentinel = scratch.write("outside/shadow", "a file outside the protected tree\n");
        // Best effort: where the scratch filesystem carries no user attributes, the refusal is
        // still what the test asserts.
        let _ = rustix::fs::lsetxattr(
            &sentinel,
            "user.ono.outside",
            b"ATTRIBUTE OF A FILE OUTSIDE THE PROTECTED TREE",
            rustix::fs::XattrFlags::empty(),
        );
        let aside = scratch.path().join("etc/current.orig");
        let swapped = link.clone();
        rendezvous::arrange(&link, move || {
            std::fs::rename(&swapped, &aside).expect("the link can be moved aside");
            std::fs::hard_link(&sentinel, &swapped).expect("a second name of the file fits");
        });

        let outcome = captured(&scratch.path().join("etc"))
            .map(|capture| {
                capture
                    .manifest()
                    .entries()
                    .iter()
                    .map(|entry| (entry.relative().to_path_buf(), entry.xattrs().to_vec()))
                    .collect::<Vec<_>>()
            })
            .map_err(|error| error.code().name().to_owned());
        assert_eq!(
            outcome,
            Err("change.target_changed".to_owned()),
            "§43.5: the attributes archived for a symlink are the symlink's own; one that is not \
             at its name any more while they are read is refused, and nothing is archived"
        );
    }
}
