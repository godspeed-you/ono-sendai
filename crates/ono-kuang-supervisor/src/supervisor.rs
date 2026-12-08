//! Spawning, handshake, and the per-instance actor that brokers every host call.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ono_kuang_protocol::{
    AuditLogParams, AuditResult, CancelParams, CancelReason, CheckAnswer, CheckParams, CloseParams,
    CommandContribution, DemandParams, EmitParams, EmitResult, Enforcement, Envelope,
    FilesystemReadParams, FilesystemReadResult, FrameError, FrameLimits, HOST_API, Hello,
    InitParams, InitResult, InvokeParams, InvokeResult, InvokeStatus, KuangError, KuangErrorCode,
    Lease, Lifecycle, Manifest, NextParams, NextResult, OverflowPolicy, PACKAGE_FORMAT,
    PluginContract, PluginState, ProbeResult, QueryParams, RequestOnceParams, SchemaGetParams,
    SchemaListParams, ShutdownParams, ShutdownReason, StateGetResult, StateKeyParams,
    StateSetParams, StreamHandleParams, TargetContribution, VersionRange, WireError,
    decode_payload, method,
};
use ono_value::{SchemaRegistry, Value, from_json, to_json};
use serde_json::{Map as JsonMap, Value as Json, json};
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};

use crate::negotiate::{HostLimits, negotiate};
use crate::platform::{ConfinementPlatform, NativePlatform};
use crate::policy::{DenialSource, Evaluation, Policy, ScopeUse, denial_error};
use crate::report::ConfinementReport;
use crate::sandbox::ExecutionEnvelope;
use crate::state::StateStore;
use crate::trail::{AuditTrail, HostClock};
use ono_kuang_protocol::ExecutionTier;

/// Whether an instance was at its memory ceiling when the host last looked (spec §31.34).
///
/// It is never *at or above* it: `RLIMIT_DATA` refuses the allocation that would cross the
/// ceiling, so an instance that ran out of room sits just below it and then fails on its next
/// request. The figure the host has is a lower bound for a second reason too — the kernel's
/// `ru_maxrss` counts the pages the instance touched, where the ceiling bounds the ones it
/// asked for. The host therefore reads "at its ceiling" as *within a sixteenth of it*, which is
/// the span those two effects can open between the measurement and the refusal (ADR-0787).
///
/// This is an inference from an observation, and it is stated as one rather than hidden: the
/// failure message carries the ceiling and the observed figure either way, so an operator can see
/// what the host saw. Making it exact instead of inferred needs the kernel to report the refusal,
/// which on Linux means a cgroup v2 `memory.events` counter, which needs a delegated cgroup the
/// shell does not have as an unprivileged user (ADR-0283).
fn at_memory_ceiling(peak: u64, ceiling: u64) -> bool {
    ceiling > 0 && peak.saturating_mul(16) >= ceiling.saturating_mul(15)
}

/// How often the host reads an instance's allocated memory (spec §31.33).
///
/// Frequent enough that a package that runs for a second is measured, cheap enough that the cost
/// is one small `/proc` read per instance per interval.
const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);

/// The platform tuple of the running host, in the manifest's vocabulary (`linux-amd64`).
#[must_use]
pub fn host_platform() -> String {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{}-{arch}", std::env::consts::OS)
}

/// Everything a load needs (spec §31.63). The manifest arrives already parsed — and therefore
/// already validated — because [`Manifest::parse`] is the only way to build one.
pub struct LoadConfig {
    /// The runtime artifact to spawn.
    pub program: PathBuf,
    /// Arguments for the artifact.
    pub args: Vec<String>,
    /// The validated manifest.
    pub manifest: Manifest,
    /// The capability policy the broker enforces.
    pub policy: Policy,
    /// The host's resource ceilings.
    pub limits: HostLimits,
    /// The host clock. Fixed under the test host (spec §31.73).
    pub clock: HostClock,
    /// The platform tuple checked against `compatibility.platforms`.
    pub platform: String,
    /// The package's own directory under the host's state root — spec §31.31's
    /// `~/.local/state/ono/kuang/<package-id>/`. It is where the instance's private working
    /// directory is made. `None` when the host has no state root, and then the artifact's own
    /// directory serves (spec §31.10, ADR-0283).
    pub private_dir: Option<PathBuf>,
    /// What installs the process-level confinement controls of v0.4.1 §16.1.
    ///
    /// The shell passes [`NativePlatform`], which is also the default. §59.7 requires an
    /// acceptance scenario in which `PR_SET_NO_NEW_PRIVS` fails and the plugin never runs, and
    /// no arrangement outside the process can make that call fail — so the platform is a seam
    /// the caller supplies rather than a constant this module reaches for (ADR-0443).
    pub confinement: Arc<dyn ConfinementPlatform>,
    /// The model broker `models.list` and `models.infer` reach (spec §31.43, ADR-0566). The
    /// default answers for a host with no catalogue: nothing configured, nothing answers.
    pub models: Arc<dyn ono_model_broker::ModelBroker>,
    /// What `context.get` answers with (spec §31.12, ADR-0567). The shell publishes its
    /// session's context; the default is the fixed context of the test host.
    pub context: Arc<dyn crate::context::ContextSource>,
    /// What `objects.*`, `relations.*`, `history.*`, `process.signal` and `secrets.*` reach
    /// (ADR-0568). The default serves nothing and says so.
    pub host: Arc<dyn crate::host::HostServices>,
    /// What takes a view (spec §31.27, ADR-0572): the shell's terminal, or a recorder under
    /// test. The default takes none, so every view falls back.
    pub views: Arc<dyn crate::view::ViewHost>,
    /// Who answers a just-in-time permission request (K11P §14, ADR-0603): the shell's prompt,
    /// a test's script, or the default that can ask nobody and answers `permission.required`.
    pub consent: Arc<dyn crate::consent::ConsentSource>,
    /// Which packages the host contract trusts as authoritative for a domain (v0.5 §37.4).
    ///
    /// Empty by default, which is what makes §37.4's ceiling the rule rather than the exception:
    /// a package's causal claim is capped at `asserted` until an operator names that package and
    /// that domain.
    pub authoritative: crate::temporal::AuthoritativeDomains,
    /// Where a component's compiled artifact is looked for, in order (ADR-0870). The default is
    /// the operator's store and then the system's, [`crate::compiled::stores`]; a native package
    /// never reads it.
    pub compiled: Vec<PathBuf>,
}

impl std::fmt::Debug for LoadConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `dyn ConfinementPlatform` is not `Debug`, and requiring it of every implementation
        // would buy nothing: what a reader wants from this is the artifact and the manifest.
        f.debug_struct("LoadConfig")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("manifest", &self.manifest)
            .field("policy", &self.policy)
            .field("limits", &self.limits)
            .field("clock", &self.clock)
            .field("platform", &self.platform)
            .field("private_dir", &self.private_dir)
            .finish_non_exhaustive()
    }
}

impl LoadConfig {
    /// A config with default limits, the system clock and the running host's platform.
    #[must_use]
    pub fn new(program: impl Into<PathBuf>, manifest: Manifest) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            manifest,
            policy: Policy::deny_all(),
            limits: HostLimits::default(),
            clock: HostClock::System,
            platform: host_platform(),
            private_dir: None,
            confinement: NativePlatform::shared(),
            models: Arc::new(ono_model_broker::NoModels),
            context: Arc::new(crate::context::FixedContext::test_host()),
            host: Arc::new(crate::host::NoHost),
            views: Arc::new(crate::view::NoViews),
            consent: Arc::new(crate::consent::NoConsent),
            authoritative: crate::temporal::AuthoritativeDomains::none(),
            compiled: crate::compiled::stores(),
        }
    }
}

/// A contributed command as the host registers it: the contract-shaped entry plus the
/// provider attribution the host sets (spec §31.64 — origin is never a manifest field).
#[derive(Debug, Clone, PartialEq)]
pub struct RegisteredCommand {
    /// The contribution, exactly as the package declared it.
    pub contribution: CommandContribution,
    /// `plugin:<package.id>`, set by the host at registration.
    pub provider: String,
}

/// A contributed target as the host registers it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegisteredTarget {
    /// The contribution, exactly as the package declared it.
    pub contribution: TargetContribution,
    /// `plugin:<package.id>`, set by the host at registration.
    pub provider: String,
}

/// One delivery on an invocation's output stream.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// A typed value, decoded from the lossless encoding and provenance-stamped by the host.
    Value(Value),
    /// A per-element or terminal failure. A stream can carry an error and continue
    /// (spec §16.5); a terminal one is followed by the end of the stream. An invocation that
    /// failed, or that its package cancelled without being asked, always ends its stream with
    /// one, so the stream alone is the whole answer (ADR-0992).
    Failed(WireError),
}

/// The supervisor: loads plugin instances (spec §31.11).
#[derive(Debug)]
pub struct Supervisor;

impl Supervisor {
    /// Loads a plugin: negotiates capabilities, spawns the artifact, drives the handshake, and
    /// returns the handle the shell wires into its registries.
    ///
    /// # Errors
    ///
    /// - `package.incompatible` before anything is spawned, when the host or platform is
    ///   outside the manifest's ranges;
    /// - `load.capability_denied` before anything is spawned, when a required capability has no
    ///   grant — the package stays enabled and unloaded, and no package code has run;
    /// - `package.invalid` when the hello does not match the manifest, or a contribution breaks
    ///   a namespacing rule;
    /// - `runtime.protocol_violation` / `runtime.trap` when the instance misframes or dies
    ///   during the handshake.
    pub async fn load(config: LoadConfig) -> Result<LoadedPlugin, KuangError> {
        let LoadConfig {
            program,
            args,
            manifest,
            policy,
            limits,
            clock,
            platform,
            private_dir,
            confinement,
            models,
            context,
            host,
            views,
            consent,
            authoritative,
            compiled,
        } = config;
        manifest.check_host(HOST_API, &platform)?;
        // The human layer over the capabilities, read once here: which families are decided just
        // in time is what the broker needs to know before it can ask (ADR-0600, ADR-0603).
        let permissions = manifest.permission_set();
        let policy = deriving(policy, &permissions);
        let package_name = manifest.package.name.clone();
        // Negotiation before code: a denied required capability means nothing is spawned.
        let contract = negotiate(&manifest, &policy, &limits)?;
        let frame_limits = FrameLimits {
            max_frame: contract.limits.max_frame,
        };
        // Spec §31.10, §31.15: the artifact runs inside the ceilings the manifest declared and
        // the host capped, in a directory and an environment it did not choose, in its own
        // session. All of it is set between fork and exec, so no package instruction ever runs
        // outside it (ADR-0283).
        let sandbox = crate::sandbox::native_process(
            contract.limits.memory_max.unwrap_or(limits.memory_max),
            manifest
                .runtime
                .as_ref()
                .map_or(ono_kuang_protocol::CpuBudget::Interactive, |runtime| {
                    runtime.cpu_budget
                }),
            crate::sandbox::working_directory(private_dir.as_deref(), &program),
        );
        let is_component = manifest
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.kind == ono_kuang_protocol::RuntimeKind::WasmComponent);
        let (frame_tx, frame_rx) = mpsc::channel(64);
        let (mut child, stdin, confinement, sandbox): (
            Runtime,
            Stdin,
            ConfinementReport,
            ExecutionEnvelope,
        ) = if is_component {
            // Spec §31.10's T2: the component runs inside the runtime Ono embeds, with
            // nothing but its standard streams (ADR-0569). What the shell reports is the
            // component's sandbox, and the report says which controls the runtime installs.
            let sandbox = crate::sandbox::wasm_component(
                sandbox.memory_max,
                sandbox.cpu_class,
                sandbox.working_directory.clone(),
            );
            let confinement =
                crate::report::parent_only(ExecutionTier::Wasm, &component_controls(&sandbox));
            if let Some(refusal) = confinement.refusal(&manifest.package.id) {
                return Err(refusal);
            }
            let (instance, host_in, host_out) =
                crate::wasm::WasmInstance::spawn(&program, &compiled, sandbox.memory_max).map_err(
                    |failure| match failure {
                        crate::compiled::LoadFailure::NotCompiled(refusal) => {
                            refusal.into_error(&manifest.package.id, &program)
                        }
                        crate::compiled::LoadFailure::Unreadable(why) => KuangError::new(
                            KuangErrorCode::PluginConfinementFailed,
                            format!(
                                "`{}` could not be started as a component: {why}",
                                manifest.package.id
                            ),
                        ),
                    },
                )?;
            tokio::spawn(read_frames(host_out, frame_limits, frame_tx));
            (
                Runtime::Wasm(instance),
                Box::new(host_in),
                confinement,
                sandbox,
            )
        } else {
            // The host's own directory under the state root is the instance's working directory
            // and its `HOME`: created private, and refused when it exists and someone else owns
            // it, could write it, or it is a link (issue #317, ADR-1410).
            if private_dir.is_some() {
                crate::sandbox::private_directory(&sandbox.working_directory).map_err(|error| {
                    crate::sandbox::working_directory_refusal(&manifest.package.id, &error)
                })?;
            }
            let mut command = Command::new(&program);
            command.args(&args);
            // v0.4.1 §2.3, §16.3, §18.1: a mandatory control that could not be installed
            // abandons the spawn here, before a single plugin instruction runs. The package
            // is not quarantined — it never started, so there is nothing to hold (ADR-0444).
            let (mut child, confinement) =
                crate::sandbox::spawn(&mut command, &sandbox, &confinement, &manifest.package.id)?;
            let stdin = child.stdin.take().ok_or_else(broken_pipes)?;
            let stdout = child.stdout.take().ok_or_else(broken_pipes)?;
            tokio::spawn(read_frames(stdout, frame_limits, frame_tx));
            let recorded = ono_core::children::Recorded::of(child.id());
            (
                Runtime::Native(child, recorded),
                Box::new(stdin),
                confinement,
                sandbox,
            )
        };

        let deadline = Duration::from_millis(contract.limits.call_deadline_ms);
        let handshake = Handshake {
            child: &mut child,
            frames: frame_rx,
            stdin,
            manifest: &manifest,
            contract: &contract,
            frame_limits,
            deadline,
        };
        let (frames, stdin, hello, init) = handshake.run().await?;

        let mut schemas = ono_value::builtin_schemas().clone();
        let mut commands = Vec::new();
        let mut targets = Vec::new();
        let package_id = manifest.package.id.clone();
        let provider = format!("plugin:{package_id}");
        let mut contributed_schemas = Vec::new();
        for schema in &hello.contributions.schemas {
            ono_kuang_protocol::validate_contributed_id(&package_id, "schema", &schema.id)?;
            let built = schema.to_schema()?;
            contributed_schemas.push(Arc::new(built.clone()));
            schemas.register(built).map_err(|error| {
                KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!("schema `{}` was refused: {error}", schema.id),
                )
            })?;
        }
        // The schema ids every target of this package answers with, so a target's declared
        // spatial parent can be settled against them (ADR-0597).
        let target_schemas: Vec<&str> = hello
            .contributions
            .targets
            .iter()
            .map(|target| target.schema.as_str())
            .collect();
        for command in &hello.contributions.commands {
            validate_command_contribution(&package_id, command)?;
            validate_action_contribution(&schemas, command)?;
            // The same rule for what a command emits and consumes: a declared type is checked
            // against the registry at load rather than at the first value (ADR-0591).
            if let Expected::Schema(id) = parse_expected(&command.output) {
                resolve_schema_reference(&schemas, &id.to_string(), "command", &command.id)?;
            }
            if let Some(input) = &command.input
                && let Expected::Schema(id) = parse_expected(input)
            {
                resolve_schema_reference(&schemas, &id.to_string(), "command", &command.id)?;
            }
            commands.push(RegisteredCommand {
                contribution: command.clone(),
                provider: provider.clone(),
            });
        }
        // v0.5 §37.5: a contributed temporal source names canonical event kinds and a canonical
        // schema, and both are settled on disk before the runtime answers anything. §37.1 keeps
        // the event vocabulary with the host: a package refines a kind through `subtype`, and
        // the top-level kind is always one Ono owns.
        for source in &hello.contributions.temporal_sources {
            ono_kuang_protocol::validate_contributed_id(
                &package_id,
                "temporal-source",
                &source.id,
            )?;
            for kind in &source.kinds {
                if ono_temporal_core::EventKind::from_name(kind).is_none() {
                    return Err(KuangError::new(
                        KuangErrorCode::PackageInvalid,
                        format!(
                            "temporal source `{}` produces `{kind}`, which is not one of Ono's \
                             event kinds (v0.5 §6.1, §37.1)",
                            source.id
                        ),
                    ));
                }
            }
            resolve_schema_reference(&schemas, &source.schema, "temporal source", &source.id)?;
        }
        // §37.4: a third-party causal rule MUST be namespaced and MUST identify its source, and
        // `ono.*` belongs to the project (§31.5). A rule that names a class Ono does not have is
        // refused here rather than at the first link, because §37.1 keeps causal labels with the
        // host.
        for rule in &hello.contributions.causal_rules {
            if !rule.rule_id.starts_with(&format!("{package_id}.")) {
                return Err(KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!(
                        "causal rule `{}` is not namespaced under `{package_id}`; v0.5 §37.4 \
                         requires a third-party rule to be namespaced and to identify its source",
                        rule.rule_id
                    ),
                ));
            }
            if ono_temporal_core::CausalRelation::from_name(&rule.relation).is_none() {
                return Err(KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!(
                        "causal rule `{}` emits `{}`, which is not one of Ono's five relation \
                         classes (v0.5 §15.1, §37.1)",
                        rule.rule_id, rule.relation
                    ),
                ));
            }
            if ono_temporal_core::EvidenceStrength::from_name(&rule.strength).is_none() {
                return Err(KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!(
                        "causal rule `{}` claims strength `{}`, which is not one of the five of \
                         v0.5 §7.2",
                        rule.rule_id, rule.strength
                    ),
                ));
            }
        }
        for view in &hello.contributions.views {
            ono_kuang_protocol::validate_contributed_id(&package_id, "view", &view.id)?;
            if !view.id.starts_with(&format!("{package_id}.view.")) {
                return Err(KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!(
                        "view id `{}` is not `<package.id>.view.<kebab-name>` (spec §31.27)",
                        view.id
                    ),
                ));
            }
            if !matches!(view.mode.as_str(), "interactive" | "static") {
                return Err(KuangError::new(
                    KuangErrorCode::PackageInvalid,
                    format!("view `{}` declares the mode `{}`", view.id, view.mode),
                ));
            }
        }
        for target in &hello.contributions.targets {
            // The schema a target answers with must exist *now*, in the registry this instance
            // will validate its records against — a schema this package contributed in the same
            // handshake, or one of core's. A prefix is not a schema: a target naming
            // `<package.id>.phantom/1` used to load and fail at its first record, at runtime,
            // under `runtime.schema_violation` (ADR-0591).
            resolve_schema_reference(&schemas, &target.schema, "target", &target.name)?;
            validate_target_semantics(target, &target_schemas)?;
            targets.push(RegisteredTarget {
                contribution: target.clone(),
                provider: provider.clone(),
            });
        }

        // v0.6 §48.4, at the one moment it can be enforced without trusting anything: the
        // package's declarations are settled against the change vocabulary and against the
        // authority it actually holds, before its runtime is asked to do anything.
        crate::change::validate(&package_id, &hello, &mut |schema, what, name| {
            resolve_schema_reference(&schemas, schema, what, name)
        })?;
        let change = crate::change::ChangeContributions::of(&hello);

        let mut lifecycle = Lifecycle::installed();
        let enabled = lifecycle.enable();
        let loaded = lifecycle.load(contract.degraded);
        debug_assert!(enabled.is_ok() && loaded.is_ok());
        let shared = Arc::new(Mutex::new(Shared {
            lifecycle,
            logs: Vec::new(),
            last_failure: None,
            peak_memory: None,
            current_memory: None,
            cpu_time: None,
        }));
        let audit = AuditTrail::for_source(&package_id);
        let (msg_tx, msg_rx) = mpsc::channel(64);
        let actor = Actor {
            child,
            stdin,
            frames,
            msgs: msg_rx,
            shared: Arc::clone(&shared),
            audit: audit.clone(),
            policy,
            clock,
            models,
            context,
            host,
            views,
            open_views: HashMap::new(),
            contributed_views: hello.contributions.views.clone(),
            secrets: HashMap::new(),
            inbound: HashMap::new(),
            disclosed_remote: false,
            contract: contract.clone(),
            state: StateStore::new(contract.limits.state_quota),
            package_id: package_id.clone(),
            commands: commands.clone(),
            targets: targets.clone(),
            seq: 2,
            pending: HashMap::new(),
            streams: HashMap::new(),
            closed_outputs: HashMap::new(),
            next_handle: 1,
            invocation_counter: 0,
            invocations: HashMap::new(),
            waiting: std::collections::VecDeque::new(),
            endings: 0,
            slot_wait: Duration::from_millis(limits.slot_wait_ms),
            frame_limits,
            shutting_down: false,
            schemas,
            msg_sender: msg_tx.clone(),
            sandbox: sandbox.clone(),
            consent,
            permissions,
            package_name,
            consents: 0,
            invocation_consents: HashMap::new(),
            exec_arguments: Vec::new(),
            temporal: temporal_surface(&contract, &hello, &package_id, authoritative),
            change: change.clone(),
            declared_memory_max: manifest.runtime.as_ref().map(|runtime| runtime.memory_max),
            package_logs: 0,
            package_events: 0,
        };
        tokio::spawn(actor.run());
        Ok(LoadedPlugin {
            views: hello.contributions.views.clone(),
            package_id,
            shared,
            sandbox,
            confinement,
            contract,
            disabled_features: init.disabled_features,
            commands,
            targets,
            schemas: contributed_schemas,
            change,
            audit,
            to_actor: msg_tx,
        })
    }
}

fn broken_pipes() -> KuangError {
    KuangError::new(
        KuangErrorCode::LoadRuntimeUnavailable,
        "the spawned instance has no stdio pipes",
    )
}

fn protocol_violation(detail: impl std::fmt::Display) -> KuangError {
    KuangError::new(
        KuangErrorCode::RuntimeProtocolViolation,
        format!("the plugin violated the negotiated protocol: {detail}"),
    )
    .with_help("this is a defect in the package, not in your pipeline; the instance is quarantined")
}

/// Settles a schema id a contribution names against the registry the instance will validate its
/// values against (spec §31.23, §31.64; ADR-0591).
///
/// `what` and `name` say which contribution named it, so a refused package is told where to look.
///
/// # Errors
///
/// `package.invalid` when no registered schema — contributed in this handshake or core's own —
/// carries the id, or when the id does not parse as one.
fn resolve_schema_reference(
    schemas: &ono_value::SchemaRegistry,
    reference: &str,
    what: &str,
    name: &str,
) -> Result<(), KuangError> {
    let Ok(id) = reference.parse::<ono_value::SchemaId>() else {
        return Err(KuangError::new(
            KuangErrorCode::PackageInvalid,
            format!("{what} `{name}` names `{reference}`, which is not a schema id"),
        )
        .with_help(
            "a schema id is `<namespace>.<kebab-name>/<major>`, e.g. `dev.example.echo.item/1`",
        ));
    };
    if schemas.get(&id).is_some() {
        return Ok(());
    }
    Err(KuangError::new(
        KuangErrorCode::PackageInvalid,
        format!(
            "{what} `{name}` names schema `{reference}`, which this package does not contribute \
             and core does not define"
        ),
    )
    .with_help(
        "every schema a target answers with or a command emits is one of the package's own \
         `contributions.schemas` or a core schema, and it is checked here rather than at the \
         first value (spec §31.23; ADR-0591)",
    ))
}

/// Settles a target's semantic roles and its declared spatial parent (ADR-0596, ADR-0597).
///
/// A role is a kebab-case word of the small cross-provider vocabulary; a parent is the schema
/// of another target this package contributes, and never the target's own.
///
/// # Errors
///
/// `package.invalid` naming the target and the role or parent that does not hold.
fn validate_target_semantics(
    target: &ono_kuang_protocol::TargetContribution,
    package_target_schemas: &[&str],
) -> Result<(), KuangError> {
    for role in &target.roles {
        if !ono_kuang_protocol::is_role_word(role) {
            return Err(KuangError::new(
                KuangErrorCode::PackageInvalid,
                format!(
                    "target `{}` declares the role `{role}`, which is not a role word",
                    target.name
                ),
            )
            .with_help(
                "a role is a kebab-case word — `workload`, `compute-node`, `storage` — from the \
                 small cross-provider vocabulary of the external-system-provider contract §25 \
                 (ADR-0596)",
            ));
        }
    }
    if let Some(parent) = &target.parent {
        if parent == &target.schema {
            return Err(KuangError::new(
                KuangErrorCode::PackageInvalid,
                format!(
                    "target `{}` declares its own schema `{parent}` as its parent",
                    target.name
                ),
            )
            .with_help("a kind of place cannot contain itself (spec v0.4 §11.3; ADR-0597)"));
        }
        if !package_target_schemas.contains(&parent.as_str()) {
            return Err(KuangError::new(
                KuangErrorCode::PackageInvalid,
                format!(
                    "target `{}` declares the parent `{parent}`, which no target of this package \
                     answers with",
                    target.name
                ),
            )
            .with_help(
                "a parent is the schema id of a kind of place this package contributes itself, \
                 so that `up` lands on one (spec v0.4 §11.3, §36.4; ADR-0597)",
            ));
        }
    }
    Ok(())
}

/// Holds a provider action's declaration to what it claims (ADR-0595).
///
/// An action that mutates carries a risk of `mutate` or `destructive` and at least one declared
/// capability of that risk; every target and result it names resolves like a schema reference.
///
/// # Errors
///
/// `package.invalid` naming the command and the claim that does not hold.
fn validate_action_contribution(
    schemas: &ono_value::SchemaRegistry,
    command: &CommandContribution,
) -> Result<(), KuangError> {
    let Some(action) = &command.action else {
        return Ok(());
    };
    if action.mutates {
        let mutating_risk = matches!(command.risk.as_deref(), Some("mutate" | "destructive"));
        if !mutating_risk {
            return Err(KuangError::new(
                KuangErrorCode::PackageInvalid,
                format!(
                    "command `{}` declares an action that mutates and a risk of `{}`",
                    command.id,
                    command.risk.as_deref().unwrap_or("nothing")
                ),
            )
            .with_help(
                "a mutating action declares `risk: mutate` or `risk: destructive`, which is what \
                 the host's confirmation policy reads (spec §31.75; provider contract §21.1, \
                 §21.5; ADR-0595)",
            ));
        }
        let authorised = command.capabilities.iter().any(|id| {
            ono_kuang_protocol::Capability::from_id(id).is_some_and(|capability| {
                matches!(
                    capability.risk(),
                    ono_kuang_protocol::Risk::Mutate | ono_kuang_protocol::Risk::Destructive
                )
            })
        });
        if !authorised {
            return Err(KuangError::new(
                KuangErrorCode::PackageInvalid,
                format!(
                    "command `{}` declares an action that mutates and no capability that \
                     authorises a mutation",
                    command.id
                ),
            )
            .with_help(
                "a mutating action declares a capability of risk `mutate` or `destructive` — \
                 `provider.mutate` for a change in the system a provider fronts — so the host \
                 can refuse it before any package code runs (ADR-0594, ADR-0595)",
            ));
        }
    }
    for target in &action.targets {
        if target == "*" {
            continue;
        }
        resolve_schema_reference(schemas, target, "command", &command.id)?;
    }
    if let Some(result) = &action.result
        && let Expected::Schema(id) = parse_expected(result)
    {
        resolve_schema_reference(schemas, &id.to_string(), "command", &command.id)?;
    }
    Ok(())
}

fn validate_command_contribution(
    package_id: &str,
    command: &CommandContribution,
) -> Result<(), KuangError> {
    ono_kuang_protocol::validate_contributed_id(package_id, "command", &command.id)?;
    let expected_prefix = format!("{package_id}.command.");
    if !command.id.starts_with(&expected_prefix) {
        return Err(KuangError::new(
            KuangErrorCode::PackageInvalid,
            format!(
                "command id `{}` is not `<package.id>.command.<kebab-name>` (spec §31.5)",
                command.id
            ),
        ));
    }
    for capability in &command.capabilities {
        let _: ono_kuang_protocol::Capability = capability.parse()?;
    }
    Ok(())
}

// --- the instance's runtime ---------------------------------------------------------------------

/// What runs the package: a confined process of the Ono user, or a component inside the
/// runtime Ono embeds (spec §31.10, ADR-0569). The actor treats both alike: a writer for its
/// standard input, frames from its standard output, and a way to end it and learn how it ended.
enum Runtime {
    /// A native process, recorded until it has been waited for, so a shell ending on a signal
    /// ends it too (ADR-0959).
    Native(Child, Option<ono_core::children::Recorded>),
    Wasm(crate::wasm::WasmInstance),
}

/// How an instance ended, in the terms the actor reports (spec §31.34).
enum Ended {
    Native(Option<std::process::ExitStatus>),
    Wasm(crate::wasm::Exit),
}

impl Runtime {
    /// The kernel's own high-water mark for the instance, read once it has ended and before it
    /// is reaped (spec §31.34). `None` for a component, whose memory the runtime accounts
    /// itself, and whenever the kernel has nothing to say.
    async fn resident_peak(&mut self) -> Option<u64> {
        match self {
            Runtime::Native(child, _) => {
                let pid = child.id()?;
                // The call blocks until the instance has ended — exactly as long as the `wait`
                // that follows it would have — so it belongs on a blocking thread.
                tokio::task::spawn_blocking(move || crate::sandbox::resident_peak_at_exit(pid))
                    .await
                    .ok()
                    .flatten()
            }
            Runtime::Wasm(_) => None,
        }
    }

    async fn kill(&mut self) {
        match self {
            Runtime::Native(child, recorded) => {
                // `kill` collects the child too; the record goes in the step right after
                // (review Z4).
                let _ = child.kill().await;
                *recorded = None;
            }
            Runtime::Wasm(instance) => instance.kill(),
        }
    }

    async fn wait(&mut self) -> Ended {
        match self {
            Runtime::Native(child, recorded) => {
                let ended = child.wait().await.ok();
                // Waited for: no longer a child to end, and its id may be another's soon.
                *recorded = None;
                Ended::Native(ended)
            }
            Runtime::Wasm(instance) => Ended::Wasm(instance.wait().await),
        }
    }
}

/// The writer the actor sends frames through: a process's pipe, or a component's stdin.
type Stdin = Box<dyn AsyncWrite + Send + Unpin>;

/// The controls the component tier installs by construction, and the ones it does not
/// (v0.4.1 §16.4, ADR-0569): the report an `inspect plugin` shows for a component.
fn component_controls(
    sandbox: &ExecutionEnvelope,
) -> Vec<(
    ono_kuang_protocol::Control,
    crate::report::ControlResult,
    Option<String>,
)> {
    use crate::report::ControlResult;
    use ono_kuang_protocol::{Control, Requirement};
    Control::ALL
        .iter()
        .map(|control| {
            let detail = match control {
                Control::RlimitData => Some(format!(
                    "the runtime refuses every growth of linear memory beyond {} bytes",
                    sandbox.memory_max
                )),
                Control::FilesystemIsolation => {
                    Some("the WASI context preopens no directory".to_owned())
                }
                Control::NetworkIsolation => Some("the WASI context allows no address".to_owned()),
                Control::FdHygiene => Some("a component holds no descriptor at all".to_owned()),
                Control::ProtocolStdio => Some(
                    "the component's standard input and output are the protocol streams".to_owned(),
                ),
                Control::EnvironmentSanitization => {
                    Some("the WASI context carries no environment".to_owned())
                }
                Control::ProcessLifetime => {
                    Some("the component's task ends with the instance".to_owned())
                }
                _ => None,
            };
            let result = if ExecutionTier::Wasm.requirement(*control) == Requirement::NotProvided {
                ControlResult::NotAttempted
            } else {
                ControlResult::Applied
            };
            (*control, result, detail)
        })
        .collect()
}

// --- handshake ---------------------------------------------------------------------------------

struct Handshake<'a> {
    child: &'a mut Runtime,
    frames: mpsc::Receiver<Result<Envelope, FrameError>>,
    stdin: Stdin,
    manifest: &'a Manifest,
    contract: &'a PluginContract,
    frame_limits: FrameLimits,
    deadline: Duration,
}

impl Handshake<'_> {
    async fn run(
        mut self,
    ) -> Result<
        (
            mpsc::Receiver<Result<Envelope, FrameError>>,
            Stdin,
            Hello,
            InitResult,
        ),
        KuangError,
    > {
        let result = self.drive().await;
        match result {
            Ok((hello, init)) => Ok((self.frames, self.stdin, hello, init)),
            Err(error) => {
                self.child.kill().await;
                Err(error)
            }
        }
    }

    async fn next_envelope(&mut self) -> Result<Envelope, KuangError> {
        let frame = tokio::time::timeout(self.deadline, self.frames.recv())
            .await
            .map_err(|_| {
                KuangError::new(
                    KuangErrorCode::RuntimeTimeout,
                    "the instance did not answer within the handshake deadline",
                )
            })?;
        match frame {
            Some(Ok(envelope)) => Ok(envelope),
            Some(Err(error)) => Err(protocol_violation(error)),
            None => Err(KuangError::new(
                KuangErrorCode::RuntimeTrap,
                "the instance exited during the handshake",
            )),
        }
    }

    async fn drive(&mut self) -> Result<(Hello, InitResult), KuangError> {
        let invalid = |detail: String| KuangError::new(KuangErrorCode::PackageInvalid, detail);
        let Envelope::Hello(hello) = self.next_envelope().await? else {
            return Err(protocol_violation("the first frame was not a hello"));
        };
        if !ono_kuang_protocol::PACKAGE_FORMATS.contains(&hello.format.as_str()) {
            return Err(invalid(format!(
                "the instance speaks `{}`, this host reads `{PACKAGE_FORMAT}`",
                hello.format
            )));
        }
        if hello.package != self.manifest.package.id
            || hello.version != self.manifest.package.version
        {
            return Err(invalid(format!(
                "the instance identifies as `{}@{}`, the manifest says `{}@{}`",
                hello.package,
                hello.version,
                self.manifest.package.id,
                self.manifest.package.version
            )));
        }
        let range: VersionRange = hello.kuang_api.parse()?;
        if !range.contains(HOST_API) {
            return Err(KuangError::new(
                KuangErrorCode::PackageIncompatible,
                format!(
                    "the instance speaks kuang-host `{}`, this host is `{HOST_API}`",
                    hello.kuang_api
                ),
            ));
        }
        let init_request = Envelope::Request {
            seq: 1,
            method: method::LIFECYCLE_INIT.to_owned(),
            params: serde_json::to_value(InitParams {
                contract: self.contract.clone(),
            })
            .unwrap_or(Json::Null),
        };
        write_envelope(&mut self.stdin, &init_request, self.frame_limits).await?;
        let init: InitResult = match self.next_envelope().await? {
            Envelope::Response {
                seq: 1,
                result,
                error,
            } => {
                if let Some(error) = error {
                    return Err(error.to_kuang_error());
                }
                serde_json::from_value(result.unwrap_or(Json::Null)).map_err(protocol_violation)?
            }
            _ => return Err(protocol_violation("expected the answer to lifecycle.init")),
        };
        if !init.ready {
            let detail = init.error.as_ref().map_or_else(
                || "the instance reported not ready".to_owned(),
                WireError::to_string,
            );
            return Err(KuangError::new(KuangErrorCode::RuntimeTrap, detail));
        }
        Ok((hello, init))
    }
}

async fn write_envelope(
    stdin: &mut Stdin,
    envelope: &Envelope,
    limits: FrameLimits,
) -> Result<(), KuangError> {
    let frame = ono_kuang_protocol::encode_frame(envelope, limits)
        .map_err(|error| protocol_violation(format!("host-side encoding failed: {error}")))?;
    stdin.write_all(&frame).await.map_err(|error| {
        KuangError::new(
            KuangErrorCode::RuntimeTrap,
            format!("the instance's stdin closed: {error}"),
        )
    })?;
    stdin.flush().await.map_err(|error| {
        KuangError::new(
            KuangErrorCode::RuntimeTrap,
            format!("the instance's stdin closed: {error}"),
        )
    })
}

async fn read_frames(
    mut stdout: impl AsyncRead + Unpin + Send + 'static,
    limits: FrameLimits,
    tx: mpsc::Sender<Result<Envelope, FrameError>>,
) {
    loop {
        let mut header = [0u8; 4];
        match stdout.read_exact(&mut header).await {
            Ok(_) => {}
            Err(_) => return,
        }
        let declared = u32::from_be_bytes(header);
        if declared > limits.max_frame {
            let _ = tx
                .send(Err(FrameError::TooLarge {
                    declared,
                    ceiling: limits.max_frame,
                }))
                .await;
            return;
        }
        let mut payload = vec![0u8; declared as usize];
        if stdout.read_exact(&mut payload).await.is_err() {
            let _ = tx
                .send(Err(FrameError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the frame ended mid-payload",
                ))))
                .await;
            return;
        }
        match decode_payload(&payload) {
            Ok(envelope) => {
                if tx.send(Ok(envelope)).await.is_err() {
                    return;
                }
            }
            Err(error) => {
                let _ = tx.send(Err(error)).await;
                return;
            }
        }
    }
}

// --- the handle --------------------------------------------------------------------------------

#[derive(Debug)]
struct Shared {
    lifecycle: Lifecycle,
    /// The structured log records the instance emitted (spec §31.33).
    logs: Vec<AuditLogParams>,
    last_failure: Option<KuangError>,
    /// The most memory the instance has been observed to have allocated, in bytes — spec
    /// §31.33's `memory/current`, and the evidence behind a resource-limit failure (§31.34).
    /// `None` until the first sample, because an unobserved figure is not a zero (spec §35.3).
    peak_memory: Option<u64>,
    /// The instance's allocated memory at the last sample, in bytes (spec §31.33's `memory`).
    current_memory: Option<u64>,
    /// The CPU time the instance has used, in nanoseconds (spec §31.33's `cpu time`).
    cpu_time: Option<i128>,
}

fn lock<'a, T>(mutex: &'a Mutex<T>) -> std::sync::MutexGuard<'a, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// A loaded plugin instance: the typed surface the shell wires into its registries and drives
/// invocations through.
#[derive(Debug)]
pub struct LoadedPlugin {
    package_id: String,
    shared: Arc<Mutex<Shared>>,
    sandbox: ExecutionEnvelope,
    confinement: ConfinementReport,
    contract: PluginContract,
    disabled_features: Vec<String>,
    commands: Vec<RegisteredCommand>,
    targets: Vec<RegisteredTarget>,
    schemas: Vec<Arc<ono_value::Schema>>,
    views: Vec<ono_kuang_protocol::ViewContribution>,
    change: crate::change::ChangeContributions,
    audit: AuditTrail,
    to_actor: mpsc::Sender<ActorMsg>,
}

impl LoadedPlugin {
    /// The package id this instance runs.
    #[must_use]
    pub fn package_id(&self) -> &str {
        &self.package_id
    }

    /// The views the package contributed (spec §31.27).
    #[must_use]
    pub fn views(&self) -> &[ono_kuang_protocol::ViewContribution] {
        &self.views
    }

    /// What the package contributes to plan intelligence (v0.6 §48.2).
    ///
    /// Every entry here passed the load-time validation of §48.4, so a host reading this table
    /// is reading declarations that have already been held to the authority the package holds.
    #[must_use]
    pub const fn change(&self) -> &crate::change::ChangeContributions {
        &self.change
    }

    /// What the instance was started inside (spec §31.10).
    #[must_use]
    pub fn envelope(&self) -> &ExecutionEnvelope {
        &self.sandbox
    }

    /// What the instance's confinement actually is, control by control (v0.4.1 §16.5).
    ///
    /// Every `required` row reads `applied`, because a spawn for which that did not hold never
    /// produced a `LoadedPlugin` (§2.3). A best-effort row that reads `failed` is the diagnostic
    /// §16.4 requires such a failure to remain visible in.
    #[must_use]
    pub const fn confinement(&self) -> &ConfinementReport {
        &self.confinement
    }

    /// The most memory the instance has been observed to have allocated, in bytes
    /// (spec §31.33). `None` until the host has taken a sample.
    #[must_use]
    pub fn peak_memory(&self) -> Option<u64> {
        lock(&self.shared).peak_memory
    }

    /// The instance's allocated memory at the last sample, in bytes (spec §31.33).
    #[must_use]
    pub fn current_memory(&self) -> Option<u64> {
        lock(&self.shared).current_memory
    }

    /// The CPU time the instance has used, in nanoseconds (spec §31.33).
    #[must_use]
    pub fn cpu_time(&self) -> Option<i128> {
        lock(&self.shared).cpu_time
    }

    /// The flat lifecycle state `get plugin` shows (spec §31.8).
    #[must_use]
    pub fn state(&self) -> PluginState {
        lock(&self.shared).lifecycle.state()
    }

    /// How many invocations are running in the instance — the foreground's and every job's
    /// together (spec §31.8, ADR-0995). Zero whenever the instance is not `active`.
    #[must_use]
    pub fn running_invocations(&self) -> u32 {
        lock(&self.shared).lifecycle.running_invocations()
    }

    /// Why the instance was quarantined, when it was.
    #[must_use]
    pub fn quarantine_reason(&self) -> Option<String> {
        lock(&self.shared)
            .lifecycle
            .quarantine_reason()
            .map(str::to_owned)
    }

    /// The failure that ended the instance, when one did.
    #[must_use]
    pub fn last_failure(&self) -> Option<KuangError> {
        lock(&self.shared).last_failure.clone()
    }

    /// The negotiated contract of spec §31.63.
    #[must_use]
    pub const fn contract(&self) -> &PluginContract {
        &self.contract
    }

    /// The features the plugin disabled in answer to denied optional capabilities.
    #[must_use]
    pub fn disabled_features(&self) -> &[String] {
        &self.disabled_features
    }

    /// The contributed commands, contract-shaped and provider-stamped, ready for registration.
    #[must_use]
    pub fn commands(&self) -> &[RegisteredCommand] {
        &self.commands
    }

    /// The contributed targets.
    #[must_use]
    pub fn targets(&self) -> &[RegisteredTarget] {
        &self.targets
    }

    /// The schemas the package contributed, in declaration order (spec §31.23).
    ///
    /// The host validated and registered them at the handshake; a target names one of them, and
    /// so does every record the package emits. A shell that mounts the package as a provider has
    /// to be able to say what it produces before it has produced anything (ADR-0583).
    #[must_use]
    pub fn schemas(&self) -> &[Arc<ono_value::Schema>] {
        &self.schemas
    }

    /// A snapshot of the audit trail (spec §31.37).
    #[must_use]
    pub fn audit(&self) -> Vec<ono_kuang_protocol::AuditEvent> {
        self.audit.snapshot()
    }

    /// The structured log records the plugin emitted (spec §31.33).
    #[must_use]
    pub fn logs(&self) -> Vec<AuditLogParams> {
        lock(&self.shared).logs.clone()
    }

    /// Runs a contributed command (spec §31.22, §31.29).
    ///
    /// # Errors
    ///
    /// `resolve.command_not_found` for a command the package did not contribute;
    /// `capability.denied` when a capability the command declares is not granted (the check is
    /// at invocation, not only at load); the instance's failure when it is gone.
    pub async fn invoke(
        &self,
        command: &str,
        arguments: JsonMap<String, Json>,
    ) -> Result<RunningInvocation, WireError> {
        self.invoke_with_consent(command, arguments, None).await
    }

    /// Runs a contributed command whose just-in-time questions `consent` answers (ADR-1023).
    ///
    /// Who may be asked belongs to whoever runs the invocation — a person's foreground or a
    /// background job — not to whoever loaded the instance. `None` leaves it to the source the
    /// instance was loaded with.
    ///
    /// # Errors
    ///
    /// As for [`Self::invoke`].
    pub async fn invoke_with_consent(
        &self,
        command: &str,
        arguments: JsonMap<String, Json>,
        consent: Option<Arc<dyn crate::consent::ConsentSource>>,
    ) -> Result<RunningInvocation, WireError> {
        let (respond, receive) = oneshot::channel();
        self.to_actor
            .send(ActorMsg::Invoke {
                command: command.to_owned(),
                arguments,
                consent,
                respond,
            })
            .await
            .map_err(|_| self.gone())?;
        receive.await.map_err(|_| self.gone())?
    }

    /// Queries a contributed target: the provider path of spec §31.23, forwarded over the
    /// protocol, answered as a value stream.
    ///
    /// # Errors
    ///
    /// As for [`Self::invoke`], with `resolve.target_not_found` for an unknown target.
    pub async fn query(
        &self,
        target: &str,
        options: JsonMap<String, Json>,
    ) -> Result<RunningInvocation, WireError> {
        self.query_with_consent(target, options, None).await
    }

    /// Queries a contributed target whose just-in-time questions `consent` answers, as
    /// [`Self::invoke_with_consent`] runs a command (ADR-1023).
    ///
    /// # Errors
    ///
    /// As for [`Self::query`].
    pub async fn query_with_consent(
        &self,
        target: &str,
        options: JsonMap<String, Json>,
        consent: Option<Arc<dyn crate::consent::ConsentSource>>,
    ) -> Result<RunningInvocation, WireError> {
        let (respond, receive) = oneshot::channel();
        self.to_actor
            .send(ActorMsg::Query {
                target: target.to_owned(),
                options,
                consent,
                respond,
            })
            .await
            .map_err(|_| self.gone())?;
        receive.await.map_err(|_| self.gone())?
    }

    /// Probes the instance's health (spec §31.35).
    ///
    /// # Errors
    ///
    /// The instance's failure when it is gone or answers outside the contract.
    pub async fn probe(&self) -> Result<ProbeResult, WireError> {
        let (respond, receive) = oneshot::channel();
        self.to_actor
            .send(ActorMsg::Probe { respond })
            .await
            .map_err(|_| self.gone())?;
        receive.await.map_err(|_| self.gone())?
    }

    /// Replaces the policy the broker evaluates from now on — a grant made or revoked at runtime
    /// (spec §31.18, §31.19). The next capability check, at the next call, sees it; nothing
    /// already granted to a running invocation is interrupted.
    pub async fn update_policy(&self, policy: Policy) {
        let (respond, receive) = oneshot::channel();
        if self
            .to_actor
            .send(ActorMsg::SetPolicy { policy, respond })
            .await
            .is_ok()
        {
            let _ = receive.await;
        }
    }

    /// Shuts the instance down: `lifecycle.shutdown` with a drain deadline, then termination
    /// (spec §31.8's unload).
    pub async fn shutdown(&self, reason: ShutdownReason) {
        let (respond, receive) = oneshot::channel();
        if self
            .to_actor
            .send(ActorMsg::Shutdown { reason, respond })
            .await
            .is_ok()
        {
            let _ = receive.await;
        }
    }

    /// Shuts the instance down as [`Self::shutdown`] does, waiting at most `bound` for it to
    /// finish; answers whether it finished within it.
    ///
    /// The instance's actor answers one thing at a time, and a call it is serving — a stream
    /// read waiting out its deadline, a question waiting for a person — holds the shutdown behind
    /// it. A caller that must not wait that long, such as `unload plugin` in the shell, stops
    /// waiting at `bound`; the shutdown is not withdrawn but delivered and carried out as soon as
    /// the actor is free, so the instance still ends (issue #327, ADR-1412).
    pub async fn shutdown_within(&self, reason: ShutdownReason, bound: Duration) -> bool {
        let to_actor = self.to_actor.clone();
        // Sent from a task of its own, so that a caller that stops waiting does not take an
        // undelivered request with it.
        let delivered = tokio::spawn(async move {
            let (respond, receive) = oneshot::channel();
            if to_actor
                .send(ActorMsg::Shutdown { reason, respond })
                .await
                .is_ok()
            {
                let _ = receive.await;
            }
        });
        tokio::time::timeout(bound, delivered).await.is_ok()
    }

    fn gone(&self) -> WireError {
        self.last_failure().map_or_else(
            || {
                KuangError::new(
                    KuangErrorCode::RuntimeTrap,
                    "the plugin instance is no longer running",
                )
                .into()
            },
            WireError::from,
        )
    }
}

/// One running invocation: the value stream and the completion status.
#[derive(Debug)]
pub struct RunningInvocation {
    handle: u64,
    values: mpsc::UnboundedReceiver<StreamEvent>,
    result: oneshot::Receiver<InvokeResult>,
    to_actor: mpsc::Sender<ActorMsg>,
}

impl RunningInvocation {
    /// The next stream delivery, or `None` when the stream has ended. Taking a value grants the
    /// producer one more credit — consumption is what creates demand (ADR-0022 §8).
    ///
    /// A stream that ends without a [`StreamEvent::Failed`] last is a complete answer, or one this
    /// consumer cancelled: a failure, and a cancellation the package made unasked, arrive here
    /// before the end, so reading [`Self::finish`] as well is never needed to see them
    /// (ADR-0992).
    pub async fn next(&mut self) -> Option<StreamEvent> {
        let event = self.values.recv().await;
        if event.is_some() {
            let _ = self
                .to_actor
                .send(ActorMsg::Demand {
                    handle: self.handle,
                    credit: 1,
                })
                .await;
        }
        event
    }

    /// Cancels the invocation's output stream. Cancellation is delivered to the plugin, not
    /// inferred from a stalled stream (spec §31.14).
    pub async fn cancel(&self) {
        let _ = self
            .to_actor
            .send(ActorMsg::CancelStream {
                handle: self.handle,
            })
            .await;
    }

    /// Waits for the plugin's completion answer, without consuming remaining values.
    pub async fn finish(self) -> InvokeResult {
        self.result.await.unwrap_or(InvokeResult {
            status: InvokeStatus::Failed,
            error: Some(
                KuangError::new(
                    KuangErrorCode::RuntimeTrap,
                    "the instance ended before answering the invocation",
                )
                .into(),
            ),
        })
    }

    /// Drains the stream, then waits for completion.
    pub async fn collect(mut self) -> (Vec<StreamEvent>, InvokeResult) {
        let mut events = Vec::new();
        while let Some(event) = self.next().await {
            events.push(event);
        }
        let result = self.finish().await;
        (events, result)
    }
}

// --- the actor ---------------------------------------------------------------------------------

enum ActorMsg {
    Invoke {
        command: String,
        arguments: JsonMap<String, Json>,
        consent: Option<Arc<dyn crate::consent::ConsentSource>>,
        respond: oneshot::Sender<Result<RunningInvocation, WireError>>,
    },
    Query {
        target: String,
        options: JsonMap<String, Json>,
        consent: Option<Arc<dyn crate::consent::ConsentSource>>,
        respond: oneshot::Sender<Result<RunningInvocation, WireError>>,
    },
    Demand {
        handle: u64,
        credit: u32,
    },
    CancelStream {
        handle: u64,
    },
    Probe {
        respond: oneshot::Sender<Result<ProbeResult, WireError>>,
    },
    Shutdown {
        reason: ShutdownReason,
        respond: oneshot::Sender<()>,
    },
    SetPolicy {
        policy: Policy,
        respond: oneshot::Sender<()>,
    },
    /// An event the terminal produced for a view, to be forwarded to the package.
    ViewEvent {
        view: u64,
        event: ono_kuang_protocol::ViewEvent,
    },
    /// A cancelled view the package did not close in time: the host closes it (§31.27).
    ForceCloseView {
        view: u64,
    },
    /// The wait of the invocation writing to `output` for a slot may be over (ADR-1027).
    SlotWaitExpired {
        output: u64,
    },
}

enum Pending {
    Invocation {
        admission: Admission,
        /// How many invocations had ended when this one was sent.
        endings_at_send: u64,
    },
    Probe(oneshot::Sender<Result<ProbeResult, WireError>>),
    Shutdown(oneshot::Sender<()>),
    FireAndForget,
}

/// An invocation as the host asks for it: enough to ask again when the instance had no room for
/// it (ADR-1027).
struct Admission {
    method: &'static str,
    params: Json,
    label: String,
    output: u64,
    invocation: u64,
    result: oneshot::Sender<InvokeResult>,
    /// When the wait for a slot ends in a refusal.
    deadline: tokio::time::Instant,
}

/// Why an invocation could not be sent.
enum Undispatched {
    /// The instance is in no state to run it; nothing was sent.
    NotLoadable(Admission, WireError),
    /// The pipe broke; the instance has already been failed, and the invocation with it.
    Transport(KuangError),
}

/// Whether an invocation's answer is the package saying it has no room for it (ADR-0586 §3).
fn refused_for_room(outcome: &InvokeResult) -> bool {
    outcome.status == InvokeStatus::Failed
        && outcome
            .error
            .as_ref()
            .is_some_and(|error| error.name == KuangErrorCode::RuntimeConcurrencyLimit.name())
}

struct OutStream {
    tx: mpsc::UnboundedSender<StreamEvent>,
    credit: u32,
    cancelled: bool,
    /// Whether the consumer asked for the cancellation, rather than the package cancelling its
    /// own output: only an asked-for cancellation ends the stream without a word (ADR-0992).
    cancel_requested: bool,
    expected: Expected,
}

/// A view the instance has open (ADR-0572).
struct OpenView {
    #[allow(dead_code, reason = "named for the trail and diagnostics that follow")]
    id: String,
    /// The invocation the view belongs to and dies with (spec §31.28, ADR-0991).
    invocation: u64,
    mounted: Option<Box<dyn crate::view::MountedView>>,
    forwarder: tokio::task::JoinHandle<()>,
}

/// A stream the host produced and the plugin pulls with `streams.next` (ADR-0567): what has
/// arrived and not been read, the live source it arrives from, whether it is over, and how.
struct Inbound {
    values: std::collections::VecDeque<Json>,
    live: Option<crate::host::LiveStream>,
    /// Where the plugin's own bytes go, when the stream is a connection.
    writer: Option<tokio::sync::mpsc::Sender<Vec<u8>>>,
    /// The connections a listener accepted and the plugin has not been handed yet.
    accepted: Option<tokio::sync::mpsc::Receiver<(String, crate::host::Connection)>>,
    complete: bool,
    error: Option<WireError>,
}

impl Inbound {
    /// Pulls from the live source: the first value with a deadline, the rest as they are there,
    /// up to `wanted`. A closed source completes the stream; a failure ends it with the error.
    async fn fill(&mut self, wanted: usize, deadline: Duration) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        while self.values.len() < wanted {
            let next = if self.values.is_empty() {
                match tokio::time::timeout(deadline, live.recv()).await {
                    Ok(next) => next,
                    Err(_) => break,
                }
            } else {
                match live.try_recv() {
                    Ok(next) => Some(next),
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                    Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => None,
                }
            };
            match next {
                Some(Ok(value)) => self.values.push_back(value),
                Some(Err(error)) => {
                    self.error = Some(error);
                    self.complete = true;
                    self.live = None;
                    break;
                }
                None => {
                    self.complete = true;
                    self.live = None;
                    break;
                }
            }
        }
    }
}

/// A schema as `schemas.get` and `schemas.list` describe it: fields, types, units, nullability,
/// identity, default view, and where it came from (spec §31.64).
/// What this package may claim about the past, built once at load (v0.5 §37.3, §37.4).
///
/// §37.3's scope rule asks a question about providers — "can this package resolve an object of
/// this schema?" — and the answer is the grant on `object.read` plus the schemas the package
/// contributes itself. A package holding no `object.read` can resolve nothing, and may therefore
/// assert the existence of nothing outside its own schemas; a package holding an unscoped grant
/// can resolve whatever the host can, and may say so.
fn temporal_surface(
    contract: &PluginContract,
    hello: &Hello,
    package_id: &str,
    authoritative: crate::temporal::AuthoritativeDomains,
) -> crate::temporal::Contribution {
    let mut visible = match contract.grant(ono_kuang_protocol::Capability::ObjectRead.id()) {
        None => crate::temporal::VisibleSchemas::none(),
        Some(grant) => match grant.scope.as_ref().and_then(|scope| scope.get("schemas")) {
            None => crate::temporal::VisibleSchemas::unscoped(),
            Some(Json::Array(ids)) => crate::temporal::VisibleSchemas::of(
                ids.iter()
                    .filter_map(Json::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            ),
            Some(_) => crate::temporal::VisibleSchemas::none(),
        },
    };
    for schema in &hello.contributions.schemas {
        visible = visible.and_own(&schema.id);
    }
    for target in &hello.contributions.targets {
        visible = visible.and_own(&target.schema);
    }
    for source in &hello.contributions.temporal_sources {
        visible = visible.and_own(&source.schema);
    }
    crate::temporal::Contribution::new(package_id)
        .seeing(visible)
        .declaring(
            hello
                .contributions
                .causal_rules
                .iter()
                .map(|rule| rule.rule_id.clone()),
        )
        .trusted_for(authoritative)
}

/// The window an event query asks over, as the scope check spells it (v0.5 §30.7).
///
/// A range with no lower bound is "everything the ledger has", which is exactly the request a
/// `window` scope exists to bound, so it is checked as `unbounded` rather than passing unchecked
/// for having no value to check.
fn window_of(query: &Json) -> Vec<String> {
    let Some(range) = query.get("range") else {
        return vec!["unbounded".to_owned()];
    };
    match range.get("from").and_then(Json::as_str) {
        Some(from) => vec![from.to_owned()],
        None => vec!["unbounded".to_owned()],
    }
}

fn schema_record(schema: &ono_value::Schema, package_id: &str) -> Json {
    let id = schema.id().to_string();
    let origin = if id.starts_with("ono.") {
        "core"
    } else if id.starts_with(package_id) {
        "package"
    } else {
        "provider"
    };
    let fields: Vec<Json> = schema
        .fields()
        .iter()
        .map(|field| {
            json!({
                "name": field.name(),
                "type": field.ty().to_string(),
                "required": field.is_required(),
                "nullable": field.is_nullable(),
                "unit": field.unit().map(|unit| unit.to_string()),
                "doc": field.doc(),
            })
        })
        .collect();
    json!({
        "id": id,
        "name": schema.name(),
        "doc": schema.doc(),
        "identity": schema.identity().iter().map(|name| name.to_string()).collect::<Vec<_>>(),
        "identity_fallback": schema.identity_fallback().iter().map(|name| name.to_string()).collect::<Vec<_>>(),
        "fields": fields,
        "default_view": schema.default_view().iter().map(|name| name.to_string()).collect::<Vec<_>>(),
        "origin": origin,
    })
}

enum Expected {
    Schema(ono_value::SchemaId),
    Type(ono_value::FieldType),
    Any,
}

struct Actor {
    child: Runtime,
    stdin: Stdin,
    frames: mpsc::Receiver<Result<Envelope, FrameError>>,
    msgs: mpsc::Receiver<ActorMsg>,
    shared: Arc<Mutex<Shared>>,
    audit: AuditTrail,
    policy: Policy,
    clock: HostClock,
    /// What `models.*` reach (ADR-0566).
    models: Arc<dyn ono_model_broker::ModelBroker>,
    /// What `context.get` answers with (ADR-0567).
    context: Arc<dyn crate::context::ContextSource>,
    /// What the object, relation, history, process and secret domains reach (ADR-0568).
    host: Arc<dyn crate::host::HostServices>,
    /// What takes a view (ADR-0572).
    views: Arc<dyn crate::view::ViewHost>,
    /// The views this instance has open, by handle.
    open_views: HashMap<u64, OpenView>,
    /// The views the package contributed in its hello.
    contributed_views: Vec<ono_kuang_protocol::ViewContribution>,
    /// The secret handles this instance holds, by handle: the name, never the material.
    secrets: HashMap<u64, String>,
    /// The streams the host produces and the plugin pulls with `streams.next`, by handle
    /// (spec §31.15, ADR-0567).
    inbound: HashMap<u64, Inbound>,
    /// Whether the data-boundary plan of spec §31.82 has been disclosed for a remote provider.
    disclosed_remote: bool,
    contract: PluginContract,
    state: StateStore,
    package_id: String,
    commands: Vec<RegisteredCommand>,
    targets: Vec<RegisteredTarget>,
    seq: u64,
    pending: HashMap<u64, Pending>,
    streams: HashMap<u64, OutStream>,
    /// Output streams the package closed cleanly before answering its invocation, held until the
    /// answer comes: a failure in the answer still reaches the consumer on the stream
    /// (ADR-0992). Whether the consumer had asked for a cancellation travels with each.
    closed_outputs: HashMap<u64, (mpsc::UnboundedSender<StreamEvent>, bool)>,
    next_handle: u64,
    invocation_counter: u64,
    invocations: HashMap<u64, String>,
    /// Invocations waiting for a slot, oldest first: beyond the negotiated ceiling, or refused by
    /// the package for a ceiling of its own while another invocation was open (ADR-1027).
    waiting: std::collections::VecDeque<Admission>,
    /// How many invocations have ended, so a refusal can tell whether a slot came free between
    /// the asking and the answer.
    endings: u64,
    /// How long an invocation waits for a slot before it is refused (ADR-1027).
    slot_wait: Duration,
    frame_limits: FrameLimits,
    shutting_down: bool,
    schemas: SchemaRegistry,
    msg_sender: mpsc::Sender<ActorMsg>,
    /// What the instance was started inside, so a death can be checked against its ceilings
    /// (spec §31.34).
    sandbox: ExecutionEnvelope,
    /// Who answers a just-in-time request no single invocation's own source answers
    /// (ADR-0603, ADR-1023).
    consent: Arc<dyn crate::consent::ConsentSource>,
    /// Who answers for each open invocation, as the evaluator that started it said (ADR-1023).
    invocation_consents: HashMap<u64, Arc<dyn crate::consent::ConsentSource>>,
    /// The package's permission layer: which families are decided just in time, and under
    /// which human permission (ADR-0600).
    permissions: ono_kuang_protocol::PermissionSet,
    /// The package's display name, for a refusal in the permission's words (K11P §24.4).
    package_name: String,
    /// How many consent requests this instance has minted, for their correlation ids.
    consents: u64,
    /// The arguments of the `process.exec` call being checked, so a consent request can show
    /// the command line (K11P §14.2). Set by the handler before the check and taken by it.
    exec_arguments: Vec<String>,
    /// What this package may claim about the past, and how fast (v0.5 §37.3, §37.4).
    ///
    /// Built once at load from the grant and the package's own contributions, so that every
    /// contribution call is checked against the same answer and a rate window survives across
    /// calls.
    temporal: crate::temporal::Contribution,
    /// What the package contributes to plan intelligence, validated at load (v0.6 §48.2).
    change: crate::change::ChangeContributions,
    /// The ceiling the package's manifest declared, beside the effective one in `sandbox`.
    /// `None` when the manifest declares no runtime at all (spec §31.15's "host policy has final
    /// authority", errors.v1.yaml K11203).
    declared_memory_max: Option<u64>,
    /// How many records the package has added to its log with `audit.log` (#325, ADR-1437).
    package_logs: usize,
    /// How many records the package has added to the trail with `audit.event` (#325, ADR-1437).
    package_events: usize,
}

/// How many records one instance may add with `audit.log`, and how many with `audit.event`
/// (#325, ADR-1437). The trail and the log live in the shell's memory, and the trail on disk;
/// what a package writes there is bounded by the host, not by the package.
pub(crate) const MAX_PACKAGE_AUDIT_RECORDS: usize = 1_000;

/// The largest record a package may add with `audit.log` or `audit.event`, as JSON.
pub(crate) const MAX_PACKAGE_AUDIT_RECORD_BYTES: usize = 16 * 1024;

/// Refuses a package's audit record past the instance's count or above the size bound.
fn package_record_refusal(method: &str, added: usize, size: usize) -> Option<WireError> {
    if size > MAX_PACKAGE_AUDIT_RECORD_BYTES {
        return Some(WireError::from_core(
            ono_core::ErrorCode::ResourceByteLimit,
            format!(
                "`{method}` takes records of at most {MAX_PACKAGE_AUDIT_RECORD_BYTES} bytes as \
                 JSON; this one is {size}"
            ),
        ));
    }
    (added >= MAX_PACKAGE_AUDIT_RECORDS).then(|| {
        WireError::from_core(
            ono_core::ErrorCode::ResourceItemLimit,
            format!(
                "`{method}` takes at most {MAX_PACKAGE_AUDIT_RECORDS} records from one instance, \
                 and this one has added them all"
            ),
        )
    })
}

enum LoopStep {
    Continue,
    Stop,
}

impl Actor {
    async fn run(mut self) {
        // Spec §31.33 asks `inspect plugin` for `memory/current/limit`, and spec §31.34 makes
        // "resource limit" a failure class of its own. Both need the same number, and the kernel
        // already keeps it: sampling `VmData` — the figure `RLIMIT_DATA` bounds — turns a
        // ceiling nobody could observe into a health field and into evidence for why an
        // instance died.
        let mut sample = tokio::time::interval(MEMORY_SAMPLE_INTERVAL);
        sample.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = sample.tick() => {
                    self.sample_memory();
                }
                frame = self.frames.recv() => match frame {
                    Some(Ok(envelope)) => {
                        // The actor is awake anyway, so this costs one small `/proc` read and
                        // makes the health figures follow the instance's real activity rather
                        // than only the tick (spec §31.33).
                        self.sample_memory();
                        match self.handle_envelope(envelope).await {
                            Ok(LoopStep::Continue) => {}
                            Ok(LoopStep::Stop) => break,
                            Err(violation) => {
                                self.quarantine(violation).await;
                                break;
                            }
                        }
                    }
                    Some(Err(frame_error)) => {
                        self.quarantine(protocol_violation(frame_error)).await;
                        break;
                    }
                    None => {
                        if !self.shutting_down {
                            let failure = self.death().await;
                            self.fail_instance(failure).await;
                        }
                        break;
                    }
                },
                msg = self.msgs.recv() => match msg {
                    Some(msg) => match self.handle_msg(msg).await {
                        LoopStep::Continue => {}
                        LoopStep::Stop => break,
                    },
                    None => {
                        // The handle is gone; stop the instance quietly.
                        self.shutting_down = true;
                        self.child.kill().await;
                        break;
                    }
                },
            }
        }
    }

    fn now(&self) -> String {
        self.clock.now()
    }

    fn invocation_label(&self) -> String {
        // One running invocation labels the trail precisely; anything else is session-scoped.
        if self.invocations.len() == 1 {
            self.invocations
                .values()
                .next()
                .cloned()
                .unwrap_or_else(|| "session".to_owned())
        } else {
            "session".to_owned()
        }
    }

    async fn send(&mut self, envelope: &Envelope) -> Result<(), KuangError> {
        write_envelope(&mut self.stdin, envelope, self.frame_limits).await
    }

    async fn reply_ok(&mut self, seq: u64, result: Json) {
        let envelope = Envelope::Response {
            seq,
            result: Some(result),
            error: None,
        };
        let _ = self.send(&envelope).await;
    }

    async fn reply_err(&mut self, seq: u64, error: WireError) {
        let envelope = Envelope::Response {
            seq,
            result: None,
            error: Some(error),
        };
        let _ = self.send(&envelope).await;
    }

    /// Reads the instance's health from the kernel: what it has allocated, its high-water mark,
    /// and the CPU time it has used (spec §31.33).
    fn sample_memory(&mut self) {
        let (allocated, cpu) = match &self.child {
            Runtime::Native(child, _) => {
                let Some(pid) = child.id() else {
                    return;
                };
                (
                    crate::sandbox::allocated_bytes(pid),
                    crate::sandbox::cpu_nanoseconds(pid),
                )
            }
            // The runtime accounts a component's memory itself: every growth passes its
            // limiter, so the gauge is exact rather than sampled.
            Runtime::Wasm(instance) => (Some(instance.gauge().current()), None),
        };
        let mut shared = lock(&self.shared);
        if let Some(allocated) = allocated {
            shared.current_memory = Some(allocated);
            shared.peak_memory = Some(
                shared
                    .peak_memory
                    .map_or(allocated, |peak| peak.max(allocated)),
            );
        }
        if cpu.is_some() {
            shared.cpu_time = cpu;
        }
    }

    /// Why the instance is gone, from what the kernel says about how it ended (spec §31.34).
    ///
    /// The classification is evidence, never a guess. A signal the kernel raises for a resource
    /// limit names that limit exactly. Memory is the case with no signal of its own:
    /// `RLIMIT_DATA` makes an over-large allocation *fail*, and what the package does then is the
    /// package's business — a Rust artifact aborts, a C one may carry on. So an instance that
    /// ended with its memory at its ceiling ended *because of* the ceiling and is reported as
    /// `runtime.memory_limit`; one that ended anywhere else is named by its signal, beside the
    /// ceiling that was in force and the high-water mark the host has, so the operator sees the
    /// relationship between them instead of being told a story about it.
    ///
    /// The high-water mark is the larger of two figures, because either alone can be the smaller
    /// truth: the host's own periodic sample of `VmData` — the memory `RLIMIT_DATA` bounds, but
    /// only as recently as the sampler last looked — and the kernel's `ru_maxrss` for the ended
    /// process, which is exact and independent of load but counts only pages the instance
    /// actually touched (ADR-0787).
    async fn death(&mut self) -> KuangError {
        // Before the wait, which reaps: a reaped process has no accounting left to read.
        let resident = self.child.resident_peak().await;
        let ended = self.child.wait().await;
        let sampled = lock(&self.shared).peak_memory;
        let peak = [sampled, resident].into_iter().flatten().max();
        let status = match ended {
            Ended::Native(status) => status,
            Ended::Wasm(exit) => return self.component_death(exit, peak),
        };
        let signal = status.and_then(|status| {
            #[cfg(unix)]
            {
                std::os::unix::process::ExitStatusExt::signal(&status)
            }
            #[cfg(not(unix))]
            {
                let _ = status;
                None
            }
        });
        let at_ceiling = peak.is_some_and(|peak| at_memory_ceiling(peak, self.sandbox.memory_max));
        match signal {
            // The kernel's own resource signals, which name their limit exactly.
            Some(libc::SIGXCPU) => KuangError::new(
                KuangErrorCode::RuntimeTimeout,
                "the plugin instance exhausted its CPU limit and was stopped",
            )
            .with_metadata("resource_class", json!("cpu")),
            Some(libc::SIGXFSZ) => KuangError::new(
                KuangErrorCode::RuntimeTrap,
                format!(
                    "the plugin instance tried to write beyond its file-size limit of {} bytes",
                    self.sandbox.file_size
                ),
            )
            .with_metadata("resource_class", json!("file_size")),
            _ if at_ceiling => self.memory_limit("the plugin instance", peak),
            Some(number) => KuangError::new(
                KuangErrorCode::RuntimeTrap,
                format!(
                    "the plugin instance was killed by signal {number}; {}",
                    self.memory_account(peak)
                ),
            ),
            None => match status.and_then(|status| status.code()) {
                Some(code) => KuangError::new(
                    KuangErrorCode::RuntimeTrap,
                    format!(
                        "the plugin instance exited with status {code}; {}",
                        self.memory_account(peak)
                    ),
                ),
                None => KuangError::new(
                    KuangErrorCode::RuntimeTrap,
                    "the plugin instance exited unexpectedly",
                ),
            },
        }
    }

    /// The resource-limit failure of spec §31.34, for an instance that ended at its ceiling.
    ///
    /// `errors.v1.yaml` promises K11203 readers "the declared and effective ceilings […] in the
    /// error metadata; the effective one is the smaller of the package's declaration and host
    /// policy", so both travel with the error together with the figure the host read.
    fn memory_limit(&self, subject: &str, peak: Option<u64>) -> KuangError {
        let error = KuangError::new(
            KuangErrorCode::RuntimeMemoryLimit,
            format!(
                "{subject} reached its memory ceiling of {} bytes and ended",
                self.sandbox.memory_max
            ),
        )
        // v0.4.1 §18.3: the error identifies the enforced resource class rather than
        // reporting "plugin exited", so a caller can tell a limit from a defect without
        // reading the sentence.
        .with_metadata("resource_class", json!("memory"))
        .with_metadata(
            "declared_memory_max",
            self.declared_memory_max.map_or(Json::Null, Json::from),
        )
        .with_metadata("effective_memory_max", json!(self.sandbox.memory_max))
        .with_help(
            "`runtime.memory_max` in the package's manifest declares the ceiling; the host \
             caps it and never raises it",
        );
        match peak {
            Some(peak) => error.with_metadata("observed_memory_peak", json!(peak)),
            None => error,
        }
    }

    /// What the host saw of the instance's memory, against the ceiling it was under.
    ///
    /// Part of every abnormal-death message, because "killed by signal 6" on its own leaves the
    /// operator to guess whether the package crashed or ran out of the room it declared.
    fn memory_account(&self, peak: Option<u64>) -> String {
        match peak {
            Some(peak) => format!(
                "it had allocated {peak} bytes of its {} byte ceiling when last observed",
                self.sandbox.memory_max
            ),
            None => format!(
                "its memory ceiling was {} bytes and the host observed no sample",
                self.sandbox.memory_max
            ),
        }
    }

    /// How a component's end reads (spec §31.34): the ceiling when it reached it, the trap
    /// otherwise, and its own status when it simply returned.
    fn component_death(&self, exit: crate::wasm::Exit, peak: Option<u64>) -> KuangError {
        let at_ceiling = peak.is_some_and(|peak| at_memory_ceiling(peak, self.sandbox.memory_max));
        match exit {
            _ if at_ceiling => self.memory_limit("the component", peak),
            crate::wasm::Exit::Trapped(trap) => KuangError::new(
                KuangErrorCode::RuntimeTrap,
                format!(
                    "the component trapped: {trap}; {}",
                    self.memory_account(peak)
                ),
            ),
            crate::wasm::Exit::Returned { success } => KuangError::new(
                KuangErrorCode::RuntimeTrap,
                format!(
                    "the component returned {} while the host still needed it; {}",
                    if success { "success" } else { "failure" },
                    self.memory_account(peak)
                ),
            ),
            crate::wasm::Exit::Killed => KuangError::new(
                KuangErrorCode::RuntimeTrap,
                "the component was stopped by the host",
            ),
        }
    }

    /// Ends the instance for a protocol violation: kill, quarantine, close every stream with
    /// the violation, resolve every pending invocation as failed (spec §31.34, ADR-0041).
    async fn quarantine(&mut self, violation: KuangError) {
        self.child.kill().await;
        {
            let mut shared = lock(&self.shared);
            shared.lifecycle.quarantine(violation.message());
            shared.last_failure = Some(violation.clone());
        }
        self.close_everything(&violation);
    }

    /// Ends the instance for a crash: streams close with `runtime.trap`, the package is not
    /// quarantined — failure degrades the plugin, not the shell (spec §31.34).
    async fn fail_instance(&mut self, failure: KuangError) {
        self.child.kill().await;
        {
            let mut shared = lock(&self.shared);
            shared.last_failure = Some(failure.clone());
            // Drain the lifecycle: every invocation ends, then the instance unloads.
            while shared.lifecycle.end_invocation().is_ok() {}
            let _ = shared.lifecycle.unload();
        }
        self.close_everything(&failure);
    }

    fn close_everything(&mut self, error: &KuangError) {
        for admission in self.waiting.drain(..) {
            let _ = admission.result.send(InvokeResult {
                status: InvokeStatus::Failed,
                error: Some(error.into()),
            });
        }
        for (_, stream) in self.streams.drain() {
            let _ = stream.tx.send(StreamEvent::Failed(error.into()));
        }
        for (_, (tx, _)) in self.closed_outputs.drain() {
            let _ = tx.send(StreamEvent::Failed(error.into()));
        }
        for (_, pending) in self.pending.drain() {
            match pending {
                Pending::Invocation { admission, .. } => {
                    let _ = admission.result.send(InvokeResult {
                        status: InvokeStatus::Failed,
                        error: Some(error.into()),
                    });
                }
                Pending::Probe(respond) => {
                    let _ = respond.send(Err(error.into()));
                }
                Pending::Shutdown(respond) => {
                    let _ = respond.send(());
                }
                Pending::FireAndForget => {}
            }
        }
    }

    async fn handle_msg(&mut self, msg: ActorMsg) -> LoopStep {
        match msg {
            ActorMsg::Invoke {
                command,
                arguments,
                consent,
                respond,
            } => {
                let started = self
                    .start_invocation(InvocationKind::Command(command), arguments)
                    .await;
                self.remember_consent(&started, consent);
                let _ = respond.send(started);
                LoopStep::Continue
            }
            ActorMsg::Query {
                target,
                options,
                consent,
                respond,
            } => {
                let started = self
                    .start_invocation(InvocationKind::Target(target), options)
                    .await;
                self.remember_consent(&started, consent);
                let _ = respond.send(started);
                LoopStep::Continue
            }
            ActorMsg::SetPolicy { policy, respond } => {
                self.policy = deriving(policy, &self.permissions);
                let _ = respond.send(());
                LoopStep::Continue
            }
            ActorMsg::ViewEvent { view, event } => {
                if self.open_views.contains_key(&view) {
                    if event.kind == "cancel" {
                        // The package has the call deadline to close it; then the host does.
                        let deadline = Duration::from_millis(self.contract.limits.call_deadline_ms);
                        let sender = self.msg_sender.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(deadline).await;
                            let _ = sender.send(ActorMsg::ForceCloseView { view }).await;
                        });
                    }
                    let params =
                        serde_json::to_value(ono_kuang_protocol::ViewEventParams { view, event })
                            .unwrap_or(Json::Null);
                    self.notify_plugin(method::VIEW_EVENT, params).await;
                }
                LoopStep::Continue
            }
            ActorMsg::ForceCloseView { view } => {
                if self.open_views.contains_key(&view) {
                    self.close_view(view, true).await;
                }
                LoopStep::Continue
            }
            ActorMsg::Demand { handle, credit } => {
                if let Some(stream) = self.streams.get_mut(&handle)
                    && !stream.cancelled
                {
                    {
                        stream.credit = stream.credit.saturating_add(credit);
                        let seq = self.next_seq(Pending::FireAndForget);
                        let envelope = Envelope::Request {
                            seq,
                            method: method::STREAM_DEMAND.to_owned(),
                            params: serde_json::to_value(DemandParams { handle, credit })
                                .unwrap_or(Json::Null),
                        };
                        let _ = self.send(&envelope).await;
                    }
                }
                LoopStep::Continue
            }
            ActorMsg::SlotWaitExpired { output } => {
                if let Some(position) = self.waiting.iter().position(|waiting| {
                    waiting.output == output && tokio::time::Instant::now() >= waiting.deadline
                }) && let Some(admission) = self.waiting.remove(position)
                {
                    let refusal = self.slot_refusal(&admission.label);
                    self.refuse_admission(admission, refusal);
                }
                LoopStep::Continue
            }
            ActorMsg::CancelStream { handle } => {
                // An invocation still waiting for a slot has not reached the package: it ends
                // here, as the cancellation it was asked for, and nothing of it ever runs.
                if let Some(position) = self
                    .waiting
                    .iter()
                    .position(|waiting| waiting.output == handle)
                    && let Some(admission) = self.waiting.remove(position)
                {
                    self.streams.remove(&handle);
                    let _ = admission.result.send(InvokeResult {
                        status: InvokeStatus::Cancelled,
                        error: None,
                    });
                    return LoopStep::Continue;
                }
                if let Some(stream) = self.streams.get_mut(&handle) {
                    stream.cancelled = true;
                    stream.cancel_requested = true;
                    let seq = self.next_seq(Pending::FireAndForget);
                    let envelope = Envelope::Request {
                        seq,
                        method: method::STREAM_CANCEL.to_owned(),
                        params: serde_json::to_value(CancelParams {
                            handle,
                            reason: CancelReason::Operator,
                        })
                        .unwrap_or(Json::Null),
                    };
                    let _ = self.send(&envelope).await;
                }
                LoopStep::Continue
            }
            ActorMsg::Probe { respond } => {
                let seq = self.next_seq(Pending::Probe(respond));
                let envelope = Envelope::Request {
                    seq,
                    method: method::HEALTH_PROBE.to_owned(),
                    params: json!({}),
                };
                let _ = self.send(&envelope).await;
                LoopStep::Continue
            }
            ActorMsg::Shutdown { reason, respond } => {
                self.shutting_down = true;
                let deadline_ms = self.contract.limits.call_deadline_ms;
                let seq = self.next_seq(Pending::Shutdown(respond));
                let envelope = Envelope::Request {
                    seq,
                    method: method::LIFECYCLE_SHUTDOWN.to_owned(),
                    params: serde_json::to_value(ShutdownParams {
                        reason,
                        deadline_ms,
                    })
                    .unwrap_or(Json::Null),
                };
                let _ = self.send(&envelope).await;
                let deadline = Duration::from_millis(deadline_ms);
                let acknowledged = tokio::time::timeout(deadline, async {
                    loop {
                        match self.frames.recv().await {
                            Some(Ok(Envelope::Response { seq: answered, .. }))
                                if answered == seq =>
                            {
                                break;
                            }
                            Some(_) => {}
                            None => break,
                        }
                    }
                })
                .await;
                let _ = acknowledged;
                self.child.kill().await;
                {
                    let mut shared = lock(&self.shared);
                    while shared.lifecycle.end_invocation().is_ok() {}
                    let _ = shared.lifecycle.unload();
                }
                let cancelled =
                    KuangError::new(KuangErrorCode::RuntimeTrap, "the instance was shut down");
                if let Some(Pending::Shutdown(respond)) = self.pending.remove(&seq) {
                    let _ = respond.send(());
                }
                self.close_everything(&cancelled);
                LoopStep::Stop
            }
        }
    }

    fn next_seq(&mut self, pending: Pending) -> u64 {
        let seq = self.seq;
        self.seq += 1;
        self.pending.insert(seq, pending);
        seq
    }

    async fn start_invocation(
        &mut self,
        kind: InvocationKind,
        arguments: JsonMap<String, Json>,
    ) -> Result<RunningInvocation, WireError> {
        let (label, expected, capabilities, method_name, params_builder): (
            String,
            Expected,
            Vec<String>,
            &str,
            _,
        );
        match &kind {
            InvocationKind::Command(command) => {
                let Some(registered) = self
                    .commands
                    .iter()
                    .find(|candidate| candidate.contribution.id == *command)
                else {
                    return Err(WireError::from_core(
                        ono_core::ErrorCode::ResolveCommandNotFound,
                        format!("the package contributes no command `{command}`"),
                    ));
                };
                label = format!("command:{command}");
                expected = parse_expected(&registered.contribution.output);
                capabilities = registered.contribution.capabilities.clone();
                method_name = method::COMMAND_INVOKE;
                params_builder = ParamsBuilder::Command(command.clone());
            }
            InvocationKind::Target(target) => {
                let Some(registered) = self
                    .targets
                    .iter()
                    .find(|candidate| candidate.contribution.name == *target)
                else {
                    return Err(WireError::from_core(
                        ono_core::ErrorCode::ResolveTargetNotFound,
                        format!("the package contributes no target `{target}`"),
                    ));
                };
                label = format!("query:{target}");
                expected =
                    Expected::Schema(registered.contribution.schema.parse().map_err(|_| {
                        WireError::from_core(
                            ono_core::ErrorCode::ProviderSchemaViolation,
                            format!(
                                "target `{target}` declares unparseable schema `{}`",
                                registered.contribution.schema
                            ),
                        )
                    })?);
                capabilities = Vec::new();
                method_name = method::PROVIDER_QUERY;
                params_builder = ParamsBuilder::Target(target.clone());
            }
        }
        // The invoked contribution's own capabilities are checked against *the plugin's*
        // grants at the moment of the call, not at load time (protocol.v1.yaml, lifecycle
        // `activate`).
        for capability_id in &capabilities {
            let Some(capability) = ono_kuang_protocol::Capability::from_id(capability_id) else {
                continue;
            };
            let evaluation = self.policy.evaluate_family(capability);
            // A family the package's permission layer decides just in time, or derives at use,
            // is decided at the host call, where the concrete scope is known — not here, where it
            // is not (K11P §14, §19.3, ADR-0603, ADR-1483). The invocation proceeds; the call
            // asks or refuses.
            if !matches!(evaluation, Evaluation::Allowed(_))
                && matches!(evaluation, Evaluation::Denied(DenialSource::Default))
                && self.asked_at_call(capability)
            {
                continue;
            }
            if let Evaluation::Allowed(grant) = &evaluation {
                // A host call inside the invocation audits itself. A capability that gates the
                // invocation and names no host call — `provider.mutate`, whose act is the
                // package's own protocol on a brokered connection (ADR-0594) — has only this
                // moment to be recorded, so an allowed *mutating* family is audited here as
                // loudly as a denial (spec §31.37).
                if matches!(
                    capability.risk(),
                    ono_kuang_protocol::Risk::Mutate | ono_kuang_protocol::Risk::Destructive
                ) {
                    self.audit.record(
                        &self.package_id,
                        &label,
                        capability_id,
                        grant.scope.clone().map(Json::Object),
                        Enforcement::Broker,
                        "command.invoke",
                        Some(Json::String(label.clone())),
                        self.now(),
                        AuditResult::Success,
                        None,
                    );
                }
                continue;
            }
            if !matches!(evaluation, Evaluation::Allowed(_)) {
                // A family a permission of the package governs is refused in the permission's
                // words, with the elevation named (K11P §24.4, §26.4; ADR-0602 §5): nothing has
                // decided it, and the command is what a person would type to decide it.
                let explicit = self
                    .permissions
                    .for_capability(capability)
                    .find(|descriptor| {
                        descriptor.phase == ono_kuang_protocol::PermissionPhase::Explicit
                    });
                let error = match (&evaluation, explicit) {
                    (Evaluation::Denied(DenialSource::Default), Some(descriptor)) => {
                        permission_refusal(&self.package_id, &self.package_name, descriptor, &label)
                    }
                    _ => denial_error(capability, &evaluation),
                };
                self.audit.record(
                    &self.package_id,
                    &label,
                    capability_id,
                    None,
                    Enforcement::Broker,
                    "command.invoke",
                    Some(Json::String(label.clone())),
                    self.now(),
                    AuditResult::Denied,
                    Some((&error).into()),
                );
                return Err(error.into());
            }
        }
        self.invocation_counter += 1;
        let invocation = self.invocation_counter;
        let output = self.next_handle;
        self.next_handle += 1;
        let credit = self.contract.limits.queue_depth;
        let (tx, rx) = mpsc::unbounded_channel();
        self.streams.insert(
            output,
            OutStream {
                tx,
                credit,
                cancelled: false,
                cancel_requested: false,
                expected,
            },
        );
        let (result_tx, result_rx) = oneshot::channel();
        let params = match params_builder {
            ParamsBuilder::Command(command) => serde_json::to_value(InvokeParams {
                command,
                arguments,
                output,
                invocation,
                credit,
            }),
            ParamsBuilder::Target(target) => serde_json::to_value(QueryParams {
                target,
                options: arguments,
                output,
                invocation,
                credit,
            }),
        }
        .unwrap_or(Json::Null);
        let admission = Admission {
            method: method_name,
            params,
            label,
            output,
            invocation,
            result: result_tx,
            deadline: tokio::time::Instant::now() + self.slot_wait,
        };
        // Beyond the negotiated ceiling the package would refuse it, so it waits for a slot here
        // instead of being sent; and behind another that waits, so the wait is in order
        // (ADR-1027).
        if self.invocations.len() >= self.ceiling() || !self.waiting.is_empty() {
            self.wait_for_slot(admission, false);
        } else {
            match self.dispatch(admission).await {
                Ok(()) => {}
                Err(Undispatched::NotLoadable(_, error)) => {
                    self.streams.remove(&output);
                    return Err(error);
                }
                Err(Undispatched::Transport(error)) => return Err(error.into()),
            }
        }
        Ok(RunningInvocation {
            handle: output,
            values: rx,
            result: result_rx,
            to_actor: self.handle_sender(),
        })
    }

    /// How many invocations the instance may have open at once, as negotiated (spec §31.15).
    fn ceiling(&self) -> usize {
        usize::try_from(self.contract.limits.max_concurrent_invocations.max(1)).unwrap_or(1)
    }

    /// Sends an invocation to the package and counts it as open.
    async fn dispatch(&mut self, admission: Admission) -> Result<(), Undispatched> {
        {
            let mut shared = lock(&self.shared);
            if shared.lifecycle.begin_invocation().is_err() {
                drop(shared);
                return Err(Undispatched::NotLoadable(
                    admission,
                    KuangError::new(
                        KuangErrorCode::RuntimeTrap,
                        "the instance is not in a loadable state for invocations",
                    )
                    .into(),
                ));
            }
        }
        self.invocations
            .insert(admission.invocation, admission.label.clone());
        let method = admission.method;
        let params = admission.params.clone();
        let seq = self.next_seq(Pending::Invocation {
            admission,
            endings_at_send: self.endings,
        });
        let envelope = Envelope::Request {
            seq,
            method: method.to_owned(),
            params,
        };
        if let Err(error) = self.send(&envelope).await {
            self.fail_instance(error.clone()).await;
            return Err(Undispatched::Transport(error));
        }
        Ok(())
    }

    /// Puts an invocation in line for a slot — at the front when it is one the package has just
    /// refused, so it keeps its place — and arranges for its wait to end at its deadline.
    fn wait_for_slot(&mut self, admission: Admission, front: bool) {
        let output = admission.output;
        let deadline = admission.deadline;
        if front {
            self.waiting.push_front(admission);
        } else {
            self.waiting.push_back(admission);
        }
        // A weak sender, so a pending expiry never keeps an instance nobody holds alive.
        let sender = self.msg_sender.downgrade();
        tokio::spawn(async move {
            tokio::time::sleep_until(deadline).await;
            if let Some(sender) = sender.upgrade() {
                let _ = sender.send(ActorMsg::SlotWaitExpired { output }).await;
            }
        });
    }

    /// Sends the waiting invocations there is room for now, oldest first.
    async fn resume_waiting(&mut self) {
        while self.invocations.len() < self.ceiling() {
            let Some(admission) = self.waiting.pop_front() else {
                return;
            };
            match self.dispatch(admission).await {
                Ok(()) => {}
                Err(Undispatched::NotLoadable(admission, error)) => {
                    self.refuse_admission(admission, error);
                }
                Err(Undispatched::Transport(_)) => return,
            }
        }
    }

    /// Ends an invocation that never ran with `error`, on its stream and in its result.
    fn refuse_admission(&mut self, admission: Admission, error: WireError) {
        if let Some(stream) = self.streams.remove(&admission.output) {
            let _ = stream.tx.send(StreamEvent::Failed(error.clone()));
        }
        let _ = admission.result.send(InvokeResult {
            status: InvokeStatus::Failed,
            error: Some(error),
        });
    }

    /// The refusal of an invocation whose wait for a slot is over: it names what holds the slots,
    /// because that is what the operator can end (ADR-1027).
    fn slot_refusal(&self, label: &str) -> WireError {
        let mut holders: Vec<&str> = self.invocations.values().map(String::as_str).collect();
        holders.sort_unstable();
        let named = if holders.is_empty() {
            "nothing the host still counts".to_owned()
        } else {
            holders
                .iter()
                .map(|holder| format!("`{holder}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        KuangError::new(
            KuangErrorCode::RuntimeConcurrencyLimit,
            format!(
                "`{label}` waited {:.1} s for a free invocation slot of `{}` and none came free; \
                 the slots are held by {named}",
                self.slot_wait.as_secs_f64(),
                self.package_id
            ),
        )
        .with_help(
            "end what holds the slot — `kill %N` for a job — or bound it with `take`; a package \
             that is safe to run several invocations at once raises its ceiling with \
             `concurrent_invocations` and `runtime.max_concurrent_invocations` (spec §31.15)",
        )
        .with_metadata(
            "holders",
            Json::Array(holders.iter().map(|holder| json!(holder)).collect()),
        )
        .into()
    }

    fn handle_sender(&self) -> mpsc::Sender<ActorMsg> {
        // The actor cannot hold its own receiver's sender permanently (it would never close);
        // hand out a clone lazily through the shared config instead.
        self.msg_sender.clone()
    }
}

/// The event that ends an invocation's stream, when its ending is one a consumer could otherwise
/// mistake for a complete answer (ADR-0992).
///
/// A failure is the failure — the package's own error, or a named one when it gave none. A
/// cancellation nobody asked for is `stream.cancelled`: the answer stopped short, and that is a
/// cancellation rather than a failure of the package. A completion, and a cancellation the
/// consumer asked for, end the stream without a word.
fn terminal_event(outcome: &InvokeResult, cancel_requested: bool) -> Option<StreamEvent> {
    match outcome.status {
        InvokeStatus::Completed => None,
        InvokeStatus::Cancelled if cancel_requested => None,
        InvokeStatus::Cancelled => Some(StreamEvent::Failed(WireError::from_core(
            ono_core::ErrorCode::StreamCancelled,
            "the package ended the invocation as cancelled without being asked; the values \
             before this are all it answered",
        ))),
        InvokeStatus::Failed => Some(StreamEvent::Failed(outcome.error.clone().unwrap_or_else(
            || {
                WireError::from_core(
                    ono_core::ErrorCode::ProviderUnavailable,
                    "the package reported the invocation failed and named no reason",
                )
            },
        ))),
    }
}

enum InvocationKind {
    Command(String),
    Target(String),
}

/// The refusal of an invocation whose capability a permission governs and nobody has decided
/// (K11P §24.4, §36.7): the permission first, the capability in the metadata, the elevation named.
fn permission_refusal(
    package_id: &str,
    package_name: &str,
    descriptor: &ono_kuang_protocol::PermissionDescriptor,
    operation: &str,
) -> KuangError {
    let mut chars = descriptor.title.chars();
    let title = match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    let mut chars = package_name.chars();
    let display = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => package_name.to_owned(),
    };
    KuangError::new(
        KuangErrorCode::PermissionDenied,
        format!(
            "{display} is installed without permission to {title}; `{operation}` is not allowed"
        ),
    )
    .with_help(format!(
        "enable the \"{}\" permission to continue: `set permission {package_name} {} --decision allow`",
        descriptor.title, descriptor.id
    ))
    .with_metadata("plugin", Json::String(package_id.to_owned()))
    .with_metadata("permission", Json::String(descriptor.id.clone()))
    .with_metadata(
        "capability",
        Json::Array(
            descriptor
                .capabilities()
                .map(|capability| Json::String(capability.id().to_owned()))
                .collect(),
        ),
    )
    .with_metadata("operation", Json::String(operation.to_owned()))
}

/// What a consent request came back as.
enum Consent {
    /// The family is not decided just in time, so nothing was asked.
    NotAsked,
    /// Allowed, for this evaluation at least, in this scope.
    Allowed(crate::policy::Grant),
    /// Refused, with the error the source built.
    Refused(KuangError),
}

/// The answered scope, never wider than the asked one (K11P §14.3): a key the request bounded
/// keeps only the values both name, and a key the request did not bound is dropped.
fn narrowed(
    asked: Option<JsonMap<String, Json>>,
    answered: Option<JsonMap<String, Json>>,
) -> Option<JsonMap<String, Json>> {
    let asked = asked?;
    let Some(answered) = answered else {
        return Some(asked);
    };
    let mut narrowed = JsonMap::new();
    for (key, value) in &asked {
        let asked_items: Vec<Json> = match value {
            Json::Array(items) => items.clone(),
            other => vec![other.clone()],
        };
        let kept: Vec<Json> = match answered.get(key) {
            Some(Json::Array(items)) => asked_items
                .into_iter()
                .filter(|item| items.contains(item))
                .collect(),
            Some(other) => asked_items
                .into_iter()
                .filter(|item| item == other)
                .collect(),
            None => asked_items,
        };
        narrowed.insert(key.clone(), Json::Array(kept));
    }
    Some(narrowed)
}

enum ParamsBuilder {
    Command(String),
    Target(String),
}

/// The concrete values a `capabilities.check` names, in the shapes the family's scope keys give
/// them, so the policy matches a checked scope exactly as it matches a call's.
///
/// A key the family does not declare is ignored rather than refused: the policy would ignore it
/// too, and a check must answer what a call would meet. A list value is several uses, each of
/// which must be covered.
fn scope_uses_of(
    capability: ono_kuang_protocol::Capability,
    scope: Option<&JsonMap<String, Json>>,
) -> Vec<ScopeUse> {
    use ono_kuang_protocol::ScopeKind;
    let Some(scope) = scope else {
        return Vec::new();
    };
    let mut used = Vec::new();
    for key in capability.scope_keys() {
        let Some(value) = scope.get(key.name) else {
            continue;
        };
        let values: Vec<&Json> = match value {
            Json::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for value in values {
            let text = match value {
                Json::String(text) => text.clone(),
                Json::Number(number) => number.to_string(),
                other => other.to_string(),
            };
            used.push(match key.kind {
                ScopeKind::PathGlob => ScopeUse::Path {
                    key: key.name,
                    value: text,
                },
                ScopeKind::PortList => {
                    match value.as_u64().and_then(|port| u16::try_from(port).ok()) {
                        Some(port) => ScopeUse::Port {
                            key: key.name,
                            value: port,
                        },
                        None => ScopeUse::Name {
                            key: key.name,
                            value: text,
                        },
                    }
                }
                _ => ScopeUse::Name {
                    key: key.name,
                    value: text,
                },
            });
        }
    }
    used
}

fn parse_expected(output: &str) -> Expected {
    let inner = output
        .strip_prefix("stream<")
        .or_else(|| output.strip_prefix("graph<"))
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or(output);
    if let Some(field_type) = ono_kuang_protocol::parse_type_name(inner) {
        return Expected::Type(field_type);
    }
    if inner.contains('/')
        && let Ok(id) = inner.parse()
    {
        return Expected::Schema(id);
    }
    Expected::Any
}

// --- plugin -> host dispatch -------------------------------------------------------------------

impl Actor {
    async fn handle_envelope(&mut self, envelope: Envelope) -> Result<LoopStep, KuangError> {
        match envelope {
            Envelope::Hello(_) => Err(protocol_violation("a second hello after the handshake")),
            Envelope::Response { seq, result, error } => {
                let Some(pending) = self.pending.remove(&seq) else {
                    return Err(protocol_violation(format!(
                        "an answer to a request nobody made (seq {seq})"
                    )));
                };
                match pending {
                    Pending::Invocation {
                        admission,
                        endings_at_send,
                    } => {
                        let mut outcome: InvokeResult = if let Some(error) = error {
                            InvokeResult {
                                status: InvokeStatus::Failed,
                                error: Some(error),
                            }
                        } else {
                            serde_json::from_value(result.unwrap_or(Json::Null))
                                .map_err(protocol_violation)?
                        };
                        {
                            let mut shared = lock(&self.shared);
                            let _ = shared.lifecycle.end_invocation();
                        }
                        self.invocations.remove(&admission.invocation);
                        let refused = refused_for_room(&outcome);
                        if refused {
                            let asked = self
                                .streams
                                .get(&admission.output)
                                .is_some_and(|stream| stream.cancel_requested);
                            let freed = self.endings > endings_at_send;
                            if asked {
                                // Nothing of it ran, and its consumer had stopped wanting it.
                                outcome = InvokeResult {
                                    status: InvokeStatus::Cancelled,
                                    error: None,
                                };
                            } else if tokio::time::Instant::now() < admission.deadline
                                && (freed || !self.invocations.is_empty())
                            {
                                // The package had no room for it while another invocation was
                                // open: it waits for that one to end and is asked again — at
                                // once, when one already ended since it was sent (ADR-1027).
                                self.wait_for_slot(admission, true);
                                if freed {
                                    self.resume_waiting().await;
                                }
                                return Ok(LoopStep::Continue);
                            } else if !self.invocations.is_empty() {
                                outcome.error = Some(self.slot_refusal(&admission.label));
                            }
                        } else {
                            self.endings += 1;
                        }
                        let (result_tx, output, invocation) =
                            (admission.result, admission.output, admission.invocation);
                        // One channel carries the whole answer (ADR-0992): the stream's last
                        // event says how the invocation ended whenever that is not "completed"
                        // or "cancelled because the consumer asked", so a consumer that reads
                        // only the stream cannot take a failure for a complete answer.
                        let ending = self
                            .streams
                            .remove(&output)
                            .map(|stream| (stream.tx, stream.cancel_requested))
                            .or_else(|| self.closed_outputs.remove(&output));
                        if let Some((tx, asked)) = ending
                            && let Some(terminal) = terminal_event(&outcome, asked)
                        {
                            let _ = tx.send(terminal);
                        }
                        // A view outlives no invocation (spec §31.28) — its own, and no other:
                        // the terminal comes back however the command ended, and a sibling
                        // invocation's view stays where it is (ADR-0991).
                        self.close_views_of(invocation).await;
                        let _ = result_tx.send(outcome);
                        // A slot came free: the oldest invocation waiting for one is sent.
                        if !refused {
                            self.resume_waiting().await;
                        }
                        Ok(LoopStep::Continue)
                    }
                    Pending::Probe(respond) => {
                        let answer = if let Some(error) = error {
                            Err(error)
                        } else {
                            serde_json::from_value::<ProbeResult>(result.unwrap_or(Json::Null))
                                .map_err(protocol_violation)
                                .map_err(|violation| WireError::from(&violation))
                        };
                        let _ = respond.send(answer);
                        Ok(LoopStep::Continue)
                    }
                    Pending::Shutdown(respond) => {
                        let _ = respond.send(());
                        Ok(LoopStep::Continue)
                    }
                    Pending::FireAndForget => Ok(LoopStep::Continue),
                }
            }
            Envelope::Request {
                seq,
                method,
                params,
            } => {
                self.dispatch_host_call(seq, &method, params).await?;
                Ok(LoopStep::Continue)
            }
        }
    }

    async fn dispatch_host_call(
        &mut self,
        seq: u64,
        method_name: &str,
        params: Json,
    ) -> Result<(), KuangError> {
        match method_name {
            method::STREAMS_EMIT => self.host_emit(seq, params).await,
            method::STREAMS_CLOSE => self.host_close(seq, params).await,
            method::CAPABILITIES_CHECK => self.host_check(seq, params).await,
            method::CAPABILITIES_REQUEST => self.host_request_once(seq, params).await,
            method::AUDIT_LOG => self.host_audit_log(seq, params).await,
            method::AUDIT_EVENT => self.host_audit_event(seq, params).await,
            method::STATE_GET => self.host_state_get(seq, params).await,
            method::STATE_SET => self.host_state_set(seq, params).await,
            method::STATE_DELETE => self.host_state_delete(seq, params).await,
            method::CLOCK_NOW => self.host_clock_now(seq).await,
            method::FILESYSTEM_READ => self.host_filesystem_read(seq, params).await,
            method::STREAMS_NEXT => self.host_streams_next(seq, params).await,
            method::STREAMS_CANCEL => self.host_streams_cancel(seq, params).await,
            method::CONTEXT_GET => self.host_context_get(seq).await,
            method::SCHEMAS_GET => self.host_schemas_get(seq, params).await,
            method::SCHEMAS_LIST => self.host_schemas_list(seq, params).await,
            method::OBJECTS_GET => self.host_objects_get(seq, params).await,
            method::OBJECTS_QUERY => self.host_objects_stream(seq, params, "objects.query").await,
            method::OBJECTS_RESOLVE => self.host_objects_resolve(seq, params).await,
            method::OBJECTS_SNAPSHOT => {
                self.host_objects_stream(seq, params, "objects.snapshot")
                    .await
            }
            method::OBJECTS_SUBSCRIBE => {
                self.host_objects_stream(seq, params, "objects.subscribe")
                    .await
            }
            method::OBJECTS_WATCH => self.host_objects_stream(seq, params, "objects.watch").await,
            method::RELATIONS_QUERY => self.host_relations_query(seq, params).await,
            method::RELATIONS_CONTRIBUTE => self.host_relations_contribute(seq, params).await,
            method::HISTORY_QUERY => self.host_history_query(seq, params).await,
            method::HISTORY_APPEND => self.host_history_append(seq, params).await,
            method::PROCESS_SIGNAL => self.host_process_signal(seq, params).await,
            method::VIEWS_OPEN => self.host_views_open(seq, params).await,
            method::VIEWS_SUBMIT => self.host_views_submit(seq, params).await,
            method::VIEWS_CLOSE => self.host_views_close(seq, params).await,
            method::PROCESS_EXEC => self.host_process_exec(seq, params).await,
            method::NETWORK_CONNECT => self.host_network_connect(seq, params).await,
            method::NETWORK_CLOSE => self.host_network_close(seq, params).await,
            method::NETWORK_LISTEN => self.host_network_listen(seq, params).await,
            method::NETWORK_REQUEST => {
                // Not the host's to serve (ADR-0573): a request is a package's own protocol over
                // the brokered connection, so the trust decision stays where §31.21 puts it — in
                // the operator's scope for `network.connect` — and the shell carries no client
                // for a protocol it does not speak.
                self.reply_err(
                    seq,
                    WireError::from_core(
                        ono_core::ErrorCode::ProviderUnavailable,
                        "this host serves no `network.request`: a request is the package's own \
                         protocol over `network.connect` (ADR-0573)",
                    ),
                )
                .await;
                Ok(())
            }
            method::SECRETS_REQUEST => self.host_secrets_request(seq, params).await,
            method::SECRETS_RELEASE => self.host_secrets_release(seq, params).await,
            method::MODELS_LIST => self.host_models_list(seq).await,
            method::MODELS_INFER => self.host_models_infer(seq, params).await,
            method::TEMPORAL_CONTEXT => self.host_temporal_context(seq).await,
            method::TEMPORAL_QUERY => self.host_temporal_query(seq, params).await,
            method::TEMPORAL_EVIDENCE => self.host_temporal_evidence(seq, params).await,
            method::TEMPORAL_CONTRIBUTE_EVENTS => {
                self.host_temporal_contribute_events(seq, params).await
            }
            method::TEMPORAL_CONTRIBUTE_CAUSALITY => {
                self.host_temporal_contribute_causality(seq, params).await
            }
            method::TEMPORAL_RECORDER => self.host_temporal_recorder(seq, params).await,
            method::CHANGE_PLAN_READ => self.host_change_plan_read(seq, params).await,
            method::CHANGE_PLAN_CONTRIBUTE => self.host_change_plan_contribute(seq, params).await,
            method::RECOVERY_DISCOVER => self.host_recovery_discover(seq, params).await,
            method::RECOVERY_PREPARE => {
                self.host_recovery_scoped(
                    seq,
                    params,
                    method::RECOVERY_PREPARE,
                    ono_kuang_protocol::Capability::RecoveryPrepare,
                )
                .await
            }
            method::RECOVERY_VALIDATE => {
                self.host_recovery_scoped(
                    seq,
                    params,
                    method::RECOVERY_VALIDATE,
                    ono_kuang_protocol::Capability::RecoveryDiscover,
                )
                .await
            }
            method::RECOVERY_RESTORE => {
                self.host_recovery_scoped(
                    seq,
                    params,
                    method::RECOVERY_RESTORE,
                    ono_kuang_protocol::Capability::RecoveryRestore,
                )
                .await
            }
            method::RECOVERY_CLEANUP => {
                self.host_recovery_scoped(
                    seq,
                    params,
                    method::RECOVERY_CLEANUP,
                    ono_kuang_protocol::Capability::RecoveryCleanup,
                )
                .await
            }
            method::RECOVERY_ESTIMATE_COST => self.host_recovery_estimate_cost(seq, params).await,
            method::RECOVERY_QUIESCE => {
                self.host_recovery_quiesce(seq, params, method::RECOVERY_QUIESCE)
                    .await
            }
            method::RECOVERY_RESUME => {
                self.host_recovery_quiesce(seq, params, method::RECOVERY_RESUME)
                    .await
            }
            method::VERIFICATION_OBSERVE => self.host_verification_observe(seq, params).await,
            unknown => Err(protocol_violation(format!(
                "a call to `{unknown}`, which the negotiated host API does not carry"
            ))),
        }
    }

    fn parse_params<T: serde::de::DeserializeOwned>(params: Json) -> Result<T, KuangError> {
        serde_json::from_value(params)
            .map_err(|error| protocol_violation(format!("malformed call parameters: {error}")))
    }

    /// Checks one capability use: evaluates policy against the values the operation will
    /// actually use, asks for consent where the package's permission layer decides the family
    /// just in time and nothing has decided it yet (ADR-0603), audits the outcome either way,
    /// and answers the structured denial the contracts name.
    async fn broker_check(
        &mut self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        used: &[ScopeUse],
        target: Option<Json>,
    ) -> Result<crate::policy::Grant, KuangError> {
        self.broker_check_auditing(capability, action, used, target, true)
            .await
    }

    /// [`Self::broker_check`], with the success record left to the caller when
    /// `audit_success` is false: a call that decides more after the policy — the address a
    /// connection goes to (ADR-1485) — records the outcome once, with what it decided.
    async fn broker_check_auditing(
        &mut self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        used: &[ScopeUse],
        target: Option<Json>,
        audit_success: bool,
    ) -> Result<crate::policy::Grant, KuangError> {
        let label = self.invocation_label();
        // A destructive capability is used only by a command that declared it: its declaration is
        // what its risk and its confirmation were decided on (ADR-1000, ADR-1001), so a
        // package-wide grant does not reach a command that never said it needs one, nor a target,
        // which is a read by construction (ADR-1022). Checked before the policy and before anyone
        // is asked, so nobody is asked about a call that is refused anyway.
        if capability.risk() == ono_kuang_protocol::Risk::Destructive
            && let Some(error) = self.undeclared_destructive_use(capability)
        {
            self.audit.record(
                &self.package_id,
                &label,
                capability.id(),
                None,
                Enforcement::Broker,
                action,
                target,
                self.now(),
                AuditResult::Denied,
                Some((&error).into()),
            );
            return Err(error);
        }
        // Nothing a person decided covers the use: no grant at all, or only a grant for another
        // scope — an earlier `always for this program` answered about a different program. A
        // system or operator deny is never re-asked.
        let evaluation = self.policy.evaluate(capability, used);
        let undecided = match &evaluation {
            Evaluation::Denied(DenialSource::Default) => true,
            // Outside the scope of a grant a just-in-time answer minted: another program is
            // another question. Outside a scope an operator wrote: a violation, as ADR-0264 says.
            Evaluation::ScopeViolation { grant, .. } => grant
                .permission
                .as_deref()
                .and_then(|permission| self.permissions.descriptor(permission))
                .is_some_and(|descriptor| descriptor.asks_at_use(capability)),
            _ => false,
        };
        let (evaluation, refusal) = if undecided {
            match self.ask_consent(capability, action, used, &label).await {
                Consent::NotAsked => (evaluation, None),
                Consent::Allowed(grant) => (Evaluation::Allowed(grant), None),
                Consent::Refused(error) => (evaluation, Some(error)),
            }
        } else {
            (evaluation, None)
        };
        match evaluation {
            Evaluation::Allowed(grant) => {
                if audit_success {
                    self.audit.record(
                        &self.package_id,
                        &label,
                        capability.id(),
                        grant.scope.clone().map(Json::Object),
                        Enforcement::Broker,
                        action,
                        target,
                        self.now(),
                        AuditResult::Success,
                        None,
                    );
                }
                Ok(grant)
            }
            refused => {
                let error = refusal.unwrap_or_else(|| denial_error(capability, &refused));
                self.audit.record(
                    &self.package_id,
                    &label,
                    capability.id(),
                    match &refused {
                        Evaluation::ScopeViolation { grant, .. } => {
                            grant.scope.clone().map(Json::Object)
                        }
                        _ => None,
                    },
                    Enforcement::Broker,
                    action,
                    target,
                    self.now(),
                    AuditResult::Denied,
                    Some((&error).into()),
                );
                Err(error)
            }
        }
    }

    /// The refusal of a host call needing the destructive `capability` that the invocations it
    /// may belong to did not all declare (ADR-1022), or `None` when they did.
    ///
    /// A host call names no invocation, so the call is attributed to every invocation open in the
    /// instance at that moment, and allowed only if each of them is a command that declared the
    /// capability. With none open, nothing declared it.
    fn undeclared_destructive_use(
        &self,
        capability: ono_kuang_protocol::Capability,
    ) -> Option<KuangError> {
        let declares = |label: &String| {
            label.strip_prefix("command:").is_some_and(|command| {
                self.commands.iter().any(|registered| {
                    registered.contribution.id == command
                        && registered
                            .contribution
                            .capabilities
                            .iter()
                            .any(|declared| declared == capability.id())
                })
            })
        };
        let undeclared: Vec<&String> = self
            .invocations
            .values()
            .filter(|label| !declares(label))
            .collect();
        if !self.invocations.is_empty() && undeclared.is_empty() {
            return None;
        }
        let by = match undeclared.as_slice() {
            [] => "no running invocation".to_owned(),
            labels => labels
                .iter()
                .map(|label| format!("`{label}`"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        Some(
            KuangError::new(
                KuangErrorCode::CapabilityDenied,
                format!(
                    "`{capability}` is destructive, and {by} did not declare it: a package-wide \
                     grant does not reach a command that never said it needs the capability"
                ),
            )
            .with_help(
                "a command that uses a destructive capability declares it, and with it `risk: \
                 destructive`, so it is confirmed before it runs (ADR-1000, ADR-1001, ADR-1022)",
            )
            .with_metadata("capability", Json::String(capability.id().to_owned()))
            .with_metadata("reason", Json::String("undeclared-by-command".to_owned())),
        )
    }

    /// Keeps the source the evaluator that started an invocation named for its questions, and
    /// forgets those of invocations that have ended (ADR-1023).
    fn remember_consent(
        &mut self,
        started: &Result<RunningInvocation, WireError>,
        consent: Option<Arc<dyn crate::consent::ConsentSource>>,
    ) {
        // An invocation waiting for a slot is open too (ADR-1027): its source is kept until it
        // runs and ends, or its wait does.
        let (invocations, waiting) = (&self.invocations, &self.waiting);
        self.invocation_consents.retain(|invocation, _| {
            invocations.contains_key(invocation)
                || waiting
                    .iter()
                    .any(|admission| admission.invocation == *invocation)
        });
        if started.is_ok()
            && let Some(consent) = consent
        {
            // `start_invocation` numbers the invocation it opened with the counter's new value.
            self.invocation_consents
                .insert(self.invocation_counter, consent);
        }
    }

    /// Whether a use of `capability` nothing covers is asked about at the host call: a
    /// just-in-time permission's family, or an install-phase runtime-derived one the broker
    /// actually checks at a call (ADR-1483 §3). A family no call checks is never asked about, so
    /// it is not let past the invocation gate undecided (re-review R-1).
    fn asked_at_call(&self, capability: ono_kuang_protocol::Capability) -> bool {
        self.permissions
            .at_use_permission(capability)
            .is_some_and(|descriptor| {
                descriptor.phase == ono_kuang_protocol::PermissionPhase::Jit
                    || DECIDED_AT_CALL.contains(&capability)
            })
    }

    /// Who answers a just-in-time question now (ADR-1023).
    ///
    /// A host call names no invocation, so it is the open invocation's own source only while
    /// exactly one is open — the rule the audit label follows. Otherwise, and for an invocation
    /// started without one, the source the instance was loaded with answers.
    fn consent_source(&self) -> Arc<dyn crate::consent::ConsentSource> {
        let mut open = self.invocations.keys();
        match (open.next(), open.next()) {
            (Some(invocation), None) => self
                .invocation_consents
                .get(invocation)
                .map_or_else(|| Arc::clone(&self.consent), Arc::clone),
            _ => Arc::clone(&self.consent),
        }
    }

    /// Asks the consent source about one use the policy does not cover, when the package's
    /// permission layer says the family is decided just in time (K11P §14, ADR-0603).
    ///
    /// Only a `Denied(Default)` reaches here — a system or operator deny is never re-asked. The
    /// request carries the concrete values the call will use, and an answer that lasts longer
    /// than once becomes a grant scoped to exactly those values, never wider (K11P §14.3).
    async fn ask_consent(
        &mut self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        used: &[ScopeUse],
        label: &str,
    ) -> Consent {
        let Some(permission) = self.permissions.at_use_permission(capability).cloned() else {
            return Consent::NotAsked;
        };
        let mut scope: JsonMap<String, Json> = JsonMap::new();
        let mut uses = Vec::new();
        for use_ in used {
            let (key, value) = (use_.key(), use_.display());
            // The person is shown the value; the grant stores the entry that covers that value
            // and nothing else. A name that cannot be written so is not asked about at all: an
            // answer to it could only be stored as a pattern (issue #323, ADR-1411).
            let Some(exact) = use_.exact_entry() else {
                return Consent::Refused(crate::consent::unaskable(
                    &self.package_id,
                    capability,
                    &permission,
                    key,
                    &value,
                ));
            };
            let entry = scope
                .entry(key.to_owned())
                .or_insert_with(|| Json::Array(Vec::new()));
            if let Json::Array(items) = entry {
                items.push(Json::String(exact));
            }
            uses.push((key.to_owned(), value));
        }
        // A runtime-derived permission is decided for exact values only: a call that names no
        // value for a key the answer would have to hold to is refused, never answered for the
        // whole family (ADR-1483 §3, K11308).
        if permission.derives_at_use(capability) {
            let gaps = capability.concrete_scope_gaps(Some(&scope));
            if !gaps.is_empty() {
                return Consent::Refused(crate::consent::scope_unavailable(
                    &self.package_id,
                    capability,
                    &permission,
                    &gaps,
                ));
            }
        }
        let scope = (!scope.is_empty()).then_some(scope);
        self.consents += 1;
        let correlation = format!("{}:consent:{}", self.package_id, self.consents);
        let request = crate::consent::ConsentRequest {
            package: self.package_id.clone(),
            capability,
            permission: permission.clone(),
            action: action.to_owned(),
            invocation: label.to_owned(),
            uses,
            arguments: std::mem::take(&mut self.exec_arguments),
            scope: scope.clone(),
        };
        let permission_target = |duration: Option<&str>| {
            let mut target = JsonMap::new();
            target.insert("permission".to_owned(), Json::String(permission.id.clone()));
            if let Some(duration) = duration {
                target.insert("duration".to_owned(), Json::String(duration.to_owned()));
            }
            Some(Json::Object(target))
        };
        self.audit.record_correlated(
            &self.package_id,
            label,
            capability.id(),
            scope.clone().map(Json::Object),
            Enforcement::Broker,
            "permission.ask",
            permission_target(None),
            self.now(),
            AuditResult::Success,
            None,
            Some(correlation.clone()),
        );
        // Off the runtime's worker threads: a source may wait for a person, and the plugin is
        // waiting for this reply anyway.
        let source = self.consent_source();
        let asked = request.clone();
        let answer = tokio::task::spawn_blocking(move || source.consent(&asked))
            .await
            .unwrap_or_else(|_| {
                crate::consent::ConsentAnswer::required(
                    &request,
                    "the consent source failed; grant the capability deliberately",
                )
            });
        match answer {
            crate::consent::ConsentAnswer::Allow {
                duration,
                scope: answered,
            } => {
                let scope = narrowed(request.scope.clone(), answered);
                let grant = crate::policy::Grant {
                    capability,
                    scope: scope.clone(),
                    expires_at: None,
                    permission: Some(permission.id.clone()),
                };
                if duration != crate::consent::ConsentDuration::Once {
                    let policy = std::mem::take(&mut self.policy);
                    self.policy = policy.grant_for(
                        capability,
                        scope.clone(),
                        None,
                        Some(permission.id.clone()),
                    );
                }
                self.audit.record_correlated(
                    &self.package_id,
                    label,
                    capability.id(),
                    scope.map(Json::Object),
                    Enforcement::Broker,
                    "permission.allow",
                    permission_target(Some(duration.word())),
                    self.now(),
                    AuditResult::Success,
                    None,
                    Some(correlation),
                );
                Consent::Allowed(grant)
            }
            crate::consent::ConsentAnswer::Deny(error) => {
                self.audit.record_correlated(
                    &self.package_id,
                    label,
                    capability.id(),
                    scope.map(Json::Object),
                    Enforcement::Broker,
                    "permission.deny",
                    permission_target(None),
                    self.now(),
                    AuditResult::Denied,
                    Some((&error).into()),
                    Some(correlation),
                );
                Consent::Refused(error)
            }
        }
    }

    async fn host_emit(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let mut emit: EmitParams = Self::parse_params(params)?;
        // A connection is written the way a stream is emitted into: the values are bytes, and
        // they go to the socket the host holds (spec §31.21).
        if let Some(writer) = self
            .inbound
            .get(&emit.handle)
            .and_then(|stream| stream.writer.clone())
        {
            for value in &emit.values {
                let bytes = match ono_value::from_json(value, &self.schemas) {
                    Ok(Value::Bytes(bytes)) => bytes.to_vec(),
                    Ok(Value::String(text)) => text.as_bytes().to_vec(),
                    _ => {
                        return Err(protocol_violation(
                            "a connection carries bytes, and the emission was neither bytes nor text",
                        ));
                    }
                };
                if writer.send(bytes).await.is_err() {
                    self.reply_err(
                        seq,
                        WireError::from_core(
                            ono_core::ErrorCode::ProviderUnavailable,
                            "the connection is closed",
                        ),
                    )
                    .await;
                    return Ok(());
                }
            }
            self.reply_ok(
                seq,
                serde_json::to_value(EmitResult { credit: u32::MAX }).unwrap_or(Json::Null),
            )
            .await;
            return Ok(());
        }
        let Some(stream) = self.streams.get(&emit.handle) else {
            return Err(protocol_violation(format!(
                "an emission into handle {} which is not the plugin's to write",
                emit.handle
            )));
        };
        let (credit, cancelled) = (stream.credit, stream.cancelled);
        let count = u32::try_from(emit.values.len())
            .map_err(|_| protocol_violation("an emission too large to count"))?;
        if count > credit {
            // §31.15: "When a plugin cannot keep up, policy can choose", and the choice is the
            // one negotiated at load. Only `block-upstream` makes an overrun a protocol
            // violation: under it the producer was told to wait and did not.
            let window = credit as usize;
            match self.contract.overflow {
                OverflowPolicy::BlockUpstream => {
                    return Err(protocol_violation(format!(
                        "an emission of {count} values against a credit of {credit}"
                    )));
                }
                OverflowPolicy::FailStream => {
                    let error: WireError = KuangError::new(
                        KuangErrorCode::RuntimeBackpressureFailure,
                        format!(
                            "the stream emitted {count} values against a credit of {credit}, and                              its overflow policy is `fail-stream`"
                        ),
                    )
                    .with_help("spec §31.15: `fail-stream` ends the stream rather than lose data")
                    .into();
                    if let Some(stream) = self.streams.remove(&emit.handle) {
                        let _ = stream.tx.send(StreamEvent::Failed(error.clone()));
                    }
                    // The producer is told too: it asked to emit and the emission did not
                    // happen, which is exactly what an error reply says.
                    self.reply_err(seq, error).await;
                    return Ok(());
                }
                // Explicit only, never inferred: `negotiate` refuses it as a manifest
                // preference, so it is here because host policy said so.
                OverflowPolicy::DropNewest => emit.values.truncate(window),
                OverflowPolicy::DropOldest => {
                    let excess = emit.values.len() - window;
                    emit.values.drain(..excess);
                }
                OverflowPolicy::Coalesce => {
                    emit.values = coalesce_by_identity(std::mem::take(&mut emit.values));
                    if emit.values.len() > window {
                        let excess = emit.values.len() - window;
                        emit.values.drain(..excess);
                    }
                }
            }
            let dropped = count - u32::try_from(emit.values.len()).unwrap_or(credit);
            self.record_overflow(dropped);
        }
        let kept = u32::try_from(emit.values.len()).unwrap_or(credit);
        if let Some(stream) = self.streams.get_mut(&emit.handle) {
            stream.credit = stream.credit.saturating_sub(kept);
        }
        if cancelled {
            // Emissions legitimately in flight after a cancel are dropped, not punished.
            self.reply_ok(
                seq,
                serde_json::to_value(EmitResult { credit: 0 }).unwrap_or(Json::Null),
            )
            .await;
            return Ok(());
        }
        let mut failure: Option<WireError> = None;
        for mut value_json in emit.values {
            restamp_provenance(&mut value_json, &self.package_id);
            let decoded = from_json(&value_json, &self.schemas);
            let stream = match self.streams.get_mut(&emit.handle) {
                Some(stream) => stream,
                None => break,
            };
            match decoded {
                Ok(value) => {
                    if let Some(violation) = schema_violation(&stream.expected, &value) {
                        failure = Some(violation);
                        break;
                    }
                    let _ = stream.tx.send(StreamEvent::Value(value));
                }
                Err(error) => {
                    failure = Some(
                        KuangError::new(
                            KuangErrorCode::RuntimeSchemaViolation,
                            format!("an emitted value could not be decoded: {error}"),
                        )
                        .into(),
                    );
                    break;
                }
            }
        }
        if let Some(violation) = failure {
            // Invalid output closes the stream with the violation; the instance keeps running
            // (spec §31.34's schema-violation class degrades the stream, not the shell).
            if let Some(stream) = self.streams.remove(&emit.handle) {
                let _ = stream.tx.send(StreamEvent::Failed(violation.clone()));
            }
            self.reply_err(seq, violation).await;
            return Ok(());
        }
        let credit = self
            .streams
            .get(&emit.handle)
            .map_or(0, |stream| stream.credit);
        self.reply_ok(
            seq,
            serde_json::to_value(EmitResult { credit }).unwrap_or(Json::Null),
        )
        .await;
        Ok(())
    }

    /// Records that an overrun cost the stream values, in the package's own structured log.
    ///
    /// §31.33's example is exactly this line — `warn event coalescing dropped=421
    /// policy=coalesce` — and §2.17's rule applies: data the shell decided to lose is a fact the
    /// operator has to be able to find, not an absence.
    fn record_overflow(&mut self, dropped: u32) {
        let policy = serde_json::to_value(self.contract.overflow)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        let mut fields = JsonMap::new();
        fields.insert("dropped".to_owned(), Json::from(dropped));
        fields.insert("policy".to_owned(), Json::String(policy));
        lock(&self.shared).logs.push(AuditLogParams {
            level: "warn".to_owned(),
            message: "stream overflow".to_owned(),
            fields,
        });
    }

    async fn host_close(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let close: CloseParams = Self::parse_params(params)?;
        let Some(stream) = self.streams.remove(&close.handle) else {
            return Err(protocol_violation(format!(
                "a close of handle {} which is not the plugin's",
                close.handle
            )));
        };
        match close.error {
            Some(error) => {
                let _ = stream.tx.send(StreamEvent::Failed(error));
            }
            // A clean close is the package's word that the values are done, not that the
            // invocation succeeded: the consumer's end of the stream waits for the answer
            // (ADR-0992).
            None => {
                self.closed_outputs
                    .insert(close.handle, (stream.tx, stream.cancel_requested));
            }
        }
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// `capabilities.check`: would a call under this capability, in this scope, proceed?
    ///
    /// Asking never prompts (`protocol.v1.yaml`). A check that names a scope is evaluated against
    /// the grant's scope exactly as the call would be — the concrete values are matched by the
    /// family's own scope kinds — so a package that fronts an external system over its own
    /// protocol can ask "may I change *this* instance, *this* resource class, with *this*
    /// action" before it composes a write the broker will never see the inside of (ADR-0594).
    /// A denied scoped check is audited, because a package probing for authority it does not
    /// hold is exactly what the trail is for; an unscoped check is a question about a family and
    /// is not.
    async fn host_check(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let check: CheckParams = Self::parse_params(params)?;
        let answer = match ono_kuang_protocol::Capability::from_id(&check.capability) {
            None => CheckAnswer::Unknown,
            Some(capability) => {
                let used = scope_uses_of(capability, check.scope.as_ref());
                let evaluation = self.policy.evaluate(capability, &used);
                if matches!(evaluation, Evaluation::Allowed(_)) {
                    CheckAnswer::Granted
                } else if matches!(evaluation, Evaluation::Denied(DenialSource::Default))
                    && self.asked_at_call(capability)
                {
                    // Nothing has decided it and the package's permission layer decides this
                    // family at use: a call would ask (ADR-0603 §4, ADR-1483). Not a grant.
                    CheckAnswer::Ask
                } else {
                    if check.scope.is_some() {
                        let error = denial_error(capability, &evaluation);
                        let label = self.invocation_label();
                        self.audit.record(
                            &self.package_id,
                            &label,
                            capability.id(),
                            check.scope.clone().map(Json::Object),
                            Enforcement::Broker,
                            "capabilities.check",
                            None,
                            self.now(),
                            AuditResult::Denied,
                            Some((&error).into()),
                        );
                    }
                    CheckAnswer::Denied
                }
            }
        };
        self.reply_ok(seq, serde_json::to_value(answer).unwrap_or(Json::Null))
            .await;
        Ok(())
    }

    async fn host_request_once(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let request: RequestOnceParams = Self::parse_params(params)?;
        let label = self.invocation_label();
        let Some(capability) = ono_kuang_protocol::Capability::from_id(&request.capability) else {
            self.reply_err(
                seq,
                KuangError::new(
                    KuangErrorCode::CapabilityDenied,
                    format!("`{}` is not a capability", request.capability),
                )
                .into(),
            )
            .await;
            return Ok(());
        };
        let declared = request.action_context.trim();
        let denied = |message: String| {
            KuangError::new(KuangErrorCode::CapabilityDenied, message).with_help(
                "a runtime request answers an explicit user action, and never re-prompts (spec §31.17)",
            )
        };
        if declared.is_empty() {
            // A request with no user action behind it is denied without prompting.
            let error = denied(format!(
                "runtime request for `{capability}` names no user action"
            ));
            self.audit.record(
                &self.package_id,
                &label,
                capability.id(),
                request.scope.clone().map(Json::Object),
                Enforcement::Broker,
                "capabilities.request",
                None,
                self.now(),
                AuditResult::Denied,
                Some((&error).into()),
            );
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let evaluation = self.policy.evaluate(capability, &[]);
        match evaluation {
            Evaluation::Allowed(_) => {
                let expires_at = lease_expiry(&self.now());
                let lease = Lease {
                    capability: capability.id().to_owned(),
                    selector: "*".to_owned(),
                    actions: None,
                    expires_at,
                    max_uses: Some(1),
                    condition: None,
                };
                self.audit.record(
                    &self.package_id,
                    &label,
                    capability.id(),
                    request.scope.clone().map(Json::Object),
                    Enforcement::Broker,
                    "capabilities.request",
                    None,
                    self.now(),
                    AuditResult::Success,
                    None,
                );
                self.reply_ok(seq, serde_json::to_value(lease).unwrap_or(Json::Null))
                    .await;
            }
            refused => {
                let error = denial_error(capability, &refused);
                self.audit.record(
                    &self.package_id,
                    &label,
                    capability.id(),
                    request.scope.clone().map(Json::Object),
                    Enforcement::Broker,
                    "capabilities.request",
                    None,
                    self.now(),
                    AuditResult::Denied,
                    Some((&error).into()),
                );
                self.reply_err(seq, error.into()).await;
            }
        }
        Ok(())
    }

    async fn host_audit_log(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let size = serde_json::to_vec(&params).map_or(usize::MAX, |bytes| bytes.len());
        if let Some(refusal) = package_record_refusal(method::AUDIT_LOG, self.package_logs, size) {
            self.reply_err(seq, refusal).await;
            return Ok(());
        }
        let record: AuditLogParams = Self::parse_params(params)?;
        self.package_logs += 1;
        lock(&self.shared).logs.push(record);
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// `audit.event`: a package adds to the audit trail (spec §31.37, ADR-0589).
    ///
    /// **The record goes into the same trail the broker's own records go into**, because a trail
    /// with a second, unreadable half is not a trail. It used to be pushed onto a vector nothing
    /// read, so a package could call this all day and no operator and no test could see it —
    /// which made the call something a package could be *told* to make and never held to.
    ///
    /// Everything that could be a claim is the host's. Attribution is `self.package_id`, the
    /// timestamp is the host clock (a package cannot backdate its own trail), and the invocation
    /// label is the one the supervisor is tracking. What the package said travels whole, as the
    /// record's `target`, so nothing it wrote is lost and nothing it wrote is believed to be
    /// something else. `action` is taken from the event's own `action` field when it names one,
    /// because that is what makes a trail readable, and it is prefixed so no package-supplied
    /// word can be mistaken for one of the broker's.
    ///
    /// `Enforcement::Advisory`, and the contract's word for it is exact: "recorded, audited and
    /// shown — and labelled advisory on every surface that shows it". No capability gates this
    /// call and no policy decision was taken, so `Broker` would assert a check that never
    /// happened.
    async fn host_audit_event(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let event = params.get("event").cloned().unwrap_or(Json::Null);
        let size = serde_json::to_vec(&event).map_or(usize::MAX, |bytes| bytes.len());
        if let Some(refusal) =
            package_record_refusal(method::AUDIT_EVENT, self.package_events, size)
        {
            self.reply_err(seq, refusal).await;
            return Ok(());
        }
        self.package_events += 1;
        let action = event
            .get("action")
            .and_then(Json::as_str)
            .filter(|action| !action.is_empty())
            .map_or_else(
                || method::AUDIT_EVENT.to_owned(),
                |action| format!("{}:{action}", method::AUDIT_EVENT),
            );
        let label = self.invocation_label();
        let at = self.now();
        self.audit.record_package_event(
            &self.package_id,
            &label,
            method::AUDIT_EVENT,
            Enforcement::Advisory,
            &action,
            event,
            at,
        );
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    async fn host_state_get(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let get: StateKeyParams = Self::parse_params(params)?;
        if let Err(error) = self.state_class_check(&get.class, "state.get").await {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let value = self.state.get(&get.class, &get.key).cloned();
        self.reply_ok(
            seq,
            serde_json::to_value(StateGetResult { value }).unwrap_or(Json::Null),
        )
        .await;
        Ok(())
    }

    async fn host_state_set(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let set: StateSetParams = Self::parse_params(params)?;
        if let Err(error) = self.state_class_check(&set.class, "state.set").await {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        match self.state.set(&set.class, &set.key, set.value) {
            Ok(()) => self.reply_ok(seq, Json::Null).await,
            Err(error) => self.reply_err(seq, error.into()).await,
        }
        Ok(())
    }

    async fn host_state_delete(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let delete: StateKeyParams = Self::parse_params(params)?;
        if let Err(error) = self.state_class_check(&delete.class, "state.delete").await {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let removed = self.state.delete(&delete.class, &delete.key);
        self.reply_ok(seq, Json::Bool(removed)).await;
        Ok(())
    }

    /// `persistent` state costs `state.persist`; the other classes are free (spec §31.31).
    async fn state_class_check(&mut self, class: &str, action: &str) -> Result<(), KuangError> {
        if class == "persistent" {
            self.broker_check(
                ono_kuang_protocol::Capability::StatePersist,
                action,
                &[],
                None,
            )
            .await?;
        }
        Ok(())
    }

    async fn host_clock_now(&mut self, seq: u64) -> Result<(), KuangError> {
        match self
            .broker_check(
                ono_kuang_protocol::Capability::ClockRead,
                "clock.now",
                &[],
                None,
            )
            .await
        {
            Ok(_) => {
                let now = self.now();
                self.reply_ok(seq, json!({"now": {"$timestamp": now}}))
                    .await;
            }
            Err(error) => self.reply_err(seq, error.into()).await,
        }
        Ok(())
    }

    /// Opens a stream the plugin pulls with `streams.next`, holding `values` already produced.
    fn open_inbound(&mut self, values: Vec<Json>) -> u64 {
        let handle = self.next_handle;
        self.next_handle += 1;
        self.inbound.insert(
            handle,
            Inbound {
                values: values.into(),
                live: None,
                writer: None,
                accepted: None,
                complete: true,
                error: None,
            },
        );
        handle
    }

    /// Opens a stream over a live source the host service produced.
    fn open_live(&mut self, live: crate::host::LiveStream) -> u64 {
        let handle = self.next_handle;
        self.next_handle += 1;
        self.inbound.insert(
            handle,
            Inbound {
                values: std::collections::VecDeque::new(),
                live: Some(live),
                writer: None,
                accepted: None,
                complete: false,
                error: None,
            },
        );
        handle
    }

    /// Opens a brokered connection as a stream the plugin reads and writes.
    fn open_connection(&mut self, connection: crate::host::Connection) -> u64 {
        let handle = self.next_handle;
        self.next_handle += 1;
        self.inbound.insert(
            handle,
            Inbound {
                values: std::collections::VecDeque::new(),
                live: Some(connection.incoming),
                writer: Some(connection.outgoing),
                accepted: None,
                complete: false,
                error: None,
            },
        );
        handle
    }

    /// `streams.next`: at most `max` values of a host stream — the credit of spec §31.15,
    /// pulled rather than pushed, so the plugin decides how much it is ready for.
    async fn host_streams_next(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let next: NextParams = Self::parse_params(params)?;
        let deadline = next_deadline(
            next.deadline.as_ref(),
            Duration::from_millis(self.contract.limits.call_deadline_ms),
        );
        let Some(mut stream) = self.inbound.remove(&next.handle) else {
            return Err(protocol_violation(format!(
                "`streams.next` on handle {}, which the host never opened",
                next.handle
            )));
        };
        let max = usize::try_from(next.max).unwrap_or(usize::MAX);
        // A listener's values are connections, and each becomes a handle of its own in the
        // table this call is reading from — so the listener is taken out, filled, and put back.
        if let Some(accepted) = stream.accepted.as_mut() {
            while stream.values.len() < max {
                let next_peer = if stream.values.is_empty() {
                    match tokio::time::timeout(deadline, accepted.recv()).await {
                        Ok(peer) => peer,
                        Err(_) => break,
                    }
                } else {
                    match accepted.try_recv() {
                        Ok(peer) => Some(peer),
                        Err(_) => break,
                    }
                };
                match next_peer {
                    Some((peer, connection)) => {
                        let handle = self.open_connection(connection);
                        stream
                            .values
                            .push_back(json!({"connection": handle, "peer": peer}));
                    }
                    None => {
                        stream.complete = true;
                        stream.accepted = None;
                        break;
                    }
                }
            }
        } else {
            stream.fill(max, deadline).await;
        }
        self.inbound.insert(next.handle, stream);
        let Some(stream) = self.inbound.get_mut(&next.handle) else {
            return Ok(());
        };
        // One answer is one frame, so the batch is bounded in bytes as well as in count: values
        // are taken while their encoding stays within half the negotiated frame, leaving room for
        // the envelope, and always at least one; the rest wait for the next call (#328,
        // ADR-1436). A line of output escaped into JSON can be six times its bytes.
        let budget = usize::try_from(self.frame_limits.max_frame / 2).unwrap_or(usize::MAX);
        let mut values = Vec::with_capacity(max.min(stream.values.len()));
        let mut bytes = 0usize;
        while values.len() < max {
            let Some(front) = stream.values.front() else {
                break;
            };
            let size = serde_json::to_vec(front).map_or(usize::MAX, |encoded| encoded.len());
            if !values.is_empty() && bytes.saturating_add(size) > budget {
                break;
            }
            bytes = bytes.saturating_add(size);
            if let Some(value) = stream.values.pop_front() {
                values.push(value);
            }
        }
        let complete = stream.complete && stream.values.is_empty();
        let error = if complete { stream.error.take() } else { None };
        if complete {
            self.inbound.remove(&next.handle);
        }
        let answer = NextResult {
            values,
            complete,
            error,
        };
        self.reply_ok(seq, serde_json::to_value(answer).unwrap_or(Json::Null))
            .await;
        Ok(())
    }

    /// `streams.cancel`: a stream in either direction is over, and the host stops feeding or
    /// accepting it.
    async fn host_streams_cancel(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let cancel: StreamHandleParams = Self::parse_params(params)?;
        if self.inbound.remove(&cancel.handle).is_none() {
            match self.streams.get_mut(&cancel.handle) {
                Some(stream) => stream.cancelled = true,
                None => {
                    return Err(protocol_violation(format!(
                        "`streams.cancel` on handle {}, which is not open",
                        cancel.handle
                    )));
                }
            }
        }
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// `context.get`: the context stack the shell published, and nothing beyond it.
    async fn host_context_get(&mut self, seq: u64) -> Result<(), KuangError> {
        match self
            .broker_check(
                ono_kuang_protocol::Capability::ContextRead,
                "context.get",
                &[],
                None,
            )
            .await
        {
            Ok(_) => {
                let context = self.context.context();
                self.reply_ok(seq, context).await;
            }
            Err(error) => self.reply_err(seq, error.into()).await,
        }
        Ok(())
    }

    /// `schemas.get`: one registered schema — core, this package's, or a provider's — as a
    /// record of its fields, identity and default view (spec §31.64).
    async fn host_schemas_get(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let get: SchemaGetParams = Self::parse_params(params)?;
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::SchemaRead,
                "schemas.get",
                &[],
                Some(Json::String(get.id.clone())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let found = get
            .id
            .parse::<ono_value::SchemaId>()
            .ok()
            .and_then(|id| self.schemas.get(&id));
        match found {
            Some(schema) => {
                let record = schema_record(&schema, &self.package_id);
                self.reply_ok(seq, record).await;
            }
            None => {
                self.reply_err(
                    seq,
                    WireError::from_core(
                        ono_core::ErrorCode::ResolveTargetNotFound,
                        format!("no schema `{}` is registered", get.id),
                    ),
                )
                .await;
            }
        }
        Ok(())
    }

    /// `schemas.list`: every registered schema under a prefix, as a stream the plugin pulls.
    async fn host_schemas_list(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let list: SchemaListParams = Self::parse_params(params)?;
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::SchemaRead,
                "schemas.list",
                &[],
                list.prefix.clone().map(Json::String),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let mut ids: Vec<String> = self
            .schemas
            .ids()
            .map(ToString::to_string)
            .filter(|id| {
                list.prefix
                    .as_ref()
                    .is_none_or(|prefix| id.starts_with(prefix))
            })
            .collect();
        ids.sort();
        let package_id = self.package_id.clone();
        let records: Vec<Json> = ids
            .iter()
            .filter_map(|id| id.parse::<ono_value::SchemaId>().ok())
            .filter_map(|id| self.schemas.get(&id))
            .map(|schema| schema_record(&schema, &package_id))
            .collect();
        let handle = self.open_inbound(records);
        self.reply_ok(seq, json!({"handle": handle})).await;
        Ok(())
    }

    /// Records a host service's failure after the check passed: the broker said yes and the
    /// operation did not happen, which the trail has to say too (spec §31.37).
    fn audit_failed(
        &mut self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        target: Option<Json>,
        error: &WireError,
    ) {
        let label = self.invocation_label();
        self.audit.record(
            &self.package_id,
            &label,
            capability.id(),
            None,
            Enforcement::Broker,
            action,
            target,
            self.now(),
            AuditResult::Failed,
            Some(error.clone()),
        );
    }

    /// Answers a host service's result: the value on success, the failure audited and answered.
    async fn reply_service(
        &mut self,
        seq: u64,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        target: Option<Json>,
        outcome: Result<Json, crate::host::HostError>,
    ) {
        match outcome {
            Ok(value) => self.reply_ok(seq, value).await,
            Err(error) => {
                let error: WireError = error.into();
                self.audit_failed(capability, action, target, &error);
                self.reply_err(seq, error).await;
            }
        }
    }

    /// `objects.get`: one object by identity, through the host's providers.
    async fn host_objects_get(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let id = params.get("id").cloned().unwrap_or(Json::Null);
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ObjectRead,
                "objects.get",
                &[],
                Some(id.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.object_get(id.clone()).await;
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::ObjectRead,
            "objects.get",
            Some(id),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `objects.query`, `objects.snapshot`, `objects.subscribe`, `objects.watch`: a stream the
    /// plugin pulls, over what the host's providers produce.
    async fn host_objects_stream(
        &mut self,
        seq: u64,
        params: Json,
        action: &'static str,
    ) -> Result<(), KuangError> {
        let query = params.get("query").cloned().unwrap_or(Json::Null);
        let target = query
            .get("target")
            .and_then(Json::as_str)
            .map(str::to_owned);
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ObjectRead,
                action,
                &[],
                target.map(Json::String),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let audited_target = query
            .get("target")
            .and_then(Json::as_str)
            .map(|target| Json::String(target.to_owned()));
        let opened = match action {
            "objects.snapshot" => host.object_snapshot(query).await,
            "objects.subscribe" => {
                let overflow = params
                    .get("overflow")
                    .and_then(Json::as_str)
                    .map(str::to_owned);
                host.object_subscribe(query, overflow).await
            }
            "objects.watch" => {
                let policy = params.get("policy").cloned().unwrap_or(Json::Null);
                host.object_watch(query, policy).await
            }
            _ => host.object_query(query).await,
        };
        let outcome = opened.map(|live| {
            let handle = self.open_live(live);
            json!({"handle": handle})
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::ObjectRead,
            action,
            audited_target,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `objects.resolve`: the references a selector matches. A selector needs a target to be
    /// resolved against; one that names an identity carries its schema and needs none.
    async fn host_objects_resolve(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let selector = params.get("selector").cloned().unwrap_or(Json::Null);
        let target = params
            .get("target")
            .and_then(Json::as_str)
            .map(str::to_owned)
            .or_else(|| {
                selector
                    .get("identity")
                    .and_then(|identity| identity.get("schema"))
                    .and_then(Json::as_str)
                    .and_then(|schema| schema.strip_prefix("ono."))
                    .and_then(|rest| rest.split('/').next())
                    .map(str::to_owned)
            });
        let Some(target) = target else {
            self.reply_err(
                seq,
                WireError::from_core(
                    ono_core::ErrorCode::TypeMismatch,
                    "`objects.resolve` needs a `target`, or a selector that names an identity",
                ),
            )
            .await;
            return Ok(());
        };
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ObjectRead,
                "objects.resolve",
                &[],
                Some(Json::String(target.clone())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host
            .object_resolve(target.clone(), selector)
            .await
            .map(Json::Array);
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::ObjectRead,
            "objects.resolve",
            Some(Json::String(target)),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.context`: whether the session is historical, and at which instant (§30.7, §4).
    async fn host_temporal_context(&mut self, seq: u64) -> Result<(), KuangError> {
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalReadCurrent,
                "temporal.context",
                &[],
                None,
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.temporal_context().await;
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalReadCurrent,
            "temporal.context",
            None,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.query`: recorded events within the granted window (§30.7, §11).
    ///
    /// §30.7: "A plugin with current object read permission does not automatically receive
    /// historical access." This is the call that makes that true — a separate capability, a
    /// separate broker check, and a `window` scope the range is measured against.
    async fn host_temporal_query(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let query = params.get("query").cloned().unwrap_or(Json::Null);
        // The `window` scope of `temporal.read.history` bounds how far back the package may
        // read. The value checked is the range the query actually asks for, so a package that
        // asks for more than it holds is refused rather than quietly narrowed (§31.16).
        let uses: Vec<ScopeUse> = window_of(&query)
            .into_iter()
            .map(|value| ScopeUse::Name {
                key: "window",
                value,
            })
            .collect();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalReadHistory,
                "temporal.query",
                &uses,
                Some(query.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.temporal_query(query.clone()).await.map(|live| {
            let handle = self.open_live(live);
            json!({"handle": handle})
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalReadHistory,
            "temporal.query",
            Some(query),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.evidence`: the evidence and coverage behind a claim (§7.3, §30.7).
    async fn host_temporal_evidence(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let ids = |name: &str| -> Vec<String> {
            params
                .get(name)
                .and_then(Json::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Json::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let evidence = ids("evidence");
        let events = ids("events");
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalReadEvidence,
                "temporal.evidence",
                &[],
                Some(Json::from(evidence.len() + events.len())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.temporal_evidence(evidence, events).await.map(|live| {
            let handle = self.open_live(live);
            json!({"handle": handle})
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalReadEvidence,
            "temporal.evidence",
            None,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.contribute.events`: events the host validates, attributes and stores (§37.3).
    async fn host_temporal_contribute_events(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        let events: Vec<Json> = params
            .get("events")
            .and_then(Json::as_array)
            .cloned()
            .unwrap_or_default();
        let source_id = params
            .get("source")
            .and_then(Json::as_str)
            .unwrap_or("events")
            .to_owned();
        // Every event's kind is a use the `kinds` scope bounds, exactly as a relation's id is
        // bounded by `relations` (ADR-0600 §2).
        let uses: Vec<ScopeUse> = events
            .iter()
            .filter_map(|event| event.get("kind").and_then(Json::as_str))
            .map(|kind| ScopeUse::Name {
                key: "kinds",
                value: kind.to_owned(),
            })
            .collect();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalContributeEvents,
                "temporal.contribute.events",
                &uses,
                Some(Json::from(events.len())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        // §37.3's own list — schema, source identity, timestamps, scope visibility, referenced
        // spatial identities, size and rate — applied before the host is asked to store
        // anything. The whole call is refused or none of it is: a partially accepted
        // contribution leaves the package unable to say which half landed.
        let now = self.instant();
        if let Err(refusal) = self.temporal.check_events(&events, &source_id, now) {
            self.audit_refusal(
                ono_kuang_protocol::Capability::TemporalContributeEvents,
                "temporal.contribute.events",
                Some(Json::from(events.len())),
                &refusal,
            );
            self.reply_err(seq, (&refusal).into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let count = events.len();
        let outcome = host
            .temporal_contribute_events(&self.package_id, &source_id, events)
            .await
            .map(Json::from);
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalContributeEvents,
            "temporal.contribute.events",
            Some(Json::from(count)),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.contribute.causality`: links from a rule the package declared (§37.4).
    ///
    /// The declared strength is lowered to §37.4's ceiling before the host sees it, so a link
    /// that reaches the ledger carries what the package is permitted to claim rather than what
    /// it claimed. Nothing here raises a strength; §7.2 has no operation that could.
    async fn host_temporal_contribute_causality(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        let links: Vec<Json> = params
            .get("links")
            .and_then(Json::as_array)
            .cloned()
            .unwrap_or_default();
        let domain = params
            .get("domain")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let uses: Vec<ScopeUse> = links
            .iter()
            .filter_map(|link| link.get("rule").and_then(Json::as_str))
            .map(|rule| ScopeUse::Name {
                key: "rules",
                value: rule.to_owned(),
            })
            .collect();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalContributeCausality,
                "temporal.contribute.causality",
                &uses,
                Some(Json::from(links.len())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let mut bounded = Vec::with_capacity(links.len());
        for mut link in links {
            match self.temporal.check_link(&link, &domain) {
                Ok((_, strength)) => {
                    if let Some(object) = link.as_object_mut() {
                        object.insert(
                            "strength".to_owned(),
                            Json::String(strength.as_str().to_owned()),
                        );
                    }
                    bounded.push(link);
                }
                Err(refusal) => {
                    self.audit_refusal(
                        ono_kuang_protocol::Capability::TemporalContributeCausality,
                        "temporal.contribute.causality",
                        None,
                        &refusal,
                    );
                    self.reply_err(seq, (&refusal).into()).await;
                    return Ok(());
                }
            }
        }
        let host = Arc::clone(&self.host);
        let count = bounded.len();
        let outcome = host
            .temporal_contribute_causality(&self.package_id, bounded)
            .await
            .map(Json::from);
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalContributeCausality,
            "temporal.contribute.causality",
            Some(Json::from(count)),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `temporal.recorder`: start, stop or report the persistent recorder (§10.3, §30.7).
    async fn host_temporal_recorder(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let action = params
            .get("action")
            .and_then(Json::as_str)
            .unwrap_or("status")
            .to_owned();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::TemporalRecorderManage,
                "temporal.recorder",
                &[],
                Some(Json::String(action.clone())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.temporal_recorder(action.clone()).await;
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::TemporalRecorderManage,
            "temporal.recorder",
            Some(Json::String(action)),
            outcome,
        )
        .await;
        Ok(())
    }

    // --- the change and recovery calls of v0.6 §48.3 ---------------------------------------------
    //
    // Eleven calls, eleven capabilities, and that is the whole of §48.4's mechanism: reading a
    // plan and executing an action are not two arguments to one call, so a grant for one cannot
    // be spent on the other. The broker checks each against the value the operation will use and
    // audits the outcome, exactly as it does for every other domain.

    /// `change.plan.read`: one plan, its actions and its computed impact (§48.3).
    async fn host_change_plan_read(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::PlanReadParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::ChangePlanRead;
        let target = Json::String(params.plan.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                method::CHANGE_PLAN_READ,
                &[ScopeUse::Name {
                    key: "plans",
                    value: params.plan.clone(),
                }],
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.change_plan_read(&params.plan).await;
        // The `schemas` scope, checked against the values the operation will actually use: the
        // schemas of the plan's frozen targets (`ono.change-plan/1.targets[].schema`, §4.3). The
        // host holds the plan and the package does not, so there is still something to refuse —
        // a plan reaching outside the grant is `capability.scope_violation` rather than a plan
        // handed over with its inconvenient targets quietly removed.
        if let Ok(plan) = &outcome {
            let uses: Vec<ScopeUse> = plan
                .get("targets")
                .and_then(Json::as_array)
                .map(|targets| {
                    targets
                        .iter()
                        .filter_map(|frozen| frozen.get("schema").and_then(Json::as_str))
                        .map(|schema| ScopeUse::Name {
                            key: "schemas",
                            value: schema.to_owned(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            if !uses.is_empty()
                && let Err(error) = self
                    .broker_check(
                        capability,
                        method::CHANGE_PLAN_READ,
                        &uses,
                        Some(target.clone()),
                    )
                    .await
            {
                self.reply_err(seq, error.into()).await;
                return Ok(());
            }
        }
        self.reply_service(
            seq,
            capability,
            method::CHANGE_PLAN_READ,
            Some(target),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `change.plan.contribute`: what one package adds to a plan (§48.2, §48.3, §19.2).
    ///
    /// Two validations happen here that nothing downstream can re-derive. Every effect is settled
    /// against Appendix A.1's domains and §8.1's confidences, so a contribution either enters the
    /// coverage matrix or is refused rather than printed. And every risk finding must name a rule
    /// this package declared and a class that rule said it may emit: §19.2 makes risk rule-based,
    /// and a finding from a rule nobody can look up is a class with no justification behind it.
    async fn host_change_plan_contribute(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::PlanContributeParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::ChangePlanContribute;
        let target = Json::String(params.plan.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                method::CHANGE_PLAN_CONTRIBUTE,
                &[],
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        if let Err(error) = self.check_contribution(&params) {
            self.audit_denied(capability, method::CHANGE_PLAN_CONTRIBUTE, &error);
            self.reply_err(seq, error).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let payload = serde_json::to_value(&params).unwrap_or(Json::Null);
        let outcome = host.change_plan_contribute(&self.package_id, payload).await;
        self.reply_service(
            seq,
            capability,
            method::CHANGE_PLAN_CONTRIBUTE,
            Some(target),
            outcome,
        )
        .await;
        Ok(())
    }

    /// The vocabulary and rule-registration checks a plan contribution must pass (§19.2, §8.1).
    fn check_contribution(
        &self,
        params: &ono_kuang_protocol::PlanContributeParams,
    ) -> Result<(), WireError> {
        for effect in &params.effects {
            crate::change::validate_effect_class(&self.package_id, effect)
                .map_err(|error| WireError::from(&error))?;
        }
        for finding in &params.risk_findings {
            let Some(rule) = self.change.risk_rule(&finding.rule) else {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::KuangCapabilityDenied,
                    format!(
                        "no rule `{}` is declared in this package's `risk_rules` contribution; \
                         v0.6 §19.2 makes risk rule-based, and a rule that is not registered is \
                         not inspectable",
                        finding.rule
                    ),
                ));
            };
            let Some(class) = ono_change_core::RiskClass::from_name(&finding.class) else {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::TypeMismatch,
                    format!(
                        "`{}` is not one of the five risk classes of v0.6 §19.2",
                        finding.class
                    ),
                ));
            };
            if ono_change_core::RiskDimension::from_name(&finding.dimension).is_none() {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::TypeMismatch,
                    format!(
                        "`{}` is not one of the ten risk dimensions of v0.6 §19.1",
                        finding.dimension
                    ),
                ));
            }
            // §19.1 gives a rule one dimension. A finding in another one is a rule reporting
            // about something it never said it looks at, and `explain` would name a rule whose
            // registered description does not describe the finding beside it.
            if finding.dimension != rule.dimension {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::KuangCapabilityDenied,
                    format!(
                        "rule `{}` emits into `{}` and found `{}`",
                        rule.rule_id, rule.dimension, finding.dimension
                    ),
                ));
            }
            // The declared ceiling, applied the only way §19.2 allows one to be applied: a
            // finding above what the rule said it emits is refused, and a finding below it is
            // taken and composed as a maximum like any other.
            let Some(ceiling) = ono_change_core::RiskClass::from_name(&rule.emits) else {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::TypeMismatch,
                    format!("rule `{}` declares an unreadable class", rule.rule_id),
                ));
            };
            if class.max_of(ceiling) != ceiling {
                return Err(WireError::from_core(
                    ono_core::ErrorCode::KuangCapabilityDenied,
                    format!(
                        "rule `{}` declared that it emits `{}` and found `{}`",
                        rule.rule_id, rule.emits, finding.class
                    ),
                ));
            }
        }
        Ok(())
    }

    /// `recovery.discover`: the candidates a provider found (§12.1, Appendix A.3).
    async fn host_recovery_discover(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::RecoveryDiscoverParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::RecoveryDiscover;
        let mut uses = vec![ScopeUse::Name {
            key: "domain_kinds",
            value: params.domain_kind.clone(),
        }];
        // A candidate about another domain kind is a use of that kind, whatever the call's own
        // header said: the scope is checked against the values the operation will actually use.
        for candidate in &params.candidates {
            uses.push(ScopeUse::Name {
                key: "domain_kinds",
                value: candidate.scope.domain_kind.clone(),
            });
        }
        let target = Json::String(params.domain_kind.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                method::RECOVERY_DISCOVER,
                &uses,
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        self.report_recovery(seq, capability, method::RECOVERY_DISCOVER, target, &params)
            .await
    }

    /// `recovery.prepare`, `recovery.validate`, `recovery.restore` and `recovery.cleanup`: the
    /// four calls that carry a `RecoveryScope`, each behind its own capability (§12.2).
    async fn host_recovery_scoped(
        &mut self,
        seq: u64,
        params: Json,
        call: &str,
        capability: ono_kuang_protocol::Capability,
    ) -> Result<(), KuangError> {
        let scope = params
            .get("scope")
            .cloned()
            .ok_or_else(|| protocol_violation(format!("`{call}` carries no `scope`")))?;
        let scope: ono_kuang_protocol::RecoveryScopeWire = serde_json::from_value(scope)
            .map_err(|error| protocol_violation(format!("malformed `scope`: {error}")))?;
        let uses = vec![
            ScopeUse::Name {
                key: "domain_kinds",
                value: scope.domain_kind.clone(),
            },
            ScopeUse::Name {
                key: "scopes",
                value: scope.domain.clone(),
            },
        ];
        let target = Json::String(scope.domain.clone());
        if let Err(error) = self
            .broker_check(capability, call, &uses, Some(target.clone()))
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        self.report_recovery(seq, capability, call, target, &params)
            .await
    }

    /// `recovery.estimate_cost`: what an asset costs now (§38).
    async fn host_recovery_estimate_cost(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::RecoveryEstimateCostParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::RecoveryEstimateCost;
        let target = Json::String(params.asset.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                method::RECOVERY_ESTIMATE_COST,
                &[ScopeUse::Name {
                    key: "domain_kinds",
                    value: params.domain_kind.clone(),
                }],
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        self.report_recovery(
            seq,
            capability,
            method::RECOVERY_ESTIMATE_COST,
            target,
            &params,
        )
        .await
    }

    /// `recovery.quiesce` and `recovery.resume`: two steps of §39.3's five, one capability.
    ///
    /// §18.4 requires the application to be resumed when creation fails, so resuming is behind
    /// the capability that paused rather than behind one of its own: a package able to pause an
    /// application must always be able to let it go again.
    async fn host_recovery_quiesce(
        &mut self,
        seq: u64,
        params: Json,
        call: &str,
    ) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::RecoveryQuiesceParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::RecoveryQuiesce;
        let target = Json::String(params.application.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                call,
                &[ScopeUse::Name {
                    key: "applications",
                    value: params.application.clone(),
                }],
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        self.report_recovery(seq, capability, call, target, &params)
            .await
    }

    /// Hands one recovery report to the host, naming the call it came from.
    async fn report_recovery<T: serde::Serialize>(
        &mut self,
        seq: u64,
        capability: ono_kuang_protocol::Capability,
        call: &str,
        target: Json,
        report: &T,
    ) -> Result<(), KuangError> {
        let host = Arc::clone(&self.host);
        let payload = serde_json::to_value(report).unwrap_or(Json::Null);
        let outcome = host.recovery_report(&self.package_id, call, payload).await;
        self.reply_service(seq, capability, call, Some(target), outcome)
            .await;
        Ok(())
    }

    /// `verification.observe`: the result of observing one contract (§23.3, §25.1).
    async fn host_verification_observe(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        let params: ono_kuang_protocol::VerificationObserveParams = Self::parse_params(params)?;
        let capability = ono_kuang_protocol::Capability::VerificationObserve;
        let target = Json::String(params.check.clone());
        if let Err(error) = self
            .broker_check(
                capability,
                method::VERIFICATION_OBSERVE,
                &[],
                Some(target.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        // §23.5 forbids treating an unanswerable check as success and §25.3 forbids a scopeless
        // claim that recovery worked, so both words are settled here rather than downstream.
        if ono_change_core::VerificationStatus::from_name(&params.status).is_none() {
            let error = WireError::from_core(
                ono_core::ErrorCode::TypeMismatch,
                format!(
                    "`{}` is not one of the four verification statuses of v0.6 §23.3",
                    params.status
                ),
            );
            self.audit_denied(capability, method::VERIFICATION_OBSERVE, &error);
            self.reply_err(seq, error).await;
            return Ok(());
        }
        if let Some(equivalence) = &params.equivalence
            && ono_change_core::EquivalenceDomain::from_name(equivalence).is_none()
        {
            let error = WireError::from_core(
                ono_core::ErrorCode::TypeMismatch,
                format!(
                    "`{equivalence}` is not one of the three equivalence domains of v0.6 §25.1"
                ),
            );
            self.audit_denied(capability, method::VERIFICATION_OBSERVE, &error);
            self.reply_err(seq, error).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let payload = serde_json::to_value(&params).unwrap_or(Json::Null);
        let outcome = host.verification_observe(&self.package_id, payload).await;
        self.reply_service(
            seq,
            capability,
            method::VERIFICATION_OBSERVE,
            Some(target),
            outcome,
        )
        .await;
        Ok(())
    }

    /// Records a refusal the host made after the grant check, as loudly as a denial (§31.37).
    fn audit_denied(
        &self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        error: &WireError,
    ) {
        let label = self.invocation_label();
        self.audit.record(
            &self.package_id,
            &label,
            capability.id(),
            None,
            Enforcement::Broker,
            action,
            None,
            self.now(),
            AuditResult::Denied,
            Some(error.clone()),
        );
    }

    /// The host clock as an instant, for the temporal validations that need one.
    ///
    /// [`HostClock::Fixed`] is the determinism hook the test host pins, so a temporal assertion
    /// in the conformance suite is exact (spec §31.73).
    fn instant(&self) -> jiff::Timestamp {
        self.clock
            .now()
            .parse()
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
    }

    /// Records a validation refusal in the trail, as loudly as a capability denial (§31.37).
    fn audit_refusal(
        &self,
        capability: ono_kuang_protocol::Capability,
        action: &str,
        target: Option<Json>,
        refusal: &crate::temporal::ContributionRefusal,
    ) {
        let label = self.invocation_label();
        let error: WireError = refusal.into();
        self.audit.record(
            &self.package_id,
            &label,
            capability.id(),
            None,
            Enforcement::Broker,
            action,
            target,
            self.now(),
            AuditResult::Denied,
            Some(error),
        );
    }

    /// `relations.query`: the edges around an object, as a stream of `ono.graph-edge/1`.
    async fn host_relations_query(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let from = params.get("from").filter(|v| !v.is_null()).cloned();
        let to = params.get("to").filter(|v| !v.is_null()).cloned();
        let relations = params
            .get("relations")
            .and_then(Json::as_array)
            .map(|names| {
                names
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_owned)
                    .collect()
            });
        let depth = params.get("depth").and_then(Json::as_u64);
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::RelationRead,
                "relations.query",
                &[],
                from.clone().or_else(|| to.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let target = from.clone().or_else(|| to.clone());
        let outcome = host
            .relations_query(from, to, relations, depth)
            .await
            .map(|live| {
                let handle = self.open_live(live);
                json!({"handle": handle})
            });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::RelationRead,
            "relations.query",
            target,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `relations.contribute`: edges the package asserts; the host sets `provider` to it.
    async fn host_relations_contribute(
        &mut self,
        seq: u64,
        params: Json,
    ) -> Result<(), KuangError> {
        // A call without a list is not a call with no edges: it is refused as the contract's
        // error says, rather than answered "none accepted" (ADR-1014).
        let Some(edges) = params.get("edges").and_then(Json::as_array).cloned() else {
            self.reply_err(
                seq,
                WireError::from_core(
                    ono_core::ErrorCode::KuangRuntimeSchemaViolation,
                    "`relations.contribute` takes `edges`, a list of `ono.graph-edge/1`",
                ),
            )
            .await;
            return Ok(());
        };
        // Every edge's relation is a use the `relations` scope bounds (ADR-0600 §2): a grant
        // bounded to the package's own declared shapes covers exactly those ids.
        let uses: Vec<ScopeUse> = edges
            .iter()
            .filter_map(|edge| edge.get("relation").and_then(Json::as_str))
            .map(|relation| ScopeUse::Name {
                key: "relations",
                value: relation.to_owned(),
            })
            .collect();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::RelationWrite,
                "relations.contribute",
                &uses,
                Some(Json::from(edges.len())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let count = edges.len();
        let outcome = host
            .relations_contribute(&self.package_id, edges)
            .await
            .map(Json::from);
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::RelationWrite,
            "relations.contribute",
            Some(Json::from(count)),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `history.query`: bounded history, redacted by the host before it is assembled.
    async fn host_history_query(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let window = params
            .get("window")
            .and_then(Json::as_str)
            .map(str::to_owned);
        let filter = params.get("filter").filter(|v| !v.is_null()).cloned();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::HistoryRead,
                "history.query",
                &[],
                window.clone().map(Json::String),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let target = window.clone().map(Json::String);
        let outcome = host.history_query(window, filter).await.map(|live| {
            let handle = self.open_live(live);
            json!({"handle": handle})
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::HistoryRead,
            "history.query",
            target,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `history.append`: an entry the host attributes to the package.
    async fn host_history_append(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let entry = params.get("entry").cloned().unwrap_or(Json::Null);
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::HistoryWrite,
                "history.append",
                &[],
                None,
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host
            .history_append(&self.package_id, entry)
            .await
            .map(|()| Json::Null);
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::HistoryWrite,
            "history.append",
            None,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `process.signal`: a signal within the granted `signals` scope, to an object the host
    /// resolves again before it acts.
    async fn host_process_signal(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let object = params.get("object").cloned().unwrap_or(Json::Null);
        let signal = params
            .get("signal")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ProcessSignal,
                "process.signal",
                &[ScopeUse::Name {
                    key: "signals",
                    value: signal.clone(),
                }],
                Some(object.clone()),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.process_signal(object.clone(), signal).await;
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::ProcessSignal,
            "process.signal",
            Some(object),
            outcome,
        )
        .await;
        Ok(())
    }

    /// A request to the package the host does not wait for: `view.mount`, `view.event`,
    /// `view.unmount`.
    async fn notify_plugin(&mut self, method_name: &str, params: Json) {
        let seq = self.next_seq(Pending::FireAndForget);
        let envelope = Envelope::Request {
            seq,
            method: method_name.to_owned(),
            params,
        };
        let _ = self.send(&envelope).await;
    }

    /// `views.open`: a contributed view, taken by the host when a terminal is there and
    /// answered `mounted: false` when output is redirected (spec §31.27, §31.28).
    async fn host_views_open(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let open: ono_kuang_protocol::ViewOpenParams = Self::parse_params(params)?;
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::UiView,
                "views.open",
                &[],
                Some(Json::String(open.view.clone())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let owner = match open.invocation {
            Some(named) if self.invocations.contains_key(&named) => Some(named),
            Some(_) => None,
            // A package that does not say is understood only when there is one candidate.
            None if self.invocations.len() == 1 => self.invocations.keys().next().copied(),
            None => None,
        };
        let Some(owner) = owner else {
            let why = match open.invocation {
                Some(named) => format!("invocation {named} is not open"),
                None => format!(
                    "{} invocations are open and `views.open` named none of them",
                    self.invocations.len()
                ),
            };
            let mut refusal = KuangError::new(
                KuangErrorCode::ViewProtocolError,
                format!(
                    "a view belongs to the invocation that opens it, and this one has none: {why}"
                ),
            );
            // Only a package built before the owner was named sends none, and the host cannot
            // guess whose terminal it would hand out; it says what makes the package work again
            // (ADR-1028).
            if open.invocation.is_none() {
                refusal = refusal.with_help(
                    "a package built with ono-kuang-sdk 0.6.5 or later names the invocation its \
                     view belongs to; rebuild it with that SDK, or declare \
                     `runtime.max_concurrent_invocations: 1` in its manifest so the host keeps \
                     one invocation open at a time and the view's owner is never in doubt",
                );
            }
            self.reply_err(seq, refusal.into()).await;
            return Ok(());
        };
        let Some(contribution) = self
            .contributed_views
            .iter()
            .find(|view| view.id == open.view)
            .cloned()
        else {
            self.reply_err(
                seq,
                KuangError::new(
                    KuangErrorCode::ViewProtocolError,
                    format!("the package contributes no view `{}`", open.view),
                )
                .into(),
            )
            .await;
            return Ok(());
        };
        let (events_tx, mut events_rx) = mpsc::channel(32);
        let mounted = match self.views.open(&self.package_id, &contribution, events_tx) {
            Ok(mounted) => mounted,
            Err(why) => {
                self.reply_err(
                    seq,
                    KuangError::new(
                        KuangErrorCode::ViewProtocolError,
                        format!("the terminal refused the view: {why}"),
                    )
                    .into(),
                )
                .await;
                return Ok(());
            }
        };
        let handle = self.next_handle;
        self.next_handle += 1;
        let size = mounted.as_ref().map(|view| view.size());
        let forwarder = {
            let sender = self.msg_sender.clone();
            tokio::spawn(async move {
                while let Some(event) = events_rx.recv().await {
                    if sender
                        .send(ActorMsg::ViewEvent {
                            view: handle,
                            event,
                        })
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            })
        };
        let is_mounted = mounted.is_some();
        self.open_views.insert(
            handle,
            OpenView {
                id: contribution.id.clone(),
                invocation: owner,
                mounted,
                forwarder,
            },
        );
        self.reply_ok(
            seq,
            serde_json::to_value(ono_kuang_protocol::ViewOpenResult {
                handle,
                mounted: is_mounted,
                size,
            })
            .unwrap_or(Json::Null),
        )
        .await;
        if let Some(size) = size {
            let params = serde_json::to_value(ono_kuang_protocol::ViewMountParams {
                view: handle,
                size,
                input: open.input,
            })
            .unwrap_or(Json::Null);
            self.notify_plugin(method::VIEW_MOUNT, params).await;
        }
        Ok(())
    }

    /// `views.submit`: a tree, validated and drawn; an invalid one tears the view down.
    async fn host_views_submit(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let submit: ono_kuang_protocol::ViewSubmitParams = Self::parse_params(params)?;
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::UiView,
                "views.submit",
                &[],
                Some(Json::from(submit.view)),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        if !self.open_views.contains_key(&submit.view) {
            self.reply_err(
                seq,
                KuangError::new(
                    KuangErrorCode::ViewProtocolError,
                    format!("view {} is not open", submit.view),
                )
                .into(),
            )
            .await;
            return Ok(());
        }
        let drawn = crate::view::validate_tree(&submit.tree, 0).and_then(|()| {
            self.open_views
                .get(&submit.view)
                .and_then(|view| view.mounted.as_ref())
                .map_or(Ok(()), |mounted| mounted.submit(&submit.tree))
        });
        match drawn {
            Ok(()) => self.reply_ok(seq, Json::Null).await,
            Err(why) => {
                // Spec §31.27: an invalid layout is the package's defect, and the terminal is
                // restored whatever the package does next.
                self.close_view(submit.view, true).await;
                self.reply_err(
                    seq,
                    KuangError::new(
                        KuangErrorCode::ViewProtocolError,
                        format!("the view tree was refused: {why}"),
                    )
                    .into(),
                )
                .await;
            }
        }
        Ok(())
    }

    /// `views.close`: idempotent; the host closes a view its invocation leaves open anyway.
    async fn host_views_close(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let close: ono_kuang_protocol::ViewHandleParams = Self::parse_params(params)?;
        if self.open_views.contains_key(&close.view) {
            self.close_view(close.view, false).await;
        }
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// Tears a view down: the terminal is restored, the package is told when the host decided.
    async fn close_view(&mut self, handle: u64, tell_plugin: bool) {
        let Some(view) = self.open_views.remove(&handle) else {
            return;
        };
        if let Some(mounted) = view.mounted {
            mounted.close();
        }
        view.forwarder.abort();
        if tell_plugin {
            let params =
                serde_json::to_value(ono_kuang_protocol::ViewHandleParams { view: handle })
                    .unwrap_or(Json::Null);
            self.notify_plugin(method::VIEW_UNMOUNT, params).await;
        }
    }

    /// Every view `invocation` opened is closed, because it ended; nobody else's is touched.
    async fn close_views_of(&mut self, invocation: u64) {
        let handles: Vec<u64> = self
            .open_views
            .iter()
            .filter(|(_, view)| view.invocation == invocation)
            .map(|(handle, _)| *handle)
            .collect();
        for handle in handles {
            self.close_view(handle, false).await;
        }
    }

    /// `process.exec`: a program within the granted `programs` scope, run under the host's own
    /// confinement; its output and exit status come back as a stream (spec §31.12).
    async fn host_process_exec(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let program = params
            .get("program")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let arguments: Vec<String> = params
            .get("arguments")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let environment: Vec<(String, String)> = params
            .get("environment")
            .and_then(Json::as_object)
            .map(|object| {
                object
                    .iter()
                    .map(|(name, value)| {
                        (
                            name.clone(),
                            value
                                .as_str()
                                .map_or_else(|| value.to_string(), str::to_owned),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Checked against the value the operation will use: the resolved program, with no
        // re-resolution between check and use (ADR-0015 T11).
        // `~` is the operator's home, resolved by the host (ADR-0593), before the program path is
        // pinned against the granted `programs` scope (ADR-0015 T11).
        let program = self.policy.resolve_home(&program);
        let resolved = std::fs::canonicalize(&program)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| program.clone());
        let executable = std::path::Path::new(&resolved)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = Some(Json::String(resolved.clone()));
        self.exec_arguments = arguments.clone();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ProcessExec,
                "process.exec",
                &[
                    ScopeUse::Path {
                        key: "programs",
                        value: resolved.clone(),
                    },
                    ScopeUse::Name {
                        key: "executables",
                        value: executable,
                    },
                ],
                target.clone(),
            )
            .await
        {
            self.exec_arguments.clear();
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        self.exec_arguments.clear();
        let host = Arc::clone(&self.host);
        let outcome = host
            .process_exec(&self.package_id, resolved, arguments, environment)
            .await
            .map(|live| {
                let handle = self.open_live(live);
                json!({"handle": handle})
            });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::ProcessExec,
            "process.exec",
            target,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `network.connect`: a brokered connection within the granted `hosts` and `ports`
    /// scopes. The package reads it with `streams.next` and writes it with `streams.emit`;
    /// it never receives a descriptor (spec §31.21).
    async fn host_network_connect(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let host_name = params
            .get("host")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let port = params
            .get("port")
            .and_then(Json::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or_default();
        let protocol = params
            .get("protocol")
            .and_then(Json::as_str)
            .unwrap_or("tcp")
            .to_owned();
        let target = |address: Option<std::net::IpAddr>| {
            let mut target = json!({"host": host_name, "port": port, "protocol": protocol});
            if let Some(address) = address {
                target["address"] = Json::String(address.to_string());
            }
            Some(target)
        };
        let grant = match self
            .broker_check_auditing(
                ono_kuang_protocol::Capability::NetworkConnect,
                "network.connect",
                &[
                    ScopeUse::Name {
                        key: "hosts",
                        value: host_name.clone(),
                    },
                    ScopeUse::Port {
                        key: "ports",
                        value: port,
                    },
                ],
                target(None),
                false,
            )
            .await
        {
            Ok(grant) => grant,
            Err(error) => {
                self.reply_err(seq, error.into()).await;
                return Ok(());
            }
        };
        // The name is covered; now the addresses it stands for (ADR-1485). One resolution, every
        // address decided, and the connection only ever to an address that was.
        let host = Arc::clone(&self.host);
        let resolved = match crate::policy::literal_address(&host_name) {
            Some(address) => Ok(vec![address]),
            None => host.resolve(&host_name, port).await,
        };
        let addresses: Vec<std::net::IpAddr> = match resolved {
            Ok(found) if !found.is_empty() => found
                .into_iter()
                .map(|address| address.to_canonical())
                .collect(),
            Ok(_) => {
                let error = crate::host::HostError {
                    code: ono_core::ErrorCode::ProviderUnavailable,
                    message: format!("`{host_name}` resolves to no address"),
                };
                self.reply_service(
                    seq,
                    ono_kuang_protocol::Capability::NetworkConnect,
                    "network.connect",
                    target(None),
                    Err(error),
                )
                .await;
                return Ok(());
            }
            Err(error) => {
                self.reply_service(
                    seq,
                    ono_kuang_protocol::Capability::NetworkConnect,
                    "network.connect",
                    target(None),
                    Err(error),
                )
                .await;
                return Ok(());
            }
        };
        if let Some(refused) = addresses
            .iter()
            .copied()
            .find(|address| !crate::policy::address_authorised(&grant, &host_name, *address))
        {
            let error = crate::policy::address_refusal(&grant, &host_name, refused);
            let label = self.invocation_label();
            self.audit.record(
                &self.package_id,
                &label,
                ono_kuang_protocol::Capability::NetworkConnect.id(),
                grant.scope.clone().map(Json::Object),
                Enforcement::Broker,
                "network.connect",
                target(Some(refused)),
                self.now(),
                AuditResult::Denied,
                Some((&error).into()),
            );
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let mut failure = None;
        let mut attempted = None;
        for address in addresses {
            attempted = Some(address);
            match host
                .network_connect(
                    host_name.clone(),
                    std::net::SocketAddr::new(address, port),
                    protocol.clone(),
                )
                .await
            {
                Ok(connection) => {
                    let label = self.invocation_label();
                    self.audit.record(
                        &self.package_id,
                        &label,
                        ono_kuang_protocol::Capability::NetworkConnect.id(),
                        grant.scope.clone().map(Json::Object),
                        Enforcement::Broker,
                        "network.connect",
                        target(Some(address)),
                        self.now(),
                        AuditResult::Success,
                        None,
                    );
                    let handle = self.open_connection(connection);
                    self.reply_ok(seq, json!({"handle": handle})).await;
                    return Ok(());
                }
                Err(error) => failure = Some(error),
            }
        }
        let error = failure.unwrap_or_else(|| crate::host::HostError {
            code: ono_core::ErrorCode::ProviderUnavailable,
            message: format!("`{host_name}:{port}` could not be reached"),
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::NetworkConnect,
            "network.connect",
            target(attempted),
            Err(error),
        )
        .await;
        Ok(())
    }

    /// `network.listen`: a listener within the granted `ports` scope. Accepted connections
    /// arrive on the listener's stream as `{connection: handle, peer}` values, each handle a
    /// connection the package reads and writes like one it opened (spec §31.21).
    async fn host_network_listen(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let port = params
            .get("port")
            .and_then(Json::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or_default();
        let protocol = params
            .get("protocol")
            .and_then(Json::as_str)
            .unwrap_or("tcp")
            .to_owned();
        let target = Some(json!({"port": port, "protocol": protocol}));
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::NetworkListen,
                "network.listen",
                &[ScopeUse::Port {
                    key: "ports",
                    value: port,
                }],
                target.clone(),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host.network_listen(port, protocol).await.map(|accepted| {
            // Each accepted connection becomes a handle of its own when the plugin pulls the
            // listener's stream; until then it waits here.
            let handle = self.next_handle;
            self.next_handle += 1;
            self.inbound.insert(
                handle,
                Inbound {
                    values: std::collections::VecDeque::new(),
                    live: None,
                    writer: None,
                    accepted: Some(accepted),
                    complete: false,
                    error: None,
                },
            );
            json!({"handle": handle})
        });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::NetworkListen,
            "network.listen",
            target,
            outcome,
        )
        .await;
        Ok(())
    }

    /// `network.close`: the connection is dropped, and with it the socket the host held.
    async fn host_network_close(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let handle = params
            .get("connection")
            .and_then(Json::as_u64)
            .unwrap_or_default();
        if self.inbound.remove(&handle).is_none() {
            return Err(protocol_violation(format!(
                "`network.close` on handle {handle}, which the host never opened"
            )));
        }
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// `secrets.request`: an opaque handle for a named secret; the material never crosses.
    async fn host_secrets_request(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let name = params
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        let purpose = params
            .get("purpose")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::SecretUse,
                "secrets.request",
                &[ScopeUse::Name {
                    key: "secrets",
                    value: name.clone(),
                }],
                Some(Json::String(name.clone())),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let host = Arc::clone(&self.host);
        let outcome = host
            .secret_request(&self.package_id, &name, &purpose)
            .await
            .map(|()| {
                let handle = self.next_handle;
                self.next_handle += 1;
                self.secrets.insert(handle, name.clone());
                json!({"handle": handle})
            });
        self.reply_service(
            seq,
            ono_kuang_protocol::Capability::SecretUse,
            "secrets.request",
            Some(Json::String(name)),
            outcome,
        )
        .await;
        Ok(())
    }

    /// `secrets.release`: the handle is invalidated; releasing early is hygiene, not a duty.
    async fn host_secrets_release(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let handle = params
            .get("secret")
            .and_then(Json::as_u64)
            .unwrap_or_default();
        if self.secrets.remove(&handle).is_none() {
            return Err(protocol_violation(format!(
                "`secrets.release` on handle {handle}, which the host never issued"
            )));
        }
        self.reply_ok(seq, Json::Null).await;
        Ok(())
    }

    /// `models.list`: the providers this package may use — the catalogue, filtered by the
    /// grant's `providers` scope (spec §31.43, ADR-0566).
    async fn host_models_list(&mut self, seq: u64) -> Result<(), KuangError> {
        match self
            .broker_check(
                ono_kuang_protocol::Capability::ModelInfer,
                "models.list",
                &[],
                None,
            )
            .await
        {
            Ok(grant) => {
                let path = std::env::var_os("PATH");
                let listed: Vec<Json> = self
                    .models
                    .providers()
                    .iter()
                    .filter(|provider| scope_names(&grant, "providers", &provider.id))
                    .map(|provider| provider.to_json(path.as_ref()))
                    .collect();
                self.reply_ok(seq, Json::Array(listed)).await;
            }
            Err(error) => self.reply_err(seq, error.into()).await,
        }
        Ok(())
    }

    /// `models.infer`: operator-approved inference (spec §31.43, §31.44, §31.82; ADR-0566).
    ///
    /// The order is the boundary: the provider is chosen, the grant is checked against that
    /// provider's id, the data policy is applied to every segment, the plan is disclosed before
    /// the first remote call, and only then does anything leave. The broker that talks to the
    /// model receives an already-checked provider and an already-classified request; it has no
    /// way to reach a grant or a decision.
    async fn host_models_infer(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let params: ModelsInferParams = Self::parse_params(params)?;
        let request = params.request;
        let path = std::env::var_os("PATH");
        let providers = self.models.providers();
        let within_scope = match self
            .policy
            .evaluate_family(ono_kuang_protocol::Capability::ModelInfer)
        {
            Evaluation::Allowed(grant) => Some(grant),
            _ => None,
        };
        let chosen = match request.provider.as_deref() {
            Some(id) => providers.iter().find(|provider| provider.id == id).cloned(),
            None => providers
                .iter()
                .filter(|provider| {
                    within_scope
                        .as_ref()
                        .is_none_or(|grant| scope_names(grant, "providers", &provider.id))
                })
                .find(|provider| provider.unavailable_reason(path.as_ref()).is_none())
                .cloned(),
        };
        let label = self.invocation_label();
        let Some(provider) = chosen else {
            let error = KuangError::new(
                KuangErrorCode::ModelProviderUnavailable,
                match request.provider.as_deref() {
                    Some(id) => format!("no configured model provider is called `{id}`"),
                    None => "no configured model provider is available within this package's \
                             grant"
                        .to_owned(),
                },
            )
            .with_help("`get model` lists what the operator configured; `<config>/kuang/models.yaml` is where a provider is added");
            self.audit.record(
                &self.package_id,
                &label,
                "model.infer",
                None,
                Enforcement::Broker,
                "models.infer",
                request.provider.clone().map(Json::String),
                self.now(),
                AuditResult::Failed,
                Some(error.clone().into()),
            );
            self.reply_err(seq, error.into()).await;
            return Ok(());
        };
        let target = Some(Json::String(provider.id.clone()));
        if let Err(error) = self
            .broker_check(
                ono_kuang_protocol::Capability::ModelInfer,
                "models.infer",
                &[ScopeUse::Name {
                    key: "providers",
                    value: provider.id.clone(),
                }],
                target.clone(),
            )
            .await
        {
            self.reply_err(seq, error.into()).await;
            return Ok(());
        }
        let (prepared, plan) = match ono_model_broker::classify(&provider, &request) {
            Ok(prepared) => prepared,
            Err(denied) => {
                let error = KuangError::new(
                    KuangErrorCode::ModelPolicyDenied,
                    format!(
                        "the request carries {} `{}` may not receive: {}",
                        if denied.classes.len() == 1 { "a data class" } else { "data classes" },
                        provider.id,
                        denied.classes.join(", ")
                    ),
                )
                .with_metadata(
                    "denied_classes",
                    Json::Array(denied.classes.iter().cloned().map(Json::String).collect()),
                )
                .with_help("nothing was sent. The request is refused whole rather than trimmed, so the boundary stays visible (spec §31.44)");
                self.audit.record(
                    &self.package_id,
                    &label,
                    "model.infer",
                    None,
                    Enforcement::Broker,
                    "models.infer",
                    target,
                    self.now(),
                    AuditResult::Failed,
                    Some(error.clone().into()),
                );
                self.reply_err(seq, error.into()).await;
                return Ok(());
            }
        };
        let plan_json = serde_json::to_value(&plan).unwrap_or(Json::Null);
        // Spec §31.82: before the first remote inference, the data-boundary plan is shown. It
        // is an audit record, so `get audit --plugin <id>` is where it stays inspectable.
        if provider.kind == ono_model_broker::Kind::Remote && !self.disclosed_remote {
            self.disclosed_remote = true;
            self.audit.record(
                &self.package_id,
                &label,
                "model.infer",
                None,
                Enforcement::Broker,
                "model.disclosure",
                Some(plan_json.clone()),
                self.now(),
                AuditResult::Success,
                None,
            );
        }
        let models = Arc::clone(&self.models);
        match models.infer(&provider, &prepared).await {
            Ok(parts) => {
                self.reply_ok(
                    seq,
                    json!({"provider": provider.id, "plan": plan_json, "parts": parts}),
                )
                .await;
            }
            Err(failure) => {
                let code = match failure {
                    ono_model_broker::InferenceError::Timeout(_) => KuangErrorCode::RuntimeTimeout,
                    _ => KuangErrorCode::ModelProviderUnavailable,
                };
                let error = KuangError::new(code, failure.to_string());
                self.audit.record(
                    &self.package_id,
                    &label,
                    "model.infer",
                    None,
                    Enforcement::Broker,
                    "models.infer",
                    target,
                    self.now(),
                    AuditResult::Failed,
                    Some(error.clone().into()),
                );
                self.reply_err(seq, error.into()).await;
            }
        }
        Ok(())
    }

    async fn host_filesystem_read(&mut self, seq: u64, params: Json) -> Result<(), KuangError> {
        let read: FilesystemReadParams = Self::parse_params(params)?;
        // `~` is the operator's home as the host knows it, never the package's sandbox
        // (ADR-0593); then check against the value the operation will actually use: the
        // canonical path, with no re-resolution between check and use (ADR-0015 T14). A symlink
        // under a granted directory that points outside it resolves outside it here, and is
        // refused by the scope rather than followed through it.
        let requested = self.policy.resolve_home(&read.path);
        let resolved = std::fs::canonicalize(&requested)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or(requested);
        let target = Some(Json::String(resolved.clone()));
        match self
            .broker_check(
                ono_kuang_protocol::Capability::FilesystemRead,
                "filesystem.read",
                &[ScopeUse::Path {
                    key: "paths",
                    value: resolved.clone(),
                }],
                target.clone(),
            )
            .await
        {
            Ok(_) => {}
            Err(error) => {
                self.reply_err(seq, error.into()).await;
                return Ok(());
            }
        }
        let ceiling: u64 = 64 * 1024;
        let length = read.length.unwrap_or(ceiling).min(ceiling);
        let offset = read.offset.unwrap_or(0);
        let reading = resolved.clone();
        let window = tokio::task::spawn_blocking(move || read_window(&reading, offset, length))
            .await
            .unwrap_or_else(|_| {
                Err(WindowError::Io(std::io::Error::other(
                    "the read ended before it finished",
                )))
            });
        match window {
            Ok(bytes) => {
                let content = to_json(&Value::Bytes(bytes.into()));
                self.reply_ok(
                    seq,
                    serde_json::to_value(FilesystemReadResult { content }).unwrap_or(Json::Null),
                )
                .await;
            }
            Err(WindowError::NotAFile(what)) => {
                let label = self.invocation_label();
                let wire = WireError::from_core(
                    ono_core::ErrorCode::ProviderUnsupported,
                    format!(
                        "`{resolved}` is {what}: `filesystem.read` reads regular files, whose \
                         content a read can bound and which never wait for a writer"
                    ),
                );
                self.audit.record(
                    &self.package_id,
                    &label,
                    ono_kuang_protocol::Capability::FilesystemRead.id(),
                    None,
                    Enforcement::Broker,
                    "filesystem.read",
                    target,
                    self.now(),
                    AuditResult::Failed,
                    Some(wire.clone()),
                );
                self.reply_err(seq, wire).await;
            }
            Err(WindowError::Io(error)) => {
                let code = if error.kind() == std::io::ErrorKind::NotFound {
                    ono_core::ErrorCode::IoNotFound
                } else {
                    ono_core::ErrorCode::IoPermissionDenied
                };
                let label = self.invocation_label();
                let wire = WireError::from_core(code, error.to_string());
                self.audit.record(
                    &self.package_id,
                    &label,
                    ono_kuang_protocol::Capability::FilesystemRead.id(),
                    None,
                    Enforcement::Broker,
                    "filesystem.read",
                    target,
                    self.now(),
                    AuditResult::Failed,
                    Some(wire.clone()),
                );
                self.reply_err(seq, wire).await;
            }
        }
        Ok(())
    }
}

/// Why a brokered read answered no bytes.
#[derive(Debug)]
enum WindowError {
    /// The path is not a regular file; what it is instead.
    NotAFile(&'static str),
    /// Opening or reading it failed.
    Io(std::io::Error),
}

/// At most `length` bytes of the regular file at `path`, from `offset` (#328, ADR-1436).
///
/// Only those bytes are read: the file is opened, positioned and read through a bounded reader,
/// never loaded whole first. It is opened without blocking, so a FIFO cannot hold the instance's
/// actor waiting for a writer, and anything but a regular file — a FIFO, a device, a socket, a
/// directory — is refused before a byte is read, by what the open descriptor is.
fn read_window(path: &str, offset: u64, length: u64) -> Result<Vec<u8>, WindowError> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    use std::os::unix::fs::{FileTypeExt as _, OpenOptionsExt as _};

    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .map_err(WindowError::Io)?;
    let kind = file.metadata().map_err(WindowError::Io)?.file_type();
    if !kind.is_file() {
        return Err(WindowError::NotAFile(if kind.is_dir() {
            "a directory"
        } else if kind.is_fifo() {
            "a FIFO"
        } else if kind.is_char_device() || kind.is_block_device() {
            "a device"
        } else if kind.is_socket() {
            "a socket"
        } else {
            "not a regular file"
        }));
    }
    file.seek(SeekFrom::Start(offset))
        .map_err(WindowError::Io)?;
    let mut bytes = Vec::new();
    file.take(length)
        .read_to_end(&mut bytes)
        .map_err(WindowError::Io)?;
    Ok(bytes)
}

/// Sets the provenance provider of a `$record` value to the emitting package — a plugin cannot
/// forge provenance (spec §31.80), so whatever it wrote is overwritten by the host.
fn restamp_provenance(value: &mut Json, package_id: &str) {
    let provider = format!("plugin:{package_id}");
    let Some(record) = value.get_mut("$record") else {
        return;
    };
    let Some(object) = record.as_object_mut() else {
        return;
    };
    let schema = object
        .get("schema")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned();
    match object.get_mut("provenance") {
        Some(Json::Object(provenance)) => {
            provenance.insert("provider".to_owned(), Json::String(provider));
        }
        _ => {
            object.insert(
                "provenance".to_owned(),
                json!({
                    "provider": provider,
                    "observed": Json::Null,
                    "source": Json::Null,
                    "link": "local",
                    "schema": schema,
                    "confidence": Json::Null,
                }),
            );
        }
    }
}

/// Whether `value` violates the output type the contribution declared (spec §31.34's
/// schema-violation class: contributed output is validated, not trusted).
fn schema_violation(expected: &Expected, value: &Value) -> Option<WireError> {
    let violation = |detail: String| {
        Some(
            KuangError::new(KuangErrorCode::RuntimeSchemaViolation, detail)
                .with_help("Ono validates contributed output rather than trusting it")
                .into(),
        )
    };
    match expected {
        Expected::Any => None,
        Expected::Type(field_type) => {
            if field_type.accepts(value) {
                None
            } else {
                violation(format!(
                    "the contribution declares `{}` and the value is `{}`",
                    field_type.name(),
                    value.type_name()
                ))
            }
        }
        Expected::Schema(id) => match value {
            Value::Record(record) if record.schema_id() == id => None,
            Value::Record(record) => violation(format!(
                "the contribution declares schema `{id}` and the value carries `{}`",
                record.schema_id()
            )),
            other => violation(format!(
                "the contribution declares schema `{id}` and the value is a bare `{}`",
                other.type_name()
            )),
        },
    }
}

/// A lease expiry five minutes after `now`, or `now` itself when it cannot be parsed.
fn lease_expiry(now: &str) -> String {
    now.parse::<jiff::Timestamp>()
        .ok()
        .and_then(|instant| instant.checked_add(jiff::Span::new().seconds(300)).ok())
        .map_or_else(|| now.to_owned(), |instant| instant.to_string())
}

/// Combines repeated updates by object identity, keeping the newest of each (spec §31.15).
///
/// "Requires the schema to declare one": a value whose JSON carries no identifiable key is left
/// alone rather than folded into its neighbours, because collapsing two things that were never
/// said to be the same object would lose data while claiming not to.
fn coalesce_by_identity(values: Vec<Json>) -> Vec<Json> {
    let mut newest: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut keep: Vec<bool> = vec![true; values.len()];
    for (index, value) in values.iter().enumerate() {
        let Some(identity) = coalescing_identity(value) else {
            continue;
        };
        if let Some(previous) = newest.insert(identity, index) {
            keep[previous] = false;
        }
    }
    values
        .into_iter()
        .zip(keep)
        .filter_map(|(value, keep)| keep.then_some(value))
        .collect()
}

/// The identity a coalescing policy folds by: the record's schema and its identity fields.
fn coalescing_identity(value: &Json) -> Option<String> {
    let object = value.as_object()?;
    let schema = object.get("schema")?.as_str()?;
    let identity = object.get("identity")?.as_object()?;
    Some(format!("{schema}:{identity:?}"))
}

#[cfg(test)]
mod tests {
    /// The families a runtime-derived permission is asked about at the call are exactly the
    /// families this file checks at a host call (ADR-1483 §3, re-review R-1): a family added to a
    /// `broker_check` call, or removed from every one, is a decision the list must follow.
    #[test]
    fn decided_at_call_names_every_family_a_call_checks() {
        let source = include_str!("supervisor.rs");
        let mut checked = std::collections::BTreeSet::new();
        let lines: Vec<&str> = source.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            let calls =
                trimmed.contains("broker_check(") || trimmed.contains("broker_check_auditing(");
            if !calls || trimmed.contains("fn ") {
                continue;
            }
            let window = lines[index..(index + 3).min(lines.len())].join(" ");
            if let Some(at) = window.find("Capability::") {
                let name: String = window[at + "Capability::".len()..]
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                checked.insert(name);
            }
        }
        let listed: std::collections::BTreeSet<String> = super::DECIDED_AT_CALL
            .iter()
            .map(|capability| format!("{capability:?}"))
            .collect();
        assert!(!checked.is_empty(), "the scan found the call sites");
        assert_eq!(listed, checked);
    }

    use super::{at_memory_ceiling, next_deadline};

    use std::time::Duration;

    use serde_json::json;

    #[test]
    fn should_bound_every_streams_next_deadline_by_the_call_deadline_without_panicking() {
        // A plugin's deadline is the plugin's: an overflowing number, an hour, a century written
        // as an ISO span, wrapped or bare — the actor waits at most the call deadline for any of
        // them, and converting one never panics (issue #327).
        let ceiling = Duration::from_secs(5);
        for asked in [
            json!(1e300),
            json!(f64::MAX),
            json!(3600),
            json!("PT876000H"),
            json!({"$duration": 1e300}),
            json!({"$duration": "PT876000H"}),
        ] {
            assert_eq!(
                next_deadline(Some(&asked), ceiling),
                ceiling,
                "a deadline of {asked} is held to the call deadline"
            );
        }
    }

    #[test]
    fn should_keep_a_shorter_streams_next_deadline_and_use_the_call_deadline_for_none() {
        let ceiling = Duration::from_secs(5);
        assert_eq!(
            next_deadline(Some(&json!(0.25)), ceiling),
            Duration::from_millis(250),
            "a plugin may always ask to wait less"
        );
        assert_eq!(
            next_deadline(Some(&json!("PT2S")), ceiling),
            Duration::from_secs(2)
        );
        for unusable in [json!(0), json!(-3), json!("soon"), json!(null)] {
            assert_eq!(
                next_deadline(Some(&unusable), ceiling),
                ceiling,
                "{unusable} is not a duration, so the call deadline serves"
            );
        }
        assert_eq!(next_deadline(None, ceiling), ceiling);
    }

    #[test]
    fn should_read_an_instance_just_under_its_ceiling_as_having_reached_it() {
        // The figures the host actually observed of a package that allocated until it could not:
        // 66_568_192 bytes against a declared 64 MiB. The kernel refused the request that would
        // have crossed the line, so the last observation is below it and never above it.
        assert!(at_memory_ceiling(66_568_192, 67_108_864));
    }

    #[test]
    fn should_not_read_an_ordinary_crash_as_a_memory_limit() {
        // A package using an eighth of its room and then trapping did not run out of room, and
        // saying it did would be a story rather than a report (spec §35.3).
        assert!(!at_memory_ceiling(8 * 1024 * 1024, 67_108_864));
    }

    #[test]
    fn should_not_claim_a_ceiling_that_does_not_exist() {
        assert!(!at_memory_ceiling(0, 0));
    }
}

/// A duration as the wire spells it: seconds, a span like `30s`, or `{"$duration": …}`.
///
/// `None` for anything that is not a positive duration a `Duration` can hold — a number too large
/// for one is the plugin's, and converting it must not be able to panic the actor (issue #327).
fn duration_of(value: &Json) -> Option<Duration> {
    match value {
        Json::Number(seconds) => seconds
            .as_f64()
            .filter(|seconds| *seconds > 0.0)
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()),
        Json::String(text) => text
            .parse::<jiff::SignedDuration>()
            .ok()
            .and_then(|span| Duration::try_from(span).ok()),
        Json::Object(object) => object.get("$duration").and_then(duration_of),
        _ => None,
    }
}

/// How long a `streams.next` waits for its first value: the deadline the plugin asked for, but
/// never longer than `ceiling`, the call deadline of the negotiated contract, which is also what
/// serves when the plugin names none or one that is not a duration.
///
/// The wait happens in the instance's actor, which answers nothing else meanwhile — not even a
/// shutdown — so a plugin-chosen wait is bounded by the host's own (issue #327, ADR-1412).
fn next_deadline(requested: Option<&Json>, ceiling: Duration) -> Duration {
    requested
        .and_then(duration_of)
        .map_or(ceiling, |asked| asked.min(ceiling))
}

/// The parameters of `models.infer`: the request, as `assistants.v1.yaml` shapes it.
#[derive(Debug, serde::Deserialize)]
struct ModelsInferParams {
    request: ono_model_broker::ModelRequest,
}

/// The families the broker checks at a host call, with the values the call uses — where a
/// runtime-derived permission can be decided for an exact value (ADR-1483 §3). Held to the
/// `broker_check` call sites of this file by `decided_at_call_names_every_family_a_call_checks`.
const DECIDED_AT_CALL: &[ono_kuang_protocol::Capability] = {
    use ono_kuang_protocol::Capability as C;
    &[
        C::ClockRead,
        C::ContextRead,
        C::FilesystemRead,
        C::HistoryRead,
        C::HistoryWrite,
        C::ModelInfer,
        C::NetworkConnect,
        C::NetworkListen,
        C::ObjectRead,
        C::ProcessExec,
        C::ProcessSignal,
        C::RelationRead,
        C::RelationWrite,
        C::SchemaRead,
        C::SecretUse,
        C::StatePersist,
        C::TemporalContributeCausality,
        C::TemporalContributeEvents,
        C::TemporalReadCurrent,
        C::TemporalReadEvidence,
        C::TemporalReadHistory,
        C::TemporalRecorderManage,
        C::UiView,
    ]
};

/// `policy` with every grant a runtime-derived permission of the package mints held to the
/// values it names (ADR-1483 §5) — applied to every policy the broker evaluates, however it
/// arrived.
fn deriving(policy: Policy, permissions: &ono_kuang_protocol::PermissionSet) -> Policy {
    permissions
        .derived_at_use()
        .fold(policy, |policy, (capability, permission)| {
            policy.derive_at_use(capability, permission)
        })
}

/// Whether `name` is inside the `key` name-list of `grant`'s scope: an absent scope or key
/// admits every name; `*`, `operator-selected` and a `prefix*` glob admit by pattern.
fn scope_names(grant: &crate::policy::Grant, key: &str, name: &str) -> bool {
    let Some(scope) = grant.scope.as_ref() else {
        return true;
    };
    let Some(Json::Array(patterns)) = scope.get(key) else {
        return true;
    };
    patterns.iter().any(|pattern| match pattern {
        Json::String(pattern) => {
            pattern == name
                || pattern == "*"
                || pattern == "operator-selected"
                || pattern
                    .strip_suffix('*')
                    .is_some_and(|prefix| name.starts_with(prefix))
        }
        _ => false,
    })
}
