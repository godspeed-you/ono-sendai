//! What a listening agent will and will not hold (v0.4.1 spec §12, Appendix A; issues #51–#54,
//! #56, #57).
//!
//! §12 is one section with six parts, and they are one subject: an agent a person exposed on a
//! network is a service strangers can reach, so every dimension in which a stranger could make it
//! grow has a ceiling. §12.4 says where the ceilings live — *"Their defaults MUST be centralized
//! in one `Limits` contract"* — and §52.2 says why that matters:
//!
//! > A number such as `max_connections = 32` MUST not be independently typed into five files if
//! > one contract can generate the others.
//!
//! So this suite asks two kinds of question. The first is contractual: does the one contract carry
//! Appendix A's numbers, and can any constructor reach past them? The second is behavioural: with
//! the ceilings set low enough to reach in a test, does the agent refuse the connection over the
//! line, keep serving the ones under it, and give the slot back when one ends?
//!
//! Everything runs on the loopback interface with keys the test generates, so the suite needs no
//! network, no certificate authority and no fixture host.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_protocol::Limits;

/// The registry that owns every hardening number (`docs/contracts/hardening/limits.yaml`).
fn limits_registry() -> serde_yaml_ng::Value {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/contracts/hardening/limits.yaml"),
    )
    .expect("docs/contracts/hardening/limits.yaml is the registry of v0.4.1 section 52.1");
    serde_yaml_ng::from_str(&text).expect("the registry is YAML")
}

/// The registry that says what enforces each connection ceiling
/// (`docs/contracts/hardening/remote_limits.yaml`).
fn remote_registry() -> serde_yaml_ng::Value {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/contracts/hardening/remote_limits.yaml"),
    )
    .expect("docs/contracts/hardening/remote_limits.yaml is the `remote_limits` registry of §52.1");
    serde_yaml_ng::from_str(&text).expect("the registry is YAML")
}

/// One row of `limits.yaml`, by its key.
fn row(registry: &serde_yaml_ng::Value, key: &str) -> serde_yaml_ng::Value {
    registry["limits"]
        .as_sequence()
        .expect("the registry declares a `limits` sequence")
        .iter()
        .find(|entry| entry["key"].as_str() == Some(key))
        .unwrap_or_else(|| panic!("`{key}` is declared in docs/contracts/hardening/limits.yaml"))
        .clone()
}

fn default_of(registry: &serde_yaml_ng::Value, key: &str) -> u64 {
    row(registry, key)["default"]
        .as_u64()
        .expect("a limit's default is a whole number in base units (Appendix A)")
}

fn max_of(registry: &serde_yaml_ng::Value, key: &str) -> u64 {
    row(registry, key)["max"]
        .as_u64()
        .expect("a limit declares the largest value it accepts (section 55.2)")
}

#[test]
fn should_read_every_connection_ceiling_from_the_one_limits_contract() {
    let registry = limits_registry();
    let limits = Limits::default();

    assert_eq!(
        u64::from(limits.max_connections()),
        default_of(&registry, "limits.remote_connections"),
        "v0.4.1 §12.1 and Appendix A fix the concurrent-connection ceiling, and §52.2 forbids a \
         second copy of it: the contract must answer what the registry declares"
    );
    assert_eq!(
        u64::from(limits.max_pending_handshakes()),
        default_of(&registry, "limits.remote_pending_handshakes"),
        "§12.2's pending-handshake ceiling comes from the registry"
    );
    assert_eq!(
        u64::from(limits.max_connections_per_client()),
        default_of(&registry, "limits.remote_connections_per_client"),
        "§12.3's per-fingerprint ceiling comes from the registry"
    );
    assert_eq!(
        u64::try_from(limits.handshake_timeout().as_millis()).unwrap(),
        default_of(&registry, "limits.remote_handshake_timeout_ms"),
        "§12.2's handshake timeout comes from the registry"
    );

    // §52.1 names `remote_limits` as a registry of its own. It carries the semantics of the
    // enforcement — what refuses, with which code, under which audit event — and deliberately no
    // numbers, because a number in two files is the defect §52.2 names.
    let remote = remote_registry();
    let ceilings = remote["ceilings"]
        .as_sequence()
        .expect("the remote registry declares a `ceilings` sequence")
        .clone();
    assert_eq!(
        ceilings.len(),
        4,
        "§12.1, §12.2 and §12.3 between them fix four connection ceilings"
    );
    for ceiling in &ceilings {
        let key = ceiling["limit_key"]
            .as_str()
            .expect("every ceiling names the `limits.*` key that holds its number");
        // Fails loudly if the key is not declared next door.
        let _ = row(&registry, key);
        assert!(
            ceiling.get("default").is_none() && ceiling.get("min").is_none(),
            "`{key}` must carry no number here: §52.2 gives a number one home and it is \
             limits.yaml"
        );
        assert_eq!(
            ceiling["enforced_by"].as_str(),
            Some("ono-remote"),
            "the registry says which component enforces the ceiling (§52.3)"
        );
    }
}

/// The figure a fixed bound's row in `limits.yaml` states.
fn fixed_bound(registry: &serde_yaml_ng::Value, key: &str) -> u64 {
    registry["fixed_bounds"]
        .as_sequence()
        .expect("limits.yaml declares its fixed bounds")
        .iter()
        .find(|row| row["key"].as_str() == Some(key))
        .unwrap_or_else(|| panic!("`{key}` is declared as a fixed bound in limits.yaml"))["value"]
        .as_u64()
        .expect("a fixed bound states its figure in base units")
}

#[test]
fn should_register_every_fixed_protocol_bound_with_the_figure_the_code_enforces() {
    // v0.4.1 §12.4: stream and credit limits are centralized in one `Limits` contract, and §52.2
    // gives every number one written-down home (review R2R-7). The bounds no operator sets are
    // rows of their own, and each is the figure the code holds.
    let registry = limits_registry();
    let limits = Limits::default();
    let millis = |duration: Duration| u64::try_from(duration.as_millis()).expect("fits");
    let expected: [(&str, u64); 13] = [
        (
            "protocol.max_frame_payload",
            limits.max_frame_payload() as u64,
        ),
        ("protocol.max_value_depth", limits.max_value_depth() as u64),
        ("protocol.max_streams", limits.max_streams() as u64),
        ("protocol.max_credit", u64::from(limits.max_credit())),
        (
            "protocol.default_credit",
            u64::from(ono_protocol::DEFAULT_CREDIT),
        ),
        (
            "protocol.max_uncredited_frames",
            limits.max_uncredited_frames() as u64,
        ),
        (
            "protocol.write_deadline_ms",
            millis(limits.write_deadline()),
        ),
        (
            "remote.max_lingering_refusals",
            ono_remote::MAX_LINGERING_REFUSALS as u64,
        ),
        (
            "remote.max_pending_handshakes_per_source",
            u64::from(ono_remote::MAX_PENDING_HANDSHAKES_PER_SOURCE),
        ),
        (
            "remote.first_byte_timeout_ms",
            millis(ono_remote::FIRST_BYTE_TIMEOUT),
        ),
        (
            "remote.store_lock_wait_ms",
            millis(ono_protocol::STORE_LOCK_WAIT),
        ),
        (
            "remote.max_refusal_message_bytes",
            ono_protocol::MAX_REFUSAL_MESSAGE as u64,
        ),
        (
            "spatial.max_reported_hosts",
            ono_spatial_core::space::MAX_REPORTED_HOSTS as u64,
        ),
    ];
    for (key, figure) in expected {
        assert_eq!(
            fixed_bound(&registry, key),
            figure,
            "`{key}`: the registry states the figure the code enforces (§52.2)"
        );
    }
    // The stream bounds an agent enforces on a connection point at those rows, as the ceilings
    // point at theirs.
    let remote = remote_registry();
    for bound in remote["stream_bounds"]
        .as_sequence()
        .expect("remote_limits.yaml declares the stream bounds")
    {
        let key = bound["bound_key"]
            .as_str()
            .expect("a stream bound names its row");
        let _ = fixed_bound(&registry, key);
        assert!(bound.get("value").is_none(), "`{key}` holds no number here");
    }
}

#[test]
fn should_offer_no_production_constructor_that_leaves_a_limit_unbounded() {
    // §12.4: "No code path may construct an effectively unlimited `Limits` instance for a network
    // listener in production." The guarantee that needs no reviewer is the one the type makes:
    // every setter clamps into the range the registry declares, so the unlimited value cannot be
    // written down (ADR-0453's pattern).
    let registry = limits_registry();

    let reached_for_the_sky = Limits::default()
        .with_max_connections(u32::MAX)
        .with_max_pending_handshakes(u32::MAX)
        .with_max_connections_per_client(u32::MAX)
        .with_handshake_timeout(Duration::MAX)
        .with_max_frame_payload(usize::MAX)
        .with_max_value_depth(usize::MAX)
        .with_max_streams(usize::MAX)
        .with_max_credit(u32::MAX);

    assert_eq!(
        u64::from(reached_for_the_sky.max_connections()),
        max_of(&registry, "limits.remote_connections")
    );
    assert_eq!(
        u64::from(reached_for_the_sky.max_pending_handshakes()),
        max_of(&registry, "limits.remote_pending_handshakes")
    );
    assert_eq!(
        u64::from(reached_for_the_sky.max_connections_per_client()),
        max_of(&registry, "limits.remote_connections_per_client")
    );
    assert_eq!(
        u64::try_from(reached_for_the_sky.handshake_timeout().as_millis()).unwrap(),
        max_of(&registry, "limits.remote_handshake_timeout_ms")
    );

    // And the wire bounds of §12.4's first sentence, which stay enforced: a frame ceiling of
    // four gibibytes is unlimited in every sense that matters to a listener.
    assert!(
        reached_for_the_sky.max_frame_payload() <= ono_protocol::MAX_FRAME_PAYLOAD,
        "a frame ceiling cannot be raised past the one the protocol declares"
    );
    assert!(reached_for_the_sky.max_value_depth() <= ono_protocol::MAX_VALUE_DEPTH);
    assert!(reached_for_the_sky.max_streams() <= ono_protocol::MAX_STREAMS);
    assert!(reached_for_the_sky.max_credit() <= ono_protocol::MAX_CREDIT);

    // A floor as well as a ceiling: a zero connection limit would turn the listener off silently,
    // and §2.3 wants a boundary that refuses rather than one that disappears (ADR-0456).
    let floored = Limits::default()
        .with_max_connections(0)
        .with_max_pending_handshakes(0)
        .with_max_connections_per_client(0)
        .with_handshake_timeout(Duration::ZERO);
    assert_eq!(floored.max_connections(), 1);
    assert_eq!(floored.max_pending_handshakes(), 1);
    assert_eq!(floored.max_connections_per_client(), 1);
    assert!(floored.handshake_timeout() >= Duration::from_millis(100));
}

// --- the listening agent, under its ceilings (§12.1, §12.2, §12.3, §12.5, §12.6) --------------

mod common;

use std::sync::Arc;

use common::fixture::{FixtureObserved, fixture_registry, fixture_schemas};
use common::within;
use ono_core::ErrorCode;
use ono_protocol::{
    AuthorizedClient, AuthorizedClients, ClientConfig, Identity, TrustPolicy, TrustStore,
};
use ono_remote::{
    AgentConfig, ConnectionRegistry, ListeningAgent, PeerIdentity, RemoteLink, TlsListener,
    tls_connect, tls_connect_over,
};
use tokio::io::AsyncReadExt as _;

/// The audit sink a test reads, so a refusal is proved to be recorded and not only made.
#[derive(Debug, Default)]
struct Recording {
    lines: std::sync::Mutex<Vec<String>>,
}

impl ono_protocol::AuditSink for Recording {
    fn record(&self, event: &ono_protocol::AuditEvent) {
        self.lines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.render());
    }
}

impl Recording {
    /// Every line recorded so far.
    fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// What a test drives: where the agent is, what it is holding, and what it may be told to serve.
struct Agent {
    address: String,
    connections: Arc<ConnectionRegistry>,
    /// What the agent wrote down about the decisions it made (§14.1).
    audit: Arc<Recording>,
    /// The store the agent re-reads: replacing it is how a test revokes a client (§12.5).
    store: Arc<std::sync::Mutex<AuthorizedClients>>,
    host: ono_protocol::HostKey,
    task: tokio::task::JoinHandle<ono_value::ErrorValue>,
}

impl Drop for Agent {
    /// Every listener a test starts is stopped by the test: a leaked accept loop outlives the
    /// suite that made it.
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// An agent on a loopback port the system chooses, serving the fixture registry under `limits`.
async fn listening(limits: ono_protocol::Limits, authorized: &[&PeerIdentity]) -> Agent {
    let store = Arc::new(std::sync::Mutex::new(store_of(authorized)));
    let reading = Arc::clone(&store);
    listening_to(limits, store, move || {
        Ok(reading
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    })
    .await
}

/// An agent that reads its authorization store from `source`, however that store came to be.
async fn listening_to(
    limits: ono_protocol::Limits,
    store: Arc<std::sync::Mutex<AuthorizedClients>>,
    source: impl Fn() -> Result<AuthorizedClients, ono_value::ErrorValue> + Send + Sync + 'static,
) -> Agent {
    let identity = PeerIdentity::generate().expect("a host identity is generated");
    let host = identity.peer_key();
    let listener = TlsListener::bind("127.0.0.1:0", &identity)
        .await
        .expect("a loopback listener binds");
    let address = listener
        .local_addr()
        .expect("the system reports the port it chose")
        .to_string();
    let audit = Arc::new(Recording::default());
    let registry = fixture_registry(Arc::new(FixtureObserved::default()));
    let agent = ListeningAgent::new(
        listener,
        AgentConfig::new(registry).with_identity(Identity::new("remote-user")),
    )
    .with_limits(limits)
    .with_audit(Arc::clone(&audit) as ono_protocol::Audit)
    .with_authorization_source(source);
    let connections = agent.connections();
    let task = tokio::spawn(agent.run());
    Agent {
        address,
        connections,
        audit,
        store,
        host,
        task,
    }
}

/// The store that authorizes exactly these client keys to observe (§9.4's default grant).
fn store_of(authorized: &[&PeerIdentity]) -> AuthorizedClients {
    AuthorizedClients::of(
        authorized
            .iter()
            .map(|identity| AuthorizedClient::observing(identity.fingerprint())),
    )
}

/// Opens one authenticated link to `agent` as `client`.
async fn link(agent: &Agent, client: &PeerIdentity) -> Result<RemoteLink, ono_value::ErrorValue> {
    let transport = tls_connect(&agent.address, client).await?;
    negotiate(agent, transport).await
}

/// Says hello over a transport that has already completed mutual TLS with `agent`.
///
/// Split from [`link`] so a test can hold a connection between the two halves of the handshake,
/// which is where a slow client — or a loaded machine — leaves it.
async fn negotiate(
    agent: &Agent,
    transport: impl ono_protocol::Transport,
) -> Result<RemoteLink, ono_value::ErrorValue> {
    let store = TrustStore::in_memory();
    store
        .pin("testbox", &agent.host)
        .expect("the key is pinned");
    RemoteLink::connect(
        transport,
        ClientConfig::new("testbox")
            .with_schemas(fixture_schemas())
            .with_trust_store(store)
            .with_trust_policy(TrustPolicy::Pinned)
            .with_identity(Identity::new("tester")),
    )
    .await
}

/// Whether `link` can still read objects from the far side.
async fn still_serves(link: &RemoteLink) -> bool {
    let mut registry = ono_provider_api::ProviderRegistry::new();
    link.register_into(&mut registry);
    let Ok(mut stream) = registry.snapshot(&ono_provider_api::Query::target("process")) else {
        return false;
    };
    let mut values = 0;
    while let Some(event) = within(stream.recv()).await {
        if let ono_pipeline::StreamEvent::Value(_) = event {
            values += 1;
        }
    }
    values > 0
}

/// Waits for a condition the agent reaches on its own, or fails the test.
///
/// A condition rather than a duration: ADR-0459 and ADR-0252 both say what a timing assertion is
/// worth on a loaded machine. What is asserted is *that* the agent lets the slot go, never how
/// many milliseconds it took.
async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    for _ in 0..2_000 {
        if condition() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the agent never reached the state this test is about: {what}");
}

/// The loopback address `127.0.0.{host}`, as a source a test connects from.
///
/// Linux routes the whole of 127.0.0.0/8 to the loopback interface, so each is a source of its own
/// without any configuration — which is what the per-source pending bound (ADR-1415) counts by.
fn loopback(host: usize) -> std::net::SocketAddr {
    let host = u8::try_from(host).expect("a loopback host number fits in one octet");
    std::net::SocketAddr::from(([127, 0, 0, host], 0))
}

/// A TCP connection to the agent at `address`, made from `127.0.0.{host}`.
async fn connect_from(address: &str, host: usize) -> tokio::net::TcpStream {
    let socket = tokio::net::TcpSocket::new_v4().expect("a TCP socket");
    socket
        .bind(loopback(host))
        .expect("a loopback source address binds");
    socket
        .connect(address.parse().expect("the agent's address"))
        .await
        .expect("TCP is accepted by the kernel before Ono sees it")
}

/// As [`connect_from`], having sent the first byte of a TLS record and nothing more: a peer that
/// began its handshake and stalls inside it, past the first-byte deadline and up to the handshake
/// timeout.
async fn stalled_from(address: &str, host: usize) -> tokio::net::TcpStream {
    let mut stream = connect_from(address, host).await;
    // A peer the agent closed at accept may refuse the byte; that peer is not pending either way.
    let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &[0x16]).await;
    stream
}

#[tokio::test(flavor = "multi_thread")]
async fn should_refuse_the_connection_past_the_global_ceiling_and_keep_serving_the_rest() {
    // Appendix A's own figure, unchanged: thirty-two. Two client keys share it, because the
    // per-client ceiling is a different rule with a test of its own and would otherwise be the
    // one that refused first.
    let ceiling = ono_protocol::MAX_CONNECTIONS as usize;
    let first = PeerIdentity::generate().expect("a client identity is generated");
    let second = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default().with_max_connections_per_client(u32::MAX),
        &[&first, &second],
    )
    .await;

    let mut held = Vec::new();
    for index in 0..ceiling {
        let client = if index % 2 == 0 { &first } else { &second };
        held.push(
            within(link(&agent, client))
                .await
                .unwrap_or_else(|error| panic!("connection {index} is under the ceiling: {error}")),
        );
    }
    assert_eq!(agent.connections.live(), ceiling);

    let refused = within(link(&agent, &first))
        .await
        .expect_err("v0.4.1 §12.1: the thirty-third concurrent connection is refused");

    assert_eq!(
        refused.code(),
        ErrorCode::RemoteConnectionLimit,
        "§53.1 and §53.2: the refusal is a stable code a caller matches on, not a message, got \
         {refused:?}"
    );
    assert!(
        refused.message().contains(&ceiling.to_string()),
        "§54.1: a refusal says which boundary decided and what it was set to, got {refused:?}"
    );
    assert_eq!(
        agent.connections.live(),
        ceiling,
        "the refusal must not disturb the connections already established"
    );
    assert!(
        still_serves(&held[0]).await,
        "§12.1: the thirty-two established sessions keep serving while the thirty-third is \
         refused"
    );

    // §14.1's fifth bullet — "connection-limit denial" — declared by phase H2 and raised by
    // nothing until there was a ceiling to reach. The line carries the code the peer received,
    // so an operator reading the trail and a script reading the refusal see one decision.
    let denials: Vec<String> = agent
        .audit
        .lines()
        .into_iter()
        .filter(|line| line.contains("event=connection.limit_denied"))
        .collect();
    assert_eq!(
        denials.len(),
        1,
        "§14.1: the refusal is recorded once, as a connection-limit denial, got {:?}",
        agent.audit.lines()
    );
    assert!(
        denials[0].contains("error_code=remote.connection_limit"),
        "§14.2: the audit record carries the code the decision answered with, got {:?}",
        denials[0]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_release_a_slot_when_a_connection_closes() {
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default()
            .with_max_connections(2)
            .with_max_connections_per_client(u32::MAX),
        &[&client],
    )
    .await;

    let first = within(link(&agent, &client)).await.expect("the first fits");
    let second = within(link(&agent, &client))
        .await
        .expect("the second fits");
    within(link(&agent, &client))
        .await
        .expect_err("the third is over the ceiling");

    drop(first);
    until("the closed connection's slot is given back", || {
        agent.connections.live() == 1
    })
    .await;

    let third = within(link(&agent, &client))
        .await
        .expect("a ceiling that never released would be a listener that dies of its own traffic");
    assert!(still_serves(&third).await);
    assert!(still_serves(&second).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_refuse_a_seventeenth_pending_handshake() {
    // Appendix A's figure, and the cheapest attack there is: sixteen peers that complete TCP and
    // say nothing. Nothing here spends a byte of cryptography, which is exactly why the ceiling
    // is applied before any is spent (§12.2).
    //
    // Sixteen distinct sources, each inside a TLS handshake it began and never finishes: the
    // per-source bound and the first-byte deadline are other rules with tests of their own, and
    // either would otherwise be the one that let a peer go first (ADR-1415).
    let pending = ono_protocol::MAX_PENDING_HANDSHAKES as usize;
    let agent = listening(ono_protocol::Limits::default(), &[]).await;

    let mut silent = Vec::new();
    for peer in 0..pending {
        silent.push(stalled_from(&agent.address, 2 + peer).await);
    }
    until("sixteen peers are negotiating", || {
        agent.connections.pending() == pending
    })
    .await;

    let mut seventeenth = connect_from(&agent.address, 2 + pending).await;
    let mut nothing = [0u8; 1];
    let read = within(seventeenth.read(&mut nothing))
        .await
        .expect("the agent closes the connection rather than answering it");

    assert_eq!(
        read, 0,
        "§12.2: the seventeenth peer is dropped, because a peer that has not completed TLS has no \
         authenticated channel to be told anything over (§13.1)"
    );
    assert_eq!(
        agent.connections.pending(),
        pending,
        "the sixteen that were negotiating are still negotiating: the refusal is of the \
         seventeenth, not of everybody"
    );
    drop(silent);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_drop_a_handshake_that_has_not_completed_within_the_timeout() {
    // The timeout and the ceiling are two protections, not one. With a ceiling of one and a peer
    // that never speaks, the ceiling alone would close this agent to everyone for ever; the
    // timeout is what gives the slot back.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default()
            .with_max_pending_handshakes(1)
            // Since the deadline runs from accept and covers TLS *and* the hello (ADR-1057, as
            // amended), the legitimate client below must fit both into it: 200 ms did not on a
            // loaded two-core host. Two seconds still makes the silent peer the one let go.
            .with_handshake_timeout(std::time::Duration::from_secs(2)),
        &[&client],
    )
    .await;

    // From a source of its own, and inside the TLS handshake it began: what lets it go is the
    // handshake timeout, not the first-byte deadline (ADR-1415).
    let mut silent = stalled_from(&agent.address, 2).await;
    until("the silent peer is counted as negotiating", || {
        agent.connections.pending() == 1
    })
    .await;

    let mut nothing = [0u8; 1];
    let read = within(silent.read(&mut nothing))
        .await
        .expect("a peer that says nothing is disconnected rather than held");
    assert_eq!(
        read, 0,
        "§12.2: a peer that does not complete TLS plus Ono negotiation within the timeout MUST be \
         disconnected"
    );
    until("the timed-out peer's slot is given back", || {
        agent.connections.pending() == 0
    })
    .await;

    // And the slot is really usable again, which is the half a dropped socket does not prove.
    let served = within(link(&agent, &client))
        .await
        .expect("a legitimate client is not starved by a peer that said nothing");
    assert!(still_serves(&served).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_let_an_authorized_client_in_while_another_source_holds_connections_open() {
    // Issue #321, ADR-1415. §12.2's pending-handshake ceiling is the agent's, and it is reached
    // before anybody has proved who they are — so one source that opens as many connections as the
    // agent may negotiate at once, and holds them, must not be able to fill it. Each of this
    // source's connections begins a TLS handshake and stalls inside it, which the first-byte
    // deadline does not end; the handshake timeout is long, so nothing but the per-source bound can
    // be what keeps room for the client.
    let authorized = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default().with_handshake_timeout(Duration::from_secs(120)),
        &[&authorized],
    )
    .await;
    let ceiling = ono_protocol::MAX_PENDING_HANDSHAKES as usize;
    let per_source = ono_remote::MAX_PENDING_HANDSHAKES_PER_SOURCE as usize;

    let mut held = Vec::new();
    for _ in 0..ceiling {
        held.push(stalled_from(&agent.address, 2).await);
    }
    until("the holding source's connections are negotiating", || {
        agent.connections.pending() >= per_source
    })
    .await;

    // The authorized client dials from 127.0.0.1, another source.
    let link = within(link(&agent, &authorized)).await.expect(
        "#321: peers holding connections open from one source do not keep an authorized client \
         from another source from completing its handshake",
    );
    assert!(still_serves(&link).await);
    assert_eq!(
        agent.connections.pending(),
        per_source,
        "the holding source was still holding the connections the agent let it keep, and no more"
    );
    drop(held);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_close_a_peer_that_sends_nothing_long_before_the_handshake_timeout() {
    // Issue #321, ADR-1415: a client's ClientHello follows its connect at once, so a peer that has
    // sent nothing by the first-byte deadline is closed then. The handshake timeout here is two
    // minutes and every wait in this suite gives up after twenty seconds, so a peer let go at all
    // was let go by the first-byte deadline.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default()
            .with_max_pending_handshakes(1)
            .with_handshake_timeout(Duration::from_secs(120)),
        &[&client],
    )
    .await;

    let mut silent = connect_from(&agent.address, 2).await;
    until("the silent peer is counted as negotiating", || {
        agent.connections.pending() == 1
    })
    .await;
    let mut nothing = [0u8; 1];
    let read = within(silent.read(&mut nothing))
        .await
        .expect("a peer that sends nothing is closed, not held for the handshake timeout");
    assert_eq!(read, 0, "the agent closed the silent peer's connection");
    until("the silent peer's slot is given back", || {
        agent.connections.pending() == 0
    })
    .await;
    assert!(
        agent.audit.lines().iter().any(|line| {
            line.contains("event=connection.limit_denied")
                && line.contains("error_code=remote.handshake_timeout")
        }),
        "§14.1: the agent records why it let the peer go, got {:?}",
        agent.audit.lines()
    );

    let served = within(link(&agent, &client))
        .await
        .expect("the one pending slot is the client's again");
    assert!(still_serves(&served).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_refuse_a_fifth_connection_from_one_authenticated_fingerprint() {
    let per_client = ono_protocol::MAX_CONNECTIONS_PER_CLIENT as usize;
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(ono_protocol::Limits::default(), &[&client]).await;

    let mut held = Vec::new();
    for index in 0..per_client {
        held.push(
            within(link(&agent, &client))
                .await
                .unwrap_or_else(|error| panic!("connection {index} is under the ceiling: {error}")),
        );
    }

    let refused = within(link(&agent, &client))
        .await
        .expect_err("v0.4.1 §12.3: one fingerprint gets four connections");

    assert_eq!(refused.code(), ErrorCode::RemoteConnectionLimit);
    assert!(
        refused.message().contains(&per_client.to_string()),
        "a refusal says the figure it enforced, got {refused:?}"
    );
    assert!(
        still_serves(&held[0]).await,
        "the four this key already holds are undisturbed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_key_the_per_client_ceiling_on_the_fingerprint_rather_than_the_address() {
    // §11.3: "Loopback, RFC1918/private address space, Unix user identity inferred from source
    // port, source IP allowlists, or 'same LAN' MUST NOT substitute for cryptographic client
    // authentication." Both clients here dial from 127.0.0.1, on different source ports the
    // kernel chose. If the ceiling were keyed on where a connection came from, the second client
    // would be refused for the first client's traffic — and one client with two addresses would
    // walk past it.
    let first = PeerIdentity::generate().expect("a client identity is generated");
    let second = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default().with_max_connections_per_client(1),
        &[&first, &second],
    )
    .await;

    let held = within(link(&agent, &first))
        .await
        .expect("the first key's one connection");
    let refused = within(link(&agent, &first))
        .await
        .expect_err("the same key's second connection is over its own ceiling");
    assert_eq!(refused.code(), ErrorCode::RemoteConnectionLimit);

    let other = within(link(&agent, &second))
        .await
        .expect("a different key from the same address is a different client (§11.3, §12.3)");

    assert!(still_serves(&other).await);
    assert!(still_serves(&held).await);
    assert_eq!(agent.connections.live(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_keep_accepting_after_one_connection_fails() {
    // §12.6's three shapes of failure, all of them still in flight, and then the question that
    // matters: is the listener still a listener *while* they are?
    //
    // The stalling peer is what makes this a test rather than a formality. It holds a
    // pre-negotiation slot for the full ten-second handshake budget, so an agent that did its
    // TLS handshakes on the accept loop would serve nobody until it gave up on this one. The
    // assertion is not that the legitimate client was served quickly — it is that the stalling
    // peer was *still stalling* when the legitimate client was served.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let stranger = PeerIdentity::generate().expect("an unauthorized client identity");
    let agent = listening(ono_protocol::Limits::default(), &[&client]).await;

    // A peer that completes TCP, begins TLS and then stalls for its whole handshake budget, from a
    // source of its own (ADR-1415).
    let staller = stalled_from(&agent.address, 2).await;
    until("the stalling peer is counted as negotiating", || {
        agent.connections.pending() == 1
    })
    .await;

    // A peer that speaks nonsense where a TLS ClientHello belongs.
    {
        let mut garbage = tokio::net::TcpStream::connect(&agent.address)
            .await
            .expect("the agent accepts the connection");
        tokio::io::AsyncWriteExt::write_all(&mut garbage, b"GET / HTTP/1.1\r\n\r\n")
            .await
            .expect("the bytes are sent");
        let mut nothing = [0u8; 1];
        let _ = within(garbage.read(&mut nothing)).await;
    }

    // A peer that authenticates perfectly and is authorized for nothing.
    let refused = within(link(&agent, &stranger))
        .await
        .expect_err("an unlisted client is refused (§9.1)");
    assert_eq!(refused.code(), ErrorCode::RemoteUnauthorized);

    let served = within(link(&agent, &client)).await.expect(
        "§12.6: one malformed, unauthorized or slow client MUST NOT terminate the listener",
    );
    assert!(
        agent.connections.pending() >= 1,
        "the stalling peer must still have been stalling: a listener that had to finish with it \
         first is a listener one silent peer can close (§12.6)"
    );
    assert!(
        still_serves(&served).await,
        "the legitimate peer is served while three others are failing, which is the whole of §12.6"
    );
    drop(staller);
    until("every failed connection is let go of", || {
        agent.connections.live() == 1
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn should_leave_every_other_session_intact_when_one_connection_is_aborted() {
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(ono_protocol::Limits::default(), &[&client]).await;

    let doomed = within(link(&agent, &client)).await.expect("the first link");
    let survivor = within(link(&agent, &client))
        .await
        .expect("the second link");
    assert_eq!(agent.connections.live(), 2);

    // Gone without a goodbye: the transport is dropped mid-session, which is what a peer whose
    // process was killed looks like from here.
    drop(doomed);
    until("the aborted session is reaped", || {
        agent.connections.live() == 1
    })
    .await;

    assert!(
        still_serves(&survivor).await,
        "§12.6: the other sessions are intact, and the task count returns to baseline"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_terminate_an_established_session_when_its_authorization_is_revoked() {
    // §12.5: "Removing an authorized client MUST prevent all new connections immediately. The
    // reference implementation SHOULD also close existing direct-TCP connections for that
    // fingerprint within 5 seconds."
    let revoked = PeerIdentity::generate().expect("a client identity is generated");
    let kept = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(ono_protocol::Limits::default(), &[&revoked, &kept]).await;

    let doomed = within(link(&agent, &revoked))
        .await
        .expect("the first link");
    let survivor = within(link(&agent, &kept)).await.expect("the second link");
    assert_eq!(agent.connections.live(), 2);

    *agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = store_of(&[&kept]);

    until("the revoked client's live session is closed", || {
        agent.connections.live() == 1
    })
    .await;
    assert!(
        !still_serves(&doomed).await,
        "the session the operator revoked is over, not merely marked"
    );
    assert!(
        still_serves(&survivor).await,
        "revoking one client is not revoking the others"
    );
    within(link(&agent, &revoked))
        .await
        .expect_err("and the next connection from that key is refused (§12.5's MUST)");
}

#[tokio::test(flavor = "multi_thread")]
async fn should_refuse_a_never_authorized_client_with_a_refusal_even_when_a_revocation_sweep_runs_first()
 {
    // Issue #161. §12.5's sweep closes every live connection whose key the store no longer lists.
    // A client the store *never* listed is not a grant being withdrawn: it is being refused, and
    // §54.1 and §59.9 want that refusal to arrive. The interleaving that lost it on a loaded
    // machine — the sweep running between the peer's TLS handshake and its `Hello` — is forced
    // here rather than waited for: the stranger holds its connection until a sweep has provably
    // run. Since review SEC-3 a stranger is refused before it is admitted, and since R2R-5 at
    // once, from the key TLS proved: its refusal is written and its pending slot given back
    // before any sweep, and the refusal waits in its socket for its late `Hello`.
    let doomed = PeerIdentity::generate().expect("a client identity is generated");
    let kept = PeerIdentity::generate().expect("a client identity is generated");
    let stranger = PeerIdentity::generate().expect("an identity nobody authorized");
    let agent = listening(ono_protocol::Limits::default(), &[&doomed, &kept]).await;

    let pending = within(tls_connect(&agent.address, &stranger))
        .await
        .expect("mutual TLS completes: the stranger's key is real, only nobody authorized it");
    let stranger_fingerprint = stranger.fingerprint().to_string();
    until("the stranger is refused, and was never admitted", || {
        agent.connections.pending() == 0
            && agent.connections.live() == 0
            && agent.audit.lines().iter().any(|line| {
                line.contains("connection.unknown_client_refused")
                    && line.contains(&stranger_fingerprint)
            })
    })
    .await;

    // A grant that really is withdrawn, so the sweep has something to do and says that it did.
    let session = within(link(&agent, &doomed))
        .await
        .expect("the doomed client is authorized for now");
    *agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = store_of(&[&kept]);
    let doomed_fingerprint = doomed.fingerprint().to_string();
    until(
        "a revocation sweep has run over every live connection",
        || {
            agent.audit.lines().iter().any(|line| {
                line.contains("connection_id=revoked") && line.contains(&doomed_fingerprint)
            })
        },
    )
    .await;
    assert!(
        !still_serves(&session).await,
        "§12.5: the withdrawn grant's session is over — the sweep this test waited for is real"
    );

    let refused = within(negotiate(&agent, pending))
        .await
        .expect_err("§59.1: a client nobody authorized is refused");
    assert_eq!(
        refused.code(),
        ErrorCode::RemoteUnauthorized,
        "§54.1, §59.9: the stranger is told it is not authorized; a sweep that ran first must \
         not turn the refusal into a dropped socket (`remote.unreachable`), got {refused:?}"
    );
    assert!(
        !agent.audit.lines().iter().any(|line| {
            line.contains("connection_id=revoked") && line.contains(&stranger_fingerprint)
        }),
        "a client that was never granted anything has nothing revoked, got {:?}",
        agent.audit.lines()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_not_tell_a_refused_peer_where_the_agent_keeps_its_store() {
    // §9.2, §59.5: a store that will not parse authorizes nobody, and the agent refuses every
    // connection until it is repaired. The *operator* is told which file and which line; the
    // peer is told that the agent cannot read its policy — §59.1 allows it "minimal rejection
    // protocol data", and a directory on the agent's host is not that (ADR-1056).
    let directory =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("limits-unreadable-store");
    std::fs::create_dir_all(&directory).expect("a scratch directory");
    let path = directory.join("authorized_clients");
    std::fs::write(&path, "this is not an authorization entry\n").expect("the store is written");
    let reading = path.clone();
    let agent = listening_to(
        ono_protocol::Limits::default(),
        Arc::new(std::sync::Mutex::new(AuthorizedClients::empty())),
        move || AuthorizedClients::open(&reading),
    )
    .await;
    let client = PeerIdentity::generate().expect("a client identity is generated");

    let refused = within(link(&agent, &client))
        .await
        .expect_err("§9.2: a malformed store authorizes nobody");

    assert_eq!(refused.code(), ErrorCode::RemoteAuthorizationStoreInvalid);
    let told = format!("{refused:?}");
    for withheld in [
        path.display().to_string(),
        directory.display().to_string(),
        "limits-unreadable-store".to_owned(),
    ] {
        assert!(
            !told.contains(&withheld),
            "§59.1: the refused peer learned `{withheld}` about the agent's filesystem: {told}"
        );
    }
    assert_eq!(
        refused.metadata().get("denied_because"),
        Some(&ono_value::Value::string("authorization_store_malformed")),
        "refusals.yaml: which boundary decided still crosses the wire, got {refused:?}"
    );
    assert!(
        refused.message().contains("authorization"),
        "§54.1: the sentence still names the boundary, got {refused:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_tell_a_client_whose_handshake_timed_out_that_it_did() {
    // Issue #181. §12.2's deadline covers TLS *and* the Ono negotiation after it. A peer that
    // completed mutual TLS has a channel to be told over, and §54.1 wants it told which boundary
    // decided: `remote.handshake_timeout` (E1502), not a socket that closed for no stated reason.
    // The client here is one whose `Hello` is late — what a stalled process or a loaded machine
    // produces — and the test waits for the agent's own record of the decision rather than for a
    // duration.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default().with_handshake_timeout(std::time::Duration::from_secs(2)),
        &[&client],
    )
    .await;

    let late = within(tls_connect(&agent.address, &client))
        .await
        .expect("mutual TLS completes in time; the Hello will not");
    until("the agent records that the handshake timed out", || {
        agent
            .audit
            .lines()
            .iter()
            .any(|line| line.contains("error_code=remote.handshake_timeout"))
    })
    .await;

    let refused = within(negotiate(&agent, late))
        .await
        .expect_err("§12.2: a handshake that missed its deadline does not become a link");
    assert_eq!(
        refused.code(),
        ErrorCode::RemoteHandshakeTimeout,
        "§54.1: the client is told its handshake timed out, got {refused:?}"
    );
    assert_eq!(
        refused.metadata().get("timeout_ms"),
        Some(&ono_value::Value::Int(2_000)),
        "refusals.yaml: E1502 carries the deadline the agent enforced, got {refused:?}"
    );
    let fingerprint = client.fingerprint().to_string();
    assert!(
        agent.audit.lines().iter().any(|line| {
            line.contains("error_code=remote.handshake_timeout") && line.contains(&fingerprint)
        }),
        "§14.1: the agent's record names the authenticated peer it gave up on, got {:?}",
        agent.audit.lines()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn should_not_let_unknown_keys_that_never_say_hello_lock_an_authorized_client_out() {
    // Reviews SEC-3, R2R-5. Any TLS peer with a fresh self-signed key completes mutual TLS. An
    // unknown key is refused as soon as TLS has told the agent who it is — the refusal does not
    // depend on a `Hello` that cannot change it — and its pending-handshake slot is released
    // once the refusal is written, whether or not the stranger reads it or ever hangs up. At the
    // default limits (16 pending): many more strangers than that, one after another, and sixteen
    // at once, all holding their sockets open and saying nothing, do not stop an authorized
    // client.
    let authorized = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(ono_protocol::Limits::default(), &[&authorized]).await;
    let pending = usize::try_from(ono_protocol::MAX_PENDING_HANDSHAKES).expect("fits");

    // Every stranger dials from a loopback address of its own, so what is proved is the global
    // ceiling's, not the per-source bound's (ADR-1415).
    let mut silent = Vec::new();
    for host in 0..pending * 3 {
        let stranger = PeerIdentity::generate().expect("an unknown identity is generated");
        let stream = connect_from(&agent.address, 2 + host).await;
        silent.push(
            within(tls_connect_over(stream, &agent.address, &stranger))
                .await
                .expect("mutual TLS completes for any key, however many strangers came before"),
        );
    }
    let at_once: Vec<_> = (0..pending)
        .map(|host| {
            let address = agent.address.clone();
            let stranger = PeerIdentity::generate().expect("an unknown identity is generated");
            tokio::spawn(async move {
                let stream = connect_from(&address, 2 + pending * 3 + host).await;
                within(tls_connect_over(stream, &address, &stranger)).await
            })
        })
        .collect();
    for stranger in at_once {
        silent.push(
            stranger
                .await
                .expect("the stranger's task does not panic")
                .expect("mutual TLS completes for sixteen strangers at once"),
        );
    }
    until(
        "the strangers' refusals were written and their slots let go",
        || agent.connections.pending() == 0,
    )
    .await;

    let link = within(link(&agent, &authorized))
        .await
        .expect("strangers that never said hello do not hold the authorized client's slot");
    assert!(still_serves(&link).await);
    drop(silent);
}

#[tokio::test(flavor = "multi_thread")]
async fn should_give_the_hello_only_what_the_tls_handshake_left_of_the_one_deadline() {
    // v0.4.1 §12.2: "A peer that does not complete TLS plus Ono protocol negotiation within the
    // timeout MUST be disconnected." One deadline, started at accept: a peer that spends most of
    // it in TLS has only the rest for its `Hello` (review ARC-4, SEC-3). The network between the
    // two ends holds the client's TLS bytes for 1.5 s of a 2 s deadline; the client then says
    // hello 1 s after TLS — inside a fresh deadline, past the one it was given.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(
        ono_protocol::Limits::default().with_handshake_timeout(std::time::Duration::from_secs(2)),
        &[&client],
    )
    .await;
    let slow = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback relay binds");
    let relay = slow.local_addr().expect("bound").to_string();
    let upstream = agent.address.clone();
    let relaying = tokio::spawn(async move {
        let (inbound, _) = slow.accept().await.expect("the client reaches the relay");
        let outbound = tokio::net::TcpStream::connect(&upstream)
            .await
            .expect("the relay reaches the agent");
        let (mut from_client, mut to_client) = inbound.into_split();
        let (mut from_agent, mut to_agent) = outbound.into_split();
        let back = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut from_agent, &mut to_client).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        let _ = tokio::io::copy(&mut from_client, &mut to_agent).await;
        let _ = back.await;
    });

    let late = within(tls_connect(&relay, &client))
        .await
        .expect("mutual TLS completes, slowly");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let refused = within(negotiate(&agent, late))
        .await
        .expect_err("the hello came after the one deadline");
    assert_eq!(
        refused.code(),
        ErrorCode::RemoteHandshakeTimeout,
        "§12.2: TLS and the Ono negotiation share one deadline, got {refused:?}"
    );
    relaying.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn should_refuse_promptly_a_stranger_that_says_hello_after_its_deadline() {
    // A key nobody authorized completes TLS, is not admitted, and says hello only after the one
    // deadline it was given has passed (ADR-1057 amended). It is told so, or finds the
    // connection closed — promptly, never a hang.
    let stranger = PeerIdentity::generate().expect("an identity nobody authorized");
    let agent = listening(
        ono_protocol::Limits::default()
            .with_handshake_timeout(std::time::Duration::from_millis(500)),
        &[],
    )
    .await;
    for wait in [600_u64, 1_200] {
        let pending = within(tls_connect(&agent.address, &stranger))
            .await
            .expect("mutual TLS completes");
        // Waiting is the case here: past the deadline (600 ms), and past the refusal's own bound
        // too (1.2 s), which is when the agent has let the socket go.
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        let started = std::time::Instant::now();
        let refused = within(negotiate(&agent, pending))
            .await
            .expect_err("a stranger past its deadline is not linked");
        assert!(
            matches!(
                refused.code(),
                ErrorCode::RemoteUnauthorized
                    | ErrorCode::RemoteHandshakeTimeout
                    | ErrorCode::RemoteUnreachable
            ),
            "refused or closed, got {refused:?}"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "promptly, not after a hang: {:?}",
            started.elapsed()
        );
    }
}

/// A transport whose reading half stops passing anything on once `deaf` is set: a client that
/// stopped reading, whose socket fills.
struct Deaf<S> {
    inner: S,
    deaf: Arc<std::sync::atomic::AtomicBool>,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Deaf<S> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if self.deaf.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Pending;
        }
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Deaf<S> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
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

/// Whether the agent listening on `port` still holds an established connection: its own end in
/// the kernel's TCP table, as `ss` reads it. An end the agent has closed is in `FIN_WAIT` or
/// gone, whatever the peer has read.
fn agent_holds_a_connection(port: u16) -> bool {
    let table = std::fs::read_to_string("/proc/net/tcp").expect("the kernel's TCP table");
    let local = format!("0100007F:{port:04X}");
    table.lines().skip(1).any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.get(1) == Some(&local.as_str()) && fields.get(3) == Some(&"01")
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn should_close_the_socket_of_a_revoked_client_that_stopped_reading_within_five_seconds() {
    // §12.5: existing connections of a revoked fingerprint SHOULD be closed within 5 seconds
    // (review R2R-4). A revoked peer is owed nothing further: what is still queued for it is
    // dropped with the session, not given the handshake timeout to leave.
    let client = PeerIdentity::generate().expect("a client identity is generated");
    let agent = listening(ono_protocol::Limits::default(), &[&client]).await;
    let port: u16 = agent
        .address
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .expect("the agent's port");
    let tls = within(tls_connect(&agent.address, &client))
        .await
        .expect("mutual TLS completes");
    let key = ono_protocol::Transport::peer_key(&tls)
        .cloned()
        .expect("the agent's key");
    let deaf = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let store = TrustStore::in_memory();
    store
        .pin("testbox", &agent.host)
        .expect("the key is pinned");
    // The widest window, so what the agent may queue is far more than the sockets between the
    // two ends hold.
    let link = within(RemoteLink::connect(
        ono_protocol::UnauthenticatedTransport::new(Deaf {
            inner: tls,
            deaf: Arc::clone(&deaf),
        })
        .with_peer_key(key),
        ClientConfig::new("testbox")
            .with_schemas(fixture_schemas())
            .with_trust_store(store)
            .with_trust_policy(TrustPolicy::Pinned)
            .with_identity(Identity::new("tester"))
            .with_credit_window(ono_protocol::MAX_CREDIT),
    ))
    .await
    .expect("the client links");
    deaf.store(true, std::sync::atomic::Ordering::SeqCst);
    // Far more than the sockets between the two ends hold (a window of ticks per stream): the
    // agent's writer is left with frames it cannot write.
    let mut registry = ono_provider_api::ProviderRegistry::new();
    link.register_into(&mut registry);
    let streams: Vec<_> = (0..64)
        .map(|_| {
            registry
                .snapshot(&ono_provider_api::Query::target("tick"))
                .expect("a stream opens")
        })
        .collect();
    until("the agent holds the client's connection", || {
        agent.connections.live() == 1 && agent_holds_a_connection(port)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    *agent
        .store
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = store_of(&[]);
    let revoked = std::time::Instant::now();
    until("the revoked session is ended", || {
        agent.connections.live() == 0
    })
    .await;
    while agent_holds_a_connection(port) {
        assert!(
            revoked.elapsed() < Duration::from_secs(5),
            "§12.5: the revoked client's socket is closed within 5 s, still open after {:?}",
            revoked.elapsed()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drop(streams);
    drop(link);
}
