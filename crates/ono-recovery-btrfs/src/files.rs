//! The seam a selective restore reads and writes bytes through (§13.5, Appendix C.1).
//!
//! A Btrfs selective restore is not a `btrfs` subcommand. Once the read-only snapshot exists,
//! putting one file back is reading it out of the snapshot path and writing it to the live path —
//! ordinary filesystem work, and the reason [`ToolRunner`](ono_change_core::ToolRunner) is not the
//! right seam for it.
//!
//! It is a seam at all for the same reason `ToolRunner` is: §54.4 asks for real filesystems where
//! the environment permits and deterministic tests everywhere else. [`SystemFiles`] is the real
//! implementation; [`RecordedFiles`] replays recorded content, so the newer-state classification
//! of Appendix C.3 can be exercised against the bytes a real `cat` printed on both sides of the
//! change without a Btrfs filesystem being present.
//!
//! §15.4 and §43.5 decide how [`SystemFiles::copy`] writes: to a sibling file that is flushed and
//! renamed over the live path, and never through a symlink. It never resolves a path twice either
//! (ADR-1400): both the snapshot's object and the live destination's directory are reached one
//! component at a time from `/`, each opened relative to the descriptor before it without
//! following a symlink, and everything after that — reading the source, creating the sibling,
//! setting its owner and mode, renaming it into place — acts on a descriptor the walk holds. A
//! directory swapped for a symlink after it was walked is either never reached or found before
//! the rename, and nothing outside the restored tree is written in either case.
//!
//! Appendix C.7 is why [`FileStore::copy`] exists rather than a write of bytes: a restore is
//! judged on what it puts back, and a copy that carries the permission bits can say it restores
//! mode as well as content. What no implementation here claims is owner, ACLs, xattrs,
//! capabilities, SELinux labels or hard-link relationships — [`METADATA_COVERAGE`] states that,
//! and Appendix C.7 requires the gaps to be visible rather than discovered.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ono_change_core::MetadataCoverage;
use ono_core::ErrorCode;
use ono_value::{ErrorValue, Value};
use rustix::fs::{AtFlags, Mode, OFlags};
use rustix::io::Errno;

/// What a Btrfs selective restore puts back (Appendix C.7).
///
/// Content and mode travel with a copy inside one filesystem. Everything else is a gap, and
/// Appendix C.7 makes an invisible gap the failure: a configuration file returned without its
/// SELinux label has not been returned.
pub const METADATA_COVERAGE: MetadataCoverage = MetadataCoverage {
    content: true,
    mode: true,
    owner: false,
    acl: false,
    xattrs: false,
    capabilities: false,
    selinux: false,
    hardlinks: false,
};

/// Reads and copies the bytes a selective restore moves (§13.5).
pub trait FileStore: Send + Sync + std::fmt::Debug {
    /// The contents of `path`, or `None` when nothing is there.
    ///
    /// The distinction matters to Appendix C.3: a file that is absent from the live tree and
    /// present in the snapshot is newer state of a different kind from one that was edited.
    ///
    /// # Errors
    ///
    /// A structured error when the path exists and could not be read, which §56.3 turns into a
    /// block rather than into "unchanged".
    fn read(&self, path: &Path) -> Result<Option<Vec<u8>>, ErrorValue>;

    /// Puts `from` in place of `to`, creating the parent directory where it is missing.
    ///
    /// §15.4: the content is written to a sibling file, flushed, and renamed over `to`, so a
    /// reader of the live path sees the old version or the new one and never a truncated mix.
    /// §43.5: nothing is written through a symlink — not one at `to`, and not one standing in
    /// for a directory on the way to it.
    ///
    /// # Errors
    ///
    /// A structured error when the copy failed or was refused. Appendix F then preserves the
    /// partial state and the evidence rather than retrying blind.
    fn copy(&self, from: &Path, to: &Path) -> Result<(), ErrorValue>;

    /// Moves `from` to `to`, which is how a subvolume is put in another's place (§14.4).
    ///
    /// Replacement is a rename rather than a copy, and the subvolume being displaced is renamed
    /// aside rather than removed: §2.15 and Appendix F both prefer keeping the state a step
    /// displaced over a tidy tree.
    ///
    /// # Errors
    ///
    /// A structured error when the move failed.
    fn rename(&self, from: &Path, to: &Path) -> Result<(), ErrorValue>;

    /// Whether anything at all is at `path`, a dangling symlink included.
    ///
    /// A rename replaces what is at its destination, and a directory rename replaces an empty
    /// directory without complaint, so a step that must not overwrite asks this first.
    ///
    /// # Errors
    ///
    /// A structured error when the answer could not be read.
    fn exists(&self, path: &Path) -> Result<bool, ErrorValue>;
}

/// The real filesystem (§54.4).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemFiles;

impl FileStore for SystemFiles {
    fn read(&self, path: &Path) -> Result<Option<Vec<u8>>, ErrorValue> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(io_error(path, &error, "could not be read")),
        }
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<(), ErrorValue> {
        let source = Source::open(from)?;
        let (Some(parent_path), Some(name)) = (to.parent(), to.file_name()) else {
            return Err(refusal(
                to,
                "names no file inside a directory, so there is nothing to replace",
            ));
        };
        // A missing directory on the way is created by the walk itself, inside the directory it
        // holds, so what is created is the provider's own and cannot lead anywhere else.
        let parent = hold_directory(parent_path, Walk::Creating, to)?;
        let live = match rustix::fs::openat(&parent, name, HANDLE, Mode::empty()) {
            Ok(handle) => Some(
                File::from(handle)
                    .metadata()
                    .map_err(|error| io_error(to, &error, "could not be examined"))?,
            ),
            Err(Errno::NOENT) => None,
            Err(errno) => {
                return Err(io_error(
                    to,
                    &std::io::Error::from(errno),
                    "could not be examined",
                ));
            }
        };
        if live
            .as_ref()
            .is_some_and(|live| live.file_type().is_symlink())
        {
            return Err(refusal(
                to,
                "is a symlink, and a restore does not write through a symlink it did not create: \
                 protecting one object and then writing to a replaced symlink's target is what \
                 §43.5 forbids",
            ));
        }
        let owner = live.filter(std::fs::Metadata::is_file);
        #[cfg(test)]
        rendezvous::reached(to);
        let temporary = temporary_name(name);
        let shown = to.with_file_name(&temporary);
        let written = match source {
            Source::Link(target) => {
                rustix::fs::symlinkat(&target, &parent, &temporary).map_err(|errno| {
                    io_error(&shown, &std::io::Error::from(errno), "could not be created")
                })
            }
            Source::Regular { file, mode } => {
                write_regular(file, mode, &parent, &temporary, &shown, owner.as_ref())
            }
        };
        if let Err(error) = written {
            let _ = rustix::fs::unlinkat(&parent, &temporary, AtFlags::empty());
            return Err(error);
        }
        // The held directory cannot be swapped, but it can be renamed away and something else put
        // under its name. The rename is the last step, so the walk is repeated just before it.
        if !still_reaches(parent_path, &parent) {
            let _ = rustix::fs::unlinkat(&parent, &temporary, AtFlags::empty());
            return Err(refusal(
                to,
                "was reached through a directory that was replaced while the restore ran, so the \
                 copy was not moved into place: writing where a replaced directory now leads is \
                 what §43.5 forbids",
            ));
        }
        if let Err(errno) = rustix::fs::renameat(&parent, &temporary, &parent, name) {
            let _ = rustix::fs::unlinkat(&parent, &temporary, AtFlags::empty());
            return Err(io_error(
                to,
                &std::io::Error::from(errno),
                "could not be replaced",
            ));
        }
        // The rename is durable only once the directory holding it is.
        rustix::fs::openat(
            &parent,
            ".",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(std::io::Error::from)
        .and_then(|directory| File::from(directory).sync_all())
        .map_err(|error| io_error(parent_path, &error, "could not be flushed after the rename"))
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), ErrorValue> {
        std::fs::rename(from, to).map_err(|error| io_error(from, &error, "could not be moved"))
    }

    fn exists(&self, path: &Path) -> Result<bool, ErrorValue> {
        match std::fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(io_error(path, &error, "could not be examined")),
        }
    }
}

/// How a walk passes through a directory: search permission only, and never through a symlink.
const SEARCH: OFlags = OFlags::PATH
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// How an object is stated without being opened: a symlink is the symlink, a FIFO does not block
/// and a device's driver is not called.
const HANDLE: OFlags = OFlags::PATH.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

/// Whether a walk to the destination's directory may create what is missing on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// The snapshot side, and the repeated walk before a rename: everything must be there.
    Existing,
    /// The live side: a missing directory is created, as the copy always did.
    Creating,
}

/// What a selective restore copies out of the snapshot, opened relative to a held directory.
enum Source {
    /// A symlink, put back as the link it is (§15.1).
    Link(PathBuf),
    /// A regular file, open for reading, and its permission bits.
    Regular { file: File, mode: u32 },
}

impl Source {
    /// Reaches `from` without following a symlink anywhere on the way, states it from a handle,
    /// and opens a regular file only once it is known to be one — refusing when what opens is not
    /// the object stated (device, inode, type; §43.5).
    fn open(from: &Path) -> Result<Self, ErrorValue> {
        let (Some(parent_path), Some(name)) = (from.parent(), from.file_name()) else {
            return Err(refusal(
                from,
                "names no file inside a directory, so there is nothing to read",
            ));
        };
        let parent = hold_directory(parent_path, Walk::Existing, from)?;
        let handle = rustix::fs::openat(&parent, name, HANDLE, Mode::empty())
            .map(File::from)
            .map_err(|errno| io_error(from, &std::io::Error::from(errno), "could not be read"))?;
        let stated = handle
            .metadata()
            .map_err(|error| io_error(from, &error, "could not be read"))?;
        if stated.file_type().is_symlink() {
            let target = rustix::fs::readlinkat(&handle, "", Vec::new()).map_err(|errno| {
                io_error(from, &std::io::Error::from(errno), "could not be read")
            })?;
            return Ok(Source::Link(PathBuf::from(OsString::from_vec(
                target.into_bytes(),
            ))));
        }
        if !stated.is_file() {
            return Err(refusal(
                from,
                "is neither a regular file nor a symlink, and a selective restore puts back only \
                 those two",
            ));
        }
        let file = rustix::fs::openat(
            &parent,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|errno| io_error(from, &std::io::Error::from(errno), "could not be read"))?;
        let opened = file
            .metadata()
            .map_err(|error| io_error(from, &error, "could not be read"))?;
        if opened.dev() != stated.dev()
            || opened.ino() != stated.ino()
            || opened.file_type() != stated.file_type()
        {
            return Err(refusal(
                from,
                "changed between the moment it was stated and the moment it was opened, so it is \
                 not the object the restore read: §43.5",
            ));
        }
        Ok(Source::Regular {
            file,
            mode: stated.mode() & 0o7777,
        })
    }
}

/// Opens the directory `path` names one component at a time from `/` (or from the current
/// directory for a relative path), each relative to the descriptor before it and never through a
/// symlink (ADR-1400). `about` is the object the walk is for, which a refusal names.
fn hold_directory(path: &Path, walk: Walk, about: &Path) -> Result<File, ErrorValue> {
    let start = if path.is_absolute() { "/" } else { "." };
    let mut reached = PathBuf::from(start);
    let mut directory = rustix::fs::openat(rustix::fs::CWD, start, SEARCH, Mode::empty())
        .map(File::from)
        .map_err(|errno| {
            io_error(
                &reached,
                &std::io::Error::from(errno),
                "could not be examined",
            )
        })?;
    for component in path.components() {
        let name = match component {
            Component::RootDir | Component::CurDir => continue,
            Component::Normal(name) => name,
            Component::ParentDir | Component::Prefix(_) => {
                return Err(refusal(
                    about,
                    "names a parent directory on its way, and a restore reaches its objects \
                     without ever leaving a directory it walked into",
                ));
            }
        };
        reached.push(name);
        let next = match rustix::fs::openat(&directory, name, SEARCH, Mode::empty()) {
            Err(Errno::NOENT) if walk == Walk::Creating => {
                match rustix::fs::mkdirat(&directory, name, Mode::RWXU | Mode::RWXG | Mode::RWXO) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(errno) => {
                        return Err(io_error(
                            &reached,
                            &std::io::Error::from(errno),
                            "could not be created",
                        ));
                    }
                }
                rustix::fs::openat(&directory, name, SEARCH, Mode::empty())
            }
            other => other,
        };
        directory = next.map(File::from).map_err(|errno| match errno {
            Errno::LOOP | Errno::NOTDIR => refusal(
                about,
                &format!(
                    "leads through {}, which is a symlink or not a directory, and a restore does \
                     not read or write through a symlink it did not create: protecting one object \
                     and then writing to a replaced symlink's target is what §43.5 forbids",
                    reached.display()
                ),
            ),
            other => io_error(
                &reached,
                &std::io::Error::from(other),
                "could not be examined",
            ),
        })?;
    }
    Ok(directory)
}

/// Whether walking to `path` again still arrives in the directory `held` is.
fn still_reaches(path: &Path, held: &File) -> bool {
    let Ok(again) = hold_directory(path, Walk::Existing, path) else {
        return false;
    };
    match (again.metadata(), held.metadata()) {
        (Ok(now), Ok(held)) => now.dev() == held.dev() && now.ino() == held.ino(),
        _ => false,
    }
}

/// A name beside `name` that nothing else is using.
fn temporary_name(name: &OsStr) -> OsString {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    OsString::from(format!(
        ".{}.ono-restore-{}-{serial}",
        name.to_string_lossy(),
        std::process::id()
    ))
}

/// Writes the content and mode of the open `source` to a new file `temporary` in the held
/// `parent`, and flushes it.
///
/// `O_CREAT | O_EXCL | O_NOFOLLOW` refuses a name that already exists, a planted symlink included.
/// The live file's owner is kept where there was a live file, which is what the in-place copy this
/// replaced did; restoring the owner the snapshot recorded is not claimed ([`METADATA_COVERAGE`]).
/// Owner and mode are set on the descriptor, so they reach the file that was created and nothing
/// else.
fn write_regular(
    mut source: File,
    mode: u32,
    parent: &File,
    temporary: &OsStr,
    shown: &Path,
    live: Option<&std::fs::Metadata>,
) -> Result<(), ErrorValue> {
    let mut output = rustix::fs::openat(
        parent,
        temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map(File::from)
    .map_err(|errno| io_error(shown, &std::io::Error::from(errno), "could not be created"))?;
    std::io::copy(&mut source, &mut output)
        .map_err(|error| io_error(shown, &error, "could not be written"))?;
    if let Some(live) = live {
        std::os::unix::fs::fchown(&output, Some(live.uid()), Some(live.gid())).map_err(
            |error| {
                io_error(
                    shown,
                    &error,
                    "could not be given the live file's owner, and replacing the live file would \
                 have changed who owns it",
                )
            },
        )?;
    }
    output
        .set_permissions(std::fs::Permissions::from_mode(mode))
        .map_err(|error| io_error(shown, &error, "could not be given the snapshot's mode"))?;
    output
        .sync_all()
        .map_err(|error| io_error(shown, &error, "could not be flushed"))
}

/// A refusal that is not an I/O failure, naming the path it is about.
fn refusal(path: &Path, why: &str) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::ProviderInconclusive,
        format!("{} {why}", path.display()),
    )
    .with_help("v0.6 §43.5 and §15.4: nothing was written")
    .with_metadata("path", Value::string(&path.to_string_lossy()))
}

/// A store that replays recorded content, for tests (§54.4).
///
/// It is the [`ScriptedRunner`](ono_change_core::ScriptedRunner) of file content: the bytes come
/// from what a real `cat` printed against the recorded filesystem, so the comparison that decides
/// Appendix C.4's conflict runs over real bytes in the ordinary gate.
#[derive(Debug, Default)]
pub struct RecordedFiles {
    contents: Vec<(Arc<str>, Vec<u8>)>,
    copies: Mutex<Vec<(String, String)>>,
    renames: Mutex<Vec<(String, String)>>,
}

impl RecordedFiles {
    /// A store holding nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `path` holds `contents`.
    #[must_use]
    pub fn holding(mut self, path: impl Into<Arc<str>>, contents: impl Into<Vec<u8>>) -> Self {
        self.contents.push((path.into(), contents.into()));
        self
    }

    /// Every copy that was performed, in order, so a test can assert what a restore put back.
    #[must_use]
    pub fn copies(&self) -> Vec<(String, String)> {
        self.copies
            .lock()
            .map(|copies| copies.clone())
            .unwrap_or_default()
    }

    /// Every move that was performed, in order.
    #[must_use]
    pub fn renames(&self) -> Vec<(String, String)> {
        self.renames
            .lock()
            .map(|renames| renames.clone())
            .unwrap_or_default()
    }
}

impl FileStore for RecordedFiles {
    fn read(&self, path: &Path) -> Result<Option<Vec<u8>>, ErrorValue> {
        let wanted = path.to_string_lossy();
        Ok(self
            .contents
            .iter()
            .find(|(known, _)| known.as_ref() == wanted.as_ref())
            .map(|(_, contents)| contents.clone()))
    }

    fn copy(&self, from: &Path, to: &Path) -> Result<(), ErrorValue> {
        if self.read(from)?.is_none() {
            return Err(ErrorValue::new(
                ErrorCode::IoNotFound,
                format!("{} holds nothing to restore", from.display()),
            )
            .with_metadata("path", Value::string(&from.to_string_lossy())));
        }
        if let Ok(mut copies) = self.copies.lock() {
            copies.push((
                from.to_string_lossy().into_owned(),
                to.to_string_lossy().into_owned(),
            ));
        }
        Ok(())
    }

    fn exists(&self, path: &Path) -> Result<bool, ErrorValue> {
        Ok(self.read(path)?.is_some())
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), ErrorValue> {
        if let Ok(mut renames) = self.renames.lock() {
            renames.push((
                from.to_string_lossy().into_owned(),
                to.to_string_lossy().into_owned(),
            ));
        }
        Ok(())
    }
}

/// Turns an I/O failure into the structured refusal §45 requires.
fn io_error(path: &Path, error: &std::io::Error, what: &str) -> ErrorValue {
    ErrorValue::new(
        match error.kind() {
            std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
            std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermissionDenied,
            _ => ErrorCode::ProviderInconclusive,
        },
        format!("{} {what}: {error}", path.display()),
    )
    .with_help(
        "v0.6 §56.3: a recovery fact that cannot be established blocks the recovery rather than \
         being assumed",
    )
    .with_metadata("path", Value::string(&path.to_string_lossy()))
}

#[cfg(test)]
mod rendezvous {
    //! A point between the destination's walk and the first write into it, for this module's own
    //! unit tests (ADR-1401). Nothing in [`super::SystemFiles::copy`] waits on anything a test
    //! controls, so the moment a replaced directory matters has to be made; it exists only in the
    //! unit-test build of this crate.

    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    type Arranged = (PathBuf, Box<dyn FnOnce()>);

    thread_local! {
        static ARRANGED: RefCell<Option<Arranged>> = const { RefCell::new(None) };
    }

    /// Runs `action` once, on this thread, when a copy to `path` reaches the rendezvous.
    pub(super) fn arrange(path: &Path, action: impl FnOnce() + 'static) {
        ARRANGED.with(|arranged| {
            *arranged.borrow_mut() = Some((path.to_path_buf(), Box::new(action)));
        });
    }

    /// Called by the copy after the destination's directory is held and before anything is
    /// created in it.
    pub(super) fn reached(path: &Path) {
        let due = ARRANGED.with(|arranged| {
            let mut arranged = arranged.borrow_mut();
            if arranged.as_ref().is_some_and(|(at, _)| at == path) {
                arranged.take()
            } else {
                None
            }
        });
        if let Some((_, action)) = due {
            action();
        }
    }
}

#[cfg(test)]
mod tests {
    //! A selective restore that meets a destination changed after it was walked (#320,
    //! ADR-1401).
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::panic,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
    use std::path::Path;

    use ono_core::ErrorCode;

    use super::{FileStore as _, SystemFiles, rendezvous};

    /// A directory's own mode, and every entry's name, mode and bytes.
    fn state_of(directory: &Path) -> Vec<(String, u32, Vec<u8>)> {
        let mode = |path: &Path| {
            std::fs::symlink_metadata(path)
                .expect("the path can be stated")
                .mode()
                & 0o7777
        };
        let mut names: Vec<_> = std::fs::read_dir(directory)
            .expect("the directory can be listed")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        names.sort();
        let mut state = vec![(".".to_owned(), mode(directory), Vec::new())];
        for name in names {
            let path = directory.join(&name);
            let bytes = if path.is_symlink() || path.is_dir() {
                Vec::new()
            } else {
                std::fs::read(&path).expect("the file can be read")
            };
            state.push((name.to_string_lossy().into_owned(), mode(&path), bytes));
        }
        state
    }

    #[test]
    fn should_refuse_and_change_nothing_outside_the_tree_when_a_directory_on_the_way_becomes_a_symlink_mid_restore()
     {
        let scratch = ono_testkit::scratch();
        let snapshot = scratch.write("snapshot/etc/nginx.conf", "worker_processes 4;\n");
        let live = scratch.write("live/etc/nginx.conf", "worker_processes 8;\n");
        let outside = scratch.path().join("outside");
        let sentinel = scratch.write("outside/nginx.conf", "outside the restored tree\n");
        std::fs::set_permissions(&sentinel, std::fs::Permissions::from_mode(0o640))
            .expect("the mode can be set");
        let before = state_of(&outside);
        let directory = scratch.path().join("live/etc");
        let aside = scratch.path().join("live/etc.moved");
        let link_target = outside.clone();
        rendezvous::arrange(&live, move || {
            std::fs::rename(&directory, &aside).expect("the directory can be moved aside");
            symlink(&link_target, &directory).expect("a symlink can take its place");
        });

        let error = SystemFiles
            .copy(&snapshot, &live)
            .expect_err("§43.5: a directory that is not the one walked through is not written");

        assert_eq!(
            error.code(),
            ErrorCode::ProviderInconclusive,
            "the refusal is structured, and names the path: {error:?}"
        );
        assert_eq!(
            state_of(&outside),
            before,
            "§43.5: nothing outside the restored tree changes — no entry created or removed, no \
             content rewritten, no mode changed"
        );
        assert_eq!(
            state_of(&scratch.path().join("live/etc.moved"))
                .into_iter()
                .map(|(name, _, bytes)| (name, bytes))
                .collect::<Vec<_>>(),
            vec![
                (".".to_owned(), Vec::new()),
                ("nginx.conf".to_owned(), b"worker_processes 8;\n".to_vec()),
            ],
            "§15.4: the live file is untouched and no temporary is left where the copy was written"
        );
    }
}
