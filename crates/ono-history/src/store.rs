//! Reading, recording and persisting history.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::entry::{HistoryEntry, Outcome};
use crate::id::IdSource;
use crate::policy::Policy;

/// Why history could not be read or written.
///
/// History failing must never take the shell down with it — the caller reports the problem and
/// carries on with an in-memory history — but it must never fail silently either, because a user
/// who thinks their history is being kept and finds it empty next week has lost real work.
#[derive(Debug)]
pub struct HistoryError {
    path: PathBuf,
    action: &'static str,
    cause: std::io::Error,
}

impl HistoryError {
    /// The file that could not be used.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The kind of I/O failure behind it, so a caller can report it with the matching code.
    #[must_use]
    pub fn kind(&self) -> std::io::ErrorKind {
        self.cause.kind()
    }
}

impl fmt::Display for HistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot {} history at {}: {}",
            self.action,
            self.path.display(),
            self.cause
        )
    }
}

impl std::error::Error for HistoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

/// What the shell remembers, and the file it remembers it in.
#[derive(Debug)]
pub struct History {
    path: PathBuf,
    policy: Policy,
    entries: Vec<HistoryEntry>,
    ids: IdSource,
    /// How many entries the file already holds, so an ordinary flush appends one line.
    persisted: usize,
    /// How many lines the file holds: up to a tenth more than the limit before it is compacted.
    on_disk: usize,
    /// Set when the file holds more than the limit and its margin, forcing a rewrite.
    stale: bool,
    /// How many lines of the file could not be read when it was opened (v0.7 §42.3).
    unreadable: usize,
}

impl History {
    /// Opens the history at `path`, creating its directory if the shell has never run before.
    ///
    /// Lines that cannot be parsed are skipped: a torn write costs one entry, not the file.
    ///
    /// # Errors
    ///
    /// Returns a [`HistoryError`] when the path exists but cannot be used as a history file —
    /// it is a directory, or its directory cannot be created or read.
    pub fn open(path: &Path, policy: Policy) -> Result<Self, HistoryError> {
        let fail = |action: &'static str, cause: std::io::Error| HistoryError {
            path: path.to_path_buf(),
            action,
            cause,
        };

        if path.is_dir() {
            return Err(fail(
                "use",
                std::io::Error::new(
                    std::io::ErrorKind::IsADirectory,
                    "the history path is a directory",
                ),
            ));
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            private_directory(parent).map_err(|cause| fail("create the directory for", cause))?;
        }

        let mut entries = Vec::new();
        let mut unreadable = 0;
        let mut on_disk = 0;
        match File::open(path) {
            Ok(file) => {
                // Split on newlines as bytes: a line that is not UTF-8 costs that line and is
                // counted, rather than ending the read and hiding every entry after it (v0.7
                // §42.3; T-REV S12).
                for line in BufReader::new(file).split(b'\n') {
                    let line = line.map_err(|cause| fail("read", cause))?;
                    let Ok(line) = std::str::from_utf8(&line) else {
                        unreadable += 1;
                        continue;
                    };
                    if line.trim().is_empty() {
                        continue;
                    }
                    on_disk += 1;
                    match serde_json::from_str::<HistoryEntry>(line) {
                        Ok(entry) => entries.push(entry),
                        Err(_) => unreadable += 1,
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(fail("read", error)),
        }

        let limit = policy.entry_limit();
        if entries.len() > limit {
            entries.drain(..entries.len() - limit);
        }
        let stale = on_disk > limit + margin(limit);

        Ok(Self {
            path: path.to_path_buf(),
            policy,
            persisted: entries.len(),
            on_disk,
            entries,
            ids: IdSource::new(),
            stale,
            unreadable,
        })
    }

    /// Records `command`, applying the policy: hidden commands are not stored at all, secrets are
    /// replaced before the text is kept, and a collapsed repeat is not stored twice.
    ///
    /// Returns the entry's identity, or `None` when the policy declined to record it.
    pub fn record(&mut self, command: &str, cwd: &Path, outcome: Outcome) -> Option<String> {
        if !self.policy.should_record(command) {
            return None;
        }
        let text = self.policy.redact(command);
        // Every other field passes the same policy, and loses whatever the command text lost
        // (v0.7 §32.5, ADR-1207) — the working directory too, which `cd api_token=…` names.
        let secrets = self.policy.secrets_in(command);
        let outcome = outcome.redacted(&self.policy, &secrets);
        let shown = cwd.to_string_lossy();
        let redacted = self.policy.redact_with(&shown, &secrets);
        let cwd = if redacted == shown {
            cwd.to_path_buf()
        } else {
            std::path::PathBuf::from(redacted)
        };
        let previous = self.entries.last().map(HistoryEntry::command_text);
        if self.policy.collapses(previous, &text) {
            return None;
        }

        let id = self.ids.next_id();
        self.entries.push(HistoryEntry::new(
            id.clone(),
            self.ids.session().to_owned(),
            text,
            cwd,
            Some(outcome),
        ));
        self.trim();
        Some(id)
    }

    /// Records an entry `package` wrote, attributed to it (spec §31.12 `history.append`,
    /// ADR-1015). The caller is the host, which knows which package is asking; the text is
    /// redacted by the policy exactly as the operator's own is (spec §17.5). Nothing collapses
    /// and nothing is hidden: a package's entry is kept or refused, never quietly dropped.
    ///
    /// Returns the entry's identity.
    pub fn record_for(
        &mut self,
        package: &str,
        text: &str,
        status: Option<ono_core::ExitStatus>,
        duration: Option<std::time::Duration>,
    ) -> String {
        let id = self.ids.next_id();
        self.entries.push(HistoryEntry::attributed(
            id.clone(),
            self.ids.session().to_owned(),
            package,
            self.policy.redact(text),
            status,
            duration,
        ));
        self.trim();
        id
    }

    /// Drops the oldest entries beyond the policy's limit from memory. The file keeps them until
    /// it is a tenth over the limit, when a flush compacts it (FINAL-PUX S2).
    fn trim(&mut self) {
        let limit = self.policy.entry_limit();
        if self.entries.len() > limit {
            let excess = self.entries.len() - limit;
            self.entries.drain(..excess);
            self.persisted = self.persisted.saturating_sub(excess);
        }
    }

    /// Writes everything not yet on disk.
    ///
    /// An ordinary flush appends the new lines, in one buffered write. Once the file would hold
    /// more than the limit and a tenth of it, the flush rewrites it to the limit through a
    /// temporary and a rename, so a reader never sees a half-written history — once per tenth of
    /// the limit, not on every command of a full history (FINAL-PUX S2).
    ///
    /// # Errors
    ///
    /// Returns a [`HistoryError`] if the file cannot be written.
    pub fn flush(&mut self) -> Result<(), HistoryError> {
        let fail = |action: &'static str, cause: std::io::Error| HistoryError {
            path: self.path.clone(),
            action,
            cause,
        };

        let pending = self.entries.len().saturating_sub(self.persisted);
        let limit = self.policy.entry_limit();
        if self.stale || self.on_disk + pending > limit + margin(limit) {
            let temporary = self.path.with_extension("jsonl.new");
            let file = private_file(&temporary).map_err(|cause| fail("write", cause))?;
            let mut writer = std::io::BufWriter::new(file);
            // A rewrite is where the file migrates forward (ADR-1194): every line is written in
            // the current format, or in its own where a later build wrote it.
            for entry in &self.entries {
                write_entry(&mut writer, &entry.migrated())
                    .map_err(|cause| fail("write", cause))?;
            }
            let file = writer
                .into_inner()
                .map_err(|error| fail("write", error.into_error()))?;
            file.sync_all().map_err(|cause| fail("write", cause))?;
            drop(file);
            std::fs::rename(&temporary, &self.path).map_err(|cause| fail("replace", cause))?;
            self.persisted = self.entries.len();
            self.on_disk = self.entries.len();
            self.stale = false;
            return Ok(());
        }

        if pending == 0 {
            return Ok(());
        }
        let file = private_options()
            .append(true)
            .open(&self.path)
            .map_err(|cause| fail("append to", cause))?;
        let mut writer = std::io::BufWriter::new(file);
        for entry in &self.entries[self.persisted..] {
            write_entry(&mut writer, entry).map_err(|cause| fail("append to", cause))?;
        }
        writer.flush().map_err(|cause| fail("append to", cause))?;
        self.persisted = self.entries.len();
        self.on_disk += pending;
        Ok(())
    }

    /// Everything remembered, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// How many lines of the file could not be read and were skipped when it was opened.
    ///
    /// A torn write costs one entry, not the history — and the shell says so rather than losing
    /// it silently (v0.7 §42.3, §45.6, ADR-1195).
    #[must_use]
    pub const fn unreadable(&self) -> usize {
        self.unreadable
    }

    /// The session this history records for: the one whose result references its new entries
    /// name (`HistoryEntry::result_ref_in`).
    #[must_use]
    pub fn session(&self) -> &str {
        self.ids.session()
    }

    /// The policy in force.
    #[must_use]
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
}

/// Options that create a file only its owner can read.
///
/// A shell's history is a record of what someone did on the machine, and a person's habits are
/// often more revealing than any single command. Created at the ambient umask it lands as 0644,
/// readable by every account on a shared host — and the redaction of spec §17.5 only ever covers
/// the secrets somebody thought to name a pattern for.
///
/// The mode is set at creation rather than afterwards, so there is no window in which the file
/// exists and is readable.
fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// Creates or truncates a file that only its owner can read.
fn private_file(path: &Path) -> std::io::Result<File> {
    private_options().truncate(true).open(path)
}

/// Creates a directory only its owner can enter.
fn private_directory(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(path)
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(path)
}

/// How far past its limit the file may grow before it is compacted: a tenth of the limit.
const fn margin(limit: usize) -> usize {
    limit / 10
}

fn write_entry(file: &mut impl Write, entry: &HistoryEntry) -> std::io::Result<()> {
    let line = serde_json::to_string(entry)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    file.write_all(line.as_bytes())?;
    file.write_all(b"\n")
}
