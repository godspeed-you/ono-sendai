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

/// A thread that forwards what arrives on `pipe` to the host, a chunk at a time.
/// A pipe whose two ends close on exec.
fn private_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC).map_err(std::io::Error::from)
}

fn reader(pipe: OwnedFd, stream: Stream, host: Sender<ToHost>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("deck-capture".to_owned())
        .spawn(move || {
            let mut file = File::from(pipe);
            let mut buffer = [0u8; 8192];
            loop {
                match file.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
                        if host.send(ToHost::Output { stream, text }).is_err() {
                            // The host is gone; keep draining so a writer never blocks.
                        }
                    }
                }
            }
        })
        .unwrap_or_else(|_| std::thread::spawn(|| {}))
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
