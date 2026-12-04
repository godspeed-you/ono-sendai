//! Putting a file back without ever truncating the live one (spec v0.6 §15.4, Appendix C.6).
//!
//! §15.4: *"Where possible, restoration SHOULD use temp-file + fsync + atomic rename semantics
//! rather than truncating the live file in place."* Every write here follows that shape, and the
//! order matters as much as the steps: the copy is written to a new file beside the destination,
//! given its permissions, its owner and its extended attributes, flushed to the disk, and only
//! then renamed over the live path. Until the rename the original is untouched and complete, and
//! after the rename the replacement is complete. There is no instant at which the destination
//! holds half a file.
//!
//! Appendix C.6 decides the other half: *"Default selective directory restore MUST NOT delete
//! newer extra files unless the recovery objective explicitly requires exact-tree equivalence."*
//! [`DirectoryRestorePolicy::KeepExtraFiles`] is therefore the default the provider carries, and
//! the exact-tree policy is a thing an operator chooses rather than a thing a restore does.
//!
//! Before any of that, §43.5. Every object is reached by a walk from the directory that holds the
//! archive root, which is held open and compared with the identity recorded when the object was
//! protected, one name at a time and never through a symlink (`beneath.rs`, ADR-1400). What
//! the restore then creates, writes, renames or removes, it does relative to the directory the
//! walk holds, and mode, owner and extended attributes go onto a descriptor of the object itself.
//! A destination that is now a symlink where a regular file was protected is refused, a directory
//! on the way that has become a symlink stops the walk, and a directory swapped while the copy was
//! being written is found before the copy is moved into place: writing through any of them would
//! put the recovered bytes wherever the link points, which is precisely the substitution §43.5
//! names unacceptable.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ono_change_core::error::{recovery_apply_failed, store_corrupt, target_unresolved};
use ono_change_core::{DirectoryRestorePolicy, RecoveryAssetId};
use ono_value::ErrorValue;

use crate::beneath::{self, Failure, Holder, Private, Reached, Tree};
use crate::identity::{ObjectIdentity, ObjectKind, identity_changed};
use crate::manifest::{ArchiveEntry, Manifest, digest_of};
use crate::store::FileRecoveryStore;

/// What one restore put back, and what it could not (Appendix C.6, C.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreReport {
    restored: Vec<PathBuf>,
    removed: Vec<PathBuf>,
    kept: Vec<PathBuf>,
    metadata_gaps: Vec<String>,
}

impl RestoreReport {
    /// The objects that were written back.
    #[must_use]
    pub fn restored(&self) -> &[PathBuf] {
        &self.restored
    }

    /// The objects an exact-tree restore removed (Appendix C.6).
    #[must_use]
    pub fn removed(&self) -> &[PathBuf] {
        &self.removed
    }

    /// The newer objects the default policy left alone (Appendix C.6).
    #[must_use]
    pub fn kept(&self) -> &[PathBuf] {
        &self.kept
    }

    /// The metadata the restore could not put back, named so §C.7 makes it visible.
    #[must_use]
    pub fn metadata_gaps(&self) -> &[String] {
        &self.metadata_gaps
    }
}

/// Restores `selection` — one object, or the whole archive — from `manifest`.
///
/// # Errors
///
/// - `change.target_changed` when a path is no longer the object that was protected, when a
///   directory on the way to it is a symlink or no longer a directory, or when one was replaced
///   while the restore ran (§43.5). Nothing outside the restored tree is touched in any of them.
/// - `recovery.scope_mismatch` when the selected object is not in the archive.
/// - `recovery.apply_failed` when a copy could not be written. The original is untouched: nothing
///   is renamed until the replacement is complete on disk (§15.4).
pub fn restore_objects(
    store: &FileRecoveryStore,
    asset: &RecoveryAssetId,
    directory: &Path,
    manifest: &Manifest,
    selection: Option<&Path>,
    policy: DirectoryRestorePolicy,
) -> Result<RestoreReport, ErrorValue> {
    let root = manifest.root();
    let tree = hold_root_parent(root, manifest)?;

    let entries = select(manifest, asset, selection)?;
    let mut report = RestoreReport::default();
    for entry in &entries {
        let destination = entry.destination(root);
        let place = tree.reach(entry.relative()).map_err(refusal)?;
        refuse_another_kind(&place, &destination, entry)?;
        match entry.kind() {
            ObjectKind::Directory => restore_directory(&place, &destination, entry, &mut report)?,
            ObjectKind::Symlink => {
                restore_symlink(&tree, &place, &destination, entry, &mut report)?;
            }
            _ => restore_file(
                store,
                directory,
                &tree,
                &place,
                &destination,
                entry,
                &mut report,
            )?,
        }
    }
    reconcile_extras(&tree, manifest, &entries, policy, &mut report)?;
    Ok(report)
}

/// Opens the directory that held the protected object and refuses it unless it is still the one
/// that was protected (§43.5).
///
/// Its own last component is not followed, so the descriptor is the object an `lstat` of the path
/// describes, and every walk afterwards starts from that descriptor rather than from the path.
fn hold_root_parent(root: &Path, manifest: &Manifest) -> Result<Tree, ErrorValue> {
    let parent = root.parent().unwrap_or(Path::new("/"));
    let changed = || {
        identity_changed(
            parent,
            "the directory that held the protected object is not the one that was protected",
        )
    };
    let tree = Tree::open(root, Holder::Unfollowed).map_err(|failure| match failure {
        Failure::Replaced { .. } => changed(),
        other => refusal(other),
    })?;
    let now = tree
        .holder()
        .metadata()
        .map(|metadata| ObjectIdentity::of_open(tree.holder(), &metadata))
        .map_err(|error| {
            target_unresolved(
                &parent.display().to_string(),
                &format!("v0.6 §43.5: the held directory could not be stated: {error}"),
            )
        })?;
    if !manifest.root_parent().is_still(&now) {
        return Err(changed());
    }
    Ok(tree)
}

/// The entries a selection names: one object, and everything beneath it when it is a directory.
fn select<'a>(
    manifest: &'a Manifest,
    asset: &RecoveryAssetId,
    selection: Option<&Path>,
) -> Result<Vec<&'a ArchiveEntry>, ErrorValue> {
    let root = manifest.root();
    let Some(object) = selection else {
        return Ok(manifest.entries().iter().collect());
    };
    if manifest.entry_for(object).is_none() {
        return Err(ono_change_core::error::scope_mismatch(
            asset,
            &object.display().to_string(),
            &manifest.covered_objects().join(", "),
        ));
    }
    Ok(manifest
        .entries()
        .iter()
        .filter(|entry| entry.destination(root).starts_with(object))
        .collect())
}

/// The refusal a walk that stopped produces (§43.5, §56.3).
fn refusal(failure: Failure) -> ErrorValue {
    match failure {
        Failure::Missing { path, error } | Failure::Unreadable { path, error } => {
            target_unresolved(
                &path.display().to_string(),
                &format!(
                    "v0.6 §43.5: the path was walked without following a symlink, and: {error}"
                ),
            )
        }
        Failure::Replaced { path } => identity_changed(
            &path,
            "a directory inside the protected tree has been replaced by something else",
        ),
        Failure::Malformed { path } => store_corrupt(&format!(
            "the archive names `{}`, which is not a path beneath its root, so nothing was restored \
             through it",
            path.display()
        )),
    }
}

/// Refuses to write over an object that is no longer the kind that was protected (§43.5).
fn refuse_another_kind(
    place: &Reached,
    destination: &Path,
    entry: &ArchiveEntry,
) -> Result<(), ErrorValue> {
    let Some(metadata) = place.stated().map_err(refusal)? else {
        return Ok(());
    };
    let kind = ObjectKind::of(&metadata);
    if kind == entry.kind() {
        return Ok(());
    }
    Err(identity_changed(
        destination,
        &format!(
            "a {} was protected here and the path is a {} now",
            entry.kind().as_str(),
            kind.as_str()
        ),
    ))
}

/// Recreates a directory that is missing and puts its metadata back. It is never removed.
fn restore_directory(
    place: &Reached,
    destination: &Path,
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    if place.stated().map_err(refusal)?.is_none() {
        // `EEXIST` is somebody else creating the name first; the open below decides what it is.
        if let Err(error) = place.make_directory()
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(recovery_apply_failed(
                &destination.display().to_string(),
                &format!("the directory could not be recreated: {error}"),
            ));
        }
    }
    match place.open_directory() {
        Ok(opened) => apply_metadata(&opened, destination, entry, report),
        // A directory this process may search but not open carries none of its metadata back,
        // and Appendix C.7 makes every piece of it a named gap rather than a silent one.
        Err(Failure::Unreadable { .. }) => {
            report.metadata_gaps.push(format!(
                "the mode of `{}` could not be restored",
                destination.display()
            ));
            let every: Vec<String> = entry
                .xattrs()
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            report_gaps(destination, false, &every, report);
        }
        Err(other) => return Err(refusal(other)),
    }
    report.restored.push(destination.to_path_buf());
    Ok(())
}

/// Replaces a symlink by creating the new one in a private directory beside it and renaming it
/// over (§15.4).
///
/// A symlink has no descriptor that carries an owner or an attribute, so both are set through its
/// name — and only inside a directory nobody but this process's user may write, where nobody else
/// can replace the name (ADR-1400). The link leaves it only by the rename that puts it in place.
fn restore_symlink(
    tree: &Tree,
    place: &Reached,
    destination: &Path,
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    let private = place.private_beside().map_err(|error| {
        recovery_apply_failed(
            &destination.display().to_string(),
            &format!("the symlink could not be recreated: {error}"),
        )
    })?;
    let link = OsStr::new(STAGED_LINK);
    let outcome = stage_symlink(tree, place, &private, link, destination, entry, report);
    place.remove_private(&private, link);
    outcome?;
    report.restored.push(destination.to_path_buf());
    Ok(())
}

/// The name a symlink is prepared under inside its private directory.
const STAGED_LINK: &str = "link";

/// Creates the link in `private`, gives it its owner and attributes there, and renames it over the
/// object once the walk still arrives in the directory it holds.
fn stage_symlink(
    tree: &Tree,
    place: &Reached,
    private: &Private,
    link: &OsStr,
    destination: &Path,
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    let target = entry.link_target().unwrap_or(Path::new(""));
    private.symlink(target, link).map_err(|error| {
        recovery_apply_failed(
            &destination.display().to_string(),
            &format!("the symlink could not be recreated: {error}"),
        )
    })?;
    #[cfg(test)]
    crate::rendezvous::reached(destination);
    let owner_held = private.chown(link, entry.uid(), entry.gid()).is_ok();
    let refused = crate::xattr::write_all(&private.through_descriptor(link), entry.xattrs());
    report_gaps(destination, owner_held, &refused, report);
    if !tree.still_reaches(entry.relative(), place) {
        return Err(identity_changed(
            destination,
            "a directory on the way to the object was replaced while the restore ran, so the \
             replacement was not moved into place",
        ));
    }
    place.rename_from(private, link).map_err(|error| {
        recovery_apply_failed(
            &destination.display().to_string(),
            &format!("the replacement could not be moved into place, and the original is untouched: {error}"),
        )
    })?;
    place.sync_directory();
    Ok(())
}

/// Writes the copy beside the live file, flushes it, and renames it over (§15.4).
fn restore_file(
    store: &FileRecoveryStore,
    directory: &Path,
    tree: &Tree,
    place: &Reached,
    destination: &Path,
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    let blob = entry.blob().unwrap_or_default();
    let bytes = store.read_blob(directory, blob)?;
    if digest_of(&bytes) != entry.digest() {
        return Err(recovery_apply_failed(
            &destination.display().to_string(),
            "the stored copy no longer matches the digest recorded when it was created, so it is \
             not the state that was protected",
        ));
    }
    let staging = staging_name(destination);
    let _ = place.unlink_beside(&staging);
    let outcome = write_staged(place, &staging, destination, &bytes, entry, report);
    if let Err(error) = outcome {
        let _ = place.unlink_beside(&staging);
        return Err(recovery_apply_failed(
            &destination.display().to_string(),
            &format!(
                "the replacement could not be written, and the original is untouched: {error}"
            ),
        ));
    }
    commit(tree, place, &staging, destination, entry)?;
    report.restored.push(destination.to_path_buf());
    Ok(())
}

/// Writes the replacement and flushes it before anything is renamed (§15.4).
fn write_staged(
    place: &Reached,
    staging: &OsStr,
    destination: &Path,
    bytes: &[u8],
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), std::io::Error> {
    use std::io::Write as _;
    let mut file = place.create_beside(staging)?;
    file.write_all(bytes)?;
    apply_metadata(&file, &destination.with_file_name(staging), entry, report);
    file.sync_all()?;
    Ok(())
}

/// Renames the replacement over the live path, then flushes the directory (§15.4).
///
/// The rename happens in the directory the walk holds. Before it, the walk is repeated: a
/// directory on the way that was renamed away and replaced while the copy was written leaves the
/// held directory somewhere the destination path no longer leads, and the restore refuses rather
/// than finish in a place nobody asked for. The copy is removed from where it was written.
fn commit(
    tree: &Tree,
    place: &Reached,
    staging: &OsStr,
    destination: &Path,
    entry: &ArchiveEntry,
) -> Result<(), ErrorValue> {
    if !tree.still_reaches(entry.relative(), place) {
        let _ = place.unlink_beside(staging);
        return Err(identity_changed(
            destination,
            "a directory on the way to the object was replaced while the restore ran, so the \
             replacement was not moved into place",
        ));
    }
    place.rename_over(staging).map_err(|error| {
        let _ = place.unlink_beside(staging);
        recovery_apply_failed(
            &destination.display().to_string(),
            &format!("the replacement could not be moved into place, and the original is untouched: {error}"),
        )
    })?;
    place.sync_directory();
    Ok(())
}

/// Puts back mode, owner and extended attributes on the open object, naming whatever it could
/// not (Appendix C.7). `shown` is the path the report names; nothing is resolved through it.
fn apply_metadata(file: &File, shown: &Path, entry: &ArchiveEntry, report: &mut RestoreReport) {
    use std::os::unix::fs::PermissionsExt as _;
    if file
        .set_permissions(std::fs::Permissions::from_mode(entry.mode()))
        .is_err()
    {
        report.metadata_gaps.push(format!(
            "the mode of `{}` could not be restored",
            shown.display()
        ));
    }
    let owner_held = std::os::unix::fs::fchown(file, Some(entry.uid()), Some(entry.gid())).is_ok();
    let refused = crate::xattr::write_all_open(file, entry.xattrs());
    report_gaps(shown, owner_held, &refused, report);
}

/// Names the owner and the extended attributes a restore could not put back (Appendix C.7).
fn report_gaps(shown: &Path, owner_held: bool, refused: &[String], report: &mut RestoreReport) {
    if !owner_held {
        report.metadata_gaps.push(format!(
            "the owner of `{}` could not be restored",
            shown.display()
        ));
    }
    for name in refused {
        report.metadata_gaps.push(format!(
            "the extended attribute `{name}` of `{}` could not be restored",
            shown.display()
        ));
    }
}

/// Applies Appendix C.6's deletion semantics to files the archive never held.
///
/// Every directory is listed from a descriptor the walk opened, and every extra is removed
/// relative to it: a directory replaced by a symlink is refused rather than listed, and nothing
/// outside the tree is ever listed or removed.
fn reconcile_extras(
    tree: &Tree,
    manifest: &Manifest,
    entries: &[&ArchiveEntry],
    policy: DirectoryRestorePolicy,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    let root = manifest.root();
    let known: Vec<PathBuf> = manifest
        .entries()
        .iter()
        .map(|entry| entry.destination(root))
        .collect();
    let mut extras: Vec<(PathBuf, Rc<File>, OsString)> = Vec::new();
    for entry in entries {
        if entry.kind() != ObjectKind::Directory {
            continue;
        }
        let directory = entry.destination(root);
        let opened = match tree
            .reach(entry.relative())
            .and_then(|place| place.open_directory())
        {
            Ok(opened) => Rc::new(opened),
            Err(Failure::Missing { .. } | Failure::Unreadable { .. }) => continue,
            Err(other) => return Err(refusal(other)),
        };
        let Ok(names) = beneath::names_in(&opened) else {
            continue;
        };
        for name in names {
            let path = directory.join(&name);
            if !known.contains(&path) && !is_staging(&path) {
                extras.push((path, Rc::clone(&opened), name));
            }
        }
    }
    extras.sort_by(|left, right| left.0.cmp(&right.0));
    match policy {
        DirectoryRestorePolicy::KeepExtraFiles => report
            .kept
            .extend(extras.into_iter().map(|(path, _, _)| path)),
        DirectoryRestorePolicy::ExactTree => {
            for (path, directory, name) in extras {
                beneath::remove(&directory, &name).map_err(|error| {
                    recovery_apply_failed(
                        &path.display().to_string(),
                        &format!(
                            "an exact-tree restore could not remove a file the archive never \
                             held: {error}"
                        ),
                    )
                })?;
                report.removed.push(path);
            }
        }
    }
    Ok(())
}

/// The name the replacement is written under before it is renamed into place (§15.4).
fn staging_name(destination: &Path) -> OsString {
    let name = destination.file_name().map_or_else(
        || "object".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    OsString::from(format!(".ono-recovery.{name}.staging"))
}

/// Whether a path is one of this provider's own staging files.
fn is_staging(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(".ono-recovery."))
}

#[cfg(test)]
mod tests {
    //! A restored symlink whose staged copy is swapped before its owner and attributes are set
    //! (#316, ADR-1400, ADR-1401).
    //!
    //! The change is arranged at the rendezvous the restore passes after it created the new link
    //! and before it gives the link its owner and extended attributes, which is where a name that
    //! somebody else may replace would be answered by another file.
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::panic,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use std::os::unix::fs::{MetadataExt as _, symlink};
    use std::path::{Path, PathBuf};

    use ono_change_core::{DirectoryRestorePolicy, RecoveryAssetId};

    use super::restore_objects;
    use crate::capture::{ScanMode, scan};
    use crate::limits::FileProtectionLimits;
    use crate::manifest::{ArchiveEntry, Manifest};
    use crate::rendezvous;
    use crate::store::FileRecoveryStore;

    /// Owner, group, mode, link count and every extended attribute of `path`: two equal answers
    /// mean nobody changed the file's metadata or gave it another name.
    fn metadata_of(path: &Path) -> (u32, u32, u32, u64, Vec<(String, Vec<u8>)>) {
        let metadata = std::fs::symlink_metadata(path).expect("the sentinel can be stated");
        let xattrs = crate::xattr::read_all(path).expect("the sentinel's attributes can be read");
        (
            metadata.uid(),
            metadata.gid(),
            metadata.mode(),
            metadata.nlink(),
            xattrs,
        )
    }

    /// The archive of `root` with every symlink in it carrying `xattrs` and an owner one above
    /// this process's — what a privileged capture of somebody else's link records.
    fn archive_with_link_metadata(root: &Path, xattrs: &[(String, Vec<u8>)]) -> Manifest {
        let captured = scan(root, &FileProtectionLimits::default(), ScanMode::Capture, 0)
            .expect("the tree is captured");
        let manifest = captured.manifest();
        manifest.entries().iter().fold(
            Manifest::new(
                manifest.root().to_path_buf(),
                *manifest.root_parent(),
                manifest.created_at_nanos(),
            ),
            |archive, entry| {
                let entry = if entry.kind() == crate::identity::ObjectKind::Symlink {
                    let restamped = ArchiveEntry::new(
                        entry.relative().to_path_buf(),
                        entry.kind(),
                        entry.mode(),
                        entry.uid() + 1,
                        entry.gid() + 1,
                        *entry.identity(),
                    )
                    .with_content(entry.size(), entry.digest().to_owned(), None)
                    .with_xattrs(xattrs.to_vec());
                    match entry.link_target() {
                        Some(target) => restamped.with_link_target(target.to_path_buf()),
                        None => restamped,
                    }
                } else {
                    entry.clone()
                };
                archive.with_entry(entry)
            },
        )
    }

    /// Replaces every symlink in `directory` other than `keep` with a second name of `sentinel`:
    /// what somebody who may write the directory, and nothing more, can do to a link the restore
    /// left there under a name of its own.
    fn swap_new_links_for(directory: &Path, keep: &str, sentinel: &Path) {
        for entry in std::fs::read_dir(directory).expect("the directory can be listed") {
            let path: PathBuf = entry.expect("an entry").path();
            if path.file_name().is_some_and(|name| name == keep) || !path.is_symlink() {
                continue;
            }
            std::fs::remove_file(&path).expect("the new link can be removed");
            std::fs::hard_link(sentinel, &path).expect("a second name of the sentinel fits");
        }
    }

    #[test]
    fn should_change_nothing_about_a_file_outside_the_tree_when_the_new_link_is_swapped_before_its_owner_and_attributes_are_set()
     {
        let scratch = ono_testkit::scratch();
        scratch.write("etc/nginx.conf", "worker_processes 1;\n");
        let link = scratch.path().join("etc/current");
        symlink("nginx.conf", &link).expect("the protected link can be made");
        let root = scratch.path().join("etc");
        let xattrs = vec![("user.ono.restored".to_owned(), b"from the archive".to_vec())];
        let archive = archive_with_link_metadata(&root, &xattrs);
        std::fs::remove_file(&link).expect("the link can be removed");
        symlink("elsewhere.conf", &link).expect("a newer link takes its place");
        let sentinel = scratch.write("outside/shadow", "a file outside the restored tree\n");
        let before = metadata_of(&sentinel);
        let store = FileRecoveryStore::open(scratch.path().join("store")).expect("a store opens");
        let directory = root.clone();
        let swapped = sentinel.clone();
        rendezvous::arrange(&link, move || {
            swap_new_links_for(&directory, "current", &swapped);
        });

        let outcome = restore_objects(
            &store,
            &RecoveryAssetId::of("files", None, "etc", "0"),
            &scratch.path().join("store"),
            &archive,
            Some(&link),
            DirectoryRestorePolicy::KeepExtraFiles,
        );

        assert_eq!(
            metadata_of(&sentinel),
            before,
            "§43.5: a restore gives no file outside the restored tree an owner, an extended \
             attribute or another name, whatever was put where the new link was made"
        );
        match outcome {
            Ok(_) => assert_eq!(
                std::fs::read_link(&link).expect("the restored object is a symlink"),
                Path::new("nginx.conf"),
                "§15.1: a restore that completes puts back the link that was protected"
            ),
            Err(error) => assert_eq!(error.code().name(), "change.target_changed"),
        }
        let left: Vec<_> = std::fs::read_dir(&root)
            .expect("the directory can be listed")
            .map(|entry| entry.expect("an entry").file_name())
            .filter(|name| name.to_string_lossy().starts_with(".ono-recovery."))
            .collect();
        assert!(
            left.is_empty(),
            "Appendix F.1: the restore leaves nothing of its own behind: {left:?}"
        );
    }
}
