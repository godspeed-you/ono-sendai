//! Reading frames off a transport and writing them back, with the bounds of ADR-0015 T7.
//!
//! # Why the outbound queue is not itself bounded
//!
//! What bounds a link's memory is **credit and the slots**, not the queue: a producer may not put
//! a data message on the wire until its consumer has granted room for it (see [`crate::link`]),
//! and never has more than its window of frames waiting to be written whatever credit is granted;
//! a stream keeps its place among `max_streams` until it is cancelled or the writer has taken its
//! last frame. A cancelled stream gives that place back at once — the client's count does the
//! same, so the two ends agree on what is open — and holds instead one of `max_streams` places
//! among the streams that *drain*, until its producer has stopped and the writer has taken its
//! `end`; its frames but the `end` are let go unwritten as the writer reaches them, because the
//! peer discards every frame of a stream it cancelled. When every draining place is taken the agent stops
//! reading the peer until one comes back (ADR-1115, review R3-1).
//!
//! So at most `2 × max_streams × (credit_window + 1)` stream frames can be waiting at any moment —
//! 16,896 at the default limits — plus the
//! [`Limits::max_uncredited_frames`](crate::Limits::max_uncredited_frames) below (1,024) and the
//! control frames of the handshake, whatever the queue's capacity. The bound is in frames, each
//! up to [`Limits::max_frame_payload`](crate::Limits::max_frame_payload). Producers running at once
//! are bounded the same way, by `2 × max_streams`: each started by one request read from the peer.
//!
//! Bounding the queue on top of that would buy nothing and cost something important: a full
//! queue would block a `cancel` behind the very data the cancel is meant to stop, and a stream
//! nobody can cancel is exactly the failure spec §18.5 forbids. Control frames must always be
//! able to leave.
//!
//! # What does bound the frames no credit governs
//!
//! An agent also writes frames that no credit governs, because its peer asked for them and they
//! cost the peer nothing to ask: the answer to a probe (ADR-1095) and the refusal of a stream
//! beyond `max_streams`. A peer that asks for them and never reads would grow the queue without
//! limit. So they are counted: at most
//! [`Limits::max_uncredited_frames`](crate::Limits::max_uncredited_frames) may wait to be written
//! at once, and a sink asked for one more refuses it with [`Overrun`] — the agent then ends the
//! session with its own error (E0602) and an audit record; nothing more is written to a peer that
//! is not reading (ADR-1115). An honest peer, which reads what it asked for, never comes near the
//! allowance.
//!
//! # Why the writer has deadlines
//!
//! A peer that stops reading leaves the writer blocked in `write_all`. While the session lives, a
//! write that makes no progress for [`WRITE_DEADLINE`](crate::WRITE_DEADLINE) ends the connection: a link that cannot
//! deliver a frame in that long is not one anybody is reading. The deadline is on progress, with
//! no overall bound: a peer that accepts a byte now and then holds the writer as long as it does
//! — within the queue bound above — and the `flush` after a frame is bounded only from the last
//! bytes the transport accepted. Once the session has ended — the
//! caller hung up, the agent revoked it, the serving loop returned — what is still queued gets
//! at most the handshake timeout to leave, and then the socket is dropped, so a peer that stops
//! reading cannot hold it past its registry slot or its revocation (v0.4.1 §12.5, §12.6).

//! # Why the inbound buffer cannot grow without limit
//!
//! A frame's header is decoded before its payload is waited for, and a header claiming more than
//! [`Limits::max_frame_payload`](crate::Limits::max_frame_payload) is refused there and then. So
//! the read buffer holds at most one header plus one maximal payload before a frame comes out of
//! it or the link fails.

use std::sync::Arc;

use bytes::BytesMut;
use ono_value::ErrorValue;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::mpsc;

use crate::error::unreachable;
use crate::{FRAME_HEADER_LEN, Frame, Limits, decode, encode};

/// The far end is gone: the link failed, or the writer stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Gone;

/// Why a frame no credit governs was not queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The far end is gone.
    Gone,
    /// [`MAX_UNCREDITED_FRAMES`](crate::MAX_UNCREDITED_FRAMES) are already waiting: the peer is not reading what it asked for.
    Overrun,
}

/// Why the writer gave up while the session still lived (review R2R-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteFailure {
    /// Nothing was accepted for the write deadline: the peer is not reading.
    Stalled(std::time::Duration),
    /// The transport failed while a frame was written.
    Failed,
}

impl WriteFailure {
    /// The error the session — the serving loop, every open stream of a link — ends with.
    pub(crate) fn error(self) -> ErrorValue {
        match self {
            Self::Stalled(deadline) => unreachable(format!(
                "the peer accepted nothing written to it for {} ms: it is not reading",
                deadline.as_millis()
            ))
            .with_metadata(
                "timeout_ms",
                ono_value::Value::Int(deadline.as_millis() as i128),
            ),
            Self::Failed => unreachable("the link failed while a frame was written"),
        }
    }
}

/// Something a queued frame holds until the writer has taken it off the queue: a unit of the
/// allowance of unread answers, a unit of its stream's window, the stream's slot (ADR-1115).
/// Dropping it gives back what it holds.
pub(crate) type Held = Box<dyn std::any::Any + Send>;

/// Set once the peer has cancelled the stream a queued frame belongs to: the writer then lets the
/// frame go without writing it, because the peer discards every frame of a stream it cancelled
/// (ADR-1115, review R3-1). A stream's `end` is not withdrawn: every stream is closed on the wire.
pub(crate) type Withdrawn = Arc<std::sync::atomic::AtomicBool>;

/// What the writer task is asked to do next.
enum Outbound {
    /// Put this frame on the wire — unless its stream was withdrawn — then let go of what it
    /// holds.
    Frame(Frame, Option<Held>, Option<Withdrawn>),
    /// Flush what is queued ahead of this and shut the wire down.
    ///
    /// Hanging up is a queue entry rather than dropping the sink because the sink is shared:
    /// the reader task holds it to grant credit and send cancels, so it going out of scope
    /// cannot be the close signal — the owner of the link says goodbye explicitly.
    Hangup,
}

/// Where every frame this end sends is queued for the writer task.
#[derive(Clone)]
pub(crate) struct FrameSink {
    sender: mpsc::UnboundedSender<Outbound>,
    /// The allowance of frames no credit governs that may be queued and not yet taken.
    uncredited: Arc<tokio::sync::Semaphore>,
    /// How the session ended, once it has: the writer's last deadline starts.
    closing: Arc<tokio::sync::watch::Sender<Closing>>,
    /// Set when the writer gave up while the session lived.
    failed: tokio::sync::watch::Receiver<Option<WriteFailure>>,
}

impl std::fmt::Debug for FrameSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrameSink")
            .field("uncredited_room", &self.uncredited.available_permits())
            .finish_non_exhaustive()
    }
}

impl FrameSink {
    /// Queues a frame. Never waits: see the module documentation.
    pub(crate) fn send(&self, frame: Frame) -> Result<(), Gone> {
        self.sender
            .send(Outbound::Frame(frame, None, None))
            .map_err(|_| Gone)
    }

    /// Queues a frame that holds `held` until the writer has taken it: a frame of a stream
    /// holds a unit of that stream's window, its last frame the stream's slot. Where the writer
    /// is gone, `held` is let go at once. Once `withdrawn` is set the frame is let go unwritten.
    pub(crate) fn send_holding(
        &self,
        frame: Frame,
        held: Held,
        withdrawn: Option<&Withdrawn>,
    ) -> Result<(), Gone> {
        self.sender
            .send(Outbound::Frame(
                frame,
                Some(held),
                withdrawn.map(Arc::clone),
            ))
            .map_err(|_| Gone)
    }

    /// Queues a frame no credit governs — a probe's answer, a refusal of a stream — within the
    /// allowance of [`MAX_UNCREDITED_FRAMES`](crate::MAX_UNCREDITED_FRAMES).
    pub(crate) fn send_uncredited(&self, frame: Frame) -> Result<(), Refused> {
        let Ok(permit) = Arc::clone(&self.uncredited).try_acquire_owned() else {
            return Err(Refused::Overrun);
        };
        self.sender
            .send(Outbound::Frame(frame, Some(Box::new(permit)), None))
            .map_err(|_| Refused::Gone)
    }

    /// Resolves when the writer has given up while the session lived — its peer stopped reading,
    /// or the transport failed — and never otherwise: the session cannot go on without it.
    pub(crate) async fn failed(&self) -> WriteFailure {
        let mut failed = self.failed.clone();
        loop {
            if let Some(failure) = *failed.borrow_and_update() {
                return failure;
            }
            if failed.changed().await.is_err() {
                // The writer ended without failing: a hang-up, which its owner asked for.
                return std::future::pending().await;
            }
        }
    }

    /// Flushes everything queued so far, then shuts the transport down — within the handshake
    /// timeout: a peer that does not read is not waited for longer.
    pub(crate) fn hangup(&self) {
        let _ = self.sender.send(Outbound::Hangup);
        self.closing.send_if_modified(|closing| {
            let modified = *closing == Closing::Live;
            if modified {
                *closing = Closing::HungUp;
            }
            modified
        });
    }

    /// Lets the socket go at once: nothing still queued is written. For a session ended from
    /// outside — a revocation, a shutdown — whose peer is owed nothing further (v0.4.1 §12.5,
    /// review R2R-4).
    pub(crate) fn abandon(&self) {
        let _ = self.sender.send(Outbound::Hangup);
        self.closing.send_replace(Closing::Abandoned);
    }
}

/// How far the session behind a writer has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    /// It has not.
    Live,
    /// Its owner hung up: what is queued gets the handshake timeout to leave.
    HungUp,
    /// It was ended from outside: nothing more is written.
    Abandoned,
}

/// Runs the writing half of a connection until the sink is dropped, the transport fails, or a
/// deadline runs out (see the module documentation).
pub(crate) fn spawn_writer<W>(writer: W, limits: Limits) -> FrameSink
where
    W: AsyncWrite + Send + Unpin + 'static,
{
    let (sender, mut receiver) = mpsc::unbounded_channel::<Outbound>();
    let uncredited = Arc::new(tokio::sync::Semaphore::new(limits.max_uncredited_frames()));
    let write_deadline = limits.write_deadline();
    let (closing, mut closed) = tokio::sync::watch::channel(Closing::Live);
    let (failing, failed) = tokio::sync::watch::channel(None);
    tokio::spawn(async move {
        let mut writer = writer;
        let mut buffer = BytesMut::new();
        // Once the session has ended, everything left must be written by this moment.
        let mut close_by: Option<tokio::time::Instant> = None;
        let linger = limits.handshake_timeout();
        // Whether the session's end can still change: once abandoned, or once every sink is
        // gone, nothing more will be said.
        let mut listening = true;
        let ended = |changed: Result<(), tokio::sync::watch::error::RecvError>,
                     closed: &tokio::sync::watch::Receiver<Closing>,
                     close_by: &mut Option<tokio::time::Instant>,
                     listening: &mut bool| {
            let now = tokio::time::Instant::now();
            let state = if changed.is_err() {
                *listening = false;
                Closing::HungUp
            } else {
                *closed.borrow()
            };
            match state {
                Closing::Live => {}
                Closing::HungUp => {
                    *close_by = Some(close_by.map_or(now + linger, |at| at.min(now + linger)));
                }
                Closing::Abandoned => {
                    *listening = false;
                    *close_by = Some(now);
                }
            }
        };
        loop {
            let outbound = tokio::select! {
                biased;
                () = until(close_by) => break,
                changed = closed.changed(), if listening => {
                    ended(changed, &closed, &mut close_by, &mut listening);
                    continue;
                }
                outbound = receiver.recv() => outbound,
            };
            let Some(outbound) = outbound else { break };
            let frame = match outbound {
                // A frame of a stream its peer cancelled is not written: the peer would discard
                // it. What it held is given back as it leaves the queue, written or not.
                Outbound::Frame(_, _held, Some(withdrawn))
                    if withdrawn.load(std::sync::atomic::Ordering::SeqCst) =>
                {
                    continue;
                }
                Outbound::Frame(frame, _held, _) => frame,
                Outbound::Hangup => break,
            };
            buffer.clear();
            if encode(&frame, &limits, &mut buffer).is_err() {
                // A frame this end built that this end would refuse to read is a bug here, not a
                // fault of the peer; stopping is better than putting it on the wire.
                failing.send_replace(Some(WriteFailure::Failed));
                break;
            }
            // The deadline is on *progress* (review R2R-6): it runs from the last moment the
            // transport accepted bytes, so a large frame over a slow link that keeps moving is
            // never cut, and one that accepts nothing for the deadline is.
            let progressed = std::sync::Mutex::new(tokio::time::Instant::now());
            let write = async {
                let mut at = 0;
                while at < buffer.len() {
                    let accepted = writer.write(&buffer[at..]).await?;
                    if accepted == 0 {
                        return Err(std::io::Error::from(std::io::ErrorKind::WriteZero));
                    }
                    at += accepted;
                    *progressed
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                        tokio::time::Instant::now();
                }
                writer.flush().await
            };
            tokio::pin!(write);
            let mut deadline = tokio::time::Instant::now() + write_deadline;
            let written = loop {
                let by = close_by.map_or(deadline, |at| at.min(deadline));
                tokio::select! {
                    written = &mut write => {
                        if written.is_err() && close_by.is_none() {
                            failing.send_replace(Some(WriteFailure::Failed));
                        }
                        break written.is_ok();
                    }
                    () = tokio::time::sleep_until(by) => {
                        let moved = *progressed
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            + write_deadline;
                        if by == deadline && moved > deadline {
                            deadline = moved;
                            continue;
                        }
                        if close_by.is_none() {
                            failing.send_replace(Some(WriteFailure::Stalled(write_deadline)));
                        }
                        break false;
                    }
                    changed = closed.changed(), if listening => {
                        ended(changed, &closed, &mut close_by, &mut listening);
                    }
                }
            };
            if !written {
                break;
            }
        }
        if close_by.is_none_or(|at| tokio::time::Instant::now() < at) {
            let _ = tokio::time::timeout(linger, writer.shutdown()).await;
        }
    });
    FrameSink {
        sender,
        uncredited,
        closing: Arc::new(closing),
        failed,
    }
}

/// Resolves at `at`, or never.
async fn until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Writes one refusal and lets the peer go, all within `limits`' handshake timeout.
///
/// A refusal is the last thing a connection carries before a link exists, so it is written here
/// rather than through a writer task: a writer task blocked on a peer that never reads would hold
/// the socket for as long as the peer liked (§12.6). Inside the one bound, three things happen:
/// the frame is written and flushed, the sending direction is shut down, and whatever the peer
/// still sends is read and discarded until it hangs up — a socket closed with unread input is
/// reset, and a reset can discard the refusal before the peer reads it. A peer that neither
/// reads nor hangs up is let go when the bound runs out, and costs the agent exactly that long
/// whatever it does (ADR-1057).
pub(crate) async fn refuse_within<R, W>(
    reader: &mut FrameReader<R>,
    mut writer: W,
    frame: &Frame,
    limits: &Limits,
) where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = BytesMut::new();
    if encode(frame, limits, &mut buffer).is_err() {
        // A refusal this end built and would not itself read is a defect here; nothing is sent.
        return;
    }
    let _ = tokio::time::timeout(limits.handshake_timeout(), async {
        if writer.write_all(&buffer).await.is_ok() && writer.flush().await.is_ok() {
            let _ = writer.shutdown().await;
        }
        while matches!(reader.next().await, Ok(Some(_))) {}
    })
    .await;
}

/// The reading half of a connection.
#[derive(Debug)]
pub(crate) struct FrameReader<R> {
    reader: R,
    buffer: BytesMut,
    limits: Limits,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    /// A reader over `reader`, enforcing `limits`.
    pub(crate) fn new(reader: R, limits: Limits) -> Self {
        Self {
            reader,
            buffer: BytesMut::with_capacity(FRAME_HEADER_LEN * 4),
            limits,
        }
    }

    /// The next frame, or `None` when the peer closed the link cleanly.
    ///
    /// # Errors
    ///
    /// Returns `remote.protocol_mismatch` when the bytes are not frames this build can read, and
    /// `remote.unreachable` when the transport failed or ended in the middle of a frame.
    pub(crate) async fn next(&mut self) -> Result<Option<Frame>, ErrorValue> {
        loop {
            if let Some(frame) = decode(&mut self.buffer, &self.limits).map_err(ErrorValue::from)? {
                return Ok(Some(frame));
            }
            let read = self
                .reader
                .read_buf(&mut self.buffer)
                .await
                .map_err(unreachable)?;
            if read == 0 {
                return if self.buffer.is_empty() {
                    Ok(None)
                } else {
                    Err(unreachable(
                        "the peer closed the link in the middle of a frame",
                    ))
                };
            }
        }
    }
}
