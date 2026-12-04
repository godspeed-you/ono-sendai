//! What a listening agent writes down about who reached it (v0.4.1 §14.1, §14.2).
//!
//! §14.1 lists the events, §14.2 lists the fields, and the last sentence of §14.2 is the one that
//! decides the shape of the record: events "MUST NOT include private keys, full secret environment
//! values or unredacted credentials from provider payloads". So the last case here feeds the agent
//! a provider payload with a credential in it and greps the whole audit stream for the secret.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::sync::{Arc, Mutex};

use ono_core::ErrorCode;
use ono_protocol::{
    ActRequest, ActionGrant, AuditEvent, AuditKind, AuditSink, AuthorizedClient, AuthorizedClients,
    HostKey, Identity, RemoteMessage, RemoteQuery, ServerAuthorization, UnauthenticatedTransport,
};
use ono_remote::{AgentConfig, RemoteLink, serve_registry};
use ono_value::SchemaId;

mod common;
use common::fixture::{FixtureObserved, fixture_registry};
use common::{client_config, within};

/// The audit stream, kept in memory so a test can read it back.
#[derive(Debug, Default)]
struct Recorded {
    lines: Mutex<Vec<String>>,
    events: Mutex<Vec<(AuditKind, String, Option<String>, Option<ErrorCode>)>>,
}

impl Recorded {
    fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .expect("the recorder is not poisoned")
            .clone()
    }

    fn kinds(&self) -> Vec<AuditKind> {
        self.events
            .lock()
            .expect("the recorder is not poisoned")
            .iter()
            .map(|(kind, _, _, _)| *kind)
            .collect()
    }

    fn of(&self, kind: AuditKind) -> Vec<(String, Option<String>, Option<ErrorCode>)> {
        self.events
            .lock()
            .expect("the recorder is not poisoned")
            .iter()
            .filter(|(recorded, _, _, _)| *recorded == kind)
            .map(|(_, id, capability, code)| (id.clone(), capability.clone(), *code))
            .collect()
    }
}

impl AuditSink for Recorded {
    fn record(&self, event: &AuditEvent) {
        self.lines
            .lock()
            .expect("the recorder is not poisoned")
            .push(event.render());
        self.events
            .lock()
            .expect("the recorder is not poisoned")
            .push((
                event.kind(),
                event.connection_id().to_owned(),
                event.requested_capability().map(ToOwned::to_owned),
                event.error_code(),
            ));
    }
}

fn client_key() -> HostKey {
    HostKey::new("ed25519", *b"the-audit-suite-client-pub-key--")
}

fn stranger_key() -> HostKey {
    HostKey::new("ed25519", *b"a-stranger-nobody-authorized----")
}

/// A listening agent whose policy is `store`, serving one connection from a peer proving `proves`.
struct Watched {
    link: Option<RemoteLink>,
    audit: Arc<Recorded>,
    refusal: Option<ono_value::ErrorValue>,
}

async fn connect_watched(store: AuthorizedClients, proves: Option<HostKey>) -> Watched {
    let (near, far) = tokio::io::duplex(16 * 1024);
    let audit = Arc::new(Recorded::default());
    let registry = fixture_registry(Arc::new(FixtureObserved::default()));
    let config = AgentConfig::new(registry)
        .with_identity(Identity::new("remote-user"))
        .with_authorization(ServerAuthorization::Store(Arc::new(store)))
        .with_action_capability("process", "stop", "process.signal")
        .with_audit(Arc::clone(&audit) as ono_protocol::Audit)
        .with_source_address("127.0.0.1:54321");
    let mut listening = UnauthenticatedTransport::new(far);
    if let Some(key) = proves {
        listening = listening.with_peer_key(key);
    }
    tokio::spawn(async move { serve_registry(listening, config).await });
    let outcome = within(RemoteLink::connect(
        UnauthenticatedTransport::new(near),
        client_config(),
    ))
    .await;
    match outcome {
        Ok(link) => Watched {
            link: Some(link),
            audit,
            refusal: None,
        },
        Err(refusal) => Watched {
            link: None,
            audit,
            refusal: Some(refusal),
        },
    }
}

/// The identity of one process on the fixture's far side.
fn process_object(pid: i128) -> ono_provider_api::ObjectId {
    ono_provider_api::ObjectId::new(
        SchemaId::new("ono.process", 1),
        [ono_value::Value::Int(pid)],
    )
}

fn observer() -> AuthorizedClients {
    AuthorizedClients::of([
        AuthorizedClient::observing(client_key().fingerprint()).with_label("watcher")
    ])
}

fn actor() -> AuthorizedClients {
    AuthorizedClients::of([AuthorizedClient::observing(client_key().fingerprint())
        .with_label("deployer")
        .with_actions(["process.signal".parse::<ActionGrant>().unwrap()])])
}

#[tokio::test]
async fn should_emit_a_structured_event_for_every_connection_lifecycle_step() {
    // Accepted, an action requested, an authorization denial, and the disconnect: four of
    // §14.1's eight on one connection, driven end to end rather than constructed by hand.
    let watched = connect_watched(actor(), Some(client_key())).await;
    let link = watched.link.expect("the authorized client is served");

    let _ = link
        .act(
            &ActRequest::new("process", "stop", process_object(4419))
                .with_argument("signal", ono_value::Value::string("TERM")),
        )
        .await;
    drop(link);
    common::settle().await;

    let kinds = watched.audit.kinds();
    assert!(
        kinds.contains(&AuditKind::ConnectionAccepted),
        "§14.1: a successful authenticated connection is recorded, got {kinds:?}"
    );
    assert!(
        kinds.contains(&AuditKind::ActionRequested),
        "§14.1: an action execution request for an authorized action is recorded, got {kinds:?}"
    );
    assert!(
        kinds.contains(&AuditKind::ClientDisconnected),
        "§14.1: a client disconnect is recorded, got {kinds:?}"
    );

    // §14.2's field set, on every line, with `-` where a field does not apply — a shape a script
    // can cut without knowing which event it is reading.
    for line in watched.audit.lines() {
        for field in [
            "event=",
            "connection_id=",
            "peer_fingerprint=",
            "peer_label=",
            "source_address=",
            "protocol_version=",
            "requested_capability=",
            "result=",
            "error_code=",
            "timestamp=",
        ] {
            assert!(line.contains(field), "§14.2 requires `{field}`, got {line}");
        }
        assert!(
            line.contains("source_address=127.0.0.1:54321"),
            "the source address travels from the listener into every event, got {line}"
        );
    }
}

#[tokio::test]
async fn should_record_the_refusal_of_a_client_nobody_authorized() {
    let watched = connect_watched(observer(), Some(stranger_key())).await;
    assert_eq!(
        watched
            .refusal
            .as_ref()
            .expect("the stranger is refused")
            .code(),
        ErrorCode::RemoteUnauthorized
    );

    let refused = watched.audit.of(AuditKind::UnknownClientRefused);
    assert_eq!(
        refused.len(),
        1,
        "§14.1: an unknown/unapproved client refusal is one event, got {refused:?}"
    );
    assert_eq!(refused[0].2, Some(ErrorCode::RemoteUnauthorized));
    assert!(
        watched
            .audit
            .lines()
            .iter()
            .any(|line| line.contains(&stranger_key().fingerprint().to_string())),
        "§53.3: the fingerprint is public identity material, and it is what an operator adds"
    );
}

#[tokio::test]
async fn should_record_a_client_that_proved_no_key_as_a_verification_failure() {
    let watched = connect_watched(observer(), None).await;
    assert_eq!(
        watched
            .refusal
            .as_ref()
            .expect("a peer that proved nothing is refused")
            .code(),
        ErrorCode::RemoteUnauthenticated
    );
    assert_eq!(
        watched.audit.of(AuditKind::ClientVerificationFailed).len(),
        1,
        "§14.1: a client-certificate verification failure is its own event class"
    );
}

#[tokio::test]
async fn should_carry_the_fingerprint_and_the_decision_on_every_authorization_event() {
    let watched = connect_watched(observer(), Some(client_key())).await;
    let link = watched.link.expect("the observer is served");

    let refused = link
        .act(&ActRequest::new("process", "stop", process_object(4419)))
        .await
        .expect_err("an observer may not act");
    assert_eq!(refused.code(), ErrorCode::RemoteCapabilityDenied);
    common::settle().await;

    let denials = watched.audit.of(AuditKind::AuthorizationDenied);
    assert_eq!(denials.len(), 1, "one denial, one event, got {denials:?}");
    assert_eq!(
        denials[0].1.as_deref(),
        Some("process.signal"),
        "§14.2 names `requested_capability` among the fields, got {denials:?}"
    );
    assert_eq!(denials[0].2, Some(ErrorCode::RemoteCapabilityDenied));

    let expected = client_key().fingerprint().to_string();
    for line in watched.audit.lines() {
        assert!(
            line.contains(&expected) || line.contains("peer_fingerprint=-"),
            "an event about a connection carries the key that connection proved, got {line}"
        );
        assert!(
            line.contains("peer_label=watcher") || line.contains("peer_label=-"),
            "§14.2: the peer label travels where one is known, got {line}"
        );
    }
}

#[tokio::test]
async fn should_never_write_key_material_or_payload_bytes_into_an_audit_event() {
    // Two kinds of secret meet the agent on one connection: a value the *caller* sent, in an
    // action argument, and the values the *provider* produced, in the records it answered with.
    // §14.2 forbids both from reaching an audit event, and the record type has no field either
    // could occupy — which is what makes the grep below worth running.
    let watched = connect_watched(actor(), Some(client_key())).await;
    let link = watched.link.expect("the authorized client is served");

    let mut processes = link
        .protocol()
        .query(&RemoteQuery::target("process"))
        .expect("the client may read");
    let mut seen = 0;
    while let Some(message) = within(processes.recv()).await {
        if matches!(message, RemoteMessage::Value(_)) {
            seen += 1;
        }
    }
    assert!(
        seen > 0,
        "the fixture answered nothing, so nothing was audited about it"
    );

    let _ = link
        .act(
            &ActRequest::new("process", "stop", process_object(4419))
                .with_argument("signal", ono_value::Value::string("hunter2")),
        )
        .await;
    drop(link);
    common::settle().await;

    let stream = watched.audit.lines().join("\n");
    for secret in [
        // The caller's argument, the provider's payload, and what key material would look like.
        "hunter2",
        "nginx",
        "portd",
        "BEGIN PRIVATE KEY",
        "the-audit-suite-client-pub-key",
    ] {
        assert!(
            !stream.contains(secret),
            "§14.2: an audit event carries no payload, no argument and no key material, and \
             `{secret}` appeared in:\n{stream}"
        );
    }
    assert!(
        stream.contains("event=connection.accepted") && stream.contains("event=action.requested"),
        "the stream is not empty, so the grep above tested something: {stream}"
    );
}

#[tokio::test]
async fn should_name_every_event_class_the_specification_lists() {
    // §14.1's eight bullets are a closed set, and the names are what an operator greps for.
    let names: Vec<&str> = AuditKind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(
        names,
        [
            "connection.accepted",
            "connection.unknown_client_refused",
            "connection.client_verification_failed",
            "authorization.denied",
            "connection.limit_denied",
            "connection.protocol_mismatch",
            "connection.disconnected",
            "action.requested",
        ]
    );
}

/// Set in the copy of this test binary that serves one connection with the agent's own sink.
const SERVE_WITH_THE_STDERR_SINK: &str = "ONO_AUDIT_SUITE_STDERR_SINK";

/// A target name a peer chose: an OSC title write, BEL, a one-character C1 CSI, a bidi override,
/// and a newline followed by what would read as a second audit line.
const HOSTILE_TARGET: &str =
    "x\u{1b}]0;pwned\u{7}\u{9b}6n\u{202e}\nono-audit event=connection.accepted result=forged";

#[tokio::test]
async fn should_write_one_inert_audit_line_for_a_hostile_target_a_peer_asked_for() {
    // v0.7 §32.1 and review SEC-6: the target name of a refused query is the peer's text, and the
    // listening agent's own sink writes the event to its standard error — the operator's terminal
    // when the agent runs in the foreground. The line is one line, and nothing in it acts on a
    // terminal. The sink is the real one, so this test binary runs again with it serving one
    // connection, and its standard error is read here.
    if std::env::var_os(SERVE_WITH_THE_STDERR_SINK).is_some() {
        let (near, far) = tokio::io::duplex(16 * 1024);
        let blind =
            AuthorizedClients::of([
                AuthorizedClient::observing(client_key().fingerprint()).with_observe(false)
            ]);
        let config = AgentConfig::new(fixture_registry(Arc::new(FixtureObserved::default())))
            .with_identity(Identity::new("remote-user"))
            .with_authorization(ServerAuthorization::Store(Arc::new(blind)))
            .with_audit(Arc::new(ono_remote::StderrAudit) as ono_protocol::Audit)
            .with_source_address("127.0.0.1:54321");
        let listening = UnauthenticatedTransport::new(far).with_peer_key(client_key());
        tokio::spawn(async move { serve_registry(listening, config).await });
        let link = within(RemoteLink::connect(
            UnauthenticatedTransport::new(near),
            client_config(),
        ))
        .await
        .expect("the client is served");
        if let Ok(mut answers) = link.protocol().query(&RemoteQuery::target(HOSTILE_TARGET)) {
            while within(answers.recv()).await.is_some() {}
        }
        drop(link);
        common::settle().await;
    } else {
        let ran = std::process::Command::new(std::env::current_exe().expect("this test binary"))
            .args([
                "--exact",
                "should_write_one_inert_audit_line_for_a_hostile_target_a_peer_asked_for",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(SERVE_WITH_THE_STDERR_SINK, "1")
            .output()
            .expect("the test binary runs again");
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "the serving copy passed: {stderr}");
        let denial: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains("event=authorization.denied"))
            .collect();
        assert_eq!(denial.len(), 1, "one denial, one line: {stderr:?}");
        assert!(
            denial[0].contains("\\u{1b}]0;pwned"),
            "the target the peer asked for is shown as text: {stderr:?}"
        );
        for raw in ["\u{1b}", "\u{7}", "\u{9b}", "\u{202e}"] {
            assert!(
                !stderr.contains(raw),
                "{raw:?} reached standard error raw: {stderr:?}"
            );
        }
        assert!(
            stderr
                .lines()
                .filter(|line| !line.trim().is_empty())
                .all(|line| line.starts_with("ono-audit event=")
                    && !line.starts_with("ono-audit event=connection.accepted result=forged")),
            "every line is one audit event, none of them forged: {stderr:?}"
        );
    }
}

/// Splits an audit line into its `key=value` fields the way a reader does: fields are separated
/// by one space, and a value that opens with a double quote runs to its closing quote, inside
/// which `\"` and `\\` stand for a quote and a backslash.
fn fields_of(line: &str) -> Vec<(String, String)> {
    let mut rest = line
        .strip_prefix("ono-audit ")
        .unwrap_or_else(|| panic!("an audit line opens with `ono-audit `: {line}"));
    let mut fields = Vec::new();
    while !rest.is_empty() {
        let (key, after) = rest
            .split_once('=')
            .unwrap_or_else(|| panic!("a field without `=` in {line}"));
        let mut value = String::new();
        let mut characters = after.char_indices();
        let end = if after.starts_with('"') {
            characters.next();
            let mut closed = None;
            while let Some((index, character)) = characters.next() {
                match character {
                    '\\' => {
                        let (_, escaped) = characters
                            .next()
                            .unwrap_or_else(|| panic!("a dangling escape in {line}"));
                        if escaped != '"' && escaped != '\\' {
                            value.push('\\');
                        }
                        value.push(escaped);
                    }
                    '"' => {
                        closed = Some(index + 1);
                        break;
                    }
                    other => value.push(other),
                }
            }
            closed.unwrap_or_else(|| panic!("an unclosed quote in {line}"))
        } else {
            let end = after.find(' ').unwrap_or(after.len());
            value.push_str(&after[..end]);
            end
        };
        fields.push((key.to_owned(), value));
        rest = after[end..].strip_prefix(' ').unwrap_or(&after[end..]);
    }
    fields
}

#[tokio::test]
async fn should_keep_a_peer_chosen_target_inside_its_own_field_when_it_holds_spaces_and_equals_signs()
 {
    // #333: the target of a refused query is the peer's text, and it is written into a line of
    // space-separated `key=value` fields. Whatever it holds, the line still reads back as exactly
    // §14.2's ten fields, with the decision and the peer the agent actually saw, and the target as
    // one value.
    let forged = format!(
        "process result=allowed peer_fingerprint={}",
        stranger_key().fingerprint()
    );
    let blind = AuthorizedClients::of([
        AuthorizedClient::observing(client_key().fingerprint()).with_observe(false)
    ]);
    let watched = connect_watched(blind, Some(client_key())).await;
    let link = watched.link.expect("the client is served");
    if let Ok(mut answers) = link.protocol().query(&RemoteQuery::target(forged.clone())) {
        while within(answers.recv()).await.is_some() {}
    }
    drop(link);
    common::settle().await;

    let lines = watched.audit.lines();
    let denial = lines
        .iter()
        .find(|line| line.contains("event=authorization.denied"))
        .unwrap_or_else(|| panic!("the refused query is recorded: {lines:?}"));
    let fields = fields_of(denial);
    let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "event",
            "connection_id",
            "peer_fingerprint",
            "peer_label",
            "source_address",
            "protocol_version",
            "requested_capability",
            "result",
            "error_code",
            "timestamp",
        ],
        "a peer-chosen target added, removed or reordered fields: {denial}"
    );
    let value = |wanted: &str| {
        fields
            .iter()
            .find(|(key, _)| key == wanted)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        value("result").as_deref(),
        Some("denied"),
        "the decision is the agent's: {denial}"
    );
    assert_eq!(
        value("peer_fingerprint"),
        Some(client_key().fingerprint().to_string()),
        "the peer is the key that connection proved: {denial}"
    );
    assert_eq!(
        value("requested_capability"),
        Some(format!("get {forged}")),
        "the target the peer asked for is one value, whole: {denial}"
    );
}
