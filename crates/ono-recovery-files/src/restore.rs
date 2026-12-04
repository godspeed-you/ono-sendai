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

use crate::beneath::{self, Failure, Holder, Reached, Tree};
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

/// Replaces a symlink by creating the new one beside it and renaming it over (§15.4).
fn restore_symlink(
    tree: &Tree,
    place: &Reached,
    destination: &Path,
    entry: &ArchiveEntry,
    report: &mut RestoreReport,
) -> Result<(), ErrorValue> {
    let target = entry.link_target().unwrap_or(Path::new(""));
    let staging = staging_name(destination);
    let _ = place.unlink_beside(&staging);
    place.symlink_beside(target, &staging).map_err(|error| {
        recovery_apply_failed(
            &destination.display().to_string(),
            &format!("the symlink could not be recreated: {error}"),
        )
    })?;
    // A symlink has no descriptor that carries a mode, an owner or an attribute, so these two are
    // the only calls that name it: relative to the held directory, and never followed.
    let shown = destination.with_file_name(&staging);
    let owner_held = place
        .chown_beside(&staging, entry.uid(), entry.gid())
        .is_ok();
    let refused = crate::xattr::write_all(&place.through_descriptor(&staging), entry.xattrs());
    report_gaps(&shown, owner_held, &refused, report);
    commit(tree, place, &staging, destination, entry)?;
    report.restored.push(destination.to_path_buf());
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
