//! The remote end of a link: what an agent implements, and the loop that drives it.
//!
//! [`serve`] is the transport half of spec §21.4's `ono-agent`. It performs the handshake,
//! multiplexes streams, enforces the bounds of ADR-0015 T7 on everything the caller sends, and
//! hands each request to a [`RemoteService`]. What the service does — which providers it consults,
//! what it is allowed to do — is the agent's business and not this crate's.
//!
//! A producer writes through a [`StreamResponder`], whose `send` waits for credit. That is where
//! spec §11.2's backpressure reaches across the machine boundary: an endless provider on the
//! remote host runs exactly as fast as the local consumer drains it, because it cannot put a
//! value on the wire without room having been granted for it.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ono_core::ErrorCode;
use ono_pipeline::{CancelToken, SinkClosed};
use ono_provider_api::{ActionOutcome, ObjectEvent};
use ono_value::{ErrorValue, SchemaRegistry, Value};
use tokio::sync::Semaphore;

use crate::audit::{Audit, AuditEvent, AuditKind, NoAudit};
use crate::authorization::{AuthorizationContext, AuthorizedClients, PeerAuthorization};
use crate::connection::{
    FrameReader, FrameSink, Refused, Withdrawn, WriteFailure, refuse_within, spawn_writer,
};
use crate::error::unreachable;
use crate::handshake::{
    CapabilityDescriptor, Identity, Offer, PeerClock, ProviderDescriptor, negotiate,
};
use crate::message::{ActRequest, AdaptRequest, RemoteQuery};
use crate::{
    Frame, FrameKind, Limits, Message, PROTOCOL_VERSION, ProtocolError, Reject, Transport,
    decode_message, encode_message,
};

/// Who decides which clients an agent serves (v0.4.1 §9.2, §4.3).
///
/// Two variants and no third, because there are exactly two ways a peer arrives: through a
/// carrier that already decided who may run the agent, or through a socket this process opened
/// itself. There is no "authorize everyone" store — the fail-open default §9.2 forbids has no
/// spelling here.
#[derive(Debug, Clone, Default)]
pub enum ServerAuthorization {
    /// The carrier authorized the peer before the agent ran: `ssh <host> ono --agent`, where
    /// OpenSSH decided who may execute the command and `peer_key` is truthfully `None` (§4.3).
    #[default]
    CarriedByTransport,
    /// The operator's `authorized_clients` store decides, and an unlisted client is refused
    /// before provider negotiation (§9.4, §59.1). This is what `--agent --listen` uses.
    Store(Arc<AuthorizedClients>),
}

/// What an agent offers, and what it enforces on the caller.
///
/// ```
/// use ono_protocol::{Identity, ProviderDescriptor, ServerConfig};
/// let config = ServerConfig::new()
///     .with_identity(Identity::new("ono-agent"))
///     .with_provider(ProviderDescriptor::new("linux.procfs").with_targets(["process"]));
/// assert_eq!(config.providers().len(), 1);
/// ```
#[derive(Debug, Clone)]
pub struct ServerConfig {
    versions: Vec<u16>,
    providers: Vec<ProviderDescriptor>,
    capabilities: Vec<String>,
    compression: Vec<String>,
    identity: Identity,
    schemas: Arc<SchemaRegistry>,
    limits: Limits,
    pty: bool,
    authorization: ServerAuthorization,
    action_capabilities: BTreeMap<(String, String), String>,
    audit: Audit,
    source_address: Option<String>,
    clock: Option<PeerClock>,
    /// The moment the whole handshake must be complete by, where the caller started counting
    /// before `serve` was called — at accept, with TLS inside the same bound (ADR-1057).
    handshake_deadline: Option<tokio::time::Instant>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            versions: vec![PROTOCOL_VERSION],
            providers: Vec::new(),
            capabilities: Vec::new(),
            compression: Vec::new(),
            identity: Identity::default(),
            schemas: Arc::new(ono_value::builtin_schemas().clone()),
            limits: Limits::default(),
            pty: false,
            authorization: ServerAuthorization::CarriedByTransport,
            action_capabilities: BTreeMap::new(),
            audit: Arc::new(NoAudit),
            source_address: None,
            clock: None,
            handshake_deadline: None,
        }
    }
}

impl ServerConfig {
    /// The default configuration: this build's protocol version, no providers, no compression.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The link protocol versions this agent speaks.
    #[must_use]
    pub fn with_versions<I: IntoIterator<Item = u16>>(mut self, versions: I) -> Self {
        self.versions = versions.into_iter().collect();
        self
    }

    /// Announces this agent's own clock identity, so the caller can tell which clock domain
    /// the events it receives belong to (v0.5 §24.2, §25.5).
    ///
    /// Self-reported context, never authority: the caller learns which boot of which host the
    /// monotonic readings came from, and nothing is granted because of it.
    #[must_use]
    pub fn with_clock(mut self, clock: PeerClock) -> Self {
        self.clock = Some(clock);
        self
    }

    /// This agent's own clock identity, where one was stated.
    #[must_use]
    pub const fn clock(&self) -> Option<&PeerClock> {
        self.clock.as_ref()
    }

    /// Announces one provider, and whether it can answer here.
    #[must_use]
    pub fn with_provider(mut self, provider: ProviderDescriptor) -> Self {
        self.providers.push(provider);
        self
    }

    /// Announces what this agent is allowed to do.
    #[must_use]
    pub fn with_capabilities<I, S>(mut self, capabilities: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.capabilities = capabilities.into_iter().map(Into::into).collect();
        self
    }

    /// Announces the compressions this agent can write.
    #[must_use]
    pub fn with_compression<I, S>(mut self, compression: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.compression = compression.into_iter().map(Into::into).collect();
        self
    }

    /// Who the agent is running as (spec §21.5: least privilege, and visibly so).
    #[must_use]
    pub fn with_identity(mut self, identity: Identity) -> Self {
        self.identity = identity;
        self
    }

    /// The schemas the agent produces and can decode.
    #[must_use]
    pub fn with_schemas(mut self, schemas: Arc<SchemaRegistry>) -> Self {
        self.schemas = schemas;
        self
    }

    /// The bounds the agent enforces on the caller.
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Who decides which clients this agent serves (v0.4.1 §9).
    ///
    /// The default is [`ServerAuthorization::CarriedByTransport`], which is the truth for the
    /// stdio agent §4.3 keeps: it is reached through a carrier that authenticated and authorized
    /// the caller, and it can see no peer key of its own. A listening agent passes a store, and
    /// then §2.2's order holds — proof, trust, policy, negotiation, dispatch.
    #[must_use]
    pub fn with_authorization(mut self, authorization: ServerAuthorization) -> Self {
        self.authorization = authorization;
        self
    }

    /// Declares which capability an action on `target` spelled `operation` needs.
    ///
    /// The serving side resolves this itself, from its own command contracts, and never from
    /// anything the caller put in the request: a capability id a peer supplied would authorize
    /// the peer against its own claim. An action whose capability is not declared here is denied
    /// under a policy, because Appendix C denies an unknown capability id always.
    #[must_use]
    pub fn with_action_capability(
        mut self,
        target: impl Into<String>,
        operation: impl Into<String>,
        capability: impl Into<String>,
    ) -> Self {
        self.action_capabilities
            .insert((target.into(), operation.into()), capability.into());
        self
    }

    /// The capability an `Act` on this target with this operation needs, where one is declared.
    #[must_use]
    pub fn action_capability(&self, target: &str, operation: &str) -> Option<&str> {
        self.action_capabilities
            .get(&(target.to_owned(), operation.to_owned()))
            .map(String::as_str)
    }

    /// Where this connection's audit events go (v0.4.1 §14.1).
    #[must_use]
    pub fn with_audit(mut self, audit: Audit) -> Self {
        self.audit = audit;
        self
    }

    /// Where this connection came from, for the `source_address` field of §14.2.
    #[must_use]
    pub fn with_source_address(mut self, address: impl Into<String>) -> Self {
        self.source_address = Some(address.into());
        self
    }

    /// The moment the handshake must be complete by: v0.4.1 §12.2's one deadline for TLS plus
    /// Ono negotiation, started by the listener at accept. Without it the deadline starts when
    /// `serve` does (a transport with no handshake of its own, such as stdio).
    #[must_use]
    pub const fn with_handshake_deadline(mut self, deadline: tokio::time::Instant) -> Self {
        self.handshake_deadline = Some(deadline);
        self
    }

    /// Declares that the agent can supply a pseudo-terminal for an interactive session.
    #[must_use]
    pub const fn with_pty(mut self, pty: bool) -> Self {
        self.pty = pty;
        self
    }

    /// The providers this agent announces.
    #[must_use]
    pub fn providers(&self) -> &[ProviderDescriptor] {
        &self.providers
    }

    /// The offer this agent negotiates with, already intersected with the peer's authorization.
    ///
    /// §10.1: "the `Offer` used to negotiate a direct link MUST first be intersected with the
    /// authenticated client's authorization", so an unauthorized capability is *absent* from the
    /// accepted contract rather than advertised and refused later. The inventory is itself
    /// information, and a client that can read the whole capability list of a machine it may only
    /// observe has learned something the policy withheld.
    ///
    /// Filtering the offer is not the enforcement — §10.2 and §65.3 are emphatic that it cannot
    /// be — it is the half that stops the offer from being a disclosure.
    pub(crate) fn offer_for(&self, peer: &PeerAuthorization) -> Offer {
        let providers = self.providers_for(peer);
        let offered: std::collections::BTreeSet<&str> = providers
            .iter()
            .flat_map(|provider| provider.capabilities())
            .map(CapabilityDescriptor::id)
            .collect();
        let capabilities = match peer {
            PeerAuthorization::CarriedByTransport => self.capabilities.clone(),
            // A bare capability name in the agent-wide list carries no risk to judge it by, so it
            // survives only when a provider that survived the filter still declares it. An id no
            // surviving provider names is dropped: fail conservative, as Appendix C's last row
            // asks.
            // A protocol feature (ADR-1095) names a request this agent understands, not a
            // permission over the machine, and it is announced to every authorized connection:
            // what it may *read* through one is decided when the request arrives (§10.2), so a
            // connection that may not observe learns "not permitted", never "not offered" —
            // which would be a false statement about the agent (ADR-1097).
            PeerAuthorization::Policy(_) => self
                .capabilities
                .iter()
                .filter(|id| crate::is_feature(id) || offered.contains(id.as_str()))
                .cloned()
                .collect(),
        };
        Offer {
            versions: self.versions.clone(),
            providers,
            schemas: self.schemas.ids().map(ToString::to_string).collect(),
            capabilities,
            compression: self.compression.clone(),
            identity: self.identity.clone(),
            pty: self.pty,
            limits: self.limits.clone(),
            clock: self.clock.clone(),
        }
    }

    fn providers_for(&self, peer: &PeerAuthorization) -> Vec<ProviderDescriptor> {
        let PeerAuthorization::Policy(_) = peer else {
            return self.providers.clone();
        };
        self.providers
            .iter()
            .filter_map(|provider| {
                let declared = provider.capabilities().len();
                let kept: Vec<CapabilityDescriptor> = provider
                    .capabilities()
                    .iter()
                    .filter(|capability| permits(peer, capability))
                    .cloned()
                    .collect();
                // A provider that declared capabilities and kept none is withheld whole: leaving
                // its targets in the offer would advertise a machine's shape to a client that may
                // not ask about it. A provider that declared none withholds nothing either way.
                if declared > 0 && kept.is_empty() {
                    return None;
                }
                Some(provider.clone().with_exact_capabilities(kept))
            })
            .collect()
    }
}

/// What the remote end of a link answers with.
///
/// The three methods are the primitives of spec §31.14 as a link sees them: state now, changes
/// over time, and a change to make. An implementation usually forwards each to a local
/// [`Provider`](ono_provider_api::Provider); nothing here assumes it does.
#[async_trait::async_trait]
pub trait RemoteService: Send + Sync + 'static {
    /// Answers a query, sending each object through `responder`.
    ///
    /// # Errors
    ///
    /// Returns a structured error when the query cannot be answered at all. A failure concerning
    /// one object belongs on [`StreamResponder::fail`] instead, so the objects that could be read
    /// still arrive (spec §16.5).
    async fn query(
        &self,
        peer: &PeerAuthorization,
        query: RemoteQuery,
        responder: &StreamResponder,
    ) -> Result<(), ErrorValue>;

    /// Answers a subscription, sending each change through `responder`.
    ///
    /// # Errors
    ///
    /// The default reports `provider.unsupported`: an agent that cannot watch must say so rather
    /// than quietly answering nothing (spec §18.2).
    async fn subscribe(
        &self,
        peer: &PeerAuthorization,
        query: RemoteQuery,
        responder: &StreamResponder,
    ) -> Result<(), ErrorValue> {
        let _ = (peer, query, responder);
        Err(ErrorValue::new(
            ErrorCode::ProviderUnsupported,
            "this agent answers queries only; it cannot watch for changes",
        ))
    }

    /// Performs one action and reports exactly what happened (spec §11.5).
    ///
    /// # Errors
    ///
    /// Returns a structured error only when the action could not be attempted at all; an action
    /// that was attempted and failed is an [`ActionOutcome`], not an error.
    async fn act(
        &self,
        peer: &PeerAuthorization,
        request: ActRequest,
    ) -> Result<ActionOutcome, ErrorValue> {
        let _ = (peer, request);
        Err(ErrorValue::new(
            ErrorCode::ProviderUnsupported,
            "this agent answers queries only; it does not change anything",
        ))
    }

    /// Answers with this agent's own link table (`ono.link.links/1`, v0.4 §19.3, ADR-1097).
    ///
    /// The serving loop has already checked that the connection may observe; an implementation
    /// answers what it holds, as it observed it. The default refuses: an agent that keeps no
    /// link table says so, and does not announce the request.
    async fn links(&self, peer: &PeerAuthorization) -> Result<crate::LinkTable, ErrorValue> {
        let _ = peer;
        Err(ErrorValue::new(
            ErrorCode::ProviderUnsupported,
            "this agent keeps no link table",
        ))
    }

    /// Adapts an external invocation on this side and streams the records it decodes, or —
    /// when the request says so — describes what would happen (spec v0.3 §1.54).
    ///
    /// The default refuses: an agent without adapters says so rather than running anything.
    async fn adapt(
        &self,
        peer: &PeerAuthorization,
        request: AdaptRequest,
        responder: &StreamResponder,
    ) -> Result<(), ErrorValue> {
        let _ = (peer, request, responder);
        Err(ErrorValue::new(
            ErrorCode::ProviderUnsupported,
            "this agent does not adapt external commands",
        ))
    }
}

/// Where a remote producer writes, and where it waits when its consumer is behind.
#[derive(Debug, Clone)]
pub struct StreamResponder {
    id: u32,
    frames: FrameSink,
    credit: Arc<Semaphore>,
    /// Room for frames this stream has queued and the writer has not yet taken: its window,
    /// whatever credit the peer grants without reading (ADR-1115, review R2R-2).
    unwritten: Arc<Semaphore>,
    /// Set when the peer cancels the stream: what it still has queued, but its `end`, is let go
    /// unwritten.
    withdrawn: Withdrawn,
    cancel: CancelToken,
    limits: Limits,
}

impl StreamResponder {
    /// The stream this responder writes to.
    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }

    /// Whether the caller has stopped reading this stream.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// The cancellation scope of this stream, so a provider can join its own work to it.
    #[must_use]
    pub const fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }

    /// Sends one value, waiting while the caller is behind.
    ///
    /// # Errors
    ///
    /// Returns [`SinkClosed`] when the stream was cancelled or the link is gone — the signal for
    /// a provider to stop producing, exactly as it is for a local one.
    pub async fn send(&self, value: Value) -> Result<(), SinkClosed> {
        self.emit(Message::Value(value)).await
    }

    /// Sends one object event, waiting while the caller is behind.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn send_event(&self, event: ObjectEvent) -> Result<(), SinkClosed> {
        self.emit(Message::Event(event)).await
    }

    /// Reports a failure concerning one item, leaving the stream running (spec §16.5).
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send).
    pub async fn fail(&self, error: ErrorValue) -> Result<(), SinkClosed> {
        self.emit(Message::Failure(error)).await
    }

    async fn send_link_table(&self, table: crate::LinkTable) -> Result<(), SinkClosed> {
        self.emit(Message::LinkTable(table)).await
    }

    async fn send_outcome(&self, outcome: ActionOutcome) -> Result<(), SinkClosed> {
        self.emit(Message::Outcome(outcome)).await
    }

    /// Spends one unit of the caller's credit, or reports the stream as closed.
    async fn spend(&self) -> Result<(), SinkClosed> {
        if self.cancel.is_cancelled() {
            return Err(SinkClosed);
        }
        tokio::select! {
            // Biased, so a cancelled stream stops rather than racing the credit for one more
            // value; cancellation that only usually wins is cancellation nobody can trust.
            biased;
            () = self.cancel.cancelled() => Err(SinkClosed),
            permit = self.credit.acquire() => match permit {
                Ok(permit) => {
                    // The grant is consumed, not returned: the caller re-grants as it reads.
                    permit.forget();
                    Ok(())
                }
                Err(_) => Err(SinkClosed),
            },
        }
    }

    async fn emit(&self, message: Message) -> Result<(), SinkClosed> {
        let room = tokio::select! {
            biased;
            () = self.cancel.cancelled() => return Err(SinkClosed),
            room = Arc::clone(&self.unwritten).acquire_owned() => room.map_err(|_| SinkClosed)?,
        };
        self.spend().await?;
        let (kind, payload) = match encode_message(&message, &self.limits) {
            Ok(payload) => (message.kind(), payload),
            Err(error) => {
                // A value too large to frame is reported as a failure of that item rather than
                // dropped, so a caller never silently receives fewer objects than exist.
                let replacement = Message::Failure(ErrorValue::from(error));
                let payload = encode_message(&replacement, &self.limits).map_err(|_| SinkClosed)?;
                (replacement.kind(), payload)
            }
        };
        self.frames
            .send_holding(
                Frame::new(kind, self.id, payload),
                Box::new(room),
                Some(&self.withdrawn),
            )
            .map_err(|_| SinkClosed)
    }

    /// Ends the stream. Costs no credit: a caller must always be able to learn that it is over.
    /// The `end` holds the stream's slot until the writer has taken it, so a finished stream
    /// whose frames still wait counts against `max_streams` (ADR-1115, review R2R-2) — and a
    /// cancelled one against the room for streams that drain (review R3-1). A cancelled stream's
    /// `end` is still written, as it always was: every stream is closed on the wire, and a peer
    /// that reads takes it at once.
    fn finish(&self, slot: Slot) {
        if let Ok(payload) = encode_message(&Message::End, &self.limits) {
            let _ = self.frames.send_holding(
                Frame::new(FrameKind::End, self.id, payload),
                Box::new(slot),
                None,
            );
        }
    }
}

#[derive(Debug)]
struct ServerStream {
    cancel: CancelToken,
    credit: Arc<Semaphore>,
    /// Which opening of this id the entry is, so a slot let go late frees only its own.
    opening: u64,
    withdrawn: Withdrawn,
    /// Where the stream keeps its place among the streams that drain, once it is cancelled.
    draining: Draining,
}

/// A cancelled stream's place among the `max_streams` streams that may drain at once: held from
/// the cancel until the writer has taken the stream's `end` — its producer has stopped and none
/// of its frames is queued any more (ADR-1115, review R3-1).
type Draining = Arc<Mutex<Option<tokio::sync::OwnedSemaphorePermit>>>;

/// A stream's place among the `max_streams` of its connection, given back when dropped; a
/// cancelled stream's place among those that drain goes with it.
struct Slot {
    streams: Streams,
    id: u32,
    opening: u64,
    _draining: Draining,
}

impl Drop for Slot {
    fn drop(&mut self) {
        with_streams(&self.streams, |open| {
            if open
                .get(&self.id)
                .is_some_and(|stream| stream.opening == self.opening)
            {
                open.remove(&self.id);
            }
        });
    }
}

type Streams = Arc<Mutex<HashMap<u32, ServerStream>>>;

fn with_streams<T>(
    streams: &Streams,
    body: impl FnOnce(&mut HashMap<u32, ServerStream>) -> T,
) -> T {
    let mut guard = match streams.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    body(&mut guard)
}

/// Refuses a connection that completed the cryptographic handshake, saying why (§54.1, §12.1).
///
/// The peer has an authenticated channel, so it can be told which boundary decided rather than
/// meeting a socket that closes for no stated reason. It is told that and nothing else: the code,
/// the sentence and the details the refusal census lets cross the wire (ADR-1056) — no provider,
/// no schema, no capability, no target, which is §59.1's rule for a refusal made before
/// negotiation.
///
/// The caller's opening `Hello` is read and discarded first, within the handshake timeout. A
/// refusal written into a connection whose other direction is still full would race the peer's
/// own write into a reset, and the reason for the refusal would be the thing that got lost. The
/// refusal itself is then written, and the peer let go, within one more handshake timeout
/// (ADR-1057), so a peer that never reads it holds the agent no longer than one that does.
///
/// # Errors
///
/// `remote.protocol_mismatch` when the refusal cannot be encoded, which is a defect on this side.
pub async fn refuse<T: Transport>(
    transport: T,
    refusal: &ErrorValue,
    limits: &Limits,
) -> Result<(), ErrorValue> {
    refuse_by(
        transport,
        refusal,
        limits,
        tokio::time::Instant::now() + limits.handshake_timeout(),
    )
    .await
}

/// As [`refuse`], with the peer's `Hello` awaited only until `deadline` — the moment the
/// listener gave the whole handshake, TLS included (§12.2's one deadline, ADR-1057).
///
/// # Errors
///
/// As [`refuse`].
pub async fn refuse_by<T: Transport>(
    transport: T,
    refusal: &ErrorValue,
    limits: &Limits,
    deadline: tokio::time::Instant,
) -> Result<(), ErrorValue> {
    let (reader, writer) = tokio::io::split(transport);
    let mut reader = FrameReader::new(reader, limits.clone());
    let payload = encode_message(&Message::Reject(Reject::refusing(refusal)), limits)
        .map_err(ErrorValue::from)?;
    let _ = tokio::time::timeout_at(deadline, reader.next()).await;
    refuse_within(
        &mut reader,
        writer,
        &Frame::new(FrameKind::Reject, 0, payload),
        limits,
    )
    .await;
    Ok(())
}

/// Refuses a connection at once, without waiting for the peer's `Hello`, and hands back what is
/// left of it for the caller to drain on a budget of its own (review R2R-5).
///
/// For a refusal the `Hello` cannot change — a key the store does not list, a store that cannot
/// be read: decided the moment the transport says who the peer is. The frame is written and
/// flushed and the sending direction shut down within the handshake timeout (a refusal is a few
/// hundred bytes, so a peer that never reads costs one bounded write); then the caller holds
/// [`Lingering`] and decides how long to read and discard what the peer still sends, so the
/// socket is not reset under the refusal before the peer has read it (ADR-1057).
///
/// # Errors
///
/// `remote.protocol_mismatch` when the refusal cannot be encoded, a defect on this side.
pub async fn refuse_at_once<T: Transport>(
    transport: T,
    refusal: &ErrorValue,
    limits: &Limits,
) -> Result<Lingering<T>, ErrorValue> {
    let (reader, mut writer) = tokio::io::split(transport);
    let payload = encode_message(&Message::Reject(Reject::refusing(refusal)), limits)
        .map_err(ErrorValue::from)?;
    let mut buffer = bytes::BytesMut::new();
    crate::encode(
        &Frame::new(FrameKind::Reject, 0, payload),
        limits,
        &mut buffer,
    )
    .map_err(ErrorValue::from)?;
    let _ = tokio::time::timeout(limits.handshake_timeout(), async {
        use tokio::io::AsyncWriteExt as _;
        if writer.write_all(&buffer).await.is_ok() && writer.flush().await.is_ok() {
            let _ = writer.shutdown().await;
        }
    })
    .await;
    Ok(Lingering {
        reader: FrameReader::new(reader, limits.clone()),
        _writer: writer,
    })
}

/// A refused connection whose refusal has been written: what the peer still sends is read and
/// discarded until it hangs up or [`drain`](Self::drain)'s bound runs out. Dropping it closes the
/// socket at once.
pub struct Lingering<T> {
    reader: FrameReader<tokio::io::ReadHalf<T>>,
    _writer: tokio::io::WriteHalf<T>,
}

impl<T> std::fmt::Debug for Lingering<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lingering").finish_non_exhaustive()
    }
}

impl<T: Transport> Lingering<T> {
    /// Reads and discards until the peer hangs up, for at most `within`.
    pub async fn drain(mut self, within: std::time::Duration) {
        let _ = tokio::time::timeout(within, async {
            while matches!(self.reader.next().await, Ok(Some(_))) {}
        })
        .await;
    }
}

/// The refusal a peer receives when it did not complete the handshake within `timeout` (§12.2).
///
/// One constructor for both halves of §12.2's deadline: the listener's TLS half, which can only
/// record it because there is no channel yet, and the Ono half in [`serve`], which also says it.
#[must_use]
pub fn handshake_timeout_refusal(timeout: std::time::Duration) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::RemoteHandshakeTimeout,
        format!(
            "the handshake did not complete within {} seconds",
            timeout.as_secs_f64()
        ),
    )
    .with_retryable(true)
    .with_metadata(
        "timeout_ms",
        Value::Int(i128::from(
            u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
        )),
    )
}

/// Refuses a link whose opening frame is not a hello this agent can read, and says so.
///
/// The peer is told `remote.protocol_mismatch` with this side's reading of what it sent, the
/// decision is recorded (§14.1), and the failure is returned: from the agent's side the caller
/// was not speaking this protocol, which is what `serve` reports.
async fn refuse_opening<R, W>(
    failure: ErrorValue,
    reader: &mut FrameReader<R>,
    writer: W,
    limits: &Limits,
    record: &impl Fn(AuditEvent),
) -> Result<(), ErrorValue>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    record(
        AuditEvent::new(AuditKind::ProtocolMismatch, "unaccepted", "denied")
            .with_error_code(failure.code()),
    );
    let payload = encode_message(&Message::Reject(Reject::refusing(&failure)), limits)
        .map_err(ErrorValue::from)?;
    refuse_within(
        reader,
        writer,
        &Frame::new(FrameKind::Reject, 0, payload),
        limits,
    )
    .await;
    Err(failure)
}

/// Answers one link with `service` until the caller disconnects.
///
/// The handshake happens first (spec §21.2). A caller that is refused — it shares no protocol
/// version, the policy does not list it, or it did not say hello before the handshake timeout —
/// is told so with a [`Reject`](crate::Reject) and the connection ends, which is a successful
/// outcome for this function: the agent did its job.
///
/// # Errors
///
/// Returns `remote.protocol_mismatch` when the caller is not speaking this protocol, and
/// `remote.unreachable` when the transport fails or ends mid-frame.
pub async fn serve<T, S>(transport: T, config: ServerConfig, service: S) -> Result<(), ErrorValue>
where
    T: Transport,
    S: RemoteService,
{
    let limits = config.limits.clone();
    let schemas = Arc::clone(&config.schemas);
    // Read before the stream is split: the peer key is what the transport verified, and it is the
    // only identity §2.2 lets a policy be resolved from.
    let peer_key = transport.peer_key().cloned();
    let (reader, writer) = tokio::io::split(transport);
    let mut reader = FrameReader::new(reader, limits.clone());

    let audit = Arc::clone(&config.audit);
    let address = config.source_address.clone();
    let fingerprint = peer_key.as_ref().map(crate::HostKey::fingerprint);
    let record = |event: AuditEvent| {
        let mut event = event.with_source_address(address.as_deref());
        if let Some(fingerprint) = fingerprint {
            event = event.with_peer(fingerprint);
        }
        audit.record(&event);
    };
    // Until a link is accepted, everything this side writes is one refusal, written and bounded
    // by `refuse_within` rather than queued for a writer task a silent peer could hold open.
    let reject = |refusal: Reject| -> Result<Frame, ErrorValue> {
        let payload =
            encode_message(&Message::Reject(refusal), &limits).map_err(ErrorValue::from)?;
        Ok(Frame::new(FrameKind::Reject, 0, payload))
    };

    // §12.2: TLS and *Ono protocol negotiation* together have a deadline. TLS is bounded by the
    // listener that accepted the socket; this is the other half — a peer that completed the
    // cryptographic handshake and then says nothing must not hold the connection open for ever.
    // It has a channel, so it is told why it is being let go (§54.1, issue #181).
    let deadline = config
        .handshake_deadline
        .unwrap_or_else(|| tokio::time::Instant::now() + limits.handshake_timeout());
    let opening = match tokio::time::timeout_at(deadline, reader.next()).await {
        Ok(Ok(Some(opening))) => opening,
        Ok(Ok(None)) => {
            // Gone before it said anything: there is nobody to tell, and still a decision to
            // record (§14.1) — a handshake that never finished is not a session that ended.
            let lost = unreachable("the caller closed the link before saying hello");
            record(
                AuditEvent::new(AuditKind::ClientDisconnected, "unaccepted", "ended")
                    .with_error_code(lost.code()),
            );
            return Err(lost);
        }
        Ok(Err(failure)) if failure.code() == ErrorCode::RemoteProtocolMismatch => {
            // Bytes that are not a frame this build reads — an unknown framing version or kind,
            // a length over the limit: the peer is told the two ends share no protocol.
            return refuse_opening(failure, &mut reader, writer, &limits, &record).await;
        }
        Ok(Err(failure)) => {
            record(
                AuditEvent::new(AuditKind::ClientDisconnected, "unaccepted", "ended")
                    .with_error_code(failure.code()),
            );
            return Err(failure);
        }
        Err(_elapsed) => {
            let refusal = handshake_timeout_refusal(limits.handshake_timeout());
            record(
                AuditEvent::new(AuditKind::ConnectionLimitDenied, "unaccepted", "denied")
                    .with_error_code(refusal.code()),
            );
            let frame = reject(Reject::refusing(&refusal))?;
            refuse_within(&mut reader, writer, &frame, &limits).await;
            return Ok(());
        }
    };
    let hello = match decode_message(opening.kind(), opening.payload(), &schemas, &limits) {
        Ok(Message::Hello(hello)) => hello,
        Ok(_) => {
            let failure = ErrorValue::from(ProtocolError::MalformedPayload {
                kind: opening.kind(),
                detail: "a link opens with a hello".to_owned(),
            });
            return refuse_opening(failure, &mut reader, writer, &limits, &record).await;
        }
        // A hello this build cannot read — what an older agent meets from a client whose hello
        // changed shape — is a protocol this agent does not share, and the peer is told so.
        Err(failure) => {
            return refuse_opening(
                ErrorValue::from(failure),
                &mut reader,
                writer,
                &limits,
                &record,
            )
            .await;
        }
    };

    let authorization = match resolve(&config.authorization, peer_key.as_ref()) {
        Ok(authorization) => authorization,
        Err(refusal) => {
            // §59.1: the refusal happens after the cryptographic handshake and *before* provider
            // negotiation, and it discloses nothing beyond the rejection itself — no provider,
            // no schema, no capability, no target.
            let kind = if refusal.code() == ErrorCode::RemoteUnauthenticated {
                AuditKind::ClientVerificationFailed
            } else {
                AuditKind::UnknownClientRefused
            };
            record(AuditEvent::new(kind, "unaccepted", "denied").with_error_code(refusal.code()));
            let frame = reject(Reject::refusing(&refusal))?;
            refuse_within(&mut reader, writer, &frame, &limits).await;
            return Ok(());
        }
    };
    let connection_id = authorization.context().map_or_else(
        || "carried".to_owned(),
        |context| context.connection_id().to_owned(),
    );
    let label = authorization
        .context()
        .and_then(AuthorizationContext::client_label)
        .map(ToOwned::to_owned);
    let event = |kind: AuditKind, result: &'static str| {
        AuditEvent::new(kind, connection_id.clone(), result).with_label(label.as_deref())
    };

    let accept = match negotiate(&hello, &config.offer_for(&authorization)) {
        Ok(accept) => accept,
        Err(refusal) => {
            record(
                event(AuditKind::ProtocolMismatch, "denied")
                    .with_error_code(ErrorCode::RemoteProtocolMismatch),
            );
            let frame = reject(refusal)?;
            refuse_within(&mut reader, writer, &frame, &limits).await;
            return Ok(());
        }
    };
    record(event(AuditKind::ConnectionAccepted, "allowed").with_protocol_version(accept.version()));
    let window = accept.credit_window();
    // The protocol features this link negotiated: a request for one the agent did not announce
    // is a frame the peer had no business sending (ADR-1056, rule 2).
    let features: Vec<String> = accept
        .capabilities()
        .iter()
        .filter(|id| crate::is_feature(id))
        .cloned()
        .collect();
    let negotiated = |feature: &str| features.iter().any(|offered| offered == feature);
    let frames = spawn_writer(writer, limits.clone());
    let payload = encode_message(&Message::Accept(accept), &limits).map_err(ErrorValue::from)?;
    frames
        .send(Frame::new(FrameKind::Accept, 0, payload))
        .map_err(|_| unreachable("the link closed before the handshake was answered"))?;

    let service = Arc::new(service);
    let streams: Streams = Arc::new(Mutex::new(HashMap::new()));
    // Cancelled streams whose producer has not stopped or whose frames are still queued: at most
    // `max_streams` at once. Past that the loop stops reading the peer until one has drained, so
    // a peer that opens and cancels without reading is held back rather than queued for
    // (ADR-1115, review R3-1).
    let draining = Arc::new(Semaphore::new(limits.max_streams()));
    // However this loop ends — the caller hung up, the transport failed, or the session was
    // dropped from outside (a revocation, a shutdown) — its streams end with it: every producer is
    // cancelled, and the wire is hung up before any of them can write a closing `end` that the
    // caller would read as a complete answer (#219 (b), ADR-1099).
    let mut ended = Ended {
        streams: Arc::clone(&streams),
        frames: frames.clone(),
        returned: false,
    };

    let session = async {
        // The writer is half the session: when it gives up — the peer read nothing for the
        // write deadline, or the transport failed — the session ends with it, rather than going
        // on reading and running requests whose answers go nowhere (review R2R-3).
        let gave_up = |failure: WriteFailure| {
            let error = failure.error();
            let (kind, result) = match failure {
                WriteFailure::Stalled(_) => (AuditKind::ConnectionLimitDenied, "denied"),
                WriteFailure::Failed => (AuditKind::ClientDisconnected, "ended"),
            };
            record(event(kind, result).with_error_code(error.code()));
            error
        };
        loop {
            let next = tokio::select! {
                next = reader.next() => next,
                failure = frames.failed() => return Err(gave_up(failure)),
            };
            let Some(frame) = next? else {
                record(event(AuditKind::ClientDisconnected, "ended"));
                return Ok(());
            };
            let id = frame.stream();
            let message = decode_message(frame.kind(), frame.payload(), &schemas, &limits)
                .map_err(ErrorValue::from)?;
            match message {
                Message::StartQuery(query) => {
                    // §10.2: the offer was already filtered, and that is not the enforcement. This
                    // check runs on the dispatch path, from the connection's own context, whatever
                    // the negotiation happened to contain — §65.3 names hiding a capability in
                    // `Accept` and executing a forged request for it as a failure mode.
                    // File content and environment values need their own grant (#318, ADR-1416).
                    let (refusal, requested) = read_refusal(&authorization, &query, "get");
                    if let Some(refusal) = &refusal {
                        record(
                            event(AuditKind::AuthorizationDenied, "denied")
                                .with_requested_capability(requested)
                                .with_error_code(refusal.code()),
                        );
                    }
                    let authorization = authorization.clone();
                    start(&streams, &frames, &limits, id, window, |responder| {
                        let service = Arc::clone(&service);
                        async move {
                            if let Some(refusal) = refusal {
                                return Some(refusal);
                            }
                            service.query(&authorization, query, &responder).await.err()
                        }
                    })
                    .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                }
                Message::StartSubscribe(query) => {
                    let (refusal, requested) = read_refusal(&authorization, &query, "watch");
                    if let Some(refusal) = &refusal {
                        record(
                            event(AuditKind::AuthorizationDenied, "denied")
                                .with_requested_capability(requested)
                                .with_error_code(refusal.code()),
                        );
                    }
                    let authorization = authorization.clone();
                    start(&streams, &frames, &limits, id, window, |responder| {
                        let service = Arc::clone(&service);
                        async move {
                            if let Some(refusal) = refusal {
                                return Some(refusal);
                            }
                            service
                                .subscribe(&authorization, query, &responder)
                                .await
                                .err()
                        }
                    })
                    .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                }
                Message::StartAdapt(request) => {
                    // Adapting runs a program of the caller's choosing on this host. No entry in
                    // `docs/contracts/capabilities.yaml` names it, so no grant can name it either, and a
                    // policy-governed connection is refused: §9.4's observe-only default does not
                    // include running things, and Appendix C denies what it cannot name.
                    let refusal = match &authorization {
                        PeerAuthorization::CarriedByTransport => None,
                        PeerAuthorization::Policy(_) => authorization
                            .require_action(None, &format!("adapt {}", request.argv().join(" ")))
                            .err(),
                    };
                    if let Some(refusal) = &refusal {
                        record(
                            event(AuditKind::AuthorizationDenied, "denied")
                                .with_requested_capability("adapt")
                                .with_error_code(refusal.code()),
                        );
                    }
                    let authorization = authorization.clone();
                    start(&streams, &frames, &limits, id, window, |responder| {
                        let service = Arc::clone(&service);
                        async move {
                            if let Some(refusal) = refusal {
                                return Some(refusal);
                            }
                            service
                                .adapt(&authorization, request, &responder)
                                .await
                                .err()
                        }
                    })
                    .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                }
                Message::Act(request) => {
                    // The capability is resolved from this agent's own contracts, never from the
                    // request: a peer that could name the capability it needs would be authorizing
                    // itself (§65.2). An action this agent cannot name is denied (Appendix C).
                    let refusal = match &authorization {
                        PeerAuthorization::CarriedByTransport => None,
                        PeerAuthorization::Policy(_) => authorization
                            .require_action(
                                config
                                    .action_capability(request.target_name(), request.operation()),
                                &format!("{} {}", request.operation(), request.target_name()),
                            )
                            .err(),
                    };
                    // §14.1's last bullet: the request and its result, for every authorized action.
                    let needed = config
                        .action_capability(request.target_name(), request.operation())
                        .map_or_else(
                            || format!("{} {}", request.operation(), request.target_name()),
                            ToOwned::to_owned,
                        );
                    record(match &refusal {
                        Some(refusal) => event(AuditKind::AuthorizationDenied, "denied")
                            .with_requested_capability(needed.clone())
                            .with_error_code(refusal.code()),
                        None => event(AuditKind::ActionRequested, "allowed")
                            .with_requested_capability(needed.clone()),
                    });
                    let authorization = authorization.clone();
                    start(&streams, &frames, &limits, id, window, |responder| {
                        let service = Arc::clone(&service);
                        async move {
                            if let Some(refusal) = refusal {
                                return Some(refusal);
                            }
                            match service.act(&authorization, request).await {
                                Ok(outcome) => {
                                    let _ = responder.send_outcome(outcome).await;
                                    None
                                }
                                Err(error) => Some(error),
                            }
                        }
                    })
                    .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                }
                Message::Probe if negotiated(crate::PROBE_CAPABILITY) => {
                    // Answered here, in the loop, at once: no task, no provider, no credit — the
                    // round trip it measures is the link and this loop, nothing else (ADR-1095).
                    // Not unbounded, though: an answer the peer leaves unread counts against the
                    // connection's allowance (ADR-1115).
                    if let Ok(payload) = encode_message(&Message::End, &limits) {
                        uncredited(&frames, Frame::new(FrameKind::End, id, payload))
                            .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                    }
                }
                Message::ListLinks if negotiated(crate::LINKS_CAPABILITY) => {
                    // The far side's link table is its information: served under exactly the check
                    // `get link` is served under (§10.2), refused and recorded where it is not
                    // (§14.1). `link.list` is the capability `get link` declares.
                    let refusal = authorization.require_observe("get link").err();
                    if let Some(refusal) = &refusal {
                        record(
                            event(AuditKind::AuthorizationDenied, "denied")
                                .with_requested_capability("link.list")
                                .with_error_code(refusal.code()),
                        );
                    }
                    let authorization = authorization.clone();
                    start(&streams, &frames, &limits, id, window, |responder| {
                        let service = Arc::clone(&service);
                        async move {
                            if let Some(refusal) = refusal {
                                return Some(refusal);
                            }
                            match service.links(&authorization).await {
                                Ok(table) => {
                                    let _ = responder.send_link_table(table).await;
                                    None
                                }
                                Err(error) => Some(error),
                            }
                        }
                    })
                    .map_err(|refusal| overrun(refusal, &limits, &record, &event))?;
                }
                Message::Cancel => {
                    // A cancelled stream gives its place among `max_streams` back at once, as the
                    // client's own count does the moment it sends the cancel; what it still has —
                    // a producer that has not stopped, frames not yet taken — holds a place among
                    // the streams that drain instead, and this loop waits for one before it reads
                    // on (ADR-1115, review R3-1).
                    if with_streams(&streams, |open| open.contains_key(&id)) {
                        let room = tokio::select! {
                            room = Arc::clone(&draining).acquire_owned() => room.ok(),
                            failure = frames.failed() => return Err(gave_up(failure)),
                        };
                        if let Some(stream) = with_streams(&streams, |open| open.remove(&id)) {
                            // Withdrawn first, so nothing it queues from here on is written.
                            stream
                                .withdrawn
                                .store(true, std::sync::atomic::Ordering::SeqCst);
                            stream.cancel.cancel();
                            // Closing the window wakes a producer that is waiting for credit it
                            // will never be granted; without it, cancelling a stalled stream would
                            // do nothing.
                            stream.credit.close();
                            *stream
                                .draining
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = room;
                        }
                    }
                }
                Message::Credit(granted) => {
                    with_streams(&streams, |open| {
                        if let Some(stream) = open.get(&id) {
                            grant(&stream.credit, granted, &limits);
                        }
                    });
                }
                other => {
                    return Err(ErrorValue::from(ProtocolError::MalformedPayload {
                        kind: other.kind(),
                        detail: "an agent is asked, it is not told".to_owned(),
                    }));
                }
            }
        }
    };
    // The loop returned: the session ended on its own terms, so what it queued may still leave
    // within the linger. A future dropped from outside (a revocation) never gets here.
    let result = session.await;
    ended.returned = true;
    result
}

/// Ends a session's streams when its serving loop ends, however it ends.
struct Ended {
    streams: Streams,
    frames: FrameSink,
    /// Whether the serving loop returned. A session whose future was dropped from outside — a
    /// revocation, a shutdown — did not, and its peer is owed nothing further: the socket is let
    /// go at once, with nothing still queued written to it (v0.4.1 §12.5, review R2R-4).
    returned: bool,
}

impl Drop for Ended {
    fn drop(&mut self) {
        // The hang-up is queued first, so whatever a cancelled producer queues after it — the
        // `end` its stream would close with — is never written.
        if self.returned {
            self.frames.hangup();
        } else {
            self.frames.abandon();
        }
        let open: Vec<ServerStream> = with_streams(&self.streams, |open| {
            open.drain().map(|(_, stream)| stream).collect()
        });
        for stream in open {
            stream.cancel.cancel();
            stream.credit.close();
        }
    }
}

/// Adds credit without ever letting the counter run away from a peer that keeps granting.
fn grant(credit: &Semaphore, granted: u32, limits: &Limits) {
    let ceiling = limits.max_credit() as usize;
    let room = ceiling.saturating_sub(credit.available_permits());
    credit.add_permits((granted as usize).min(room));
}

/// Registers a stream and runs `body` on it, ending the stream when the body returns.
fn start<F, Fut>(
    streams: &Streams,
    frames: &FrameSink,
    limits: &Limits,
    id: u32,
    window: u32,
    body: F,
) -> Result<(), Refused>
where
    F: FnOnce(StreamResponder) -> Fut,
    Fut: std::future::Future<Output = Option<ErrorValue>> + Send + 'static,
{
    static OPENINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let opening = OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let responder = StreamResponder {
        id,
        frames: frames.clone(),
        credit: Arc::new(Semaphore::new(window as usize)),
        unwritten: Arc::new(Semaphore::new(window.max(1) as usize)),
        withdrawn: Withdrawn::default(),
        cancel: CancelToken::new(),
        limits: limits.clone(),
    };
    let draining = Draining::default();
    let admitted = with_streams(streams, |open| {
        if open.len() >= limits.max_streams() || open.contains_key(&id) {
            return false;
        }
        open.insert(
            id,
            ServerStream {
                cancel: responder.cancel.clone(),
                credit: Arc::clone(&responder.credit),
                opening,
                withdrawn: Arc::clone(&responder.withdrawn),
                draining: Arc::clone(&draining),
            },
        );
        true
    });
    if !admitted {
        // The refusal and its `end` cost the peer nothing to ask for, so they count against the
        // connection's allowance like a probe's answer (ADR-1115).
        let refusal = ErrorValue::from(ProtocolError::TooManyStreams {
            limit: limits.max_streams(),
        });
        if let Ok(payload) = encode_message(&Message::Failure(refusal), limits) {
            uncredited(frames, Frame::new(FrameKind::Failure, id, payload))?;
        }
        if let Ok(payload) = encode_message(&Message::End, limits) {
            uncredited(frames, Frame::new(FrameKind::End, id, payload))?;
        }
        return Ok(());
    }
    let future = body(responder.clone());
    let streams = Arc::clone(streams);
    tokio::spawn(async move {
        if let Some(error) = future.await {
            let _ = responder.fail(error).await;
        }
        responder.finish(Slot {
            streams,
            id: responder.id,
            opening,
            _draining: draining,
        });
    });
    Ok(())
}

/// Queues a frame no credit governs; an overrun is the peer not reading what it asked for.
fn uncredited(frames: &FrameSink, frame: Frame) -> Result<(), Refused> {
    match frames.send_uncredited(frame) {
        Ok(()) | Err(Refused::Gone) => Ok(()),
        Err(Refused::Overrun) => Err(Refused::Overrun),
    }
}

/// Ends a connection whose peer left [`Limits::max_uncredited_frames`] answers unread: recorded
/// as a
/// connection ended for a limit, and failed with the bound it exceeded (ADR-1115).
fn overrun(
    _refused: Refused,
    limits: &Limits,
    record: &impl Fn(AuditEvent),
    event: &impl Fn(AuditKind, &'static str) -> AuditEvent,
) -> ErrorValue {
    let error = ErrorValue::from(ProtocolError::UnreadAnswers {
        limit: limits.max_uncredited_frames(),
    });
    record(event(AuditKind::ConnectionLimitDenied, "denied").with_error_code(error.code()));
    error
}

/// Whether one declared capability is inside what this peer may use (§9.4, §9.6).
///
/// Two rules, and the second is the one that stops a risk class from being a back door: a
/// capability that needs elevation requires an exact grant even when its risk reads as a plain
/// read, because §9.6 says elevation and destructiveness "MUST require exact explicit grant even
/// if a future policy profile otherwise allows mutations".
fn permits(peer: &PeerAuthorization, capability: &CapabilityDescriptor) -> bool {
    use ono_provider_api::Risk;
    // A read of file content or environment values is outside observe, and is offered only to a
    // client that may observe and holds the exact id (#318, ADR-1416).
    if crate::EXPLICIT_READ_CAPABILITIES.contains(&capability.id()) {
        return peer.allows_observe() && peer.allows_action(capability.id());
    }
    let observation = matches!(capability.risk(), Risk::Read | Risk::Observe);
    if observation && !capability.needs_elevation() {
        return peer.allows_observe();
    }
    peer.allows_action(capability.id())
}

/// The refusal a query or a subscription meets on the dispatch path, and the capability the audit
/// event names for it (§10.2, §14.2).
///
/// `default_verb` is how the request is spelled when the peer sent no verb — `get` for a query,
/// `watch` for a subscription — which is what every earlier build recorded.
fn read_refusal(
    authorization: &PeerAuthorization,
    query: &RemoteQuery,
    default_verb: &str,
) -> (Option<ErrorValue>, String) {
    let verb = if query.verb().is_empty() {
        default_verb
    } else {
        query.verb()
    };
    let what = format!("{verb} {}", query.target_name());
    let refusal = authorization
        .require_read(query.target_name(), query.verb(), &what)
        .err();
    let requested = crate::explicit_read_capability(query.target_name(), query.verb())
        .map_or(what, ToOwned::to_owned);
    (refusal, requested)
}

/// Decides what this connection may do, once, from what the transport proved (§2.2, §10.3).
///
/// # Errors
///
/// `remote.unauthenticated` when the transport authenticated nobody and a store was configured,
/// and `remote.unauthorized` when the authenticated client is not listed.
fn resolve(
    authorization: &ServerAuthorization,
    peer_key: Option<&crate::HostKey>,
) -> Result<PeerAuthorization, ErrorValue> {
    let ServerAuthorization::Store(store) = authorization else {
        return Ok(PeerAuthorization::CarriedByTransport);
    };
    let Some(key) = peer_key else {
        return Err(crate::authorization::unauthenticated_refusal());
    };
    let context: AuthorizationContext = store.authorize(key.fingerprint())?;
    Ok(PeerAuthorization::Policy(Arc::new(context)))
}
