//! What an agent may queue for a peer that does not read: bounded by
//! `2 × max_streams × (window + 1)` frames plus the allowance of unread answers, whatever the peer
//! asks for (ADR-1115, reviews R2R-2, R3-1).
//!
//! Credit bounds what a stream may queue only while the stream holds its slot: a stream that
//! fails at once spends its window on its failure, and its `end` costs nothing. So a stream keeps
//! its slot until the writer has taken its last frame, and a producer never has more than its
//! window waiting to be written, whatever credit the peer grants without reading. A cancelled
//! stream gives its slot back at once, as the client's count does, and holds a place among the
//! streams that drain instead; when those are taken the agent stops reading the peer.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::sync::Arc;

use ono_core::ErrorCode;
use ono_protocol::{
    DEFAULT_CREDIT, Frame, FrameKind, Limits, Message, RemoteMessage, RemoteQuery, encode_message,
};

mod common;
use common::{DemoService, Observed, client_config, server_config, tap, within};

fn start_query(id: u32, target: &str) -> Frame {
    let payload = encode_message(
        &Message::StartQuery(RemoteQuery::target(target)),
        &Limits::default(),
    )
    .expect("a query encodes");
    Frame::new(FrameKind::StartQuery, id, payload)
}

#[tokio::test]
async fn should_end_the_connection_of_a_peer_that_opens_many_short_streams_and_reads_nothing() {
    // The reviewer's flood: every stream asks for a target the agent does not have, so it fails
    // at once — a `failure` and an `end` per stream — and the peer reads none of them.
    let audit = Arc::new(common::Recording::default());
    let tapped = tap::connect_through(
        client_config("testhost"),
        server_config().with_audit(audit.clone()),
        DemoService::new(Arc::new(Observed::default())),
        None,
        1024,
    )
    .await
    .expect("the handshake succeeds");
    tapped.tap.hold_answers();
    let streams =
        u32::try_from(ono_protocol::MAX_STREAMS + 2 * ono_protocol::MAX_UNCREDITED_FRAMES + 1024)
            .expect("fits");
    for index in 0..streams {
        tapped
            .tap
            .inject(start_query(1_000_000 + index * 2, "nosuchthing"));
    }
    let outcome = within(tapped.server)
        .await
        .expect("the serving task does not panic");
    let refusal = outcome.expect_err("the agent ends a connection that leaves its answers unread");
    assert_eq!(refusal.code(), ErrorCode::RemoteProtocolMismatch);
    assert!(
        refusal.message().contains("unread"),
        "the refusal names the bound, got {}",
        refusal.message()
    );
    assert!(
        audit
            .lines()
            .iter()
            .any(|line| line.contains("connection.limit_denied")),
        "the agent records why it ended the connection, got {:?}",
        audit.lines()
    );
}

#[tokio::test]
async fn should_serve_a_client_that_opens_and_finishes_many_streams_and_reads_them() {
    // The same streams from an honest client, many at a time and many more than `max_streams`
    // in total: each is read to its end, so none of them is ever left waiting.
    let fixture = common::try_connect(client_config("testhost"), server_config(), None)
        .await
        .expect("the handshake succeeds");
    let link = Arc::new(fixture.link);
    for _batch in 0..20 {
        let mut asked = Vec::new();
        for _ in 0..200 {
            let link = Arc::clone(&link);
            asked.push(tokio::spawn(async move {
                let mut stream = link
                    .query(&RemoteQuery::target("nosuchthing"))
                    .expect("the link is up");
                let mut failed = false;
                while let Some(message) = stream.recv().await {
                    if let RemoteMessage::Failure(error) = message {
                        failed = error.code() == ErrorCode::ResolveTargetNotFound;
                    }
                }
                failed
            }));
        }
        for answer in asked {
            assert!(
                within(answer).await.expect("the reader does not panic"),
                "every stream gets its own answer"
            );
        }
    }
    assert!(link.is_alive(), "an honest client is never cut off");
    assert!(
        !fixture.server.is_finished(),
        "the agent still serves the honest client"
    );
}

#[tokio::test]
async fn should_not_queue_more_than_a_window_for_a_peer_that_grants_credit_without_reading() {
    // Credit is the peer's word that it has read. A peer that grants it and reads nothing must
    // not make the agent queue what it granted: a producer has at most its window waiting.
    let observed = Arc::new(Observed::default());
    let tapped = tap::connect_through(
        client_config("testhost"),
        server_config(),
        DemoService::new(Arc::clone(&observed)),
        None,
        1024,
    )
    .await
    .expect("the handshake succeeds");
    tapped.tap.hold_answers();
    let id = 1_000_001;
    tapped.tap.inject(start_query(id, "endless"));
    let credit = encode_message(&Message::Credit(1_000), &Limits::default()).expect("credit");
    for _ in 0..100 {
        tapped
            .tap
            .inject(Frame::new(FrameKind::Credit, id, credit.clone()));
        common::settle().await;
    }
    common::settle().await;
    // What a 1 KiB socket took, and one window more: the frames are a dozen bytes each.
    let most = DEFAULT_CREDIT as usize * 2 + 1024 / 12;
    // The bound is only exercised if the producer ran into it: it must have filled at least its
    // window, or a producer that never started would pass (review R3-7).
    assert!(
        observed.sent() >= DEFAULT_CREDIT as usize,
        "the producer ran: it sent {} values, fewer than one window",
        observed.sent()
    );
    assert!(
        observed.sent() <= most,
        "the agent produced {} values for a peer that read none of them; at most {most} may \
         wait",
        observed.sent()
    );
}

// --- A cancelled stream gives its place back (review R3-1) ---------------------------------

fn cancel(id: u32) -> Frame {
    let payload = encode_message(&Message::Cancel, &Limits::default()).expect("a cancel encodes");
    Frame::new(FrameKind::Cancel, id, payload)
}

/// Opens and at once cancels `streams` streams whose producers stop only a while after they are
/// cancelled — the client never has more than one of them open — then asks for one stream it
/// wants, and reads it.
async fn cancel_in_bulk_then_ask(link: &ono_protocol::Link, streams: usize) -> Vec<RemoteMessage> {
    for _ in 0..streams {
        drop(
            link.query(&RemoteQuery::target("busy"))
                .expect("the client never has more than its own count open"),
        );
    }
    let mut wanted = link
        .query(&RemoteQuery::target("demo"))
        .expect("the client has room for the stream it wants");
    within(async {
        let mut messages = Vec::new();
        while let Some(message) = wanted.recv().await {
            messages.push(message);
        }
        messages
    })
    .await
}

#[tokio::test(start_paused = true)]
async fn should_admit_and_answer_a_prompt_reader_that_cancels_streams_in_bulk() {
    let fixture = common::try_connect(client_config("testhost"), server_config(), None)
        .await
        .expect("the handshake succeeds");
    let answer = cancel_in_bulk_then_ask(&fixture.link, 4 * ono_protocol::MAX_STREAMS).await;
    assert!(
        matches!(
            answer.as_slice(),
            [
                RemoteMessage::Value(_),
                RemoteMessage::Value(_),
                RemoteMessage::Value(_)
            ]
        ),
        "a stream opened within the client's own count is admitted and answered, got {answer:?}"
    );
    assert!(
        fixture.link.is_alive(),
        "a client that cancels is not cut off"
    );
    assert!(
        !fixture.server.is_finished(),
        "the agent still serves the client"
    );
}

#[tokio::test(start_paused = true)]
async fn should_admit_and_answer_a_slow_reader_that_cancels_streams_in_bulk() {
    // It reads everything, a little at a time, through a socket that fills at once.
    let tapped = tap::connect_through(
        client_config("testhost"),
        server_config(),
        DemoService::new(Arc::new(Observed::default())),
        None,
        1024,
    )
    .await
    .expect("the handshake succeeds");
    tapped
        .tap
        .read_slowly(256, std::time::Duration::from_millis(5));
    let answer = cancel_in_bulk_then_ask(&tapped.link, 4 * ono_protocol::MAX_STREAMS).await;
    assert!(
        matches!(
            answer.as_slice(),
            [
                RemoteMessage::Value(_),
                RemoteMessage::Value(_),
                RemoteMessage::Value(_)
            ]
        ),
        "a slow reader's stream is admitted and answered, got {answer:?}"
    );
    assert!(
        tapped.link.is_alive(),
        "a slow reader that cancels is not cut off"
    );
    assert!(
        !tapped.server.is_finished(),
        "the agent still serves the client"
    );
}

#[tokio::test(start_paused = true)]
async fn should_bound_what_a_peer_that_opens_and_cancels_and_reads_nothing_makes_the_agent_hold() {
    // Every other stream is cancelled the moment it is opened, so the peer has one open; it
    // reads nothing. The agent may hold only a bounded number of cancelled streams that have not
    // drained; past that it stops reading the peer, and a peer that reads nothing is ended.
    let audit = Arc::new(common::Recording::default());
    let tapped = tap::connect_through(
        client_config("testhost"),
        server_config().with_audit(audit.clone()),
        DemoService::new(Arc::new(Observed::default())),
        None,
        1024,
    )
    .await
    .expect("the handshake succeeds");
    tapped.tap.hold_answers();
    // One stream it does not cancel, with more credit than the socket holds: the writer has
    // something it cannot write, so what the cancelled streams leave queued stays queued.
    tapped.tap.inject(start_query(1, "endless"));
    let credit = encode_message(&Message::Credit(1_000), &Limits::default()).expect("credit");
    tapped.tap.inject(Frame::new(FrameKind::Credit, 1, credit));
    let pairs = 20_000u32;
    for index in 0..pairs {
        let id = 1_000_001 + index * 2;
        tapped.tap.inject(start_query(id, "busy"));
        tapped.tap.inject(cancel(id));
    }
    let ended = tokio::time::timeout(ono_protocol::WRITE_DEADLINE * 4, tapped.server)
        .await
        .expect("the agent does not serve a peer that reads nothing for ever")
        .expect("the serving task does not panic");
    ended.expect_err("a peer that reads nothing is not a session that ended well");
    assert!(
        audit
            .lines()
            .iter()
            .any(|line| line.contains("connection.limit_denied")),
        "the agent records why it ended the connection, got {:?}",
        audit.lines()
    );
    // The stream it kept, `max_streams` cancelled streams that may drain and the one whose
    // cancel waits for room, and what two 1 KiB buffers — the socket's and the agent's own read
    // buffer — hold of frames no smaller than a header.
    let most = 2 + 2 * (ono_protocol::MAX_STREAMS + 1) + 2 * 1024 / ono_protocol::FRAME_HEADER_LEN;
    assert!(
        tapped.tap.forwarded() <= most,
        "the agent read {} frames from a peer that read none of its answers; at most {most} may \
         be taken before it stops reading",
        tapped.tap.forwarded()
    );
}

// --- When the writer ends, the session ends (review R2R-3) ----------------------------------

#[tokio::test(start_paused = true)]
async fn should_end_the_session_when_its_peer_reads_nothing_for_the_write_deadline() {
    // A peer that stops reading stalls the agent's writer; past the deadline the writer gives
    // up, and the session must end with it rather than go on reading and running requests whose
    // answers go nowhere while it holds its slot.
    let audit = Arc::new(common::Recording::default());
    let tapped = tap::connect_through(
        client_config("testhost"),
        server_config().with_audit(audit.clone()),
        DemoService::new(Arc::new(Observed::default())),
        None,
        1024,
    )
    .await
    .expect("the handshake succeeds");
    tapped.tap.hold_answers();
    tapped.tap.inject(start_query(1_000_001, "endless"));
    // Credit for more than the socket holds: the writer has something it cannot write.
    let credit = encode_message(&Message::Credit(1_000), &Limits::default()).expect("credit");
    tapped
        .tap
        .inject(Frame::new(FrameKind::Credit, 1_000_001, credit));
    let ended = tokio::time::timeout(ono_protocol::WRITE_DEADLINE * 4, tapped.server)
        .await
        .expect("the serving loop ends once its writer has given up")
        .expect("the serving task does not panic");
    let failure = ended.expect_err("a peer that reads nothing is not a session that ended well");
    assert_eq!(
        failure.code(),
        ErrorCode::RemoteUnreachable,
        "got {failure:?}"
    );
    assert!(
        audit
            .lines()
            .iter()
            .any(|line| line.contains("connection.limit_denied")),
        "the agent records why it ended the connection, got {:?}",
        audit.lines()
    );
}

/// A transport whose writing half stops accepting bytes — and flushes and shutdowns — once
/// `choked` is set: a peer whose receive window never opens again.
struct Choking<S> {
    inner: S,
    choked: Arc<std::sync::atomic::AtomicBool>,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Choking<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Choking<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if self.choked.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Pending;
        }
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if self.choked.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Pending;
        }
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if self.choked.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Pending;
        }
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[tokio::test(start_paused = true)]
async fn should_fail_the_link_when_its_transport_stops_accepting_what_it_writes() {
    let (near, far) = tokio::io::duplex(16 * 1024);
    let server = tokio::spawn(ono_protocol::serve(
        ono_protocol::UnauthenticatedTransport::new(far),
        server_config(),
        DemoService::new(Arc::new(Observed::default())),
    ));
    let choked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let link = ono_protocol::Link::connect(
        ono_protocol::UnauthenticatedTransport::new(Choking {
            inner: near,
            choked: Arc::clone(&choked),
        }),
        client_config("testhost"),
    )
    .await
    .expect("the handshake succeeds");
    choked.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut stream = link
        .query(&RemoteQuery::target("demo"))
        .expect("the link is up when the stream is opened");
    let answer = tokio::time::timeout(ono_protocol::WRITE_DEADLINE * 4, async {
        let mut last = None;
        while let Some(message) = stream.recv().await {
            last = Some(message);
        }
        last
    })
    .await
    .expect("the open stream ends once the writer has given up");
    match answer {
        Some(RemoteMessage::Failure(error)) => {
            assert_eq!(error.code(), ErrorCode::RemoteUnreachable, "got {error:?}");
        }
        other => panic!("the stream ends with the link's failure, got {other:?}"),
    }
    assert!(!link.is_alive(), "a link that cannot write is not alive");
    tokio::time::timeout(std::time::Duration::from_secs(1), link.closed())
        .await
        .expect("whoever waits on the link is told it closed");
    server.abort();
}

// --- The write deadline is on progress (review R2R-6) ---------------------------------------

/// A transport that, once `slow` is set, accepts one byte every three seconds: a link far slower
/// than any frame's whole time, that never stops moving.
struct Trickle<S> {
    inner: S,
    slow: Arc<std::sync::atomic::AtomicBool>,
    wait: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Trickle<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Trickle<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if !self.slow.load(std::sync::atomic::Ordering::SeqCst) {
            return std::pin::Pin::new(&mut self.inner).poll_write(cx, buf);
        }
        let wait = self
            .wait
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(std::time::Duration::from_secs(3))));
        if wait.as_mut().poll(cx).is_pending() {
            return std::task::Poll::Pending;
        }
        self.wait = None;
        let one = &buf[..buf.len().min(1)];
        std::pin::Pin::new(&mut self.inner).poll_write(cx, one)
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[tokio::test(start_paused = true)]
async fn should_not_cut_a_frame_that_keeps_moving_however_long_it_takes_in_total() {
    // One frame takes about 45 s at a byte every 3 s — longer than the write deadline in total,
    // never that long without progress.
    let (near, far) = tokio::io::duplex(16 * 1024);
    let slow = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let server = tokio::spawn(ono_protocol::serve(
        ono_protocol::UnauthenticatedTransport::new(Trickle {
            inner: far,
            slow: Arc::clone(&slow),
            wait: None,
        }),
        server_config(),
        DemoService::new(Arc::new(Observed::default())),
    ));
    let link = ono_protocol::Link::connect(
        ono_protocol::UnauthenticatedTransport::new(near),
        client_config("testhost"),
    )
    .await
    .expect("the handshake succeeds");
    slow.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut stream = link
        .query(&RemoteQuery::target("demo").limit(1))
        .expect("the link is up");
    let answer = tokio::time::timeout(std::time::Duration::from_secs(600), async {
        let mut messages = Vec::new();
        while let Some(message) = stream.recv().await {
            messages.push(message);
        }
        messages
    })
    .await
    .expect("the answer arrives, slowly");
    assert!(
        matches!(answer.as_slice(), [RemoteMessage::Value(_)]),
        "a slow link that keeps moving delivers the whole answer, got {answer:?}"
    );
    assert!(link.is_alive(), "and is not cut");
    server.abort();
}
