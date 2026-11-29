//! What an agent may queue for a peer that does not read: bounded by `max_streams × window` plus
//! the allowance of unread answers, whatever the peer asks for (ADR-1115, review R2R-2).
//!
//! Credit bounds what a stream may queue only while the stream holds its slot: a stream that
//! fails at once spends its window on its failure, and its `end` costs nothing. So a stream keeps
//! its slot until the writer has taken its last frame, and a producer never has more than its
//! window waiting to be written, whatever credit the peer grants without reading.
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
    assert!(
        observed.sent() <= most,
        "the agent produced {} values for a peer that read none of them; at most {most} may \
         wait",
        observed.sent()
    );
}
