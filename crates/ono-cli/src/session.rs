//! The state one shell session carries: where it is, what it knows, and what it is running.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use ono_core::{ErrorCode, ExitStatus};
use ono_pipeline::Budget;
use ono_process::Executor;
use ono_provider_api::ProviderRegistry;
use ono_value::{ErrorValue, Value};

/// What the evaluator is allowed to do.
///
/// Config mode is the restricted evaluation of ADR-0010: reading `config.ono` must not execute a
/// program, reach the network or load a plugin, so the restriction lives in the context rather
/// than in each command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Ordinary evaluation.
    Normal,
    /// Reading a configuration file (ADR-0010).
    Config,
}

/// One lexical scope's bindings.
type Scope = BTreeMap<String, Value>;

/// Scopes taken off a session by [`Session::detach_scopes`], to be put back by
/// [`Session::attach_scopes`]: the invocation frame of a function whose body outlives the call.
#[derive(Debug, Default)]
pub struct DetachedScopes {
    scopes: Vec<Scope>,
    definitions: Vec<BTreeMap<String, Definition>>,
}

/// The part of a session a background job's evaluator is built from (ADR-0952).
///
/// Every field can cross to the job's thread, which a whole `Session` cannot: the job builds its
/// own session out of this on its own thread, with an executor that never touches a terminal.
pub struct JobSnapshot {
    executor: Executor,
    cwd: PathBuf,
    env: BTreeMap<OsString, OsString>,
    inherited_env: BTreeMap<OsString, OsString>,
    env_provider: std::sync::Arc<ono_provider_linux::EnvProvider>,
    scopes: Vec<Scope>,
    definitions: Vec<BTreeMap<String, Definition>>,
    status: ExitStatus,
    runtime: Option<std::sync::Arc<tokio::runtime::Runtime>>,
    frames: Vec<ShellFrame>,
    selection: Option<Value>,
    results: ono_history::ResultHistory,
    providers: Option<ProviderRegistry>,
    adapters: Option<std::sync::Arc<ono_adapter::Registry>>,
    #[cfg(feature = "kuang")]
    plugin_providers: Vec<std::sync::Arc<crate::plugin_provider::PluginProvider>>,
    /// The session's tables, the KUANG/11 host among them: a job runs packages in the instances
    /// the session knows, and publishes nothing into them (ADR-0995).
    tables: std::sync::Arc<std::sync::Mutex<crate::session_provider::SessionTables>>,
    settings: crate::settings::Settings,
    theme: std::sync::Arc<ono_render::Theme>,
    live: Option<LiveModel>,
    /// The registry of the link frame the job was started in, for a native line (review R3).
    #[cfg(feature = "remote")]
    linked: Option<ProviderRegistry>,
}

impl JobSnapshot {
    /// Gives the job the model a live stream at the end of its line folds its events into, which
    /// `fg` repaints (ADR-0024, ADR-0958).
    #[must_use]
    pub fn with_live_model(mut self, model: LiveModel) -> Self {
        self.live = Some(model);
        self
    }

    /// What signals the process group the job's evaluator is waiting on, if any — `kill %N` and
    /// Ctrl-C under `fg` reach the job's children through it (spec §18.4).
    #[must_use]
    pub fn canceller(&self) -> ono_process::Canceller {
        self.executor.canceller()
    }

    /// The job's own session, on the thread that will run it.
    #[must_use]
    pub fn into_session(self) -> Session {
        Session {
            environment: EnvironmentState {
                cwd: self.cwd,
                env: self.env,
                inherited_env: self.inherited_env,
                env_provider: self.env_provider,
            },
            scope: ScopeState {
                scopes: self.scopes,
                definitions: self.definitions,
                expanding: Vec::new(),
                published: SharedDefinitions::default(),
            },
            execution: ExecutionState {
                status: self.status,
                executor: self.executor,
                mode: Mode::Normal,
                interactive: false,
                leaving: None,
                runtime: self.runtime,
                background_job: true,
                captures: Vec::new(),
                capture_budget: Budget::command_captures(),
                job_model: self.live,
                handed_over: std::sync::Arc::default(),
            },
            navigation: NavigationState {
                frames: self.frames,
                #[cfg(feature = "remote")]
                links: Vec::new(),
                selection: self.selection,
            },
            history: ResultHistoryState {
                results: self.results,
                #[cfg(feature = "temporal")]
                timeline_windows: Vec::new(),
            },
            jobs: JobState {
                native_jobs: Vec::new(),
                job_started: BTreeMap::new(),
                tables: self.tables,
            },
            provider: ProviderState {
                providers: self.providers,
                adapters: self.adapters,
                adaptations: Vec::new(),
                #[cfg(feature = "kuang")]
                plugin_providers: self.plugin_providers,
                #[cfg(feature = "remote")]
                linked: self.linked,
            },
            presentation: PresentationState {
                settings: self.settings,
                theme: self.theme,
                footer_quiet: false,
            },
        }
    }
}

/// A function the user declared with `fn` (spec §19.3, ADR-0070).
#[derive(Debug)]
pub struct Function {
    /// The declaration, whose spans index `source`.
    pub declaration: ono_parser::FnDecl,
    /// The whole source the declaration was read from, so its body can be run later.
    pub source: std::sync::Arc<str>,
}

/// An alias the user declared with `alias` (spec §6.5, ADR-0070).
#[derive(Debug)]
pub struct Alias {
    /// The pipeline text the alias stands for, exactly as written after the `=`.
    pub expansion: String,
}

/// A function or an alias the session defines at its outermost scope, as completion offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedName {
    /// The name a line calls it by.
    pub name: String,
    /// Whether it is a function or an alias.
    pub kind: ono_command::CandidateKind,
    /// The declaration signature of a function, the expansion of an alias.
    pub doc: String,
}

/// The session's functions and aliases as a view the line editor can hold while the evaluator
/// keeps defining them: the completer is built once, and a name defined at the prompt a moment
/// ago must still complete (issue #223).
pub type SharedDefinitions = std::sync::Arc<std::sync::RwLock<Vec<DefinedName>>>;

/// What a name can be defined as, beside the values `let` binds.
#[derive(Debug, Clone)]
pub enum Definition {
    /// A user function, resolution step 2 (ADR-0011).
    Function(std::sync::Arc<Function>),
    /// An alias, resolution step 3.
    Alias(std::sync::Arc<Alias>),
}

/// How long a link's agent is given to notice the hang-up before it is signalled, and again
/// before it is killed (ADR-0161).
///
/// Closing the agent's input ends it in about a millisecond, so this bound is never reached in
/// practice; it exists so that a far end which ignores end of input cannot make the shell wait
/// for it forever.
#[cfg(feature = "remote")]
pub(crate) const AGENT_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Everything a running shell knows.
/// Everything a running shell knows.
///
/// v0.4.1 §31.1: the shell is not stateless and does not try to be; the goal is that the
/// categories of state are explicit. §31.2's eight groups are the fields below, each owning the
/// invariants for its own data (§31.3), and the methods stay on `Session` so no caller has to
/// know the split.
pub struct Session {
    environment: EnvironmentState,
    scope: ScopeState,
    execution: ExecutionState,
    navigation: NavigationState,
    history: ResultHistoryState,
    jobs: JobState,
    provider: ProviderState,
    presentation: PresentationState,
}

/// Where the session is, and what it hands to a child process.
///
/// v0.4.1 §31.3: this group owns the invariant that binds `cwd` and `PWD` together, and the one
/// that tells an inherited binding from a bound one — `set env` writes here and `get env` reads
/// what was written, through the provider below.
struct EnvironmentState {
    cwd: PathBuf,
    env: BTreeMap<OsString, OsString>,
    /// The environment as the process that started the shell handed it over — what tells an
    /// `inherited` binding from one the session bound (`ono.env-var/1`'s `source`).
    inherited_env: BTreeMap<OsString, OsString>,
    /// The `env` provider registered in `providers()`, handed the session's bindings before
    /// each pipeline runs so `get env` sees what `set env` bound.
    env_provider: std::sync::Arc<ono_provider_linux::EnvProvider>,
}

/// What a name means here: values, functions, aliases, and the expansion in flight.
///
/// Three stacks that are pushed and popped together, which is the invariant this group owns: a
/// scope's bindings and its definitions have the same lifetime, and an alias being expanded is
/// never expanded again (ADR-0011 step 3, ADR-0070).
struct ScopeState {
    scopes: Vec<Scope>,
    /// Functions and aliases, one map per lexical scope, innermost last (ADR-0070).
    definitions: Vec<BTreeMap<String, Definition>>,
    /// The aliases being expanded right now, so an expansion is never expanded again
    /// (ADR-0011 step 3, ADR-0070).
    expanding: Vec<String>,
    /// The outermost scope's functions and aliases, published for completion (issue #223).
    published: SharedDefinitions,
}

/// What the session is running, under which rules, and what it has captured.
///
/// The capture stack and the budget that bounds it are one thing and live together: v0.4.1
/// §23.1 forbids the buffer being "an invisible unlimited vector", and it is not one because
/// every value pushed is charged to the `Budget` beside it (§23.4, ADR-0453, ADR-0457).
struct ExecutionState {
    status: ExitStatus,
    executor: Executor,
    mode: Mode,
    interactive: bool,
    /// Set by `exit`, so the evaluator can unwind without unwinding the process.
    leaving: Option<ExitStatus>,
    /// Built on first use. A shell that runs `echo hi` should not have paid for a thread pool to
    /// do it, and spec §34's cold-start budget is measured on exactly that command.
    ///
    /// Shared with the evaluator a background job forks off (ADR-0952): a provider's sockets
    /// belong to the reactor of the runtime that opened them, so a job runs on the same one.
    runtime: Option<std::sync::Arc<tokio::runtime::Runtime>>,
    /// Whether this session is the evaluator of a background job (spec §18.4, ADR-0952): what it
    /// runs never reads the terminal, and its Ctrl-C is the job's own cancellation.
    background_job: bool,
    /// Sub-pipelines being captured as values, innermost last: while one is open, a finished
    /// native pipeline hands its values here instead of to the terminal (ADR-0072 §4).
    captures: Vec<Vec<Value>>,
    /// What every capture inside the current shell command may retain together (v0.4.1 §23.4).
    capture_budget: Budget,
    /// A background job's live model: where a live stream at the end of the job's own line folds
    /// its events, for `fg` to repaint (ADR-0024, ADR-0958). `None` outside a job.
    job_model: Option<LiveModel>,
    /// Bytes of programs' output held right now for the native stages that read them — counted
    /// against the command's capture ceiling while held, released once read (ADR-0958, review Y1).
    handed_over: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

/// Where the session has gone: the context stack, the links it stands on, what it selected.
///
/// Appendix I.3 protects the trail's semantics, and they are the ones this group holds: a frame
/// remembers what leaving it restores, a link's frames go when the link does, and bare `@` is
/// whatever the last interactive view left selected.
struct NavigationState {
    /// The context stack of spec §14.1, above the implicit ground frame. Each entry pairs the
    /// frame every command sees with what popping it must restore.
    frames: Vec<ShellFrame>,
    /// The remote links this session holds (spec §21.1), by the name the user gave them.
    #[cfg(feature = "remote")]
    links: Vec<SessionLink>,
    /// What the last interactive view left selected — the referent of bare `@` (spec §6.4,
    /// ADR-0033, ADR-0050).
    selection: Option<Value>,
}

/// The retained results of spec §20.2, and the ceilings v0.4.1 §24.1 bounds them by.
///
/// v0.4.1 §31.3 names this group by name: "result-history byte-budget enforcement belongs in
/// `ResultHistoryState`, not scattered across evaluator call sites". It is not scattered —
/// [`Session::retain`] is the one door, it applies the configured limits before it retains, and
/// `ono_history` enforces all four dimensions inside. No evaluator call site decides what fits.
struct ResultHistoryState {
    /// Recent structured results, newest last (spec §20.2). Bounded, so a long session cannot
    /// hold every table it ever printed.
    results: ono_history::ResultHistory,
    /// The window a `timeline` result was drawn from, by the number of the result it drew: the
    /// presentation fact `@-N` replays it with (FINAL-ARC S6, ADR-1340). Only results still
    /// retained keep theirs.
    #[cfg(feature = "temporal")]
    timeline_windows: Vec<(u64, std::sync::Arc<ono_value::RecordValue>)>,
}

/// Background work, and the tables that make it answerable.
///
/// Appendix I.3 protects job reaping, which is this group's invariant: a job leaves the table
/// when it is taken, the detach times are keyed by the same job number the executor issued, and
/// what `get job` answers is published from here before every pipeline (ADR-0090).
struct JobState {
    /// Backgrounded native pipelines (spec §18.4, ADR-0024): jobs in the same table as external
    /// commands, numbered from the executor's own sequence.
    native_jobs: Vec<NativeJob>,
    /// When each external job was detached, by job number; the executor's table does not
    /// record it, and `ono.job/1` requires it.
    job_started: BTreeMap<u32, Value>,
    /// The tables the session publishes for `ono.shell` to answer from — the job table today
    /// (spec §18.4, ADR-0090). Shared with the provider registered in `providers()`.
    tables: std::sync::Arc<std::sync::Mutex<crate::session_provider::SessionTables>>,
}

/// What answers a question: the provider registry, and the external command adapters.
///
/// Both are built on first use and neither is state a session could be reconstructed from —
/// v0.4.1 §31.4: segmentation "MUST not accidentally turn ephemeral handles, runtimes or jobs
/// into serializable state", and nothing here is serializable.
struct ProviderState {
    /// Built on first use, for the same reason: constructing it opens sockets and speaks D-Bus.
    providers: Option<ProviderRegistry>,
    /// The external command adapters (spec v0.3 §1.24), built on first use: the registry holds
    /// the version probe cache, which is per session by design (§1.46).
    adapters: Option<std::sync::Arc<ono_adapter::Registry>>,
    /// The adapters that shaped the statement being run, with the argv each one planned —
    /// what history records about it (spec v0.3 §1.62).
    adaptations: Vec<(String, String)>,
    /// The contributed targets already mounted in `providers`, so a package reaches the registry
    /// once and a reload re-points the entry it already has rather than adding a second
    /// (ADR-0583).
    #[cfg(feature = "kuang")]
    plugin_providers: Vec<std::sync::Arc<crate::plugin_provider::PluginProvider>>,
    /// In a job started inside a link frame, the link's registry, which answers its pipelines
    /// (review R3). `None` everywhere else.
    #[cfg(feature = "remote")]
    linked: Option<ProviderRegistry>,
}

/// How the session behaves and how it looks.
///
/// The layered configuration of ADR-0010 with the provenance of every value (ADR-0094), and the
/// theme resolved once it has been read. §31.2 names no configuration group; the settings live
/// beside the theme because that is what a session's declaration of itself is read for, and
/// Appendix I.3's config precedence is `Settings`' own invariant, unchanged by where it sits.
struct PresentationState {
    /// The layered configuration of ADR-0010, with the provenance of every value (ADR-0094).
    settings: crate::settings::Settings,
    /// The theme every renderer paints with, resolved once configuration has been read
    /// (spec §44, §30; ADR-0332).
    theme: std::sync::Arc<ono_render::Theme>,
    /// Set while the shell draws output of its own — the startup horizon — that no user typed, so
    /// the retained-result footer stays off it (v0.7 §44.2, ADR-1196).
    footer_quiet: bool,
}

/// One remote link the session knows: a definition, established or not (spec §21.1, ADR-0103).
#[cfg(feature = "remote")]
#[derive(Debug)]
pub struct SessionLink {
    /// The link's name, as the user gave it: the prompt's spelling, `enter link`'s argument.
    pub name: String,
    /// The host the link points at — the name itself for `link host`, whatever `--host` said
    /// for a definition.
    pub host: String,
    /// How the bytes travel, for `get link`.
    pub transport: String,
    /// Whether the agentless fallback of spec §21.3 was asked for.
    pub agentless: bool,
    /// Whether the link outlives its frame: `link host` and `add link` persist, `connect host`
    /// is one-shot and goes when its frame is left (ADR-0104).
    pub persistent: bool,
    /// The connection, once the handshake succeeded.
    pub connection: Option<LinkConnection>,
}

#[cfg(feature = "remote")]
impl SessionLink {
    /// The row `get link` shows for this link (ADR-0090 §3).
    #[must_use]
    pub fn row(&self) -> crate::session_provider::LinkRow {
        let connection = self.connection.as_ref();
        crate::session_provider::LinkRow {
            name: self.name.clone(),
            host: self.host.clone(),
            transport: self.transport.clone(),
            // The mode a link *is* in, not the one it was asked for: a link that fell back
            // reports the fallback, and a definition that was never established reports what it
            // would be made in (spec §21.3).
            agentless: connection.map_or(self.agentless, LinkConnection::is_agentless),
            state: if connection.is_some() {
                "connected"
            } else {
                "defined"
            },
            targets: connection.map_or_else(Vec::new, LinkConnection::targets),
            protocol: connection.and_then(LinkConnection::protocol_version),
            providers: connection.map(LinkConnection::provider_ids),
            transport_fingerprint: connection.and_then(LinkConnection::transport_fingerprint),
            transport_trust: connection.and_then(LinkConnection::transport_trust),
            runtime_user: connection.and_then(LinkConnection::runtime_user),
            runtime_uid: connection.and_then(LinkConnection::runtime_uid),
            runtime_elevated: connection.and_then(LinkConnection::runtime_elevated),
            clock_id: connection.and_then(LinkConnection::peer_clock_id),
            clock_offset: connection.and_then(LinkConnection::peer_clock_offset),
            clock_uncertainty: connection.and_then(LinkConnection::peer_clock_uncertainty),
            boot_id: connection.and_then(|connection| connection.boot_id.clone()),
            round_trip: connection.and_then(LinkConnection::handshake_round_trip),
            prober: connection
                .and_then(LinkConnection::agent_link)
                .map(|link| link.protocol().prober()),
        }
    }
}

/// What answers on the far side of an established link.
///
/// Spec §21 has two: the agent of §21.4, which speaks the link protocol, and the agentless
/// fallback of §21.3, which is a reduced set of providers reading the far side with standard
/// commands. Everything above the registry is identical for both — that is the point — so the
/// difference lives here, where the shell describes a link rather than where it uses one.
#[cfg(feature = "remote")]
pub enum FarEnd {
    /// The Ono agent of spec §21.4, reached over the link protocol.
    Agent(ono_remote::RemoteLink),
    /// The reduced provider set of spec §21.3: no agent on the far side.
    Agentless(ono_remote::AgentlessLink),
}

/// An established link: the connection, and the registry its providers are mounted in.
#[cfg(feature = "remote")]
pub struct LinkConnection {
    /// What is answering over there, kept so dropping the session hangs up.
    pub far_end: FarEnd,
    /// The mounted registry an active link frame answers from (spec §14.4).
    pub registry: std::sync::Arc<ProviderRegistry>,
    /// The process serving this link, where the shell started one: `ono --agent` under the
    /// `local` transport, `ssh` under `ssh`. A link's agent is a resource of the link
    /// (spec §21.4), so the session that started it is the one that ends it — see
    /// [`Session::hang_up`].
    pub agent: Option<ono_remote::ChildProcess>,
    /// The boot of the kernel the far side runs, as its `kernel` target answered when the link
    /// was made: what two links to one machine have in common (v0.4 §19.1, ADR-0985).
    pub boot_id: Option<String>,
}

#[cfg(feature = "remote")]
impl LinkConnection {
    /// What the link's context can answer, in mount order.
    ///
    /// For an agent link that is what the handshake negotiated (spec §21.2). For a reduced link
    /// nothing was negotiated, so the honest content of the field is the set of targets the
    /// fallback can actually read — which is what makes the reduction visible in the table
    /// itself, beside the targets it refuses (spec §21.3).
    #[must_use]
    pub fn targets(&self) -> Vec<String> {
        match &self.far_end {
            FarEnd::Agent(_) => self
                .registry
                .providers()
                .iter()
                .flat_map(|provider| provider.targets().iter().map(|target| (*target).to_owned()))
                .collect(),
            FarEnd::Agentless(link) => link.answered_targets(),
        }
    }

    /// The agent behind this link, where the far side has one (spec §21.4).
    ///
    /// `None` for the agentless fallback of §21.3: there is nobody over there to speak the link
    /// protocol, which is precisely what makes that link reduced.
    #[must_use]
    pub const fn agent_link(&self) -> Option<&ono_remote::RemoteLink> {
        match &self.far_end {
            FarEnd::Agent(link) => Some(link),
            FarEnd::Agentless(_) => None,
        }
    }

    /// Whether the far side is the reduced set of spec §21.3 rather than the agent of §21.4.
    #[must_use]
    pub const fn is_agentless(&self) -> bool {
        matches!(self.far_end, FarEnd::Agentless(_))
    }

    /// The link protocol version the handshake settled on, or `None` when no handshake happened.
    #[must_use]
    pub fn protocol_version(&self) -> Option<u16> {
        match &self.far_end {
            FarEnd::Agent(link) => Some(link.negotiated().version()),
            FarEnd::Agentless(_) => None,
        }
    }

    /// How the far side named itself: `ono/<version>` for the agent of spec §21.4, and the
    /// reduced set naming itself and what `uname` said for the fallback of §21.3.
    #[must_use]
    pub fn far_end_name(&self) -> String {
        match &self.far_end {
            FarEnd::Agent(link) => link.negotiated().peer().agent().to_owned(),
            FarEnd::Agentless(link) => match link.system() {
                Some(system) => format!("agentless ({system})"),
                None => "agentless".to_owned(),
            },
        }
    }

    /// The fingerprint of the key the far side proved it holds during this link's handshake
    /// (v0.4.1 §7.3).
    ///
    /// `None` where the transport authenticated nobody to this process. That is the honest answer
    /// for `ssh`, where OpenSSH verified the host in its own `known_hosts` and will not say which
    /// key it accepted (§4.3, ADR-0037 §4), and for `local`, where the far side is this shell's
    /// own child — and it stays `None` rather than borrowing somebody else's verification.
    #[must_use]
    pub fn transport_fingerprint(&self) -> Option<String> {
        self.agent_link().and_then(|link| {
            link.negotiated()
                .fingerprint()
                .map(|fingerprint| fingerprint.to_string())
        })
    }

    /// What the trust store concluded about that key, as `ono.link/1` spells it.
    ///
    /// The shell asks for `TrustPolicy::Pinned` or `Unauthenticated` and never for trust on first
    /// use, so a link it made cannot carry `NewlyPinned`; should one ever, the answer is unknown
    /// rather than `pinned`, a word for a key somebody pinned before the handshake (ADR-1044).
    #[must_use]
    pub fn transport_trust(&self) -> Option<&'static str> {
        self.agent_link()
            .and_then(|link| match link.negotiated().trust() {
                ono_protocol::TrustDecision::Pinned => Some("pinned"),
                ono_protocol::TrustDecision::Unauthenticated => Some("unauthenticated"),
                ono_protocol::TrustDecision::NewlyPinned => None,
            })
    }

    /// The user the far side reports it runs as (v0.4.1 §7.3).
    ///
    /// Kept apart from [`transport_fingerprint`](Self::transport_fingerprint) on purpose: this is
    /// what the peer said about itself, and §2.1 forbids a self-reported field from satisfying
    /// the word authenticated.
    #[must_use]
    pub fn runtime_user(&self) -> Option<String> {
        self.agent_link()
            .map(|link| link.negotiated().peer().identity().user().to_owned())
    }

    /// The numeric user id the far side reports, where it reports one.
    #[must_use]
    pub fn runtime_uid(&self) -> Option<u32> {
        self.agent_link()
            .and_then(|link| link.negotiated().peer().identity().uid())
    }

    /// The clock identity the peer named for itself at the handshake (v0.5 §24.2, §25.5).
    #[must_use]
    pub fn peer_clock_id(&self) -> Option<String> {
        self.agent_link()
            .and_then(|link| link.negotiated().peer().clock())
            .map(|clock| clock.clock_id().to_owned())
    }

    /// How far the peer's wall clock was from this host's at the handshake (§24.2).
    ///
    /// Measured against the clock now rather than kept from the handshake, because the figure a
    /// reader wants is how far apart the two hosts are while they are reading it. `None` where
    /// the peer stated no reading — an unmeasured offset is unknown, never zero (§35.3).
    #[must_use]
    pub fn peer_clock_offset(&self) -> Option<ono_value::Duration> {
        self.agent_link()
            .and_then(|link| link.negotiated().peer().clock())
            .and_then(|clock| clock.offset_from(jiff::Timestamp::now()))
    }

    /// How long the handshake's exchange took, where a handshake was made (v0.4 §19.1).
    #[must_use]
    pub fn handshake_round_trip(&self) -> Option<std::time::Duration> {
        self.agent_link()
            .map(|link| link.protocol().handshake_round_trip())
    }

    /// The bound the peer stated on its own reading, where it stated one (§24.4).
    #[must_use]
    pub fn peer_clock_uncertainty(&self) -> Option<ono_value::Duration> {
        self.agent_link()
            .and_then(|link| link.negotiated().peer().clock())
            .and_then(ono_protocol::PeerClock::uncertainty)
    }

    /// Whether the far side reports it is elevated.
    #[must_use]
    pub fn runtime_elevated(&self) -> Option<bool> {
        self.agent_link()
            .map(|link| link.negotiated().peer().identity().is_elevated())
    }

    /// The ids of the providers the far side offers (spec §21.2).
    #[must_use]
    pub fn provider_ids(&self) -> Vec<String> {
        match &self.far_end {
            FarEnd::Agent(link) => link
                .negotiated()
                .providers()
                .iter()
                .map(|descriptor| descriptor.id().to_owned())
                .collect(),
            FarEnd::Agentless(_) => vec![ono_remote::AGENTLESS_PROVIDER.to_owned()],
        }
    }

    /// Says goodbye to the far side, where there is somebody to say it to.
    pub fn hangup(&self) {
        match &self.far_end {
            FarEnd::Agent(link) => link.hangup(),
            // A reduced link holds nothing open: each query is one command that has already
            // ended by the time its records arrive.
            FarEnd::Agentless(_) => {}
        }
    }
}

#[cfg(feature = "remote")]
impl std::fmt::Debug for LinkConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let host = match &self.far_end {
            FarEnd::Agent(link) => link.host(),
            FarEnd::Agentless(link) => link.host(),
        };
        f.debug_struct("LinkConnection")
            .field("host", &host)
            .field("agentless", &self.is_agentless())
            .finish_non_exhaustive()
    }
}

/// Bytes of a program's output held for the native stage that reads them; released when dropped
/// (ADR-0958, review Z1).
#[derive(Debug)]
pub struct HandOver {
    held: std::sync::Arc<std::sync::atomic::AtomicU64>,
    bytes: u64,
}

impl Drop for HandOver {
    fn drop(&mut self) {
        let _ = self.held.fetch_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |held| Some(held.saturating_sub(self.bytes)),
        );
    }
}

/// The rows a live job folds its events into, keyed by identity — what `fg` repaints at a
/// terminal (ADR-0024).
pub type LiveModel = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Value>>>;

/// One backgrounded line, run by an evaluator of its own (ADR-0952, ADR-0958).
#[derive(Debug)]
pub struct NativeJob {
    /// The number the user addresses it by, reserved from the executor's sequence.
    pub number: u32,
    /// The pipeline as it was typed.
    pub command: String,
    /// Rows keyed by identity — what a live stream at the end of the job's line folds its events
    /// into, and what `fg` repaints.
    pub model: LiveModel,
    /// What the job produced, handed over when it has ended: its capture, bounded by v0.4.1
    /// §23.4's ceiling (ADR-0958).
    pub values: std::sync::Arc<std::sync::Mutex<Vec<Value>>>,
    /// The failures the job's line reported.
    pub failures: std::sync::Arc<std::sync::Mutex<Vec<ono_value::ErrorValue>>>,
    /// When the pipeline was detached.
    pub started: Value,
    /// The evaluator running the job.
    pub handle: JobRun,
    /// Whether the shell has said that the job ended with a failure, so it says so once.
    pub reported: bool,
}

/// The handles on a job's evaluator, which runs the line on a thread of its own (ADR-0952).
#[derive(Debug)]
pub struct JobRun {
    /// The job's Ctrl-C: what its evaluator reads where the foreground reads the terminal's.
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Signals the process group the job's evaluator is waiting on, if it is waiting on one.
    pub canceller: ono_process::Canceller,
    /// The evaluator's thread.
    pub thread: std::thread::JoinHandle<()>,
    /// The status the line ended with, once it has.
    pub status: std::sync::Arc<std::sync::Mutex<Option<ExitStatus>>>,
}

impl JobRun {
    /// Whether the job has ended.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Stops the job: its evaluator is cancelled, and the process group it waits on is sent
    /// `signal` — `SIGTERM` for `kill %N`, `SIGINT` for Ctrl-C under `fg`.
    pub fn stop(&self, signal: ono_process::Signal) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.canceller.send(signal);
    }

    /// Waits for a stopped job to end, signalling its evaluator's process group again while it
    /// has not: a child it started in the instant after the first signal is stopped too. Gives up
    /// after `budget` — a job is never a reason for the shell itself to hang.
    ///
    /// Each group is signalled once: a program that ignores the signal is not sent it again
    /// every few milliseconds, only a group that appeared since is (review R6).
    pub fn wait_until_finished(&self, budget: std::time::Duration) {
        let deadline = std::time::Instant::now() + budget;
        let mut signalled = self.canceller.group();
        while !self.thread.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let group = self.canceller.group();
            if self.cancel.load(std::sync::atomic::Ordering::SeqCst)
                && group != 0
                && group != signalled
            {
                let _ = self.canceller.send(ono_process::Signal::TERM);
                signalled = group;
            }
        }
    }

    /// The status the job ended with.
    ///
    /// `None` while it runs. A job whose evaluator ended without recording one did not finish
    /// its line — its thread died — and that is a failure, never a success (ADR-0958).
    #[must_use]
    pub fn status(&self) -> Option<ExitStatus> {
        if !self.thread.is_finished() {
            return None;
        }
        Some(
            self.status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .unwrap_or(ExitStatus::FAILURE),
        )
    }
}

/// One pushed frame, with the shell-side state `leave` restores.
#[derive(Debug, Clone)]
pub struct ShellFrame {
    /// The frame as commands see it (spec §14.3).
    pub frame: ono_command::ContextFrame,
    /// Where the session stood before a filesystem frame moved it (spec §14.2).
    pub restore_cwd: Option<PathBuf>,
}

impl ShellFrame {
    /// Whether this frame stands on the link named `name` (spec §14.4).
    #[must_use]
    pub fn is_link(&self, name: &str) -> bool {
        matches!(self.frame.kind(), ono_command::FrameKind::Link)
            && self.frame.identity().to_string() == name
    }
}

impl EnvironmentState {
    /// Moves the session to `directory`, or leaves it where it was.
    ///
    /// The process moves with it, and that pairing is this group's invariant (§31.3): a session
    /// `cwd` the process did not follow would leave every command that resolves a relative path
    /// through the kernel answering about wherever the shell happened to start. A kernel that
    /// refuses the move — the directory went away between the caller's check and here — leaves
    /// both where they were rather than splitting them.
    fn set_cwd(&mut self, directory: PathBuf) {
        if std::env::set_current_dir(&directory).is_err() {
            return;
        }
        self.cwd = directory;
    }
}

impl ExecutionState {
    /// Opens a capture buffer for the next finished pipeline.
    fn begin_capture(&mut self) {
        self.captures.push(Vec::new());
    }

    /// Ends the innermost capture and answers what it collected.
    fn end_capture(&mut self) -> Vec<Value> {
        self.captures.pop().unwrap_or_default()
    }

    /// Whether a pipeline's result is being captured rather than shown.
    fn capturing(&self) -> bool {
        !self.captures.is_empty()
    }

    /// Starts one shell command's capture accounting afresh, at `bytes` (v0.4.1 §23.4).
    fn begin_command_captures(&mut self, bytes: u64) {
        self.capture_budget = Budget::of(
            "this command's captures",
            ono_pipeline::COMMAND_CAPTURE_MAX_ITEMS,
            bytes,
        )
        .for_settings("limits.materialize_items", "limits.command_capture_bytes");
    }

    /// Hands finished values to the innermost capture, charging every one of them.
    ///
    /// The invariant this group owns (§31.3): a value is in a capture buffer only if it was
    /// charged to the budget beside it, so §23.1's "invisible unlimited vector" cannot exist
    /// here however deeply captures nest (§23.4, ADR-0453, ADR-0457).
    fn capture(&mut self, values: &[Value]) -> Result<bool, ErrorValue> {
        if self.captures.is_empty() {
            return Ok(false);
        }
        for value in values {
            self.capture_budget
                .charge(value)
                .map_err(ono_pipeline::Exceeded::into_error)?;
            if let Some(capture) = self.captures.last_mut() {
                capture.push(value.clone());
            }
        }
        Ok(true)
    }
}

impl ResultHistoryState {
    /// Retains a finished pipeline's values, answering what was kept and what was not.
    ///
    /// v0.4.1 §31.3 asks for exactly this: the byte-budget enforcement is here rather than at the
    /// evaluator call sites, so there is one place that decides what fits. The ceilings are read
    /// on every retention rather than only at startup, so a `set config limits.history_…` at the
    /// prompt takes effect on the next result — the same way the materialization limits are read
    /// per pipeline and the capture ceiling per command.
    fn retain(
        &mut self,
        values: &[Value],
        settings: &crate::settings::Settings,
    ) -> ono_history::Retained {
        self.apply_limits(settings);
        // Spec §20.2: "Retention policy must protect secrets". The policy that keeps a secret
        // out of history is the one that keeps it out of what `@-1` replays, or the shell would
        // redact the command that read a token and keep the token (spec §17.5, ADR-0262). It runs
        // inside retention, so only what is kept pays for it.
        // v0.7 §17.4, ADR-1193: under `history.exclude_sensitive_results` a result holding a
        // secret the policy names is withheld rather than kept redacted.
        let sensitive = if settings.flag("history.exclude_sensitive_results") == Some(true) {
            ono_history::SensitiveResults::Exclude
        } else {
            ono_history::SensitiveResults::Redact
        };
        self.results
            .retain_with(values, redaction_policy(), sensitive)
    }

    /// Narrows the four retention dimensions to what the settings declare (v0.4.1 §24.1, §55.1).
    fn apply_limits(&mut self, settings: &crate::settings::Settings) {
        let limits = crate::limits::HistoryLimits::of(settings);
        self.results.set_limits(ono_history::RetentionLimits {
            results: limits.results,
            items_per_result: limits.items_per_result,
            bytes_per_result: limits.bytes_per_result,
            bytes_total: limits.bytes_total,
            max_age: limits.max_age,
        });
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("cwd", &self.environment.cwd)
            .field("status", &self.execution.status)
            .field("mode", &self.execution.mode)
            .field("interactive", &self.execution.interactive)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// A session inheriting this process's environment and working directory.
    ///
    /// A working directory that no longer exists is not fatal: the session starts at the root,
    /// because a shell that cannot start in a deleted directory is a shell that cannot be used to
    /// leave one.
    #[must_use]
    pub fn new(interactive: bool) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut env: BTreeMap<OsString, OsString> = std::env::vars_os().collect();
        // v0.4 §30.4: "`PWD` remains the filesystem working directory." A shell started from a
        // parent that never updated it would hand every external command a `PWD` that is not
        // where they run, so the session states its own the moment it has one.
        env.insert(OsString::from("PWD"), cwd.as_os_str().to_owned());
        let env_provider = std::sync::Arc::new(ono_provider_linux::EnvProvider::new(
            env.iter().map(|(name, value)| {
                ono_provider_linux::EnvBinding::inherited(
                    name.to_string_lossy(),
                    value.to_string_lossy(),
                )
            }),
        ));
        // The executor attaches to the controlling terminal whenever there is one, whether or not
        // the session is interactive. `ono -c 'less file'` typed at a terminal must hand that
        // terminal to `less`, exactly as `bash -c` does — a child that is never given the
        // terminal is stopped by SIGTTOU the moment it tries to configure it (spec §18.1,
        // ADR-0013). With no controlling terminal there is nothing to hand over and the executor
        // detaches.
        let executor = Executor::new().unwrap_or_else(|_| Executor::detached());
        Self {
            environment: EnvironmentState {
                cwd,
                inherited_env: env.clone(),
                env,
                env_provider,
            },
            scope: ScopeState {
                scopes: vec![Scope::new()],
                definitions: vec![BTreeMap::new()],
                expanding: Vec::new(),
                published: SharedDefinitions::default(),
            },
            execution: ExecutionState {
                status: ExitStatus::SUCCESS,
                executor,
                mode: Mode::Normal,
                interactive,
                leaving: None,
                runtime: None,
                background_job: false,
                captures: Vec::new(),
                capture_budget: Budget::command_captures(),
                job_model: None,
                handed_over: std::sync::Arc::default(),
            },
            navigation: NavigationState {
                frames: Vec::new(),
                #[cfg(feature = "remote")]
                links: Vec::new(),
                selection: None,
            },
            history: ResultHistoryState {
                results: ono_history::ResultHistory::new(ono_history::RetentionLimits::default()),
                #[cfg(feature = "temporal")]
                timeline_windows: Vec::new(),
            },
            jobs: JobState {
                native_jobs: Vec::new(),
                job_started: BTreeMap::new(),
                tables: std::sync::Arc::default(),
            },
            provider: ProviderState {
                providers: None,
                adapters: None,
                adaptations: Vec::new(),
                #[cfg(feature = "kuang")]
                plugin_providers: Vec::new(),
                #[cfg(feature = "remote")]
                linked: None,
            },
            presentation: PresentationState {
                settings: crate::settings::Settings::new(),
                theme: std::sync::Arc::new(ono_render::Theme::default()),
                footer_quiet: false,
            },
        }
    }

    /// What a background job's evaluator starts from: this session as it stands, copied where it
    /// is state and shared where it is a resource (spec §18.4, ADR-0952).
    ///
    /// Copied: the working directory, the environment, the scopes and their definitions, the
    /// frames, the retained results and the settings — so a job reads what its line could read
    /// when it was started, and what its blocks bind or rebind stays in the job. Shared: the
    /// runtime, the providers, the adapters and the theme, which are resources rather than state —
    /// except the `env` provider, which answers from the environment and is the job's own — and
    /// the session's tables, so a package the job runs is an instance the session's KUANG/11 host
    /// knows, lists and unloads (ADR-0995); the job publishes nothing into them.
    /// Not carried: links (a job inside a link frame is refused), the job table, captures, and the
    /// terminal — the job's executor never touches one.
    ///
    /// # Errors
    ///
    /// `type.mismatch` inside a link frame, whose connection cannot be shared with a job.
    pub fn fork_for_job(&mut self, native_only: bool) -> Result<JobSnapshot, ErrorValue> {
        // A line of native stages only asks providers and nothing else, so inside a link frame
        // it runs on the link's registry, shared as the session's own providers are (review R3).
        // A block, a call or a program would need the connection itself, which is not shared.
        #[cfg(feature = "remote")]
        let linked = match self.link_host() {
            Some(_) if native_only => self
                .pipeline_context()
                .map(|(_, registry)| registry.clone()),
            _ => None,
        };
        #[cfg(feature = "remote")]
        let refused = self.link_host().filter(|_| linked.is_none());
        #[cfg(not(feature = "remote"))]
        let refused = {
            let _ = native_only;
            self.link_host()
        };
        if let Some(host) = refused {
            return Err(ErrorValue::new(
                ono_core::ErrorCode::TypeMismatch,
                format!(
                    "a background job cannot run a block inside the link frame on `{host}` yet"
                ),
            )
            .with_help("leave the frame and background it here, or run it in the foreground"));
        }
        // The job shares the session's runtime and providers, so they exist before it starts.
        let _ = self.runtime();
        let _ = self.providers();
        let _ = self.shared_adapters();
        // The job runs packages in the session's host and never configures it, so the session
        // does, as it would before a pipeline of its own (ADR-0995).
        #[cfg(feature = "kuang")]
        self.publish_host();
        // The environment is state, so the job answers `get env` from a provider of its own: the
        // session's is published before each of its pipelines, and a job publishing into the same
        // one would be what the shell's next `get env` read (review R7). Every other provider is
        // shared as it is.
        let env_provider = std::sync::Arc::new(ono_provider_linux::EnvProvider::new(
            self.environment.env_provider.bindings(),
        ));
        let providers = self.provider.providers.as_ref().map(|shared| {
            let session_env = std::sync::Arc::as_ptr(&self.environment.env_provider).cast::<()>();
            let mut own = ProviderRegistry::new();
            for provider in shared.providers() {
                if std::sync::Arc::as_ptr(provider).cast::<()>() == session_env {
                    own.register(std::sync::Arc::clone(&env_provider)
                        as std::sync::Arc<dyn ono_provider_api::Provider>);
                } else {
                    own.register(std::sync::Arc::clone(provider));
                }
            }
            own
        });
        Ok(JobSnapshot {
            // A job's children run in process groups of their own and are never handed the
            // terminal: a background job does not read it (spec §18.4). They belong to this
            // session, which ends them when it ends (ADR-0959).
            executor: Executor::detached_within(self.execution.executor.ownership()),
            cwd: self.environment.cwd.clone(),
            env: self.environment.env.clone(),
            inherited_env: self.environment.inherited_env.clone(),
            env_provider,
            scopes: self.scope.scopes.clone(),
            definitions: self.scope.definitions.clone(),
            status: self.execution.status,
            runtime: self.execution.runtime.clone(),
            frames: self.navigation.frames.clone(),
            selection: self.navigation.selection.clone(),
            results: self.history.results.clone(),
            providers,
            adapters: self.provider.adapters.clone(),
            #[cfg(feature = "kuang")]
            plugin_providers: self.provider.plugin_providers.clone(),
            tables: std::sync::Arc::clone(&self.jobs.tables),
            settings: self.presentation.settings.clone(),
            theme: std::sync::Arc::clone(&self.presentation.theme),
            live: None,
            #[cfg(feature = "remote")]
            linked,
        })
    }

    /// The configuration settings, with the layer that set each one (spec §30).
    #[must_use]
    pub fn settings(&self) -> &crate::settings::Settings {
        &self.presentation.settings
    }

    /// The configuration settings, for a layer that sets one.
    pub fn settings_mut(&mut self) -> &mut crate::settings::Settings {
        &mut self.presentation.settings
    }

    /// Keeps the retained-result footer off output the shell draws of its own accord, such as the
    /// startup horizon (v0.7 §44.2, ADR-1196).
    pub fn set_footer_quiet(&mut self, quiet: bool) {
        self.presentation.footer_quiet = quiet;
    }

    /// Whether the retained-result footer is held back right now.
    #[must_use]
    pub const fn footer_quiet(&self) -> bool {
        self.presentation.footer_quiet
    }

    /// The theme every renderer paints with (spec §44).
    #[must_use]
    pub fn theme(&self) -> &std::sync::Arc<ono_render::Theme> {
        &self.presentation.theme
    }

    /// Replaces the theme, which `config::load` does once the settings are in (ADR-0332).
    pub fn set_theme(&mut self, theme: ono_render::Theme) {
        self.presentation.theme = std::sync::Arc::new(theme);
    }

    /// Defines `name` as a function or an alias in the innermost scope (ADR-0070).
    pub fn define(&mut self, name: impl Into<String>, definition: Definition) {
        if let Some(scope) = self.scope.definitions.last_mut() {
            scope.insert(name.into(), definition);
        }
        // The prompt only ever stands in the outermost scope, so that is what completion sees.
        if self.scope.definitions.len() == 1 {
            self.publish_definitions();
        }
    }

    /// The session's functions and aliases as completion reads them, kept current as the
    /// session defines more (issue #223).
    #[must_use]
    pub fn shared_definitions(&self) -> SharedDefinitions {
        std::sync::Arc::clone(&self.scope.published)
    }

    fn publish_definitions(&self) {
        let Some(outermost) = self.scope.definitions.first() else {
            return;
        };
        let names = outermost
            .iter()
            .map(|(name, definition)| match definition {
                Definition::Function(function) => DefinedName {
                    name: name.clone(),
                    kind: ono_command::CandidateKind::Function,
                    doc: signature(function),
                },
                Definition::Alias(alias) => DefinedName {
                    name: name.clone(),
                    kind: ono_command::CandidateKind::Alias,
                    doc: alias.expansion.clone(),
                },
            })
            .collect();
        if let Ok(mut published) = self.scope.published.write() {
            *published = names;
        }
    }

    /// The user function `name`, from the innermost scope that defines one.
    #[must_use]
    pub fn function(&self, name: &str) -> Option<std::sync::Arc<Function>> {
        self.scope
            .definitions
            .iter()
            .rev()
            .find_map(|scope| match scope.get(name) {
                Some(Definition::Function(function)) => Some(std::sync::Arc::clone(function)),
                _ => None,
            })
    }

    /// The alias `name`, from the innermost scope that defines one — unless it is being
    /// expanded right now, in which case it is not an alias for the head it produced.
    #[must_use]
    pub fn alias(&self, name: &str) -> Option<std::sync::Arc<Alias>> {
        if self
            .scope
            .expanding
            .iter()
            .any(|expanding| expanding == name)
        {
            return None;
        }
        self.scope
            .definitions
            .iter()
            .rev()
            .find_map(|scope| match scope.get(name) {
                Some(Definition::Alias(alias)) => Some(std::sync::Arc::clone(alias)),
                _ => None,
            })
    }

    /// Marks `name` as being expanded, until [`Session::finish_expanding`].
    pub fn begin_expanding(&mut self, name: impl Into<String>) {
        self.scope.expanding.push(name.into());
    }

    /// Ends the innermost alias expansion.
    pub fn finish_expanding(&mut self) {
        self.scope.expanding.pop();
    }

    /// The async runtime native pipelines run on, built the first time one is needed.
    ///
    /// Returns `None` only if the operating system refuses to start it, which a caller reports as
    /// a structured error rather than treating as impossible.
    pub fn runtime(&mut self) -> Option<&tokio::runtime::Runtime> {
        if self.execution.runtime.is_none() {
            self.execution.runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("ono")
                .build()
                .ok()
                .map(std::sync::Arc::new);
        }
        self.execution.runtime.as_deref()
    }

    /// A handle to the runtime, cloneable and borrow-free, once it exists.
    #[must_use]
    pub fn runtime_handle(&self) -> Option<tokio::runtime::Handle> {
        self.execution
            .runtime
            .as_deref()
            .map(tokio::runtime::Runtime::handle)
            .cloned()
    }

    /// The tables the session shares with `ono.shell` — the job table and the KUANG/11 host
    /// (ADR-0090, ADR-0107).
    #[must_use]
    pub fn tables(
        &self,
    ) -> &std::sync::Arc<std::sync::Mutex<crate::session_provider::SessionTables>> {
        &self.jobs.tables
    }

    /// Runs `body` over the KUANG/11 host, locked for that one operation.
    #[cfg(feature = "kuang")]
    pub fn with_kuang<T>(&self, body: impl FnOnce(&mut crate::kuang_host::Host) -> T) -> T {
        let mut tables = self
            .jobs
            .tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        body(&mut tables.kuang)
    }

    /// Tells the host where this session's plugin home and state directory are, so the tables
    /// it answers from follow the environment (spec §31.9, §31.31).
    #[cfg(feature = "kuang")]
    pub fn publish_host(&mut self) {
        // A job runs packages in the session's host, which the session configures and whose
        // context the session publishes; the job only adds what it recorded to the trail
        // (ADR-0995).
        if self.execution.background_job {
            self.with_kuang(crate::kuang_host::Host::persist_audit);
            return;
        }
        let plugin_path = crate::plugins::plugin_path(self);
        let state_dir = crate::config::state_dir(self);
        let config_dir = crate::config::user_config_dir(self);
        // The machine-wide trust store is the administrator's, so it comes from the environment
        // and not from the user's configuration directory (ADR-0312).
        let system_trust = crate::kuang_trust::system_path(self.env_var("ONO_KUANG_SYSTEM_TRUST"));
        let env = |name: &str| {
            self.env_var(name)
                .map(|value| value.to_string_lossy().into_owned())
        };
        let home = self.home();
        let sources = crate::kuang_catalog::local_sources(env, home.as_deref());
        let cache = crate::kuang_catalog::cache_dir(env, home.as_deref());
        let system_roots = crate::kuang_acquire::system_roots(env);
        // The machine's configuration, where an administrator places catalogs beside the trust
        // store (ADR-0601 §2); `ONO_SYSTEM_CONFIG_DIR` points a test at a scratch directory.
        let system_config_dir = env("ONO_SYSTEM_CONFIG_DIR").map_or_else(
            || std::path::PathBuf::from("/etc/ono"),
            std::path::PathBuf::from,
        );
        // The artifact stores, as `kuang-compile` typed in this session would find them: it
        // receives the session's environment, not the one the process started with (ADR-0917).
        let compiled = ono_kuang_supervisor::compiled::stores_in(
            ono_kuang_supervisor::compiled::user_store_in(
                self.env_var("XDG_CACHE_HOME"),
                self.env_var("HOME"),
            ),
        );
        self.with_kuang(|host| {
            host.configure(plugin_path, state_dir, config_dir, system_trust);
            host.configure_compiled(compiled);
            host.configure_sources(system_config_dir, sources, cache, system_roots);
            // Spec §31.37: the trail outlives the process. Appending at the start of every
            // pipeline keeps a session that is killed from losing everything before it.
            host.persist_audit();
        });
        let context = self.context_for_packages();
        self.jobs
            .tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publish_context(context);
    }

    /// The context stack as a package may see it through `context.get` (spec §31.12,
    /// ADR-0567): where the session stands, what it entered, which link it is on, whether a
    /// person is at the terminal — and nothing beyond it. No environment, no history.
    #[cfg(feature = "kuang")]
    fn context_for_packages(&self) -> serde_json::Value {
        let object = self
            .navigation
            .frames
            .iter()
            .rev()
            .find(|frame| matches!(frame.frame.kind(), ono_command::FrameKind::Object))
            .map(|frame| {
                serde_json::json!({
                    "target": frame.frame.target(),
                    "identity": ono_value::to_json(frame.frame.identity()),
                })
            });
        let link = self.link_host();
        let host = link.clone().unwrap_or_else(|| {
            std::fs::read_to_string("/proc/sys/kernel/hostname")
                .map(|name| name.trim().to_owned())
                .ok()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "local".to_owned())
        });
        serde_json::json!({
            "cwd": self.cwd().display().to_string(),
            "object": object,
            "link": link,
            "host": host,
            "interactive": self.execution.interactive,
            "redirected": !crate::terminal::capabilities().facts().stdout_is_tty,
        })
    }

    /// Keeps a loaded KUANG/11 package on the session (spec §31.10), answering the instance it
    /// replaces so the caller can shut it down.
    #[cfg(feature = "kuang")]
    pub fn add_plugin(
        &mut self,
        id: String,
        plugin: ono_kuang_supervisor::LoadedPlugin,
    ) -> Option<crate::kuang_host::Instance> {
        self.with_kuang(|host| host.add_instance(id, plugin))
    }

    /// Unloads every instance the host knows as the session ends (spec §31.8's `unload`,
    /// lifecycle.v1 `HostExit`), all of them at once and within one grace period (ADR-0959,
    /// ADR-0995). An instance that has not acknowledged its shutdown by then is ended when its
    /// handle goes.
    #[cfg(feature = "kuang")]
    fn unload_instances(&self) {
        let instances = self.with_kuang(crate::kuang_host::Host::take_instances);
        if instances.is_empty() {
            return;
        }
        let Some(runtime) = self.execution.runtime.as_ref() else {
            return;
        };
        runtime.block_on(async {
            let shutdowns: Vec<_> = instances
                .iter()
                .map(|instance| {
                    let plugin = std::sync::Arc::clone(&instance.plugin);
                    tokio::spawn(async move {
                        plugin
                            .shutdown(ono_kuang_protocol::ShutdownReason::HostExit)
                            .await;
                    })
                })
                .collect();
            let _ = tokio::time::timeout(crate::shutdown::GRACE, async {
                for shutdown in shutdowns {
                    let _ = shutdown.await;
                }
            })
            .await;
        });
    }

    /// A loaded package by its manifest id.
    #[cfg(feature = "kuang")]
    #[must_use]
    pub fn plugin(&self, id: &str) -> Option<std::sync::Arc<ono_kuang_supervisor::LoadedPlugin>> {
        self.with_kuang(|host| host.plugin(id))
    }

    /// The ids of every loaded package.
    #[cfg(feature = "kuang")]
    #[must_use]
    pub fn plugin_ids(&self) -> Vec<String> {
        self.with_kuang(|host| host.plugin_ids().map(str::to_owned).collect())
    }

    /// Adds a remote link to the session's table, ending whatever link held the name before it.
    #[cfg(feature = "remote")]
    pub fn add_link(&mut self, link: SessionLink) {
        while let Some(replaced) = self.remove_link(&link.name) {
            self.hang_up(replaced);
        }
        self.navigation.links.push(link);
    }

    /// The links this session holds, oldest first.
    #[cfg(feature = "remote")]
    #[must_use]
    pub fn links(&self) -> &[SessionLink] {
        &self.navigation.links
    }

    /// The named link, if the session knows it.
    #[cfg(feature = "remote")]
    #[must_use]
    pub fn link(&self, name: &str) -> Option<&SessionLink> {
        self.navigation.links.iter().find(|link| link.name == name)
    }

    /// The named link, to change its definition.
    #[cfg(feature = "remote")]
    pub fn link_mut(&mut self, name: &str) -> Option<&mut SessionLink> {
        self.navigation
            .links
            .iter_mut()
            .find(|link| link.name == name)
    }

    /// Forgets the named link and hands it back, so the caller decides when the connection
    /// drops — and with it, hangs up (ADR-0036 §8). A caller that is letting the link go for
    /// good passes it to [`hang_up`](Self::hang_up), which also ends the process serving it.
    #[cfg(feature = "remote")]
    pub fn remove_link(&mut self, name: &str) -> Option<SessionLink> {
        let index = self
            .navigation
            .links
            .iter()
            .position(|link| link.name == name)?;
        Some(self.navigation.links.remove(index))
    }

    /// Ends a link the session has let go of: it hangs up, and the process it started to serve
    /// the link is waited for (spec §21.4, §18.1, ADR-0161).
    ///
    /// A shell owns the processes it starts. `ono --agent` under the `local` transport, and the
    /// `ssh` that carries the agent under `ssh`, are started by `link host` and are therefore
    /// the shell's to end: hanging up closes their input, which is the ordinary way an agent
    /// loop finishes, and this waits for that to happen rather than leaving an orphan behind.
    #[cfg(feature = "remote")]
    pub fn hang_up(&self, link: SessionLink) {
        let Some(connection) = link.connection else {
            return;
        };
        // The hang-up is said explicitly rather than left to the drop, because a provider of
        // this link may still be mounted somewhere and would hold the connection open.
        connection.hangup();
        let agent = connection.agent.clone();
        drop(connection);
        let (Some(agent), Some(runtime)) = (agent, self.execution.runtime.as_deref()) else {
            return;
        };
        runtime.block_on(agent.end(AGENT_GRACE));
    }

    /// Ends every link the session still holds. Called when the session goes, so no agent it
    /// started can outlive the shell and reparent to init.
    #[cfg(feature = "remote")]
    fn hang_up_all(&mut self) {
        for link in std::mem::take(&mut self.navigation.links) {
            self.hang_up(link);
        }
    }

    /// How many frames on the stack stand on the named link.
    #[cfg(feature = "remote")]
    #[must_use]
    pub fn link_frames(&self, name: &str) -> usize {
        self.navigation
            .frames
            .iter()
            .filter(|frame| frame.is_link(name))
            .count()
    }

    /// Pops every frame standing on the named link, wherever it is in the stack, and answers
    /// how many went. Frames above it stay: an entered directory inside a link is still the
    /// directory (spec §14.1 nests frames; only the link's own are the link's).
    #[cfg(feature = "remote")]
    pub fn pop_link_frames(&mut self, name: &str) -> usize {
        let before = self.navigation.frames.len();
        self.navigation.frames.retain(|frame| !frame.is_link(name));
        before - self.navigation.frames.len()
    }

    /// The mounted registry of the named link, if the session holds it established.
    #[cfg(feature = "remote")]
    #[must_use]
    pub fn link_registry(&self, name: &str) -> Option<std::sync::Arc<ProviderRegistry>> {
        self.navigation
            .links
            .iter()
            .find(|link| link.name == name)
            .and_then(|link| link.connection.as_ref())
            .map(|held| std::sync::Arc::clone(&held.registry))
    }

    /// Where the host sources of spec §9.1 live for this session's environment (ADR-0103).
    #[must_use]
    pub fn host_sources(&self) -> crate::hosts::HostSources {
        let pairs: Vec<(String, String)> = self
            .environment
            .env
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        crate::hosts::HostSources::from_environment(
            pairs
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        )
    }

    /// Publishes the link table as it is now, for `get link` and `get host` (ADR-0103).
    #[cfg(feature = "remote")]
    pub fn publish_links(&mut self) {
        let rows: Vec<crate::session_provider::LinkRow> =
            self.navigation.links.iter().map(SessionLink::row).collect();
        // §19.1: the same table is what the local root's link map is built from, and it must
        // never quietly drop a link that is no longer connected (§35.2).
        crate::spatial::links::publish(&rows);
        // A job's tables are the session's, and so is the link table in them (ADR-0995).
        if self.execution.background_job {
            return;
        }
        self.jobs
            .tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publish_links(rows);
    }

    /// Keeps `value` as the interactive selection bare `@` refers to (ADR-0050).
    pub fn select(&mut self, value: Value) {
        self.navigation.selection = Some(value);
    }

    /// The interactive selection, if a view has set one.
    #[must_use]
    pub fn selection(&self) -> Option<&Value> {
        self.navigation.selection.as_ref()
    }

    /// Adds a backgrounded native pipeline to the job table.
    pub fn push_native_job(&mut self, job: NativeJob) {
        self.jobs.native_jobs.push(job);
    }

    /// The backgrounded native pipelines, oldest first.
    #[must_use]
    pub fn native_jobs(&self) -> &[NativeJob] {
        &self.jobs.native_jobs
    }

    /// Native job `number`, left in the table.
    #[must_use]
    pub fn native_job(&self, number: u32) -> Option<&NativeJob> {
        self.jobs
            .native_jobs
            .iter()
            .find(|job| job.number == number)
    }

    /// Removes and answers native job `number`, releasing its number.
    pub fn take_native_job(&mut self, number: u32) -> Option<NativeJob> {
        let index = self
            .jobs
            .native_jobs
            .iter()
            .position(|job| job.number == number)?;
        let job = self.jobs.native_jobs.remove(index);
        self.execution.executor.release_job_number(number);
        Some(job)
    }

    /// Says which jobs have ended with a failure nobody has collected yet (review R8).
    ///
    /// A job's failures are reported when `fg` collects it; one that fails while nobody watches
    /// would otherwise say nothing until then, or ever. At the prompt the shell names it once —
    /// its number, its status, the line — and `fg` still shows why. When the shell is leaving,
    /// nobody can collect it any more, so the failures themselves are reported, as the
    /// foreground would have reported them (spec §43).
    pub fn report_failed_jobs(&mut self, leaving: bool) {
        let reporter = crate::terminal::reporter();
        for job in &mut self.jobs.native_jobs {
            let Some(status) = job.handle.status() else {
                continue;
            };
            if status.is_success() || (job.reported && !leaving) {
                continue;
            }
            if leaving {
                for failure in job
                    .failures
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .iter()
                {
                    reporter.error(failure);
                }
                ono_core::diagnostic!(
                    "ono: job %{} ended with status {} and was not collected: {}",
                    job.number,
                    status.code(),
                    ono_render::sanitise(&job.command)
                );
            } else {
                ono_core::diagnostic!(
                    "ono: job %{} ended with status {}: {} — `fg %{}` shows why",
                    job.number,
                    status.code(),
                    ono_render::sanitise(&job.command),
                    job.number
                );
            }
            job.reported = true;
        }
    }

    /// Records that external job `number` was just detached, for `ono.job/1`'s `started`.
    pub fn note_job_started(&mut self, number: u32) {
        self.jobs
            .job_started
            .entry(number)
            .or_insert_with(Value::now);
    }

    /// Publishes the job table as it is now, for `get job` (spec §18.4, ADR-0090).
    ///
    /// Reaps first, so a job that finished since the last prompt is `done` here and not still
    /// `running`. Both halves of the table — the executor's process groups and the detached
    /// native pipelines — become rows of one list, in job-number order.
    pub fn publish_jobs(&mut self) {
        use crate::session_provider::JobRow;
        let _ = self.execution.executor.poll_jobs();
        let mut rows: Vec<JobRow> = Vec::new();
        for job in self.execution.executor.jobs() {
            let number = job.id.number();
            // A job that entered the table by being stopped rather than by `&` was never noted;
            // its first publication is the closest instant the shell has.
            let started = self
                .jobs
                .job_started
                .entry(number)
                .or_insert_with(Value::now)
                .clone();
            let (state, exit_status) = match job.state {
                ono_process::JobState::Running => ("running", None),
                ono_process::JobState::Stopped(_) => ("stopped", None),
                ono_process::JobState::Exited(status) => {
                    if job
                        .processes
                        .iter()
                        .any(|process| process.failure.is_some())
                    {
                        ("failed", None)
                    } else if !status.is_success() {
                        // The word the prompt counts it by (ADR-1187; FINAL-PUX S4).
                        ("failed", status.signal().is_none().then_some(status))
                    } else {
                        // A signal death has no exit status to report (job.v1): null, never
                        // 128 + n dressed up as one.
                        ("done", status.signal().is_none().then_some(status))
                    }
                }
            };
            rows.push(JobRow {
                number,
                kind: "external",
                state,
                command: job.command.clone(),
                process_group: Some(job.pgid),
                pids: Some(
                    job.processes
                        .iter()
                        .map(|process| process.pid)
                        .filter(|pid| *pid != 0)
                        .collect(),
                ),
                started,
                exit_status,
            });
        }
        for job in &self.jobs.native_jobs {
            let finished = job.handle.is_finished();
            rows.push(JobRow {
                number: job.number,
                kind: "native",
                state: match job.handle.status() {
                    Some(status) if !status.is_success() => "failed",
                    _ if finished => "done",
                    _ => "running",
                },
                command: job.command.clone(),
                process_group: None,
                pids: None,
                started: job.started.clone(),
                exit_status: job.handle.status(),
            });
        }
        rows.sort_by_key(|row| row.number);
        self.jobs
            .job_started
            .retain(|number, _| rows.iter().any(|row| row.number == *number));
        // A job's tables are the session's, and the session's job table is the session's to
        // publish (ADR-0995).
        if self.execution.background_job {
            return;
        }
        self.jobs
            .tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publish_jobs(rows);
    }

    /// Retains a finished pipeline's values for `@-1` and `@N` (spec §6.4, §20.2), and answers
    /// how many values it could not keep.
    ///
    /// Retention is bounded in four dimensions by [`ono_history::RetentionLimits`], because spec
    /// §20.2 asks for *bounded* recent results and v0.4.1 §2.4 will not accept a count as a
    /// memory bound. The count of what was dropped is returned rather than swallowed: a caller
    /// shows it, so a later `@-1` that is short of what the screen held is never a surprise
    /// (ADR-0249, v0.4.1 §24.3).
    pub fn retain_result(&mut self, values: Vec<Value>) -> usize {
        self.retain(&values).dropped()
    }

    /// Retains a finished pipeline's values, answering what was kept and what was not.
    ///
    /// The values are borrowed and never edited: v0.4.1 §24.2 rule 1 is that *"the live pipeline
    /// result is never truncated merely to fit history"*, and a borrow is how that becomes a
    /// property of the type rather than a promise in a comment (§60.6).
    pub fn retain(&mut self, values: &[Value]) -> ono_history::Retained {
        let retained = self.history.retain(values, &self.presentation.settings);
        // The window a timeline is drawn from is part of the result it draws: kept with its
        // number, so `@-N` replays it with its own bounds and gaps, never another run's
        // (v0.7 §2 invariants 6 and 11; FINAL-ARC S6, ADR-1340).
        #[cfg(feature = "temporal")]
        {
            let results = &self.history.results;
            self.history.timeline_windows.retain(|(number, _)| {
                ono_history::ResultRef::from_number(*number)
                    .is_some_and(|reference| results.resolve(reference).is_ok())
            });
            if let Some(reference) = retained.reference()
                && let Some(window) = crate::sink::published_window_of(values)
            {
                self.history
                    .timeline_windows
                    .push((reference.number(), window));
            }
        }
        retained
    }

    /// The values `@-back` names, resolved to the `ResultRef` it stands for (ADR-1132, ADR-1192):
    /// the retained values, shared rather than copied, or the error that says why there are none.
    ///
    /// # Errors
    ///
    /// `result.expired` for a result that was retained and has gone, `result.not_retained` for
    /// one that was withheld or never produced. Nothing is run again to answer (v0.7 §17.3).
    pub fn resolve_previous(&self, back: u32) -> Result<std::sync::Arc<[Value]>, ErrorValue> {
        let results = &self.history.results;
        let written = format!("@-{back}");
        let Some(reference) = results.relative(back) else {
            let produced = results.newest().map_or(0, ono_history::ResultRef::number);
            let message = if produced == 0 {
                format!("`{written}` names no result: this session has retained none yet")
            } else {
                format!(
                    "`{written}` names no result: this session has produced {produced} \
                     result{}",
                    if produced == 1 { "" } else { "s" }
                )
            };
            return Err(ErrorValue::new(ErrorCode::ResultNotRetained, message)
                .with_help("`@-1` is the newest result that had values (v0.2 §20.2, ADR-1192)")
                .with_metadata("written", Value::string(&written))
                .with_metadata("reason", Value::string("never_produced")));
        };
        let values = results
            .resolve(reference)
            .map(std::sync::Arc::clone)
            .map_err(|unavailable| unavailable_result(&written, &unavailable))?;
        // A replayed timeline is drawn from its own window (ADR-1340).
        #[cfg(feature = "temporal")]
        if let Some((_, window)) = self
            .history
            .timeline_windows
            .iter()
            .find(|(number, _)| *number == reference.number())
        {
            crate::sink::republish_timeline(std::sync::Arc::clone(window));
        }
        Ok(values)
    }

    /// The result `@N` reads an item of — the most recent one (v0.2 §6.4) — or, when that result
    /// was retained and has expired, the expiry error naming `written` (v0.7 §17.3, §45.7).
    ///
    /// `None` where no retained result answers at all: the session produced none, or it was
    /// withheld. An item of nothing is not found, as ADR-1192 decision 6 keeps it.
    pub fn current_result(
        &self,
        written: &str,
    ) -> Option<Result<std::sync::Arc<[Value]>, ErrorValue>> {
        let results = &self.history.results;
        let reference = results.relative(1)?;
        match results.resolve(reference) {
            Ok(values) => Some(Ok(std::sync::Arc::clone(values))),
            Err(unavailable @ ono_history::Unavailable::Expired { .. }) => {
                Some(Err(unavailable_result(written, &unavailable)))
            }
            Err(_) => None,
        }
    }

    /// The `n`th previous result, `1` for the most recent (spec §6.4 `@-1`).
    #[must_use]
    pub fn previous_result(&self, n: u32) -> Option<&[Value]> {
        let reference = self.history.results.relative(n)?;
        self.history
            .results
            .resolve(reference)
            .ok()
            .map(|values| &values[..])
    }

    /// What retaining the `n`th previous result did, so an inspection can say it is partial
    /// (v0.4.1 §24.3).
    #[must_use]
    pub fn previous_result_retention(&self, n: u32) -> Option<ono_history::Retained> {
        let reference = self.history.results.relative(n)?;
        self.history.results.retention_of(reference)
    }

    /// The retained result history, for a diagnostic that reports what it holds.
    #[must_use]
    pub const fn result_history(&self) -> &ono_history::ResultHistory {
        &self.history.results
    }

    /// Applies the configured retention limits to the result history (v0.4.1 §24.1, §55.1).
    ///
    /// Called once configuration has been read: the session exists before the config layers do,
    /// so it starts at Appendix A's defaults and narrows to the user's.
    pub fn apply_retention_limits(&mut self) {
        self.history.apply_limits(&self.presentation.settings);
    }

    /// The context stack above the ground frame, outermost first (spec §14.1).
    #[must_use]
    pub fn frames(&self) -> &[ShellFrame] {
        &self.navigation.frames
    }

    /// The frames as commands see them, for an [`ono_command::Invocation`].
    #[must_use]
    pub fn context(&self) -> Vec<ono_command::ContextFrame> {
        self.navigation
            .frames
            .iter()
            .map(|entry| entry.frame.clone())
            .collect()
    }

    /// Pushes a frame (spec §14.1: `enter` pushes).
    pub fn push_frame(&mut self, frame: ShellFrame) {
        self.navigation.frames.push(frame);
    }

    /// Pops the innermost frame, answering it so the caller can restore what it changed.
    pub fn pop_frame(&mut self) -> Option<ShellFrame> {
        self.navigation.frames.pop()
    }

    /// The index of the link whose registry answers this pipeline, where one does (spec §14.4).
    #[cfg(feature = "remote")]
    fn linked_registry(&self) -> Option<usize> {
        // Spec §14.4: the active link frame decides where provider calls run. The innermost
        // link frame wins; without one, the local registry answers.
        let remote = self
            .navigation
            .frames
            .iter()
            .rev()
            .find_map(|frame| {
                matches!(frame.frame.kind(), ono_command::FrameKind::Link)
                    .then(|| frame.frame.identity().to_string())
            })
            // v0.4 §19.2: standing on a linked host is the same statement about where provider
            // calls run, made by `jump` instead of by `enter link`. A link the session has
            // detached from is not reached: what is behind it is reported `stale` rather than
            // answered with local objects wearing a remote name (§35.2, §35.4).
            .or_else(|| {
                ono_spatial_core::space::standing_in()
                    .map(|scope| scope.host_scope().id().to_owned())
                    .filter(|name| crate::spatial::links::reachable(name))
            });
        let host = remote?;
        self.navigation
            .links
            .iter()
            .position(|link| link.name == host && link.connection.is_some())
    }

    /// The runtime and the providers together, for a caller that needs both at once.
    ///
    /// Both are borrowed from the same `&mut self`, and a native pipeline needs to hold them for
    /// as long as it runs. Asking for them one at a time would mean two overlapping borrows of the
    /// session, so they are handed out together.
    ///
    /// Returns `None` only if the operating system refuses to start the runtime.
    pub fn pipeline_context(&mut self) -> Option<(&tokio::runtime::Runtime, &ProviderRegistry)> {
        self.runtime()?;
        // What `get job`, `get link` and `get plugin` answer is what is true when the pipeline
        // starts (ADR-0090, ADR-0103, ADR-0107).
        self.publish_jobs();
        #[cfg(feature = "remote")]
        self.publish_links();
        #[cfg(feature = "kuang")]
        self.publish_host();
        self.publish_env();
        #[cfg(feature = "remote")]
        if let Some(linked) = self.linked_registry() {
            let runtime = self.execution.runtime.as_deref()?;
            let held = self.navigation.links[linked].connection.as_ref()?;
            return Some((runtime, &held.registry));
        }
        #[cfg(feature = "remote")]
        if self.provider.linked.is_some() {
            let runtime = self.execution.runtime.as_deref()?;
            return self
                .provider
                .linked
                .as_ref()
                .map(|linked| (runtime, linked));
        }
        self.providers();
        match (
            self.execution.runtime.as_deref(),
            self.provider.providers.as_ref(),
        ) {
            (Some(runtime), Some(providers)) => Some((runtime, providers)),
            _ => None,
        }
    }

    /// The providers this session can ask, built the first time one is needed.
    ///
    /// The adapter registry (spec v0.3 §1.24), built on first use.
    ///
    /// Version probes run through `probe_version`: a declared, bounded, non-interactive
    /// invocation with stdin closed and `LC_ALL=C`, whose output is read whole (ADR-0056).
    pub fn adapters(&mut self) -> &ono_adapter::Registry {
        self.shared_adapters();
        self.provider
            .adapters
            .as_deref()
            .unwrap_or_else(|| unreachable!("just constructed"))
    }

    /// The same registry, shared: commands that plan while they run (`type`), and the line
    /// editor's completion, hold it alongside the session (ADR-0067).
    pub fn shared_adapters(&mut self) -> std::sync::Arc<ono_adapter::Registry> {
        if self.provider.adapters.is_none() {
            self.provider.adapters = Some(std::sync::Arc::new(adapter_registry()));
        }
        self.provider
            .adapters
            .clone()
            .unwrap_or_else(|| unreachable!("just constructed"))
    }

    /// Remembers that an adapter shaped the statement being run (spec v0.3 §1.62).
    pub fn note_adaptation(&mut self, adapter: String, plan: String) {
        self.provider.adaptations.push((adapter, plan));
    }

    /// The adaptations noted since the last call, for the history entry of the statement.
    pub fn take_adaptations(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.provider.adaptations)
    }

    /// The host of the innermost link frame, when the session is inside one (spec §21.2).
    #[must_use]
    pub fn link_host(&self) -> Option<String> {
        self.navigation
            .frames
            .iter()
            .rev()
            .find(|frame| matches!(frame.frame.kind(), ono_command::FrameKind::Link))
            .map(|frame| frame.frame.identity().to_string())
    }

    /// The connection the innermost link frame stands on, when the session is inside one.
    #[cfg(feature = "remote")]
    #[must_use]
    pub fn remote_link(&self) -> Option<&LinkConnection> {
        let host = self.link_host()?;
        self.navigation
            .links
            .iter()
            .find(|link| link.name == host)
            .and_then(|link| link.connection.as_ref())
    }

    /// Both registries a plan consults, borrowed together.
    pub fn registries(&mut self) -> (&ProviderRegistry, &ono_adapter::Registry) {
        let _ = self.providers();
        let _ = self.adapters();
        match (&self.provider.providers, self.provider.adapters.as_deref()) {
            (Some(providers), Some(adapters)) => (providers, adapters),
            _ => unreachable!("just constructed"),
        }
    }

    /// Building them opens sockets and speaks D-Bus, so it happens here rather than at startup.
    /// A provider that cannot be reached is still registered: it reports its own unavailability
    /// with a reason, which is a different answer from there being none of the thing asked for.
    pub fn providers(&mut self) -> &ProviderRegistry {
        if self.provider.providers.is_none() {
            let environment: Vec<(String, String)> = self
                .environment
                .env
                .iter()
                .map(|(name, value)| {
                    (
                        name.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
                .collect();
            let mut registry = crate::providers::registry_with_tables(
                environment,
                std::sync::Arc::clone(&self.jobs.tables),
                std::sync::Arc::clone(&self.environment.env_provider),
            );
            if let Some(runtime) = self.runtime() {
                runtime.block_on(crate::providers::register_async(&mut registry));
            }
            self.provider.providers = Some(registry);
        }
        #[cfg(feature = "kuang")]
        self.mount_loaded_packages();
        self.provider
            .providers
            .as_ref()
            .unwrap_or_else(|| unreachable!("just constructed"))
    }

    /// Puts every loaded package that contributes a target into the provider registry
    /// (spec §31.23, ADR-0583).
    ///
    /// It runs here, on the way to the registry, rather than at the moment a package loads,
    /// because the registry is built on first use and a package may well be loaded before
    /// anything has needed it. The order §31.68 fixes is the reason this is the earliest it can
    /// happen at all: a contributed target is a *placeholder* until its package runs, and until
    /// then there is no instance to query. Registration therefore follows the load, and a
    /// package the session has never loaded claims no target.
    ///
    /// Registration order is kept: the built-in providers were registered first, so a package
    /// that names a target the shell already answers extends it rather than displacing it, which
    /// is what §31.23 asks for.
    #[cfg(feature = "kuang")]
    fn mount_loaded_packages(&mut self) {
        let loaded: Vec<std::sync::Arc<ono_kuang_supervisor::LoadedPlugin>> = self
            .plugin_ids()
            .into_iter()
            .filter_map(|id| self.plugin(&id))
            .filter(|plugin| !plugin.targets().is_empty())
            .collect();
        for plugin in loaded {
            // A reload replaces the instance behind an id (spec §31.72), and the registry entry
            // is the same noun either way: every entry already mounted for the package follows
            // it, and one the new instance no longer contributes reports itself unavailable
            // rather than answering out of a stopped instance.
            for provider in &self.provider.plugin_providers {
                if provider.package_id() == plugin.package_id() {
                    provider.adopt(std::sync::Arc::clone(&plugin));
                }
            }
            for registered in plugin.targets() {
                let target = registered.contribution.name.as_str();
                contribute_spatial_type(&plugin, registered);
                if self.provider.plugin_providers.iter().any(|provider| {
                    provider.package_id() == plugin.package_id() && provider.target() == target
                }) {
                    continue;
                }
                let Some(registry) = self.provider.providers.as_mut() else {
                    continue;
                };
                let provider = std::sync::Arc::new(
                    crate::plugin_provider::PluginProvider::for_target(&plugin, target),
                );
                registry.register(std::sync::Arc::clone(&provider)
                    as std::sync::Arc<dyn ono_provider_api::Provider>);
                self.provider.plugin_providers.push(provider);
            }
        }
    }

    /// Hands the `env` provider what the session holds now, so `get env` answers for this
    /// session rather than for the environment the shell was started with.
    pub fn publish_env(&self) {
        self.environment
            .env_provider
            .publish(self.environment.env.iter().map(|(name, value)| {
                let inherited = self.environment.inherited_env.get(name) == Some(value);
                let name = name.to_string_lossy();
                let value = value.to_string_lossy();
                if inherited {
                    ono_provider_linux::EnvBinding::inherited(name, value)
                } else {
                    ono_provider_linux::EnvBinding::shell(name, value, true)
                }
            }));
    }

    /// The current working directory.
    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.environment.cwd
    }

    /// Moves the session to `directory`, which must exist and be a directory.
    ///
    /// The process moves with it. A shell's working directory is the process's working directory:
    /// `find file .` and every other native command that takes a relative path resolves it
    /// through the kernel, so a session cwd the process did not follow would leave those commands
    /// answering about wherever the shell happened to start. A kernel that refuses the move —
    /// the directory went away between the caller's check and here — leaves the session where it
    /// was rather than splitting the two.
    ///
    /// A background job's session never moves: its evaluator is a thread of this process, whose
    /// one working directory is the foreground's too (ADR-0955). Whatever would move a job is
    /// refused before it gets here, by [`Session::refuse_moving_a_job`].
    pub fn set_cwd(&mut self, directory: PathBuf) {
        if self.execution.background_job {
            return;
        }
        self.environment.set_cwd(directory);
    }

    /// Refuses a change of working directory in a background job's session (ADR-0955).
    ///
    /// The kernel keeps one working directory per process, and a job's evaluator is a thread of
    /// the shell's own: moving it would move the foreground, whose next relative path would then
    /// be resolved wherever the job went. A job keeps the directory it was started in, and its
    /// programs run there.
    ///
    /// # Errors
    ///
    /// `type.mismatch` in a background job, naming what tried to move it.
    pub fn refuse_moving_a_job(&self, what: &str) -> Result<(), ErrorValue> {
        if !self.execution.background_job {
            return Ok(());
        }
        Err(ErrorValue::new(
            ono_core::ErrorCode::TypeMismatch,
            format!("a background job cannot change the working directory: `{what}` would move the shell with it"),
        )
        .with_help(
            "a job runs where it was started; `cd` before backgrounding it, or give the program \
             its directory (`make -C <dir>`, `sh -c 'cd <dir> && …'`) (ADR-0955)",
        ))
    }

    /// The environment external commands will inherit.
    #[must_use]
    pub fn env(&self) -> &BTreeMap<OsString, OsString> {
        &self.environment.env
    }

    /// Reads one environment variable.
    #[must_use]
    pub fn env_var(&self, name: &str) -> Option<&OsStr> {
        self.environment
            .env
            .get(OsStr::new(name))
            .map(OsString::as_os_str)
    }

    /// Sets one environment variable.
    pub fn set_env(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        self.environment.env.insert(name.into(), value.into());
    }

    /// Removes one environment variable.
    pub fn remove_env(&mut self, name: &str) {
        self.environment.env.remove(OsStr::new(name));
    }

    /// The home directory, from the environment.
    #[must_use]
    pub fn home(&self) -> Option<PathBuf> {
        self.env_var("HOME").map(PathBuf::from)
    }

    /// Looks a binding up, innermost scope first (ADR-0010).
    #[must_use]
    pub fn binding(&self, name: &str) -> Option<&Value> {
        self.scope
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
    }

    /// Every visible binding, innermost scope winning, as a native stage's expressions see them.
    #[must_use]
    pub fn bindings(&self) -> BTreeMap<String, Value> {
        let mut visible = BTreeMap::new();
        for scope in &self.scope.scopes {
            visible.extend(
                scope
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone())),
            );
        }
        visible
    }

    /// Starts capturing: the next finished pipeline's values go to [`end_capture`] rather than
    /// to the terminal (ADR-0072 §4).
    ///
    /// [`end_capture`]: Self::end_capture
    pub fn begin_capture(&mut self) {
        self.execution.begin_capture();
    }

    /// Ends the innermost capture and returns what it collected.
    ///
    /// The bytes it held stay charged to the command's budget until the command ends. v0.4.1
    /// §23.4 bounds *"the total bytes retained by simultaneous evaluator captures"*, and a
    /// capture whose values were just handed to an enclosing scope, a variable or an argument
    /// list is still retained — a budget that refunded on `end_capture` would bound nothing that
    /// nesting does (ADR-0457).
    pub fn end_capture(&mut self) -> Vec<Value> {
        self.execution.end_capture()
    }

    /// Whether a pipeline's result is currently being captured rather than shown.
    #[must_use]
    pub fn capturing(&self) -> bool {
        self.execution.capturing()
    }

    /// Starts one shell command's capture accounting afresh (v0.4.1 §23.4).
    ///
    /// The ceiling is per command, so the statement loop calls this once per top-level statement.
    /// Nothing inside a command resets it: that is what makes nested captures share one allowance
    /// rather than each starting again at the global default.
    pub fn begin_command_captures(&mut self) {
        let bytes = crate::limits::command_capture_bytes(&self.presentation.settings);
        self.execution.begin_command_captures(bytes);
    }

    /// What this command's captures have retained so far, and what they may still retain.
    #[must_use]
    pub const fn capture_budget(&self) -> &Budget {
        &self.execution.capture_budget
    }

    /// Hands finished values to the innermost capture, if one is open.
    ///
    /// Returns whether they were taken; when they were not, they are the terminal's to show.
    ///
    /// Every value is charged to the one budget this command's captures share (v0.4.1 §23.1,
    /// §23.4), so a construction that nests captures cannot spend the ceiling once per level.
    ///
    /// # Errors
    ///
    /// The structured resource refusal of §21.4 when the command's capture ceiling is reached.
    /// §21.3 forbids the alternative: nothing is kept from the values that would not fit, and the
    /// capture is not silently truncated.
    pub fn capture(&mut self, values: &[Value]) -> Result<bool, ErrorValue> {
        self.execution.capture(values)
    }

    /// Declares `name` in the innermost scope, shadowing any outer binding of the name: what a
    /// loop variable, a parameter, a `catch` name and a block's `@` do.
    pub fn bind(&mut self, name: impl Into<String>, value: Value) {
        if let Some(scope) = self.scope.scopes.last_mut() {
            scope.insert(name.into(), value);
        }
    }

    /// What `let name = …` does (ADR-0009, ADR-0119): rebinds the innermost visible binding of
    /// `name` where there is one, so a block or a function body can advance a counter of the
    /// enclosing scope; otherwise declares it in the innermost scope, where it stays local.
    pub fn assign(&mut self, name: impl Into<String>, value: Value) {
        let name = name.into();
        match self
            .scope
            .scopes
            .iter_mut()
            .rev()
            .find(|scope| scope.contains_key(&name))
        {
            Some(scope) => {
                scope.insert(name, value);
            }
            None => self.bind(name, value),
        }
    }

    /// Enters a nested scope, for a block or a function body.
    pub fn push_scope(&mut self) {
        self.scope.scopes.push(Scope::new());
        self.scope.definitions.push(BTreeMap::new());
    }

    /// Leaves the innermost scope. The outermost scope is never popped.
    pub fn pop_scope(&mut self) {
        if self.scope.scopes.len() > 1 {
            self.scope.scopes.pop();
            self.scope.definitions.pop();
        }
    }

    /// Whether this session is a background job's evaluator (ADR-0952).
    #[must_use]
    pub const fn is_background_job(&self) -> bool {
        self.execution.background_job
    }

    /// Whether the innermost open capture is a background job's own: the one its evaluator opens
    /// around the job's line, which `fg` hands over (ADR-0952 §4). A capture the line opens itself
    /// — `let x = (…)` — is not.
    #[must_use]
    pub fn capturing_for_a_job(&self) -> bool {
        self.execution.background_job && self.execution.captures.len() == 1
    }

    /// The live model of the job this session runs, when it is a job's (ADR-0958).
    #[must_use]
    pub fn job_model(&self) -> Option<&LiveModel> {
        self.execution.job_model.as_ref()
    }

    /// Holds `bytes` collected from a program for the native stage that will read them, against
    /// this command's capture ceiling (v0.4.1 §23.4): what is held at once — these, every other
    /// hand-over not yet read, and what the command's captures keep — stays under it. Only bytes
    /// count: a hand-over is not an item (review Z9). The hold is released when the returned guard
    /// is dropped, on every path — read, failed, cancelled (ADR-0958, reviews Y1, Z1).
    ///
    /// # Errors
    ///
    /// The structured refusal of §21.4 when the ceiling is passed.
    pub fn hold_hand_over(&mut self, bytes: u64) -> Result<HandOver, ErrorValue> {
        let held = self.handed_over().saturating_add(bytes);
        let budget = &self.execution.capture_budget;
        let room = budget.max_bytes().saturating_sub(budget.consumed_bytes());
        if held > room {
            // The same refusal a capture past the ceiling raises, counted in bytes alone.
            let mut probe = Budget::of("this command's captures", u64::MAX, budget.max_bytes())
                .for_settings("limits.materialize_items", "limits.command_capture_bytes");
            return Err(probe
                .charge_estimate(budget.consumed_bytes().saturating_add(held))
                .map_err(ono_pipeline::Exceeded::into_error)
                .err()
                .unwrap_or_else(|| {
                    ErrorValue::new(
                        ono_core::ErrorCode::ResourceByteLimit,
                        "this command's captures reached their budget",
                    )
                }));
        }
        self.execution
            .handed_over
            .fetch_add(bytes, std::sync::atomic::Ordering::SeqCst);
        Ok(HandOver {
            held: std::sync::Arc::clone(&self.execution.handed_over),
            bytes,
        })
    }

    /// How many bytes of programs' output are held right now for native stages.
    #[must_use]
    pub fn handed_over(&self) -> u64 {
        self.execution
            .handed_over
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Hands the text a serializer or a program wrote to the innermost capture.
    ///
    /// A capture inside a line is a value, so the text becomes one string with its trailing
    /// newlines removed, as command substitution has it (ADR-0072 §4). A job's own capture is not
    /// a value anybody reads: it is what `fg` shows in place of the terminal the job never had, so
    /// it keeps the bytes as they were written, and `fg` writes them as the foreground would have
    /// (ADR-0958). Nothing written is nothing kept.
    ///
    /// # Errors
    ///
    /// The structured refusal of §21.4 when the command's capture ceiling is reached.
    pub fn capture_text(&mut self, bytes: &[u8]) -> Result<bool, ErrorValue> {
        if self.capturing_for_a_job() {
            if bytes.is_empty() {
                return Ok(true);
            }
            return self.capture(&[Value::Bytes(bytes.to_vec().into())]);
        }
        self.capture(&[crate::eval::captured_text(bytes)])
    }

    /// The directory this session's relative paths are anchored on, when the process's working
    /// directory is not theirs: a background job's, which is the directory it was started in
    /// while the foreground moves the process (issue #302, ADR-0957). `None` for the foreground,
    /// whose relative paths the kernel resolves through the directory the session keeps it in.
    #[must_use]
    pub fn anchoring_directory(&self) -> Option<std::sync::Arc<Path>> {
        if !self.execution.background_job {
            return None;
        }
        Some(std::sync::Arc::from(self.environment.cwd.as_path()))
    }

    /// `path` as this session means it: anchored on a job's directory when it is relative and
    /// the session is a job's (ADR-0957), as it stands otherwise.
    #[must_use]
    pub fn anchored_path(&self, path: &Path) -> PathBuf {
        if self.anchoring_directory().is_some() {
            return ono_provider_api::anchor_path(Some(&self.environment.cwd), path);
        }
        path.to_path_buf()
    }

    /// How many scopes are open, for [`Session::detach_scopes`].
    #[must_use]
    pub fn scope_depth(&self) -> usize {
        self.scope.scopes.len()
    }

    /// Takes every scope above `depth` off the session, innermost last, without dropping them.
    ///
    /// A function call whose body streams into its caller's pipeline ends before the stream does
    /// (v0.4.1 §26.2, §26.3): its invocation scope must leave the session when the call returns,
    /// or the caller's later stages would read the callee's parameters, and must still exist for
    /// the blocks of its body, which run while the caller's pipeline drains. Detaching it keeps
    /// both promises (ADR-0950). The outermost scope is never detached.
    pub fn detach_scopes(&mut self, depth: usize) -> DetachedScopes {
        let depth = depth.max(1);
        if depth >= self.scope.scopes.len() {
            return DetachedScopes::default();
        }
        DetachedScopes {
            scopes: self.scope.scopes.split_off(depth),
            definitions: self.scope.definitions.split_off(depth),
        }
    }

    /// Puts scopes [`Session::detach_scopes`] took back on top of the session, as they were.
    pub fn attach_scopes(&mut self, detached: DetachedScopes) {
        self.scope.scopes.extend(detached.scopes);
        self.scope.definitions.extend(detached.definitions);
    }

    /// The status of the last statement.
    #[must_use]
    pub fn status(&self) -> ExitStatus {
        self.execution.status
    }

    /// Records the status of a statement.
    pub fn set_status(&mut self, status: ExitStatus) {
        self.execution.status = status;
    }

    /// The process executor.
    pub fn executor(&mut self) -> &mut Executor {
        &mut self.execution.executor
    }

    /// What the evaluator is currently allowed to do.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.execution.mode
    }

    /// Runs `body` under `mode`, restoring the previous mode afterwards.
    pub fn in_mode<T>(&mut self, mode: Mode, body: impl FnOnce(&mut Self) -> T) -> T {
        let previous = std::mem::replace(&mut self.execution.mode, mode);
        let outcome = body(self);
        self.execution.mode = previous;
        outcome
    }

    /// Whether the session is attached to a person rather than to a script.
    #[must_use]
    pub fn is_interactive(&self) -> bool {
        self.execution.interactive
    }

    /// Asks the session to leave with `status` once the current statement finishes.
    pub fn leave(&mut self, status: ExitStatus) {
        self.execution.leaving = Some(status);
    }

    /// The status the session was asked to leave with, if it was.
    #[must_use]
    pub fn leaving(&self) -> Option<ExitStatus> {
        self.execution.leaving
    }

    /// Withdraws a request to leave.
    ///
    /// Used after reading configuration: a configuration file must not be able to end the session
    /// it is configuring. Without this, an `exit` in `config.ono` would replace the status of
    /// every command the shell ever ran and short-circuit every statement after the first
    /// (ADR-0010).
    pub fn stay(&mut self) {
        self.execution.leaving = None;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // A job with an evaluator of its own may be waiting on a child process; a shell that
        // leaves stops it first, so the child is signalled and reaped rather than left running
        // after the shell has gone (v0.4.1 §28.4, ADR-0952).
        self.report_failed_jobs(true);
        // A shell that leaves ends what it owns, all of it at once and within one bounded grace
        // period (issue #303, ADR-0959). The shell itself — not a job's evaluator — leaves the
        // process with it, so every group any executor of the process owns is ended; a job's
        // session ends its own jobs and its own executor's groups.
        let natives = &self.jobs.native_jobs;
        for job in natives {
            job.handle
                .cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let settled = || natives.iter().all(|job| job.handle.is_finished());
        if ono_process::terminating() {
            // A signal is ending the shell, and the thread it woke ends what the process owns;
            // ending it here too would ask every group twice (review M2). The session is not
            // taken apart meanwhile: its executors hold the cells that name the groups being
            // ended, so this thread waits for the process to end rather than drop them.
            crate::shutdown::yield_to_termination();
        } else if self.execution.background_job {
            let executor = &self.execution.executor;
            crate::shutdown::end_owned(
                || {
                    executor
                        .owned_groups()
                        .into_iter()
                        .chain(natives.iter().map(|job| job.handle.canceller.owned()))
                        .collect()
                },
                settled,
                false,
            );
        } else {
            // The session's own groups and those of its jobs' evaluators, which share its set —
            // not every group in the process: another session there owns its own (review S4).
            let ownership = self.execution.executor.ownership();
            crate::shutdown::end_shell(|| ownership.groups(), settled, false);
        }
        // The instances are the session's, not a job's: once the jobs have ended, every one of
        // them is unloaded in order, and its unload is in the trail written next (ADR-0995).
        #[cfg(feature = "kuang")]
        if !self.execution.background_job {
            self.unload_instances();
        }
        // Spec §31.37: the last pipeline's audit events are written before the session goes.
        #[cfg(feature = "kuang")]
        self.with_kuang(crate::kuang_host::Host::persist_audit);
        // Fields are dropped after this runs, so the runtime is still here to wait on: a link
        // torn down after the runtime has gone could only abandon its agent (ADR-0161).
        #[cfg(feature = "remote")]
        self.hang_up_all();
    }
}

/// The external command adapters this build carries: the bundled packs (spec v0.3 §1.24).
#[cfg(feature = "adapter")]
fn adapter_registry() -> ono_adapter::Registry {
    ono_adapter::Registry::bundled(Box::new(probe_version))
}

/// A build without the adapter tier carries no pack, so every program runs as the bytes it
/// writes — what v0.3 calls a program no adapter names — and `adapt` is refused before it gets
/// here (#127, ADR-0910).
#[cfg(not(feature = "adapter"))]
fn adapter_registry() -> ono_adapter::Registry {
    ono_adapter::Registry::new(Vec::new(), Box::new(|_, _| None))
}

/// Runs an adapter's version probe and returns what the program wrote (spec v0.3 §1.46).
///
/// The probe is not a job: it has no terminal, no stdin and no place in the job table, so the
/// standard library's process API is the right tool rather than the executor of spec §18.
pub fn probe_version(executable: &std::path::Path, argv: &[String]) -> Option<String> {
    // Recorded while it runs, so a shell ending on a signal ends it too (ADR-0959).
    let mut command = std::process::Command::new(executable);
    command
        .args(argv)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let output = std::os::unix::process::CommandExt::process_group(&mut command, 0)
        .spawn()
        .and_then(|child| {
            let recorded = ono_core::children::Recorded::group(child.id());
            let output = child.wait_with_output();
            drop(recorded);
            output
        })
        .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text)
}

/// The redaction policy the retention of spec §20.2 applies, which is history's own (§17.5).
///
/// One policy, built once: the patterns are the same ones `history` redacts by, so a secret
/// cannot be kept in one place because it was removed from the other (ADR-0262).
fn redaction_policy() -> &'static ono_history::Policy {
    static POLICY: std::sync::OnceLock<ono_history::Policy> = std::sync::OnceLock::new();
    POLICY.get_or_init(ono_history::Policy::default)
}

/// The error for a reference that does not answer (v0.7 §17.3, §45.7, ADR-1192): which result it
/// named, what it was where that is remembered, and why it is gone — never a value it held.
fn unavailable_result(written: &str, unavailable: &ono_history::Unavailable) -> ErrorValue {
    use ono_history::{Expiry, Unavailable};
    let described = |reference: ono_history::ResultRef,
                     summary: Option<&ono_history::ResultSummary>| match summary
        .and_then(|summary| Some((summary.count()?, summary.type_name())))
    {
        Some((count, type_name)) => format!(
            "{reference} ({count} {type_name} value{})",
            if count == 1 { "" } else { "s" }
        ),
        None => reference.to_string(),
    };
    let with_summary = |error: ErrorValue,
                        reference: ono_history::ResultRef,
                        summary: Option<&ono_history::ResultSummary>| {
        let mut error = error
            .with_metadata("written", Value::string(written))
            .with_metadata("reference", Value::Int(i128::from(reference.number())));
        if let Some(summary) = summary {
            error = error.with_metadata("type", Value::string(summary.type_name()));
            if let Some(count) = summary.count() {
                error = error.with_metadata("count", Value::Int(i128::from(count)));
            }
        }
        error
    };
    match unavailable {
        Unavailable::Expired {
            reference,
            expiry,
            summary,
        } => {
            let (reason, because) = match expiry {
                Expiry::Count => ("count", "evicted to keep `limits.history_results`"),
                Expiry::Bytes => ("bytes", "evicted to keep `limits.history_bytes_total`"),
                Expiry::Age => ("age", "older than `limits.history_result_age_ms`"),
                Expiry::Forgotten => ("forgotten", "evicted from result history"),
            };
            let mut error = with_summary(
                ErrorValue::new(
                    ErrorCode::ResultExpired,
                    format!(
                        "`{written}` names {}, which has expired: {because}",
                        described(*reference, summary.as_ref())
                    ),
                ),
                *reference,
                summary.as_ref(),
            )
            .with_metadata("reason", Value::string(reason))
            .with_help(
                "nothing was run again to answer it (v0.7 §17.3); run the command again for its \
                 current answer, or raise the limit deliberately",
            );
            if let Some(setting) = expiry.setting() {
                error = error.with_metadata("setting", Value::string(setting));
            }
            error
        }
        Unavailable::Withheld { reference, summary } => with_summary(
            ErrorValue::new(
                ErrorCode::ResultNotRetained,
                format!(
                    "`{written}` names {}, which was withheld from result history because it \
                     holds a secret the history policy names",
                    described(*reference, Some(summary))
                ),
            ),
            *reference,
            Some(summary),
        )
        .with_metadata("reason", Value::string("withheld"))
        .with_metadata(
            "setting",
            Value::string("history.exclude_sensitive_results"),
        )
        .with_help("`history.exclude_sensitive_results` is `true` (v0.7 §17.4, ADR-1193)"),
        Unavailable::NeverRetained { reference } => with_summary(
            ErrorValue::new(
                ErrorCode::ResultNotRetained,
                format!("`{written}` names {reference}, which no command has produced"),
            ),
            *reference,
            None,
        )
        .with_metadata("reason", Value::string("never_produced")),
    }
}

/// Records the kind of *place* a contributed target answers with (spec v0.4 §36.1, ADR-0584).
///
/// It happens beside the provider registration, and for the same reason: until a package has run
/// its handshake there is no schema to place anything by. §36.1 lets a package contribute "object
/// schemas that implement `SpatialObject`", and the schema is where every part of the answer is —
/// the display name the type is called by, and the `identity` fields that make two observations
/// of one resource one place rather than two (§3.1, §31.23).
///
/// A target whose schema the package did not register, or whose schema declares no identity, is
/// left alone: §3.1 composes a place's identity from what makes the object that object, and a
/// schema that declares none has not said what that is. Such a target stays a `get` and no more.
#[cfg(feature = "kuang")]
fn contribute_spatial_type(
    plugin: &ono_kuang_supervisor::LoadedPlugin,
    registered: &ono_kuang_supervisor::RegisteredTarget,
) {
    let Some(schema) = plugin
        .schemas()
        .iter()
        .find(|schema| schema.id().to_string() == registered.contribution.schema)
    else {
        return;
    };
    let identity: Vec<&str> = schema.identity().iter().map(AsRef::as_ref).collect();
    if identity.is_empty() {
        return;
    }
    let roles: Vec<&str> = registered
        .contribution
        .roles
        .iter()
        .map(String::as_str)
        .collect();
    ono_spatial_core::types::contribute(
        &schema.id().to_string(),
        schema.name(),
        &registered.contribution.name,
        &identity,
        plugin.package_id(),
        &roles,
        registered.contribution.parent.as_deref(),
    );
}

/// A function's declaration up to its body — `fn top(limit)` — the line completion shows beside it.
fn signature(function: &Function) -> String {
    let declaration = &function.declaration;
    function
        .source
        .get(declaration.span.start() as usize..declaration.body.span.start() as usize)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("fn {}", declaration.name))
}
