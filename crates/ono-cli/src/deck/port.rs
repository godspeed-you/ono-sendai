//! Where a command's output goes while the Deck owns the terminal (v0.8 §14.5, §16, §18.6, §28;
//! ADR-1455).
//!
//! Three things, all undone by [`Port::close`]:
//!
//! - **the capture**: descriptors 1 and 2 of the shell point at pipes a thread each reads, so no
//!   byte a native command writes to its standard streams can reach the screen; what arrives is
//!   handed to the host as text, which it sanitises before it draws it;
//! - **the terminal descriptor**: a duplicate of the original standard output the host writes the
//!   screen to, and the lease writes its mode switches to;
//! - **the handover hook**: before the shell gives the terminal to a job, the host steps aside and
//!   the original descriptors come back, so the job inherits the real terminal; after the shell
//!   takes it back, the capture and the screen return (§16.3).

use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};

use super::message::{Stream, ToHost};

/// The captured standard streams and the descriptors they replaced.
pub struct Port {
    saved_out: OwnedFd,
    saved_err: OwnedFd,
    capture_out: OwnedFd,
    capture_err: OwnedFd,
    readers: Vec<std::thread::JoinHandle<()>>,
    captured: Arc<Mutex<bool>>,
    /// Whether a job was handed the terminal since [`Port::take_handed`] last answered.
    handed: std::sync::atomic::AtomicBool,
}

impl Port {
    /// Opens the capture: the terminal descriptor is returned for the host, and from now on the
    /// shell's standard output and error are pipes whose bytes reach `host`.
    ///
    /// # Errors
    ///
    /// Fails when a descriptor cannot be duplicated or a pipe cannot be made; nothing is captured
    /// then.
    pub fn open(host: &Sender<ToHost>) -> std::io::Result<(Self, File)> {
        let stdout = std::io::stdout();
        let stderr = std::io::stderr();
        // Every descriptor the Deck keeps for itself is close-on-exec: a program it starts gets
        // its standard streams and nothing else — not a capture pipe it could drain or hold open,
        // not the saved terminal (§17.4, §32.6).
        if let Ok(mut after) = AFTER_CLOSE.lock() {
            *after = None;
        }
        let saved_out = stdout.as_fd().try_clone_to_owned()?;
        let saved_err = stderr.as_fd().try_clone_to_owned()?;
        let terminal = File::from(stdout.as_fd().try_clone_to_owned()?);
        let (read_out, capture_out) = private_pipe()?;
        let (read_err, capture_err) = private_pipe()?;
        let readers = vec![
            reader(read_out, Stream::Out, host.clone()),
            reader(read_err, Stream::Err, host.clone()),
        ];
        let port = Self {
            saved_out,
            saved_err,
            capture_out,
            capture_err,
            readers,
            captured: Arc::new(Mutex::new(false)),
            handed: std::sync::atomic::AtomicBool::new(false),
        };
        port.capture();
        Ok((port, terminal))
    }

    /// Whether a job had the terminal since this was last asked, and forgets it.
    pub fn take_handed(&self) -> bool {
        self.handed.swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// Points descriptors 1 and 2 at the pipes.
    pub fn capture(&self) {
        remember_saved(&self.saved_out, &self.saved_err);
        let Ok(mut captured) = self.captured.lock() else {
            return;
        };
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let _ = nix::unistd::dup2_stdout(self.capture_out.as_fd());
        let _ = nix::unistd::dup2_stderr(self.capture_err.as_fd());
        *captured = true;
    }

    /// Points descriptors 1 and 2 at what they were: the terminal, for a job handed it.
    pub fn release(&self) {
        let Ok(mut captured) = self.captured.lock() else {
            return;
        };
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let _ = nix::unistd::dup2_stdout(self.saved_out.as_fd());
        let _ = nix::unistd::dup2_stderr(self.saved_err.as_fd());
        *captured = false;
    }

    /// Gives the descriptors back for good. The readers end at end of file, once nobody holds a
    /// write end any more — a background job started in the Deck may hold one for as long as it
    /// runs, so they are not waited for.
    pub fn close(self) {
        if let Ok(mut saved) = SAVED.lock() {
            *saved = None;
        }
        if let (Ok(out), Ok(err), Ok(mut after)) = (
            self.saved_out.try_clone(),
            self.saved_err.try_clone(),
            AFTER_CLOSE.lock(),
        ) {
            *after = Some((File::from(out), File::from(err)));
        }
        self.release();
        let Self {
            capture_out,
            capture_err,
            readers,
            ..
        } = self;
        drop(capture_out);
        drop(capture_err);
        drop(readers);
    }
}

/// A pipe whose two ends close on exec.
fn private_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC).map_err(std::io::Error::from)
}

/// Duplicates of the saved terminal descriptors, for the panic path: it takes them with
/// `try_lock` and never waits.
static SAVED: Mutex<Option<(OwnedFd, OwnedFd)>> = Mutex::new(None);

fn remember_saved(out: &OwnedFd, err: &OwnedFd) {
    if let (Ok(out), Ok(err), Ok(mut saved)) = (out.try_clone(), err.try_clone(), SAVED.try_lock())
        && saved.is_none()
    {
        *saved = Some((out, err));
    }
}

/// Points descriptors 1 and 2 back at the terminal from a panicking main thread, without the
/// port's lock, so the panic's message reaches the person rather than the capture (§33.2).
pub fn give_back_on_panic() {
    if let Ok(saved) = SAVED.try_lock()
        && let Some((out, err)) = saved.as_ref()
    {
        let _ = nix::unistd::dup2_stdout(out.as_fd());
        let _ = nix::unistd::dup2_stderr(err.as_fd());
    }
}

/// How much captured text waits for the host at most, per stream. A writer faster than the host
/// draws loses what does not fit, and the host says how much (§31.1, §32.1); nothing it writes
/// ever blocks on the Deck.
const WAITING_BYTES: usize = 256 * 1024;

/// What one stream's reader has read and the host has not taken yet.
#[derive(Debug, Default)]
pub struct Waiting {
    state: Mutex<(String, u64)>,
    /// Whether a message telling the host is on its way.
    told: std::sync::atomic::AtomicBool,
}

impl Waiting {
    /// The text read since the last call, and how many bytes did not fit and were dropped.
    pub fn take(&self) -> (String, u64) {
        self.told.store(false, std::sync::atomic::Ordering::SeqCst);
        self.state
            .lock()
            .map(|mut state| std::mem::take(&mut *state))
            .unwrap_or_default()
    }

    fn put(&self, text: &str) {
        if let Ok(mut state) = self.state.lock() {
            let room = WAITING_BYTES.saturating_sub(state.0.len());
            if text.len() <= room {
                state.0.push_str(text);
            } else {
                let mut cut = room;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                state.0.push_str(&text[..cut]);
                state.1 += u64::try_from(text.len() - cut).unwrap_or(u64::MAX);
            }
        }
    }
}

/// Where a capture's text goes once the Deck is closed: the terminal, as a background job's output
/// goes at the prompt. A job started in the Deck keeps its capture pipe as its standard stream and
/// may write long after the Deck is left (§5.4, §17).
static AFTER_CLOSE: Mutex<Option<(File, File)>> = Mutex::new(None);

/// A thread that forwards what arrives on `pipe` to the host, a chunk at a time.
fn reader(pipe: OwnedFd, stream: Stream, host: Sender<ToHost>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("deck-capture".to_owned())
        .spawn(move || {
            let mut file = File::from(pipe);
            let mut buffer = [0u8; 8192];
            let waiting = Arc::new(Waiting::default());
            // The bytes of a character a read cut in two, kept for the next read.
            let mut carry: Vec<u8> = Vec::new();
            loop {
                match file.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        carry.extend_from_slice(&buffer[..read]);
                        let text = decoded(&mut carry);
                        if let Ok(after) = AFTER_CLOSE.lock()
                            && let Some((out, err)) = after.as_ref()
                        {
                            let mut terminal = if matches!(stream, Stream::Out) {
                                out
                            } else {
                                err
                            };
                            let _ = std::io::Write::write_all(&mut terminal, text.as_bytes());
                            continue;
                        }
                        waiting.put(&text);
                        // One message at a time tells the host there is text; it takes all of
                        // it, so a flood is one message, not one per read.
                        if !waiting.told.swap(true, std::sync::atomic::Ordering::SeqCst) {
                            let _ = host.send(ToHost::Output {
                                stream,
                                waiting: Arc::clone(&waiting),
                            });
                        }
                    }
                }
            }
        })
        .unwrap_or_else(|_| std::thread::spawn(|| {}))
}

/// The text `bytes` hold, leaving in them the start of a character the next read completes.
fn decoded(bytes: &mut Vec<u8>) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            let text = text.to_owned();
            bytes.clear();
            text
        }
        Err(error) if error.error_len().is_none() => {
            let complete = error.valid_up_to();
            let text = String::from_utf8_lossy(&bytes[..complete]).into_owned();
            bytes.drain(..complete);
            text
        }
        Err(_) => {
            let text = String::from_utf8_lossy(bytes).into_owned();
            bytes.clear();
            text
        }
    }
}

/// The handover hook the Deck registers with job control: the host steps aside before a job gets
/// the terminal and comes back after the shell takes it back.
pub struct Handover {
    host: Sender<ToHost>,
    port: Arc<Port>,
}

impl Handover {
    /// The hook for `port`, telling `host`.
    pub fn new(host: Sender<ToHost>, port: Arc<Port>) -> Self {
        Self { host, port }
    }

    fn ask(&self, message: impl FnOnce(SyncSender<()>) -> ToHost) {
        let (done, wait) = sync_channel(1);
        if self.host.send(message(done)).is_ok() {
            // The host answers once it has stopped writing (§34.5); a host that died answers by
            // dropping the sender.
            let _ = wait.recv();
        }
    }
}

impl ono_process::Handover for Handover {
    fn before(&self) {
        self.port
            .handed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // The real terminal first, so the host can ask it where its cursor stands.
        self.port.release();
        self.ask(ToHost::HandOff);
    }

    fn after(&self, stopped: bool) {
        self.ask(|done| ToHost::TakeBack(done, stopped));
        self.port.capture();
    }
}

#[cfg(test)]
mod testing {
    use super::*;

    impl Port {
        /// A capture that redirects nothing: pipes no descriptor points at, for a host's test.
        pub fn detached(host: &Sender<ToHost>) -> (Self, File) {
            let stdout = std::io::stdout();
            let duplicate = || nix::unistd::dup(stdout.as_fd()).expect("a duplicate of stdout");
            let (read_out, capture_out) = nix::unistd::pipe().expect("a pipe");
            let (read_err, capture_err) = nix::unistd::pipe().expect("a pipe");
            let port = Self {
                saved_out: duplicate(),
                saved_err: duplicate(),
                capture_out,
                capture_err,
                readers: vec![
                    reader(read_out, Stream::Out, host.clone()),
                    reader(read_err, Stream::Err, host.clone()),
                ],
                captured: Arc::new(Mutex::new(false)),
                handed: std::sync::atomic::AtomicBool::new(false),
            };
            (port, File::from(duplicate()))
        }
    }
}
