//! Signals, the shell's own dispositions, and child-transition notification.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

use nix::libc;
use nix::sys::signal::{SaFlags, SigAction, SigHandler, SigSet, Signal as NixSignal, sigaction};

use crate::error::{Error, Result};

/// A Unix signal number.
///
/// The shell needs to name signals in job records, in `kill`-like commands and in the
/// `128 + N` statuses of ADR-0008, without leaking a third-party enum into its own vocabulary.
///
/// ```
/// use ono_process::Signal;
/// assert_eq!(Signal::INT.number(), 2);
/// assert_eq!(Signal::INT.name(), Some("SIGINT"));
/// assert_eq!(Signal::from_number(9), Some(Signal::KILL));
/// assert_eq!(Signal::from_number(0), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Signal(i32);

macro_rules! signals {
    ($( $konst:ident => $libc:ident, $name:literal, $doc:literal; )*) => {
        impl Signal {
            $( #[doc = $doc] pub const $konst: Self = Self(libc::$libc); )*

            /// Every signal this crate names, in declaration order.
            pub const NAMED: &'static [Signal] = &[ $( Signal::$konst, )* ];

            /// The signal's conventional name, if it is one of the named signals.
            #[must_use]
            pub fn name(self) -> Option<&'static str> {
                match self.0 {
                    $( libc::$libc => Some($name), )*
                    _ => None,
                }
            }
        }
    };
}

signals! {
    HUP => SIGHUP, "SIGHUP", "The terminal or controlling process went away.";
    INT => SIGINT, "SIGINT", "The interrupt character was typed, or a cancel was requested.";
    QUIT => SIGQUIT, "SIGQUIT", "The quit character was typed.";
    ILL => SIGILL, "SIGILL", "Illegal instruction.";
    ABRT => SIGABRT, "SIGABRT", "The process aborted itself.";
    FPE => SIGFPE, "SIGFPE", "Erroneous arithmetic operation.";
    KILL => SIGKILL, "SIGKILL", "Unconditional termination.";
    SEGV => SIGSEGV, "SIGSEGV", "Invalid memory reference.";
    PIPE => SIGPIPE, "SIGPIPE", "Wrote to a pipe with no reader.";
    ALRM => SIGALRM, "SIGALRM", "A timer expired.";
    TERM => SIGTERM, "SIGTERM", "Polite termination request.";
    USR1 => SIGUSR1, "SIGUSR1", "Application-defined signal 1.";
    USR2 => SIGUSR2, "SIGUSR2", "Application-defined signal 2.";
    CHLD => SIGCHLD, "SIGCHLD", "A child changed state.";
    CONT => SIGCONT, "SIGCONT", "Continue a stopped process.";
    STOP => SIGSTOP, "SIGSTOP", "Unconditional stop.";
    TSTP => SIGTSTP, "SIGTSTP", "The suspend character was typed.";
    TTIN => SIGTTIN, "SIGTTIN", "A background process tried to read the terminal.";
    TTOU => SIGTTOU, "SIGTTOU", "A background process tried to write the terminal.";
    WINCH => SIGWINCH, "SIGWINCH", "The terminal window changed size.";
}

impl Signal {
    /// The signal with this number, or `None` if the number is not a valid signal.
    #[must_use]
    pub fn from_number(number: i32) -> Option<Self> {
        NixSignal::try_from(number).ok().map(|_| Self(number))
    }

    /// The signal's number.
    #[must_use]
    pub const fn number(self) -> i32 {
        self.0
    }

    pub(crate) fn to_nix(self) -> Result<NixSignal> {
        NixSignal::try_from(self.0).map_err(|_| {
            Error::new(
                ono_core::ErrorCode::TypeMismatch,
                format!("{} is not a signal", self.0),
            )
        })
    }

    pub(crate) fn from_nix(signal: NixSignal) -> Self {
        Self(signal as i32)
    }
}

impl fmt::Display for Signal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "signal {}", self.0),
        }
    }
}

/// Set by [`install_child_watch`]'s handler; read and cleared by [`take_child_transition`].
static CHILD_TRANSITION: AtomicBool = AtomicBool::new(false);

extern "C" fn note_child_transition(_signal: libc::c_int) {
    CHILD_TRANSITION.store(true, Ordering::Relaxed);
}

/// Set by the `SIGCONT` handler of [`install_continue_watch`]; read and cleared by
/// [`take_continued`].
static CONTINUED: AtomicBool = AtomicBool::new(false);

extern "C" fn note_continued(_signal: libc::c_int) {
    CONTINUED.store(true, Ordering::Relaxed);
}

/// Notes every `SIGCONT` this process receives, so a presentation that owns the terminal can put
/// its modes back and redraw after the process was stopped and continued (v0.8 §17.3). The
/// default action — continuing — is unchanged; a child starts with the default disposition
/// because `exec` resets a handled signal.
///
/// # Errors
///
/// Returns an error if the operating system refuses to install the handler.
pub fn install_continue_watch() -> Result<()> {
    let action = SigAction::new(
        SigHandler::Handler(note_continued),
        SaFlags::SA_RESTART,
        SigSet::empty(),
    );
    // SAFETY: the handler stores a `bool` into a `static AtomicBool` with a relaxed ordering and
    // returns: no library call, no allocation, no lock, no panic — ADR-0007's rule.
    unsafe { sigaction(NixSignal::SIGCONT, &action) }
        .map_err(|errno| Error::from_errno("watching SIGCONT", errno))?;
    Ok(())
}

/// Whether the process was continued since this was last asked, and forgets it.
#[must_use]
pub fn take_continued() -> bool {
    CONTINUED.swap(false, Ordering::Relaxed)
}

/// Set by the shell's `SIGINT` handler; read and cleared by [`take_interrupt`].
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn note_interrupt(_signal: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
    // A foreground command's own children run in groups of their own, which the terminal's
    // Ctrl-C does not reach; it is handed on to them as the terminal would have delivered it
    // (review W1, ADR-0959). The walk reads atomics only.
    ono_core::children::for_each_foreground_group(|group| {
        // SAFETY: `kill(2)` is async-signal-safe; the target is a recorded process group.
        unsafe {
            libc::kill(group, libc::SIGINT);
        }
    });
}

/// Whether `SIGINT` arrived since the last call, clearing the note.
///
/// A native pipeline runs *in* the shell, so the `SIGINT` a terminal sends for Ctrl-C is
/// delivered to the shell itself — there is no child for the kernel to interrupt. The shell's
/// disposition notes the signal instead of dying of it, and whatever is driving a native
/// pipeline polls this to cancel (spec §18.5).
#[must_use]
pub fn take_interrupt() -> bool {
    INTERRUPTED.swap(false, Ordering::Relaxed)
}

/// Gives the shell process the signal dispositions an interactive shell needs (spec §18.1).
///
/// The signals a terminal generates for the foreground job — `SIGINT`, `SIGQUIT`, `SIGTSTP` —
/// are ignored by the shell itself, so they reach the foreground process group and leave the
/// prompt standing. `SIGTTIN` and `SIGTTOU` are ignored so the shell can move the terminal
/// between process groups without stopping itself. `SIGCHLD` is left at its default: setting it
/// to `SIG_IGN` would make the kernel reap children behind the shell's back and lose the
/// transitions the job table is built from.
///
/// Every child this crate spawns has these dispositions reset to their defaults before `exec`,
/// so a program still sees a normal signal environment. Calling this more than once is
/// harmless.
///
/// # Errors
///
/// Returns an error if the operating system refuses to change a disposition.
pub fn install_shell_signals() -> Result<()> {
    for signal in [
        NixSignal::SIGQUIT,
        NixSignal::SIGTSTP,
        NixSignal::SIGTTIN,
        NixSignal::SIGTTOU,
    ] {
        let action = SigAction::new(SigHandler::SigIgn, SaFlags::empty(), SigSet::empty());
        // SAFETY: `SIG_IGN` runs no code at all, so no async-signal-safety rule can be broken
        // by it; ADR-0007 permits signal-disposition changes in this crate.
        unsafe { sigaction(signal, &action) }
            .map_err(|errno| Error::from_errno(format!("ignoring {signal:?}"), errno))?;
    }
    // `SIGINT` is noted rather than ignored outright: an external foreground job owns the
    // terminal and receives Ctrl-C itself, but a *native* pipeline runs in the shell, and the
    // note is the only way spec §18.5's cancellation can reach it. The handler sets one flag —
    // async-signal-safe by construction — and the shell behaves as if ignored wherever nothing
    // polls the flag. `SA_RESTART` is deliberately absent so a blocking read returns.
    let action = SigAction::new(
        SigHandler::Handler(note_interrupt),
        SaFlags::empty(),
        SigSet::empty(),
    );
    // SAFETY: the handler stores one atomic flag, which is async-signal-safe; ADR-0007 permits
    // signal-disposition changes in this crate.
    unsafe { sigaction(NixSignal::SIGINT, &action) }
        .map_err(|errno| Error::from_errno("noting SIGINT", errno))?;
    Ok(())
}

/// Installs a `SIGCHLD` handler that records that some child changed state.
///
/// The handler does one thing: set a flag. Reaping stays with the job table, which uses
/// `waitpid` with `WUNTRACED | WCONTINUED | WNOHANG`, so no transition can be lost even if
/// several arrive while the shell is busy — the kernel holds each child in its stopped or
/// zombie state until the table asks for it. The flag exists only so a shell blocked on the
/// prompt knows there is something to reap; the handler is installed without `SA_RESTART` so
/// that blocking reads return and the prompt can poll.
///
/// # Errors
///
/// Returns an error if the operating system refuses to install the handler.
pub fn install_child_watch() -> Result<()> {
    let action = SigAction::new(
        SigHandler::Handler(note_child_transition),
        SaFlags::empty(),
        SigSet::empty(),
    );
    // SAFETY: the handler stores a `bool` into a `static AtomicBool` with a relaxed ordering and
    // returns. It calls no library function, allocates nothing, takes no lock and cannot panic,
    // which is exactly the async-signal-safety rule ADR-0007 requires.
    unsafe { sigaction(NixSignal::SIGCHLD, &action) }
        .map_err(|errno| Error::from_errno("watching SIGCHLD", errno))?;
    Ok(())
}

/// The write end of the pipe the termination handler writes a signal's number into, or `-1`.
static TERMINATION_PIPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// How many termination signals have arrived; the first starts the shell's end, a second one
/// asks it to hurry (ADR-0959).
static TERMINATION_SIGNALS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Set once the shell has begun to end on a signal: from then on no statement starts and no
/// program is started (ADR-0959).
static TERMINATING: AtomicBool = AtomicBool::new(false);

/// Whether the shell has begun to end on a signal.
#[must_use]
pub fn terminating() -> bool {
    TERMINATING.load(Ordering::SeqCst)
}

/// How many termination signals have arrived.
#[must_use]
pub fn termination_signals() -> u32 {
    TERMINATION_SIGNALS.load(Ordering::SeqCst)
}

/// The first termination signal's number, or `0`.
static TERMINATION_SIGNAL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// The signal the shell is ending on, once it has begun to end on one.
#[must_use]
pub fn termination_signal() -> Option<Signal> {
    match TERMINATION_SIGNAL.load(Ordering::SeqCst) {
        0 => None,
        number => Signal::from_number(number),
    }
}

extern "C" fn note_termination(signal: libc::c_int) {
    let _ = TERMINATION_SIGNAL.compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst);
    TERMINATING.store(true, Ordering::SeqCst);
    TERMINATION_SIGNALS.fetch_add(1, Ordering::SeqCst);
    let descriptor = TERMINATION_PIPE.load(Ordering::Relaxed);
    if descriptor >= 0 {
        let byte = u8::try_from(signal).unwrap_or(0);
        // SAFETY: `write` is async-signal-safe; the buffer is one byte on this frame, and a
        // failed write — a full pipe, a second signal — loses nothing the first one did not say.
        unsafe {
            let _ = libc::write(descriptor, std::ptr::from_ref(&byte).cast(), 1);
        }
    }
}

/// Hands the first of `signals` that arrives to `leave`, on a thread of its own (ADR-0959).
///
/// A shell told to end — its terminal hung up, `SIGTERM`, `SIGINT` where nothing else takes it —
/// still owns its jobs, and ending them takes longer than a signal handler may run. The handler
/// writes the signal's number into a pipe and nothing else, async-signal-safe by construction;
/// a thread reading the pipe calls `leave`, which is expected not to return. `SA_RESTART` is set,
/// so whatever the shell was doing carries on undisturbed while the thread ends its jobs.
///
/// # Errors
///
/// Returns an error if the pipe, the thread or a disposition cannot be set up.
pub fn install_termination_watch(
    signals: &[Signal],
    leave: impl FnOnce(Signal) + Send + 'static,
) -> Result<()> {
    let (read_end, write_end) = nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC)
        .map_err(|errno| Error::from_errno("opening the termination pipe", errno))?;
    nix::fcntl::fcntl(
        &write_end,
        nix::fcntl::FcntlArg::F_SETFL(nix::fcntl::OFlag::O_NONBLOCK),
    )
    .map_err(|errno| Error::from_errno("opening the termination pipe", errno))?;
    TERMINATION_PIPE.store(
        std::os::fd::IntoRawFd::into_raw_fd(write_end),
        Ordering::Relaxed,
    );
    std::thread::Builder::new()
        .name("ono-termination".to_owned())
        .spawn(move || {
            let mut file = std::fs::File::from(read_end);
            let mut byte = [0u8; 1];
            loop {
                match std::io::Read::read(&mut file, &mut byte) {
                    Ok(1) => {
                        if let Some(signal) = Signal::from_number(i32::from(byte[0])) {
                            leave(signal);
                            return;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    _ => return,
                }
            }
        })
        .map_err(|error| Error::new(ono_core::ErrorCode::IoPermissionDenied, error.to_string()))?;
    for signal in signals {
        // POSIX: a signal the shell was started with ignored stays ignored — `nohup ono …`, a
        // background list of a shell without job control (review B2).
        if ignored_on_entry(*signal) {
            continue;
        }
        let action = SigAction::new(
            SigHandler::Handler(note_termination),
            SaFlags::SA_RESTART,
            SigSet::empty(),
        );
        // SAFETY: the handler loads one atomic and calls `write`, both async-signal-safe;
        // ADR-0007 permits signal-disposition changes in this crate.
        unsafe { sigaction(signal.to_nix()?, &action) }
            .map_err(|errno| Error::from_errno(format!("watching {signal}"), errno))?;
    }
    Ok(())
}

/// Whether `signal`'s disposition is "ignore" right now, without changing it.
fn ignored_on_entry(signal: Signal) -> bool {
    // SAFETY: querying with a null new action changes nothing; the old action is written into a
    // zeroed struct this frame owns.
    unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();
        libc::sigaction(signal.number(), std::ptr::null(), &raw mut current) == 0
            && current.sa_sigaction == libc::SIG_IGN
    }
}

/// Ends the process by `signal`, as its default disposition would have: restored to the default,
/// unblocked, raised. Used once the shell has ended what it owns, so whoever waits for it sees a
/// death by that signal (ADR-0959, review S1).
pub fn die_of(signal: Signal) -> ! {
    // SAFETY: restoring a default disposition and raising a signal at the calling thread; the
    // process ends there, so nothing that follows can observe a half-changed state.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&raw mut set);
        libc::sigaddset(&raw mut set, signal.number());
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, std::ptr::null_mut());
        libc::signal(signal.number(), libc::SIG_DFL);
        libc::raise(signal.number());
    }
    std::process::exit(128 + signal.number())
}

/// Reports whether a child changed state since this was last called, and clears the flag.
///
/// Always `false` unless [`install_child_watch`] has been called.
#[must_use]
pub fn take_child_transition() -> bool {
    CHILD_TRANSITION.swap(false, Ordering::Relaxed)
}

/// The dispositions a child gets back before `exec`, in the order the child resets them.
pub(crate) const RESET_IN_CHILD: &[libc::c_int] = &[
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGPIPE,
    libc::SIGTERM,
    libc::SIGCHLD,
    libc::SIGTSTP,
    libc::SIGTTIN,
    libc::SIGTTOU,
    libc::SIGWINCH,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_name_every_signal_it_declares() {
        for signal in Signal::NAMED {
            assert!(signal.name().is_some(), "{signal} must have a name");
            assert_eq!(Signal::from_number(signal.number()), Some(*signal));
        }
    }

    #[test]
    fn should_reject_a_number_that_is_not_a_signal() {
        assert_eq!(Signal::from_number(0), None);
        assert_eq!(Signal::from_number(-1), None);
        assert_eq!(Signal::from_number(9999), None);
    }

    #[test]
    fn should_render_a_signal_the_shell_does_not_name_by_its_number() {
        let other = Signal::from_number(libc::SIGSYS).expect("SIGSYS is a signal");
        assert_eq!(other.name(), None);
        assert_eq!(other.to_string(), format!("signal {}", libc::SIGSYS));
    }
}
