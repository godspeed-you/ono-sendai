//! The local end of a link: a remote machine mounted as ordinary providers (spec §21.4).
//!
//! Spec §21's promise is that a linked machine is not a different kind of thing to talk to:
//! `get process` against it is the same command, the same records, the same schema, the same
//! partial-failure semantics as at home. The way this crate keeps that promise is to make the
//! remote end *be* a [`Provider`]: [`RemoteLink::connect`] performs the handshake and the trust
//! decision, and hands back one [`RemoteProvider`] per negotiated target, ready to be
//! registered into the same [`ProviderRegistry`](ono_provider_api::ProviderRegistry) the local
//! providers live in. Everything above the registry — the evaluator, the pipeline, the renderer
//! — works unchanged, because nothing above the registry can tell.
//!
//! What does change is provenance: every arriving record is re-tagged with the host it came
//! from (spec §25.2, [`crate::retag`]), so `inspect` and the remote-context prompt of spec
//! §14.4 can always say where an object lives.

use std::sync::{Arc, Mutex, OnceLock};

use ono_core::ErrorCode;
use ono_pipeline::{Boundedness, PipelineConfig, ValueStream};
use ono_protocol::{
    ActRequest, ClientConfig, Link, Negotiated, ProviderDescriptor, RemoteMessage, RemoteQuery,
    RemoteStream, Transport,
};
use ono_provider_api::{
    Action, ActionOutcome, Availability, Capability, EventStream, ObjectRef, Provider, Query,
    Selector,
};
use ono_value::{ErrorValue, Schema, Value};

use crate::retag::{retag_event, retag_record, retag_value};

/// An established link to a remote machine, and the providers it negotiated.
///
/// Dropping the link does not tear down providers that were already registered elsewhere: each
/// [`RemoteProvider`] keeps the connection alive for as long as it is mounted.
#[derive(Debug)]
pub struct RemoteLink {
    link: Arc<Link>,
    host: Arc<str>,
    providers: Vec<Arc<RemoteProvider>>,
}

impl RemoteLink {
    /// Performs the handshake and the trust decision over `transport`, then derives one
    /// mountable provider per target the remote negotiated.
    ///
    /// # Errors
    ///
    /// Exactly [`Link::connect`]'s: `remote.host_key_changed` (E0603) for a peer presenting a
    /// key other than the pinned one — never a prompt (ADR-0015 T5/T6) — `safety.policy_denied`
    /// (E0702) when the trust policy will not accept the peer, `remote.protocol_mismatch`
    /// (E0602) and `remote.unreachable` (E0601) for a peer that cannot be spoken to.
    pub async fn connect<T: Transport>(
        transport: T,
        config: ClientConfig,
    ) -> Result<Self, ErrorValue> {
        let host: Arc<str> = Arc::from(config.host());
        let schemas = Arc::clone(config.schemas());
        let link = Arc::new(Link::connect(transport, config).await?);

        // The schemas the remote will send, as this side defines them; decoding already
        // guarantees an arriving record satisfies a schema this side knows.
        let negotiated_schemas: Vec<Arc<Schema>> = schemas
            .schemas()
            .filter(|schema| {
                link.negotiated()
                    .schemas()
                    .iter()
                    .any(|id| id == &schema.id().to_string())
            })
            .map(Arc::clone)
            .collect();

        let mut providers = Vec::new();
        for descriptor in link.negotiated().providers() {
            for target in descriptor.targets() {
                // A name the peer advertised that is not a target word, or that would take the
                // process past its bound of interned names, mounts nothing (#335, ADR-1442).
                let Some(target) = intern_target(target) else {
                    continue;
                };
                providers.push(Arc::new(RemoteProvider::new(
                    Arc::clone(&link),
                    Arc::clone(&host),
                    descriptor,
                    target,
                    negotiated_schemas.clone(),
                    link.negotiated().peer().clock().cloned(),
                )));
            }
        }
        Ok(Self {
            link,
            host,
            providers,
        })
    }

    /// The host this link is to, as the user named it.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Says goodbye to the far end now: queued frames are flushed and the transport is shut
    /// down, so an agent reading a pipe sees end of input and ends its loop.
    ///
    /// Dropping the link does the same, but only once every mounted provider derived from it
    /// has gone too; a caller that must know the peer is leaving — because it is about to wait
    /// for the process serving it — says so explicitly.
    pub fn hangup(&self) {
        self.link.hangup();
    }

    /// Everything the handshake settled (spec §21.2).
    #[must_use]
    pub fn negotiated(&self) -> &Negotiated {
        self.link.negotiated()
    }

    /// One mountable provider per negotiated target, the visibly unavailable ones included
    /// (spec §21.3: a reduced capability set must be visible, not silent).
    #[must_use]
    pub fn providers(&self) -> &[Arc<RemoteProvider>] {
        &self.providers
    }

    /// Registers every negotiated provider into `registry`, after which `get <target>` reaches
    /// the remote machine through the ordinary provider path.
    pub fn register_into(&self, registry: &mut ono_provider_api::ProviderRegistry) {
        for provider in &self.providers {
            registry.register(Arc::clone(provider) as Arc<dyn Provider>);
        }
    }

    /// Performs one action on the remote machine and waits for its structured outcome
    /// (spec §11.5).
    ///
    /// The mounted [`RemoteProvider`] forwards [`Provider::act`] through this same path; the
    /// explicit form exists for callers that build an [`ActRequest`] directly.
    ///
    /// # Errors
    ///
    /// Whatever the remote refused with, or `remote.unreachable` when the link failed first.
    pub async fn act(&self, request: &ActRequest) -> Result<ActionOutcome, ErrorValue> {
        self.link.act(request).await
    }

    /// Asks the remote to adapt `argv` for `demand` (spec v0.3 §1.54): the stream carries the
    /// records it decoded — retag them with [`RemoteLink::retag`] — or its refusal.
    ///
    /// # Errors
    ///
    /// As [`Link::adapt`].
    pub fn adapt(
        &self,
        argv: &[String],
        demand: &str,
        explain_only: bool,
    ) -> Result<RemoteStream, ErrorValue> {
        self.link.adapt(
            &ono_protocol::AdaptRequest::new(argv.iter().cloned(), demand)
                .explain_only(explain_only),
        )
    }

    /// Marks a value as observed across this link, the way every remote record is marked.
    #[must_use]
    pub fn retag(&self, value: Value) -> Value {
        retag_value(value, &self.host)
    }

    /// The stamp everything arriving over this link carries (v0.5 §24.2).
    #[must_use]
    pub fn ingest(&self) -> crate::RemoteIngest {
        crate::RemoteIngest::new(&self.host, self.link.negotiated().peer().clock().cloned())
    }

    /// What the far side can answer about time, as §24.1 requires negotiation to report.
    #[must_use]
    pub fn temporal(&self) -> ono_protocol::RemoteTemporal {
        self.link.negotiated().temporal()
    }

    /// The underlying protocol link, for callers that need raw streams.
    #[must_use]
    pub fn protocol(&self) -> &Link {
        &self.link
    }
}

/// One remote target, mounted as an ordinary [`Provider`].
///
/// Its `id` is the *remote* provider's id — `linux.procfs` stays `linux.procfs` — because that
/// is who really produced the records, and provenance must keep saying so (spec §25.2). Which
/// machine it ran on is the provenance link, not the provider name.
#[derive(Debug)]
pub struct RemoteProvider {
    link: Arc<Link>,
    host: Arc<str>,
    id: String,
    targets: [&'static str; 1],
    schemas: Vec<Arc<Schema>>,
    capabilities: Vec<Capability>,
    availability: Availability,
    temporal: ono_provider_api::TemporalCapabilities,
    clock: Option<ono_protocol::PeerClock>,
}

impl RemoteProvider {
    fn new(
        link: Arc<Link>,
        host: Arc<str>,
        descriptor: &ProviderDescriptor,
        target: &'static str,
        schemas: Vec<Arc<Schema>>,
        clock: Option<ono_protocol::PeerClock>,
    ) -> Self {
        let availability = match descriptor.unavailable_reason() {
            None => Availability::Available,
            Some(reason) => Availability::unavailable(reason),
        };
        Self {
            link,
            host,
            id: descriptor.id().to_owned(),
            targets: [target],
            schemas,
            capabilities: descriptor
                .capabilities()
                .iter()
                .map(ono_protocol::CapabilityDescriptor::to_capability)
                .collect(),
            availability,
            temporal: descriptor.temporal(),
            clock,
        }
    }

    /// The one target this instance answers about.
    fn target(&self) -> &'static str {
        self.targets[0]
    }

    /// The stamp this provider's arriving observations carry (v0.5 §24.2).
    ///
    /// The three instants of §3.3 and the clock domain of §25.5, for whoever turns an arriving
    /// record into a temporal event. The provider itself never writes one: a `ValueStream`
    /// carries values, and where those values become ledger events is the recorder's business.
    #[must_use]
    pub fn ingest(&self) -> crate::RemoteIngest {
        crate::RemoteIngest::new(&self.host, self.clock.clone())
    }
}

#[async_trait::async_trait]
impl Provider for RemoteProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn targets(&self) -> &[&str] {
        &self.targets
    }

    fn schemas(&self) -> Vec<Arc<Schema>> {
        self.schemas.clone()
    }

    fn capabilities(&self) -> Vec<Capability> {
        self.capabilities.clone()
    }

    fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// What the far side said it can answer about time, as negotiation reported it (§24.1).
    ///
    /// Never widened here. A peer built before v0.5 declared nothing and therefore claims
    /// nothing, which is the honest reading and the one §24.5 acts on.
    fn temporal(&self) -> ono_provider_api::TemporalCapabilities {
        self.temporal
    }

    /// The objects `query` matched within `window`, asked of the far side (§24.5).
    ///
    /// §24.5: "If the local machine has only local history and the remote has none, it MUST say
    /// so." So a remote that did not declare `historical_query` is refused here, by name and by
    /// host, rather than being asked a question it would answer with current state.
    fn history(
        &self,
        query: &Query,
        window: &ono_provider_api::TimeWindow,
    ) -> Result<ValueStream, ErrorValue> {
        if !self.temporal.historical_query {
            return Err(ono_provider_api::unsupported_history(&format!(
                "{} on {}",
                self.id, self.host
            ))
            .with_metadata("host", Value::string(&self.host))
            .with_metadata("provider", Value::string(&self.id)));
        }
        let remote = self
            .link
            .query(&RemoteQuery::from_query(query).over(*window))?;
        let host = Arc::clone(&self.host);
        Ok(ValueStream::spawn(
            PipelineConfig::new(),
            Boundedness::Bounded,
            move |sink| async move {
                let mut remote = remote;
                loop {
                    let message = tokio::select! {
                        biased;
                        () = sink.cancel_token().cancelled() => break,
                        message = remote.recv() => message,
                    };
                    let delivered = match message {
                        Some(RemoteMessage::Value(value)) => {
                            sink.send(retag_value(value, &host)).await
                        }
                        Some(RemoteMessage::Failure(error)) => sink.fail(error).await,
                        Some(RemoteMessage::Event(_)) => Ok(()),
                        None => break,
                    };
                    if delivered.is_err() {
                        break;
                    }
                }
            },
        ))
    }

    fn snapshot(&self, query: &Query) -> Result<ValueStream, ErrorValue> {
        let remote = self.link.query(&RemoteQuery::from_query(query))?;
        let host = Arc::clone(&self.host);
        Ok(ValueStream::spawn(
            PipelineConfig::new(),
            Boundedness::Bounded,
            move |sink| async move {
                let mut remote = remote;
                loop {
                    // Biased, so cancelling the pipeline stops the remote producer rather than
                    // racing it for one more value; dropping `remote` sends the cancel.
                    let message = tokio::select! {
                        biased;
                        () = sink.cancel_token().cancelled() => break,
                        message = remote.recv() => message,
                    };
                    let delivered = match message {
                        Some(RemoteMessage::Value(value)) => {
                            sink.send(retag_value(value, &host)).await
                        }
                        Some(RemoteMessage::Failure(error)) => sink.fail(error).await,
                        Some(RemoteMessage::Event(_)) => Ok(()),
                        None => break,
                    };
                    if delivered.is_err() {
                        break;
                    }
                }
            },
        ))
    }

    fn subscribe(&self, query: &Query) -> Result<EventStream, ErrorValue> {
        let remote = self.link.subscribe(&RemoteQuery::from_query(query))?;
        let host = Arc::clone(&self.host);
        let link = Arc::clone(&self.link);
        Ok(EventStream::spawn(PipelineConfig::new(), move |sink| {
            async move {
                let mut remote = remote;
                // A failure on a subscription concerns one item and the stream goes on (spec
                // §16.5); a subscription that then ends did not finish — its source failed — and
                // one that ends while the link is down lost its link. Either way the consumer is
                // told why, never handed an ending (v0.9 §14.9, §20.2; ADR-1476).
                let mut failed = None;
                while let Some(message) = remote.recv().await {
                    match message {
                        RemoteMessage::Event(event) => {
                            if sink.send(retag_event(event, &host)).await.is_err() {
                                return;
                            }
                        }
                        RemoteMessage::Failure(error) => failed = Some(error),
                        RemoteMessage::Value(_) => {}
                    }
                }
                if sink.is_cancelled() {
                    return;
                }
                if let Some(error) = failed.or_else(|| link.failure()) {
                    sink.fail(error);
                }
            }
        }))
    }

    async fn resolve(&self, selector: &Selector) -> Result<Vec<ObjectRef>, ErrorValue> {
        let mut remote = self
            .link
            .query(&RemoteQuery::target(self.target()).with(selector.clone()))?;
        let mut refs = Vec::new();
        let mut failure = None;
        while let Some(message) = remote.recv().await {
            match message {
                RemoteMessage::Value(Value::Record(record)) => {
                    let retagged = retag_record(&record, &self.host);
                    if let Some(reference) = ObjectRef::of(&retagged) {
                        refs.push(reference);
                    }
                }
                RemoteMessage::Failure(error) => failure = Some(error),
                RemoteMessage::Value(_) | RemoteMessage::Event(_) => {}
            }
        }
        match failure {
            // A failure beside resolved objects is a partial answer; the objects stand. An
            // object that is not there is not a failure to resolve either — the local
            // providers answer "nothing" for a missing pid, and ADR-0036 wants the far side to
            // end the same way, so the shell writes the same `io.not_found` row for both.
            Some(error) if refs.is_empty() && error.code() != ErrorCode::IoNotFound => Err(error),
            _ => Ok(refs),
        }
    }

    async fn act(&self, action: &Action) -> Result<ActionOutcome, ErrorValue> {
        // The request crosses whole — operation, target identity, every argument, the dry-run
        // flag — and the answer comes back as the structured outcome of spec §11.5: an action
        // that was attempted and failed arrives as a `Failed` outcome with its error intact,
        // never collapsed into a transport error (spec §16.5).
        self.link.act(&ActRequest::from_action(action)).await
    }
}

/// The most distinct target names one process interns (#335, ADR-1442).
///
/// The core vocabulary (`docs/contracts/targets.yaml`) is about a hundred words and a machine's
/// plugins add tens; the bound is far above both and keeps what a hostile peer can make a client
/// hold forever to `MAX_INTERNED_TARGETS * MAX_TARGET_NAME` bytes.
pub(crate) const MAX_INTERNED_TARGETS: usize = 1024;

/// The longest target name a peer may advertise, in bytes.
pub(crate) const MAX_TARGET_NAME: usize = 64;

/// Whether `name` is a target word: a lowercase ASCII letter, then lowercase letters, digits,
/// `-`, `_` or `.`, at most [`MAX_TARGET_NAME`] bytes (`pod`, `zfs-dataset`).
fn target_word(name: &str) -> bool {
    name.len() <= MAX_TARGET_NAME
        && name
            .bytes()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
}

/// Interns a target name, so a provider whose targets are only known at negotiation time can
/// still answer [`Provider::targets`], which returns borrowed names.
///
/// The table keeps one copy of each *distinct* name for the life of the process. The names come
/// from whatever a peer advertised, so the table holds only target words, and at most
/// [`MAX_INTERNED_TARGETS`] of them: a name that is not a target word, or a new name once the table
/// is full, is answered with `None`, and its provider is not mounted (#335, ADR-1442). A name
/// already in the table is always answered, so the targets a session has used keep working.
pub(crate) fn intern_target(name: &str) -> Option<&'static str> {
    static NAMES: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    if !target_word(name) {
        return None;
    }
    let names = NAMES.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = match names.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(existing) = guard.iter().find(|candidate| **candidate == name) {
        return Some(existing);
    }
    if guard.len() >= MAX_INTERNED_TARGETS {
        return None;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    guard.push(leaked);
    Some(leaked)
}
