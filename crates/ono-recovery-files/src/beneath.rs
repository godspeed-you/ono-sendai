//! Reaching an object inside a protected tree without resolving its path again (spec v0.6 §43.5,
//! ADR-1400).
//!
//! A path is a question the kernel answers afresh every time it is used. A provider that states a
//! path with `lstat` and then writes, reads, renames or removes by that same path has asked the
//! question twice, and somebody who can write a directory inside the tree can change the answer in
//! between: a checked directory becomes a symlink, and the second answer is a directory outside
//! the tree. §43.5 calls protecting one object and then mutating a replaced symlink target
//! unacceptable, and a second resolution is exactly how that happens.
//!
//! So every walk here starts from a directory this process holds open — the directory that holds
//! the archive root — and opens one name at a time relative to the descriptor before it, each with
//! `O_NOFOLLOW`. A symlink where a directory is expected stops the walk with `ELOOP`, something that
//! is no longer a directory with `ENOTDIR`, and neither is ever resolved. What the walk returns is
//! the open directory that holds the object and the object's name in it, and everything a caller
//! does next is relative to that descriptor: `openat`, `mkdirat`, `symlinkat`, `renameat`,
//! `unlinkat`, and `fchmod` / `fchown` / `fsetxattr` on a descriptor of the object itself. Whoever
//! renames a directory away while it is held moves the held directory with it; nothing they put in
//! its place is reached.
//!
//! The interior directories are opened with `O_PATH`, which needs search permission and nothing
//! more, so a walk reaches exactly what a path lookup would have reached. A directory is opened for
//! reading only where it is listed or its metadata is set.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::os::fd::{AsFd as _, AsRawFd as _, BorrowedFd};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};

use rustix::fs::{AtFlags, Mode, OFlags};
use rustix::io::Errno;

/// How a walk passes through a directory it does not read: search permission, no symlink.
const SEARCH: OFlags = OFlags::PATH
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// How a directory is opened to be listed or to have its metadata set.
const LIST: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// How an object is opened to be stated without being opened at all: a symlink is the symlink, a
/// FIFO does not block and a device's driver is not called.
const HANDLE: OFlags = OFlags::PATH.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

/// How a regular file is opened to be read. `O_NONBLOCK` keeps an object swapped for a FIFO from
/// holding the walk, and the identity check after the open refuses it.
const READ: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOCTTY)
    .union(OFlags::CLOEXEC);

/// Why a walk stopped, with the path it stopped at.
#[derive(Debug)]
pub(crate) enum Failure {
    /// A component is not there.
    Missing {
        path: PathBuf,
        error: std::io::Error,
    },
    /// A component is a symlink or not a directory, or what opened is not the object that was
    /// stated: the tree is no longer what was checked.
    Replaced { path: PathBuf },
    /// A component could not be opened for another reason, permission among them.
    Unreadable {
        path: PathBuf,
        error: std::io::Error,
    },
    /// The relative path names a parent directory, the root or `.`, which no archive entry does.
    Malformed { path: PathBuf },
}

/// Whether the directory that holds the archive root is resolved as named or has its own last
/// component left unfollowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// Resolved as named, as `lstat` on the root resolved it. Capture: the root's parent is where
    /// the operator pointed, and what the walk guarantees starts at the root (ADR-1400).
    AsNamed,
    /// Its last component is not followed, so the descriptor is the directory an `lstat` of the
    /// path describes, and the identity recorded when the object was protected can be compared
    /// with it. Restore.
    Unfollowed,
}

/// The directory that holds the archive root, held open, and the root's name in it.
#[derive(Debug)]
pub(crate) struct Tree {
    holder: File,
    holder_path: PathBuf,
    name: OsString,
}

impl Tree {
    /// Opens the directory that holds `root`.
    pub(crate) fn open(root: &Path, holder: Holder) -> Result<Self, Failure> {
        let holder_path = root.parent().unwrap_or(Path::new("/")).to_path_buf();
        let Some(name) = root.file_name() else {
            return Err(Failure::Malformed {
                path: root.to_path_buf(),
            });
        };
        let flags = match holder {
            Holder::AsNamed => OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Holder::Unfollowed => SEARCH,
        };
        let opened = open(
            rustix::fs::CWD,
            holder_path.as_os_str(),
            flags,
            &holder_path,
        )?;
        Ok(Self {
            holder: opened,
            holder_path,
            name: name.to_os_string(),
        })
    }

    /// The held directory that holds the archive root.
    pub(crate) const fn holder(&self) -> &File {
        &self.holder
    }

    /// Walks to the object `relative` names under the root (empty: the root itself), holding the
    /// directory it is in.
    pub(crate) fn reach(&self, relative: &Path) -> Result<Reached, Failure> {
        let mut names = vec![self.name.as_os_str()];
        for component in relative.components() {
            match component {
                Component::Normal(name) => names.push(name),
                _ => {
                    return Err(Failure::Malformed {
                        path: relative.to_path_buf(),
                    });
                }
            }
        }
        let mut path = self.holder_path.clone();
        let mut directory = self
            .holder
            .try_clone()
            .map_err(|error| Failure::Unreadable {
                path: path.clone(),
                error,
            })?;
        let Some((last, interior)) = names.split_last() else {
            return Err(Failure::Malformed { path });
        };
        for name in interior {
            path.push(name);
            directory = open(directory.as_fd(), name, SEARCH, &path)?;
        }
        path.push(last);
        Ok(Reached {
            directory,
            name: last.to_os_string(),
            path,
        })
    }

    /// Whether walking to `relative` again still arrives in the directory `reached` holds.
    ///
    /// A held directory cannot be swapped, but it can be renamed away and something else put under
    /// its name. Writing into the held one changes nothing outside the tree; moving the result into
    /// place there would still not be the restore that was asked for, so a caller asks this last.
    pub(crate) fn still_reaches(&self, relative: &Path, reached: &Reached) -> bool {
        let Ok(again) = self.reach(relative) else {
            return false;
        };
        match (again.directory.metadata(), reached.directory.metadata()) {
            (Ok(now), Ok(held)) => now.dev() == held.dev() && now.ino() == held.ino(),
            _ => false,
        }
    }
}

/// An object reached by a walk: the open directory that holds it, and its name there.
#[derive(Debug)]
pub(crate) struct Reached {
    directory: File,
    name: OsString,
    path: PathBuf,
}

impl Reached {
    /// The object's name in the held directory.
    pub(crate) fn name(&self) -> &OsStr {
        &self.name
    }

    /// A descriptor of the object itself, opened without following it or opening it.
    pub(crate) fn handle(&self) -> Result<File, Failure> {
        open(self.directory.as_fd(), &self.name, HANDLE, &self.path)
    }

    /// What is at the name now, or `None` when nothing is.
    pub(crate) fn stated(&self) -> Result<Option<Metadata>, Failure> {
        match self.handle() {
            Ok(handle) => handle
                .metadata()
                .map(Some)
                .map_err(|error| Failure::Unreadable {
                    path: self.path.clone(),
                    error,
                }),
            Err(Failure::Missing { .. }) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// Opens the object to read it — a directory to list, a regular file for its bytes — and
    /// refuses when what opened is not the object `stated` describes: device, inode and file type
    /// (§43.5). A name that is gone by now is the same refusal: what was stated is not there.
    pub(crate) fn open_as(&self, stated: &Metadata) -> Result<File, Failure> {
        let flags = if stated.is_dir() { LIST } else { READ };
        let file =
            open(self.directory.as_fd(), &self.name, flags, &self.path).map_err(|failure| {
                match failure {
                    Failure::Missing { path, .. } => Failure::Replaced { path },
                    other => other,
                }
            })?;
        let opened = file.metadata().map_err(|error| Failure::Unreadable {
            path: self.path.clone(),
            error,
        })?;
        if same_object(stated, &opened) {
            Ok(file)
        } else {
            Err(Failure::Replaced {
                path: self.path.clone(),
            })
        }
    }

    /// Whether the name in the held directory still names the object `stated` describes: device,
    /// inode and file type, stated without following it (§43.5).
    pub(crate) fn still_names(&self, stated: &Metadata) -> bool {
        self.handle()
            .and_then(|handle| {
                handle.metadata().map_err(|error| Failure::Unreadable {
                    path: self.path.clone(),
                    error,
                })
            })
            .is_ok_and(|now| same_object(stated, &now))
    }

    /// Opens the object as a directory, refusing a symlink or anything else in its place.
    pub(crate) fn open_directory(&self) -> Result<File, Failure> {
        open(self.directory.as_fd(), &self.name, LIST, &self.path)
    }

    /// Creates `name` beside the object as a new regular file only this user can read, refusing
    /// anything already there — a planted symlink included.
    pub(crate) fn create_beside(&self, name: &OsStr) -> std::io::Result<File> {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        rustix::fs::openat(&self.directory, name, flags, Mode::RUSR | Mode::WUSR)
            .map(File::from)
            .map_err(std::io::Error::from)
    }

    /// Creates the object as a directory only this user can enter, until its mode is restored.
    pub(crate) fn make_directory(&self) -> std::io::Result<()> {
        rustix::fs::mkdirat(&self.directory, &self.name, Mode::RWXU).map_err(std::io::Error::from)
    }

    /// Removes `name` beside the object, if it is anything but a directory.
    pub(crate) fn unlink_beside(&self, name: &OsStr) -> std::io::Result<()> {
        rustix::fs::unlinkat(&self.directory, name, AtFlags::empty()).map_err(std::io::Error::from)
    }

    /// Renames `name` beside the object over the object, inside the one held directory.
    pub(crate) fn rename_over(&self, name: &OsStr) -> std::io::Result<()> {
        rustix::fs::renameat(&self.directory, name, &self.directory, &self.name)
            .map_err(std::io::Error::from)
    }

    /// Flushes the held directory, so a rename in it is durable (§15.4).
    pub(crate) fn sync_directory(&self) {
        if let Ok(directory) = rustix::fs::openat(
            &self.directory,
            ".",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            let _ = File::from(directory).sync_all();
        }
    }

    /// Makes a directory beside the object that only this process's user may enter, holds it
    /// open, and refuses it unless what opened is a directory this user owns that nobody else may
    /// search or write: the one it just made (ADR-1400).
    pub(crate) fn private_beside(&self) -> std::io::Result<Private> {
        let user = rustix::process::geteuid().as_raw();
        for _ in 0..8 {
            let name = private_name();
            match rustix::fs::mkdirat(&self.directory, &name, Mode::RWXU) {
                Ok(()) => {}
                Err(Errno::EXIST) => continue,
                Err(error) => return Err(error.into()),
            }
            let directory = rustix::fs::openat(&self.directory, &name, LIST, Mode::empty())
                .map(File::from)
                .map_err(std::io::Error::from)?;
            let metadata = directory.metadata()?;
            // The set-group-ID bit a parent hands down grants nothing; every access bit does.
            if !metadata.is_dir() || metadata.uid() != user || metadata.mode() & 0o077 != 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "the directory made to prepare the replacement in was replaced before it \
                     was opened",
                ));
            }
            return Ok(Private { directory, name });
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "no unused name for a private directory was found",
        ))
    }

    /// Renames `name` out of `private` over the object, into the held directory.
    pub(crate) fn rename_from(&self, private: &Private, name: &OsStr) -> std::io::Result<()> {
        rustix::fs::renameat(&private.directory, name, &self.directory, &self.name)
            .map_err(std::io::Error::from)
    }

    /// Removes `private`, and `name` inside it when it is still there. The directory is removed
    /// from the held one only while its name there is still the directory this process holds;
    /// one that is gone, or that somebody put in its place, is left alone.
    pub(crate) fn remove_private(&self, private: &Private, name: &OsStr) {
        let _ = rustix::fs::unlinkat(&private.directory, name, AtFlags::empty());
        let named =
            open(self.directory.as_fd(), &private.name, HANDLE, &self.path).and_then(|handle| {
                handle.metadata().map_err(|error| Failure::Unreadable {
                    path: self.path.clone(),
                    error,
                })
            });
        let (Ok(held), Ok(named)) = (private.directory.metadata(), named) else {
            return;
        };
        if same_object(&held, &named) {
            let _ = rustix::fs::unlinkat(&self.directory, &private.name, AtFlags::REMOVEDIR);
        }
    }

    /// The path through which `name` in the held directory is reached without resolving the
    /// directory's own path again: the kernel's link to the descriptor, then one name, whose last
    /// component the `l*xattr` calls do not follow. It exists for the extended attributes of a
    /// symlink, which no descriptor of the symlink can carry (ADR-1400).
    pub(crate) fn through_descriptor(&self, name: &OsStr) -> PathBuf {
        let mut path = PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd()));
        path.push(name);
        path
    }
}

/// A directory this process made beside an object to prepare its replacement in, held open.
///
/// A symlink has no descriptor of its own, so its owner and its extended attributes can only be
/// set through its name. Beside the object, that name is one anybody who may write the directory
/// can replace, and what the restore set would land on whatever the name answers by then
/// (ADR-1400). Inside a directory only its owner may write, nobody else can add, replace or remove
/// a name, so everything done to the link by name is done there.
#[derive(Debug)]
pub(crate) struct Private {
    directory: File,
    name: OsString,
}

impl Private {
    /// Creates `name` in the private directory as a symlink to `target`.
    pub(crate) fn symlink(&self, target: &Path, name: &OsStr) -> std::io::Result<()> {
        rustix::fs::symlinkat(target, &self.directory, name).map_err(std::io::Error::from)
    }

    /// Gives `name` in the private directory an owner and group, without following it.
    pub(crate) fn chown(&self, name: &OsStr, uid: u32, gid: u32) -> std::io::Result<()> {
        rustix::fs::chownat(
            &self.directory,
            name,
            Some(rustix::fs::Uid::from_raw(uid)),
            Some(rustix::fs::Gid::from_raw(gid)),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(std::io::Error::from)
    }

    /// The path through which `name` in the private directory is reached without resolving the
    /// directory's own path: the kernel's link to the descriptor, then one name, whose last
    /// component the `l*xattr` calls do not follow.
    pub(crate) fn through_descriptor(&self, name: &OsStr) -> PathBuf {
        let mut path = PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd()));
        path.push(name);
        path
    }
}

/// The name of a private directory: the provider's own prefix, which an exact-tree restore never
/// counts as an extra, and a part nobody can predict, so nobody can occupy it first.
fn private_name() -> OsString {
    use std::hash::{BuildHasher as _, Hasher as _};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        hasher.write_u128(now.as_nanos());
    }
    OsString::from(format!(".ono-recovery.{:016x}.private", hasher.finish()))
}

/// The names in an open directory, without `.` and `..`, sorted so two walks agree.
pub(crate) fn names_in(directory: &File) -> std::io::Result<Vec<OsString>> {
    let listing = rustix::fs::openat(
        directory,
        ".",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let mut names = Vec::new();
    for entry in rustix::fs::Dir::new(listing)? {
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        names.push(OsStr::from_bytes(bytes).to_os_string());
    }
    names.sort();
    Ok(names)
}

/// Removes `name` from the open `directory`, a whole directory tree included, never following a
/// symlink: a symlink is removed as the link it is.
pub(crate) fn remove(directory: &File, name: &OsStr) -> std::io::Result<()> {
    match rustix::fs::unlinkat(directory, name, AtFlags::empty()) {
        Ok(()) => Ok(()),
        Err(Errno::ISDIR) => {
            let inner = rustix::fs::openat(directory, name, LIST, Mode::empty()).map(File::from)?;
            for child in names_in(&inner)? {
                remove(&inner, &child)?;
            }
            rustix::fs::unlinkat(directory, name, AtFlags::REMOVEDIR)?;
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

/// What a symlink, open as a handle, points at.
pub(crate) fn link_target(handle: &File) -> std::io::Result<PathBuf> {
    let target = rustix::fs::readlinkat(handle, "", Vec::new())?;
    Ok(PathBuf::from(OsString::from_vec(target.into_bytes())))
}

/// Whether two statements describe one object: device, inode and file type (§43.5).
fn same_object(stated: &Metadata, opened: &Metadata) -> bool {
    stated.dev() == opened.dev()
        && stated.ino() == opened.ino()
        && stated.file_type() == opened.file_type()
}

fn open(
    directory: BorrowedFd<'_>,
    name: &OsStr,
    flags: OFlags,
    path: &Path,
) -> Result<File, Failure> {
    rustix::fs::openat(directory, name, flags, Mode::empty())
        .map(File::from)
        .map_err(|errno| match errno {
            Errno::LOOP | Errno::NOTDIR => Failure::Replaced {
                path: path.to_path_buf(),
            },
            Errno::NOENT => Failure::Missing {
                path: path.to_path_buf(),
                error: errno.into(),
            },
            _ => Failure::Unreadable {
                path: path.to_path_buf(),
                error: errno.into(),
            },
        })
}
