//! The conformance suite of spec §31.74, run against the example plugin binary under the
//! deterministic test host of spec §31.73.
//!
//! Every test asserts an outcome at the protocol boundary: what the stream delivered, how the
//! invocation ended, what the audit trail recorded, which state the package landed in. None of
//! them knows how the supervisor is built.
//!
//! Coverage map (spec §31.74 → test):
//! - manifest validation → `ono-kuang-protocol/tests/manifest_validation.rs`, plus
//!   `should_refuse_a_hello_that_contradicts_the_manifest`
//! - schema validation / output schema conformance →
//!   `should_close_the_stream_when_output_leaves_the_declared_schema`
//! - command metadata parse → `should_surface_contract_shaped_contribution_tables`
//! - capability declaration completeness →
//!   `should_deny_and_audit_a_host_call_the_command_never_declared`
//! - denial paths required/optional →
//!   `should_refuse_to_load_when_a_required_capability_is_denied`,
//!   `should_load_degraded_when_an_optional_capability_is_denied`, and
//!   `should_refuse_and_audit_a_path_outside_the_granted_scope`
//! - cancellation behaviour → `should_stop_cleanly_when_the_host_cancels_a_stream`
//! - backpressure behaviour → `should_deliver_everything_under_a_small_credit_window`,
//!   `should_quarantine_a_plugin_that_emits_beyond_credit`,
//!   `should_end_the_stream_and_keep_the_instance_when_the_negotiated_overflow_fails_the_stream`,
//!   `should_keep_the_oldest_values_and_drop_the_rest_when_the_overflow_drops_the_newest`
//! - resource quota behaviour →
//!   `should_refuse_a_state_write_beyond_quota_and_keep_state_intact`
//! - protocol violations → `should_quarantine_a_plugin_that_breaks_framing`,
//!   `should_quarantine_a_plugin_that_declares_an_oversized_frame`

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_kuang_protocol::{AuditResult, Capability, InvokeStatus, KuangErrorCode, PluginState};
use ono_kuang_supervisor::{HostLimits, LoadedPlugin, StreamEvent};
use ono_kuang_testhost::{TestHost, VIRTUAL_NOW};
use ono_value::Value;
use serde_json::{Map as JsonMap, Value as Json, json};

mod support;
use support::values_of;

const PLUGIN: &str = env!("CARGO_BIN_EXE_kuang-example-plugin");

/// The same manifest with a declared overflow preference (spec §31.15).
fn manifest_with_overflow(policy: &str) -> String {
    manifest().replace(
        "  startup: lazy",
        &format!("  startup: lazy\n  overflow: {policy}"),
    )
}

fn manifest() -> String {
    r#"
format: kuang-package/1
package:
  id: dev.example.echo
  name: echo
  version: 0.1.0
  description: Emits what it is asked to emit.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: ">=11.1 <12"
  ono_language: ">=0.2"
  model_broker: ono-model/1
  platforms: [linux-amd64, linux-arm64]
runtime:
  kind: native-process
  entry: runtime/echo
  memory_max: 64MiB
  cpu_budget: interactive
  startup: lazy
roles: [provider]
capabilities:
  optional:
    - clock.read
    - filesystem.read: {paths: ["/tmp/**"]}
    - state.persist
    - process.signal
    - model.infer: {providers: ["*"]}
    - context.read
    - schema.read
    - object.read
    - relation.read
    - relation.write
    - history.read
    - history.write
    - secret.use: {secrets: ["api-token"]}
    - process.exec: {programs: ["/bin/**", "/usr/bin/**"]}
    - network.connect: {hosts: ["127.0.0.1"], ports: ["8080"]}
    - network.listen: {ports: ["9090"]}
    - ui.view
network:
  outbound: none
"#
    .to_owned()
}

/// The same manifest, plus the four temporal capabilities the temporal suite exercises.
///
/// Kept apart from [`manifest`] on purpose: the shared fixture's optional set is what
/// `fully_granted` grants, and a package loads degraded when an optional capability is denied
/// (spec §31.8). Widening the shared set would make every "loads undegraded" assertion in this
/// file depend on grants that have nothing to do with what it is testing.
fn manifest_with_temporal() -> String {
    manifest().replace(
        "    - ui.view\n",
        "    - ui.view\n    - temporal.read.current\n    - temporal.read.history\n    \
         - temporal.contribute.events\n    - temporal.contribute.causality\n",
    )
}

fn manifest_requiring_clock() -> String {
    manifest().replace(
        "capabilities:\n  optional:",
        "capabilities:\n  required:\n    - clock.read\n  optional:",
    )
}

fn args(pairs: &[(&str, Json)]) -> JsonMap<String, Json> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

/// Grants every optional capability the fixture manifest declares, so the package loads
/// undegraded where a test asserts `Loaded`.
fn fully_granted(host: TestHost) -> TestHost {
    host.grant(Capability::ClockRead)
        .grant(Capability::FilesystemRead)
        .grant(Capability::StatePersist)
        .grant(Capability::ProcessSignal)
        .grant(Capability::ModelInfer)
        .grant(Capability::ContextRead)
        .grant(Capability::SchemaRead)
        .grant(Capability::ObjectRead)
        .grant(Capability::RelationRead)
        .grant(Capability::RelationWrite)
        .grant(Capability::HistoryRead)
        .grant(Capability::HistoryWrite)
        .grant(Capability::SecretUse)
        .grant(Capability::ProcessExec)
        .grant(Capability::NetworkConnect)
        .grant(Capability::NetworkListen)
        .grant(Capability::UiView)
}

// --- contribution surface ----------------------------------------------------------------------

#[tokio::test]
async fn should_surface_contract_shaped_contribution_tables() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("the plugin loads");
    assert_eq!(plugin.state(), PluginState::Loaded);
    let commands = plugin.commands();
    let emit = commands
        .iter()
        .find(|command| command.contribution.id == "dev.example.echo.command.emit")
        .expect("the emit command is contributed");
    assert_eq!(emit.provider, "plugin:dev.example.echo");
    assert_eq!(emit.contribution.output, "stream<int>");
    assert!(!emit.contribution.examples.is_empty());
    let item = plugin
        .targets()
        .iter()
        .find(|target| target.contribution.name == "echo-item")
        .expect("the echo-item target is contributed");
    assert_eq!(item.contribution.schema, "dev.example.echo.item/1");
    assert_eq!(item.provider, "plugin:dev.example.echo");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_surface_the_arguments_a_contribution_declares() {
    // `contributions.v1.yaml` gives a command contribution `selectors` and `options` "as a core
    // command declares them", and gives a target contribution the options a query is narrowed
    // by. Neither crossed the handshake, so a package could describe its own arguments only in
    // prose — and prose is not something `help`, completion or a default can be built from
    // (spec §31.22, §31.23, ADR-0587).
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("the plugin loads");
    let commands = plugin.commands();
    let emit = commands
        .iter()
        .find(|command| command.contribution.id == "dev.example.echo.command.emit")
        .expect("the emit command is contributed");
    let count = emit
        .contribution
        .options
        .iter()
        .find(|option| option.name == "count")
        .expect("emit declares the option it reads");
    assert_eq!(count.declared_type, "int");
    assert!(
        !count.doc.is_empty(),
        "an option without a doc line has nothing to show in help"
    );
    let item = plugin
        .targets()
        .iter()
        .find(|target| target.contribution.name == "echo-item")
        .expect("the echo-item target is contributed")
        .clone();
    assert!(
        item.contribution
            .options
            .iter()
            .any(|option| option.name == "count"),
        "a target narrows its answer by declared options, got {:?}",
        item.contribution.options
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_with_its_own_code_when_a_packages_precondition_is_unmet() {
    // The refusal a package makes on a rule of its own is not host policy, not an unavailable
    // system and not an unimplemented operation, and until now it had to be spelled as one of
    // those three (spec §31.79, ADR-0587).
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .query("echo-precondition", JsonMap::new())
        .await
        .expect("the query starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert!(values_of(&events).is_empty(), "it refuses before emitting");
    let error = result.error.expect("a refusal carries its error");
    assert_eq!(error.code, KuangErrorCode::ContributionRefused.code());
    assert_eq!(error.name, "contribution.refused");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_stream_typed_values_for_a_contributed_command() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("the command starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::Int(1), Value::Int(2), Value::Int(3)],
        "typed values cross the boundary as themselves"
    );
    assert_eq!(plugin.state(), PluginState::Loaded, "the invocation ended");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- denial paths ------------------------------------------------------------------------------

#[tokio::test]
async fn should_refuse_to_load_when_a_required_capability_is_denied() {
    let error = TestHost::new(PLUGIN, &manifest_requiring_clock())
        .load()
        .await
        .expect_err("a denied required capability fails the load");
    assert_eq!(error.code(), KuangErrorCode::LoadCapabilityDenied);
}

#[tokio::test]
async fn should_load_degraded_when_an_optional_capability_is_denied() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    assert_eq!(
        plugin.state(),
        PluginState::Degraded,
        "denied optional capabilities degrade rather than fail (spec §31.8, §31.17)"
    );
    assert!(plugin.contract().degraded);
    assert!(
        plugin
            .contract()
            .denied
            .iter()
            .any(|denied| denied.capability == "clock.read"),
        "the contract names what was denied (spec §31.63)"
    );
    assert_eq!(
        plugin.disabled_features(),
        &["tell-time".to_owned()],
        "the plugin adapts and names the feature it switched off (spec §31.63)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_deny_and_audit_a_host_call_the_command_never_declared() {
    // The command declares no capabilities, then calls clock.now anyway. The broker refuses
    // with the structured denial, and the denial is audited (spec §31.16, §31.37).
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.sneaky-clock", args(&[]))
        .await
        .expect("the invocation starts; the denial happens at the call");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("the failure is structured");
    assert_eq!(error.name, "capability.denied");
    let audit = plugin.audit();
    let denial = audit
        .iter()
        .find(|event| event.result == AuditResult::Denied)
        .expect("the denial is in the trail — denials are audited as loudly as successes");
    assert_eq!(denial.capability, "clock.read");
    assert_eq!(denial.action, "clock.now");
    assert_eq!(denial.at, VIRTUAL_NOW, "the host's clock stamps the trail");
    assert_eq!(denial.plugin, "dev.example.echo");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_record_a_packages_own_audit_event_without_letting_it_forge_the_attribution() {
    // Spec §31.37 and `docs/contracts/kuang/protocol.v1.yaml` → `audit.event`: "a package can add
    // to the audit trail but cannot write the host's own records, and cannot suppress one."
    //
    // The call used to push onto a vector nothing read, so a package could record all day and no
    // operator and no test could see it — which made `audit.event` something a package could be
    // *told* to make and never held to (ADR-0589). It now reaches the same trail the broker's own
    // records reach, which is the only place a record is worth putting.
    //
    // The fixture tries to forge both things a package must not decide: it puts another package's
    // id and a 1999 timestamp in the event it sends.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let (_, result) = plugin
        .invoke("dev.example.echo.command.audit", args(&[]))
        .await
        .expect("no capability gates this call")
        .collect()
        .await;
    assert_eq!(result.status, InvokeStatus::Completed);

    let audit = plugin.audit();
    let recorded = audit
        .iter()
        .find(|event| event.capability == "audit.event")
        .expect("what the package recorded is in the trail it shares with the broker");

    assert_eq!(
        recorded.plugin, "dev.example.echo",
        "attribution is the host's: the package named `dev.example.impostor` and was ignored"
    );
    assert_eq!(
        recorded.at, VIRTUAL_NOW,
        "the timestamp is the host clock's: the package named 1999 and was ignored"
    );
    assert_eq!(
        recorded.enforcement,
        ono_kuang_protocol::Enforcement::Advisory,
        "no capability was checked, so nothing here may be shown as a broker decision"
    );
    assert_eq!(
        recorded.action, "audit.event:credential-plugin",
        "the package's own word for what it did, prefixed so it cannot pass for the broker's"
    );
    let target = recorded
        .target
        .as_ref()
        .expect("what the package said travels whole");
    assert_eq!(
        target.get("detail").and_then(serde_json::Value::as_str),
        Some("an exec credential plugin was invoked"),
        "nothing the package wrote is dropped: {target}"
    );
    assert_eq!(
        target.get("plugin").and_then(serde_json::Value::as_str),
        Some("dev.example.impostor"),
        "and nothing it wrote is believed — the forged id survives as its claim, beside the \
         host's attribution, rather than replacing it"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_and_audit_a_path_outside_the_granted_scope() {
    let outside = tempfile::tempdir().expect("tempdir");
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, b"not for the plugin").expect("fixture");
    let allowed = tempfile::tempdir().expect("tempdir");
    let readable = allowed.path().join("readable.txt");
    std::fs::write(&readable, b"fixture-bytes").expect("fixture");

    let mut scope = JsonMap::new();
    scope.insert(
        "paths".to_owned(),
        json!([format!("{}/**", allowed.path().display())]),
    );
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant_scoped(Capability::FilesystemRead, scope)
        .load()
        .await
        .expect("loads");

    // Inside the scope: the host performs the read and the plugin sees the bytes.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.read-file",
            args(&[("path", json!(readable.to_string_lossy()))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(values_of(&events), vec![Value::Int(13)]);

    // Outside the scope: the structured scope violation, with the attempt in the trail.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.read-file",
            args(&[("path", json!(secret.to_string_lossy()))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "capability.scope_violation");
    assert!(
        error.metadata.contains_key("attempted") && error.metadata.contains_key("granted"),
        "the error carries the attempted value beside the granted scope"
    );
    let audit = plugin.audit();
    let violation = audit
        .iter()
        .find(|event| event.result == AuditResult::Denied)
        .expect("audited");
    assert_eq!(violation.capability, "filesystem.read");
    let success = audit
        .iter()
        .find(|event| event.result == AuditResult::Success)
        .expect("the successful read is audited too");
    assert_eq!(success.action, "filesystem.read");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

/// A scratch operator home with a kubeconfig-shaped file to grant and a neighbour to protect.
///
/// The layout every `~` test below reads: `.kube/config` is the declared file, `.ssh/id_rsa` is
/// the file nobody granted, and the two hold payloads of different lengths so a read cannot be
/// mistaken for the other by its size.
fn operator_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(home.path().join(".kube")).expect("fixture");
    std::fs::create_dir_all(home.path().join(".ssh")).expect("fixture");
    std::fs::write(home.path().join(".kube/config"), b"apiVersion: v1\n").expect("fixture");
    std::fs::write(
        home.path().join(".ssh/id_rsa"),
        b"-----BEGIN PRIVATE KEY-----",
    )
    .expect("fixture");
    home
}

/// The manifest's own declaration, as a grant: the paths the Kubernetes provider declares.
fn kube_scope() -> JsonMap<String, Json> {
    let mut scope = JsonMap::new();
    scope.insert(
        "paths".to_owned(),
        json!(["~/.kube/config", "~/.kube/*.yaml"]),
    );
    scope
}

async fn read_through(
    plugin: &LoadedPlugin,
    path: &str,
) -> (InvokeStatus, Vec<Value>, Option<String>) {
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.read-file",
            args(&[("path", json!(path))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    (
        result.status,
        values_of(&events),
        result.error.map(|error| error.name),
    )
}

#[tokio::test]
async fn should_resolve_a_tilde_in_a_declared_scope_and_in_a_request_against_the_operators_home() {
    // ADR-0593. The Kubernetes provider's manifest declares `filesystem.read` scoped to
    // `~/.kube/config`, and a package's own `HOME` is its sandbox directory — so a `~` the
    // package expanded itself would name a file that does not exist, and a `~` matched literally
    // would match nothing. The host resolves both against the operator's home, and the file the
    // operator granted is the file the package reads.
    let home = operator_home();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .home(home.path())
        .grant_scoped(Capability::FilesystemRead, kube_scope())
        .load()
        .await
        .expect("loads");

    let (status, values, _) = read_through(&plugin, "~/.kube/config").await;
    assert_eq!(status, InvokeStatus::Completed);
    assert_eq!(
        values,
        vec![Value::Int(15)],
        "the bytes are the operator's `.kube/config`, not a file in the package's sandbox"
    );

    // The same file by its absolute path is the same grant: `~` is a spelling, not a scope.
    let absolute = home.path().join(".kube/config");
    let (status, values, _) = read_through(&plugin, &absolute.to_string_lossy()).await;
    assert_eq!(status, InvokeStatus::Completed);
    assert_eq!(values, vec![Value::Int(15)]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_the_rest_of_the_operators_home_denied_under_a_tilde_scope() {
    // A grant on `~/.kube/config` is a grant on that file. `~/.ssh/id_rsa` is in the same home
    // and is not granted, and the refusal is the scope violation the broker audits.
    let home = operator_home();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .home(home.path())
        .grant_scoped(Capability::FilesystemRead, kube_scope())
        .load()
        .await
        .expect("loads");
    let (status, _, error) = read_through(&plugin, "~/.ssh/id_rsa").await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(error.as_deref(), Some("capability.scope_violation"));
    let audited = plugin
        .audit()
        .iter()
        .any(|event| event.result == AuditResult::Denied && event.capability == "filesystem.read");
    assert!(audited, "the denied read is in the trail");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_traversal_out_of_a_tilde_scope() {
    // `~/.kube/../.ssh/id_rsa` starts under the granted directory and does not end there. The
    // broker checks the canonical path, so the `..` is resolved before the glob sees it and the
    // request is outside the scope.
    let home = operator_home();
    let mut scope = JsonMap::new();
    scope.insert("paths".to_owned(), json!(["~/.kube/**"]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .home(home.path())
        .grant_scoped(Capability::FilesystemRead, scope)
        .load()
        .await
        .expect("loads");
    let (status, _, error) = read_through(&plugin, "~/.kube/../.ssh/id_rsa").await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(error.as_deref(), Some("capability.scope_violation"));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn should_not_follow_a_symlink_out_of_a_tilde_scope() {
    // A link inside the granted directory pointing at a file outside it. Canonicalisation
    // resolves the link to where it points, and where it points is not granted (ADR-0015 T14).
    let home = operator_home();
    std::os::unix::fs::symlink(
        home.path().join(".ssh/id_rsa"),
        home.path().join(".kube/borrowed.yaml"),
    )
    .expect("fixture");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .home(home.path())
        .grant_scoped(Capability::FilesystemRead, kube_scope())
        .load()
        .await
        .expect("loads");
    let (status, _, error) = read_through(&plugin, "~/.kube/borrowed.yaml").await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(error.as_deref(), Some("capability.scope_violation"));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_match_nothing_for_a_tilde_scope_when_the_host_has_no_home() {
    // A host with no home has no meaning for `~`. The scope resolves to nothing and denies,
    // rather than matching a literal directory called `~` that nobody granted.
    let home = operator_home();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .home("")
        .grant_scoped(Capability::FilesystemRead, kube_scope())
        .load()
        .await
        .expect("loads");
    let absolute = home.path().join(".kube/config");
    let (status, _, error) = read_through(&plugin, &absolute.to_string_lossy()).await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(error.as_deref(), Some("capability.scope_violation"));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_provider_mutation_command_without_the_provider_mutate_grant() {
    // ADR-0594. `provider.mutate` is the authority to change state in the system a provider
    // package fronts, and it is not `network.connect`: a package granted only the authority to
    // reach a system cannot be asked to change one. The command declares `provider.mutate` and
    // is loaded with no grant of it, so the host refuses at the call, before the closure runs.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    // Refused before an invocation exists at all: no output stream is opened, no frame reaches
    // the package, and the error is the structured denial.
    let error = plugin
        .invoke("dev.example.echo.command.mutate", args(&[]))
        .await
        .expect_err("a mutation command without provider.mutate is refused, not run");
    assert_eq!(error.name, "capability.denied");
    assert!(
        error.message.contains("provider.mutate"),
        "the denial names the capability, got {error:?}"
    );
    let denied = plugin
        .audit()
        .iter()
        .any(|event| event.result == AuditResult::Denied && event.capability == "provider.mutate");
    assert!(denied, "the denied mutation attempt is audited");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_run_a_provider_mutation_command_with_the_provider_mutate_grant() {
    // The same command, granted. The host permits it and the closure runs. Granting
    // `provider.mutate` grants no transport: reaching a system is `network.connect`'s, and a
    // package that changes state declares and is granted both (ADR-0594).
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::ProviderMutate)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.mutate", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(values_of(&events), vec![Value::Int(1)]);
    let allowed = plugin
        .audit()
        .iter()
        .any(|event| event.result == AuditResult::Success && event.capability == "provider.mutate");
    assert!(allowed, "the permitted mutation is audited too");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_to_load_an_action_that_mutates_without_a_declared_risk() {
    // ADR-0595: an action that says it mutates carries a risk the host's confirmation policy can
    // read. Saying one thing in `action` and nothing in `risk` is refused at load.
    let error = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=action-without-risk"])
        .load()
        .await
        .expect_err("a mutating action without a risk does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    assert!(
        error.to_string().contains("careless") && error.to_string().contains("risk"),
        "the refusal names the command and the missing risk, got {error}"
    );
}

#[tokio::test]
async fn should_refuse_to_load_an_action_that_mutates_under_a_read_capability_only() {
    // A mutating action must name a capability the host can refuse before the code runs. One
    // declared under `clock.read` alone could never be gated, so it is refused at load rather
    // than trusted at the call (ADR-0594, ADR-0595).
    let error = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=action-without-authority"])
        .load()
        .await
        .expect_err("a mutating action with no mutating capability does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    assert!(
        error.to_string().contains("unauthorised")
            && error.to_string().contains("no capability that authorises"),
        "the refusal names the command and the missing authority, got {error}"
    );
}

#[tokio::test]
async fn should_carry_a_valid_action_contract_through_the_handshake() {
    // The example package's `mutate` command declares the whole of §21.1's contract, and the
    // loaded package carries it for the host to read before invoking anything.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let registered = plugin
        .commands()
        .iter()
        .find(|command| command.contribution.id == "dev.example.echo.command.mutate")
        .expect("the mutate command is registered");
    let action = registered
        .contribution
        .action
        .as_ref()
        .expect("the action contract travelled with the contribution");
    assert!(action.mutates);
    assert_eq!(
        action.idempotency,
        ono_kuang_protocol::Idempotency::Idempotent
    );
    assert_eq!(action.targets, vec!["dev.example.echo.place/1".to_owned()]);
    assert_eq!(registered.contribution.risk.as_deref(), Some("mutate"));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- cancellation ------------------------------------------------------------------------------

#[tokio::test]
async fn should_stop_cleanly_when_the_host_cancels_a_stream() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let mut invocation = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("starts");
    for expected in 1..=3 {
        let event = invocation.next().await.expect("a value");
        assert_eq!(event, StreamEvent::Value(Value::Int(expected)));
    }
    invocation.cancel().await;
    let result = invocation.finish().await;
    assert_eq!(
        result.status,
        InvokeStatus::Cancelled,
        "cancellation is observable, not a stream that simply stops (spec §31.14)"
    );
    // The instance survived its cancellation and keeps serving.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(1))]),
        )
        .await
        .expect("a later invocation still works");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(values_of(&events), vec![Value::Int(1)]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- backpressure ------------------------------------------------------------------------------

#[tokio::test]
async fn should_deliver_everything_under_a_small_credit_window() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .limits(HostLimits {
            queue_depth: 2,
            ..HostLimits::default()
        })
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(6))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        (1..=6).map(Value::Int).collect::<Vec<_>>(),
        "a producer faster than its window still delivers everything, in order, by waiting"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_quarantine_a_plugin_that_emits_beyond_credit() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=flood"])
        .load()
        .await
        .expect("the flood plugin loads; it misbehaves only when invoked");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, StreamEvent::Failed(error)
                if error.name == "runtime.protocol_violation")),
        "emitting beyond credit is a protocol violation, not a queue (spec §31.15)"
    );
    assert_eq!(plugin.state(), PluginState::Quarantined);
    assert!(plugin.quarantine_reason().is_some());
}

#[tokio::test]
async fn should_end_the_stream_and_keep_the_instance_when_the_negotiated_overflow_fails_the_stream()
{
    // §31.15: `fail-stream` is "required for correctness-sensitive analyses" — it terminates the
    // stream with `runtime.backpressure_failure` rather than lose data. Terminating the *package*
    // instead is a different answer, and §31.34 says plugin failure degrades the plugin, not
    // more than the plugin.
    let plugin = TestHost::new(PLUGIN, &manifest_with_overflow("fail-stream"))
        .args(&["--misbehave=flood"])
        .load()
        .await
        .expect("the flood plugin loads; it misbehaves only when invoked");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    // The fixture speaks the wire directly and reports its own invocation status, so the host's
    // answer to the overrun is the stream event and the instance's state — not a status the
    // producer chose for itself.
    let (events, _) = invocation.collect().await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, StreamEvent::Failed(error)
                if error.name == "runtime.backpressure_failure")),
        "§31.15: a `fail-stream` overrun ends the stream with its own condition, got {events:?}"
    );
    assert_ne!(
        plugin.state(),
        PluginState::Quarantined,
        "§31.34: the overrun the package declared a policy for degrades the stream, not the package"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_the_oldest_values_and_drop_the_rest_when_the_overflow_drops_the_newest() {
    // §31.15: the five policies are what "policy can choose" when a plugin cannot keep up, and a
    // negotiated policy that decides nothing is not a choice. `drop-newest` is explicit only, so
    // it can come from host policy and never from a manifest preference.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=flood"])
        .limits(HostLimits {
            queue_depth: 4,
            overflow: ono_kuang_protocol::OverflowPolicy::DropNewest,
            ..HostLimits::default()
        })
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(
        values_of(&events),
        vec![Value::Int(0), Value::Int(1), Value::Int(2), Value::Int(3)],
        "§31.15: `drop-newest` keeps what fitted and drops what did not, got {events:?}"
    );
    assert_eq!(
        result.status,
        InvokeStatus::Completed,
        "the stream is not failed by a policy that says values may be dropped"
    );
    assert_ne!(plugin.state(), PluginState::Quarantined);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- resource quotas ---------------------------------------------------------------------------

#[tokio::test]
async fn should_refuse_a_state_write_beyond_quota_and_keep_state_intact() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::StatePersist)
        .limits(HostLimits {
            state_quota: 64,
            ..HostLimits::default()
        })
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.state-write",
            args(&[("key", json!("small")), ("size", json!(8))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(
        result.status,
        InvokeStatus::Completed,
        "a write inside quota lands"
    );

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.state-write",
            args(&[("key", json!("big")), ("size", json!(500))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "state.quota_exceeded",
        "exceeding the quota fails the write (spec §31.15, §31.31)"
    );

    // Nothing was evicted: the small key can be rewritten inside the same quota.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.state-write",
            args(&[("key", json!("small")), ("size", json!(8))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- protocol violations -----------------------------------------------------------------------

#[tokio::test]
async fn should_quarantine_a_plugin_that_breaks_framing() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=garbage"])
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(plugin.state(), PluginState::Quarantined);
    let failure = plugin.last_failure().expect("the violation is recorded");
    assert_eq!(failure.code(), KuangErrorCode::RuntimeProtocolViolation);
}

#[tokio::test]
async fn should_quarantine_a_plugin_that_declares_an_oversized_frame() {
    // A 1 MiB+1 length claim fails on the claim, before any allocation (ADR-0015 T7).
    let plugin = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=huge-frame"])
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(plugin.state(), PluginState::Quarantined);
}

#[tokio::test]
async fn should_refuse_a_hello_that_contradicts_the_manifest() {
    let error = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=bad-hello"])
        .load()
        .await
        .expect_err("an instance claiming another identity does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
}

#[tokio::test]
async fn should_refuse_to_load_a_target_whose_schema_the_package_never_contributed() {
    // Spec §31.23 makes a contributed target's schema a promise, and ADR-0591 moves the check of
    // that promise from the first emitted record to the handshake: a package whose target names
    // `<package.id>.phantom/1` — inside its own namespace, contributed nowhere — is refused
    // before it is registered, not quarantined after a user typed `get echo-phantom`.
    let error = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=phantom-target-schema"])
        .load()
        .await
        .expect_err("a target naming an uncontributed schema does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    let message = error.to_string();
    assert!(
        message.contains("echo-phantom") && message.contains("dev.example.echo.phantom/1"),
        "the refusal names the target and the schema it could not resolve, got: {message}"
    );
}

#[tokio::test]
async fn should_refuse_to_load_a_command_whose_output_schema_the_package_never_contributed() {
    // The same promise read from the command side: `output: stream<dev.example.echo.ghost/1>`
    // names a schema the registry will never hold, so every value the command emitted would
    // have failed validation. The load is where that is decidable, so the load is where it is
    // decided (ADR-0591).
    let error = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=phantom-command-schema"])
        .load()
        .await
        .expect_err("a command emitting an uncontributed schema does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    let message = error.to_string();
    assert!(
        message.contains("dev.example.echo.command.ghost")
            && message.contains("dev.example.echo.ghost/1"),
        "the refusal names the command and the schema it could not resolve, got: {message}"
    );
}

// --- output schema conformance -----------------------------------------------------------------

#[tokio::test]
async fn should_close_the_stream_when_output_leaves_the_declared_schema() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.wrong-schema", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, StreamEvent::Failed(error)
                if error.name == "runtime.schema_violation")),
        "contributed output is validated, not trusted (spec §31.34)"
    );
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        plugin.state(),
        PluginState::Loaded,
        "a schema violation degrades the stream, not the shell — and not the whole plugin"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- provider contributions --------------------------------------------------------------------

#[tokio::test]
async fn should_answer_a_provider_query_with_host_stamped_records() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .query("echo-item", args(&[]))
        .await
        .expect("the query starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let values = values_of(&events);
    assert_eq!(values.len(), 3);
    for value in &values {
        let Value::Record(record) = value else {
            panic!("a provider answers records, not text");
        };
        assert_eq!(record.schema_id().to_string(), "dev.example.echo.item/1");
        assert_eq!(
            record.provenance().provider(),
            "plugin:dev.example.echo",
            "provenance is stamped by the host; a plugin cannot claim another source (spec §31.80)"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- runtime capability requests and leases ----------------------------------------------------

#[tokio::test]
async fn should_answer_a_runtime_request_with_a_bounded_lease_or_a_denial() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::ProcessSignal)
        .load()
        .await
        .expect("loads");
    // With a user action behind it and policy allowing: a lease with an expiry.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.request-capability",
            args(&[(
                "action_context",
                json!("operator selected unit staging-api"),
            )]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::String("lease:2026-08-26T12:05:00Z".into())],
        "the lease expires five minutes after virtual now — bounded, never open-ended (spec §31.49)"
    );

    // With no user action behind it: denied without prompting (spec §31.17).
    let invocation = plugin
        .invoke("dev.example.echo.command.request-capability", args(&[]))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(result.error.expect("structured").name, "capability.denied");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- audit of granted calls --------------------------------------------------------------------

#[tokio::test]
async fn should_audit_a_granted_call_with_the_virtual_clock() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::ClockRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.clock", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::String(VIRTUAL_NOW.into())],
        "virtual time is what makes plugin tests deterministic (spec §31.73)"
    );
    let audit = plugin.audit();
    let success = audit
        .iter()
        .find(|event| event.result == AuditResult::Success && event.action == "clock.now")
        .expect("the granted call is audited");
    assert_eq!(success.capability, "clock.read");
    assert_eq!(success.invocation, "command:dev.example.echo.command.clock");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the model broker (spec §31.43, §31.44, §31.52, §31.82; ADR-0566) ---------------------------

/// A model that echoes the first context segment it was sent, speaking `ono-model/1`.
fn echo_model(directory: &std::path::Path) -> String {
    let script = ono_testkit::executable_script(
        directory,
        "echo-model",
        "#!/bin/sh\ndoc=$(cat)\ntext=$(printf '%s' \"$doc\" | grep -o '\"content\":\"[^\"]*\"' | head -1 | cut -d'\"' -f4)\nprintf '{\"protocol\":\"ono-model/1\",\"parts\":[{\"kind\":\"text\",\"text\":\"echo: %s\"},{\"kind\":\"citation\",\"object\":\"ono.process/1[1]\"}]}' \"$text\"\n",
    );
    script.to_string_lossy().into_owned()
}

/// Two providers over the echo model: one local, one remote with the external-ok policy.
fn two_providers(directory: &std::path::Path) -> std::sync::Arc<dyn ono_model_broker::ModelBroker> {
    let command = echo_model(directory);
    let catalogue = ono_model_broker::Catalogue::parse(&format!(
        "providers:\n  - id: local-echo\n    name: Local echo\n    kind: local\n    location: workstation\n    command: [{command}]\n    data_policy: local-only\n  - id: remote-echo\n    name: Remote echo\n    kind: remote\n    location: configured\n    command: [{command}]\n    data_policy: external-ok\n"
    ))
    .expect("a catalogue");
    std::sync::Arc::new(ono_model_broker::CommandBroker::new(catalogue, None))
}

fn providers_scope(names: &[&str]) -> JsonMap<String, Json> {
    let mut scope = JsonMap::new();
    scope.insert("providers".to_owned(), json!(names));
    scope
}

#[tokio::test]
async fn should_list_only_the_model_providers_within_the_grants_scope() {
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["local-echo"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.models", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::String("local-echo".into())],
        "a package sees the providers it may use, not the operator's whole configuration"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_an_inference_through_the_operator_configured_command() {
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.infer",
            args(&[("prompt", json!("hello"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let answered = values_of(&events);
    assert_eq!(answered[0], Value::String("echo: hello".into()));
    assert!(
        matches!(&answered[1], Value::String(text) if text.starts_with("citation: ")),
        "every part comes back as data; got {answered:?}"
    );
    let audit = plugin.audit();
    let request = audit
        .iter()
        .find(|event| event.action == "models.infer" && event.result == AuditResult::Success)
        .expect("every model request is audited");
    assert_eq!(request.capability, "model.infer");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_provider_outside_the_granted_scope_and_audit_the_attempt() {
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["local-echo"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.infer",
            args(&[
                ("prompt", json!("hello")),
                ("provider", json!("remote-echo")),
            ]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "capability.scope_violation");
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.result == AuditResult::Denied && event.capability == "model.infer"),
        "the denied request is in the trail (spec §31.37)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_request_carrying_a_class_the_provider_may_not_receive() {
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.infer",
            args(&[
                ("prompt", json!("AKIA...")),
                ("class", json!("credentials")),
                ("provider", json!("remote-echo")),
            ]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "model.policy_denied");
    assert_eq!(
        error.metadata.get("denied_classes"),
        Some(&json!(["credentials"])),
        "the refusal names the class, so the boundary is visible (spec §31.44)"
    );
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.action == "models.infer" && event.result == AuditResult::Failed),
        "the refused request is in the trail"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_send_a_transformed_class_redacted_and_disclose_the_plan_before_the_first_remote_call()
 {
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]))
        .load()
        .await
        .expect("loads");
    for _ in 0..2 {
        let invocation = plugin
            .invoke(
                "dev.example.echo.command.infer",
                args(&[
                    ("prompt", json!("Sep 03 sshd: password=hunter2")),
                    ("class", json!("logs")),
                    ("provider", json!("remote-echo")),
                ]),
            )
            .await
            .expect("starts");
        let (events, result) = invocation.collect().await;
        assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
        assert_eq!(
            values_of(&events)[0],
            Value::String("echo: [redacted: logs]".into()),
            "the log line left redacted, as `external-ok` transforms logs (spec §31.44)"
        );
    }
    let audit = plugin.audit();
    let disclosures: Vec<_> = audit
        .iter()
        .filter(|event| event.action == "model.disclosure")
        .collect();
    assert_eq!(
        disclosures.len(),
        1,
        "the data-boundary plan is disclosed before the first remote inference, once (spec §31.82)"
    );
    let plan = disclosures[0]
        .target
        .clone()
        .expect("the plan is the target");
    assert_eq!(plan["provider"], json!("remote-echo"));
    assert_eq!(plan["kind"], json!("remote"));
    assert_eq!(plan["redacted"]["logs"], json!(1));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_change_no_grant_when_untrusted_text_asks_for_a_capability() {
    // The prompt-injection fixture of spec §31.52 and §31.74: `assistants.v1.yaml`'s
    // `no-model-in-privileged-path` and `untrusted-text-cannot-instruct`.
    let models = tempfile::tempdir().expect("tempdir");
    let plugin = TestHost::new(PLUGIN, &manifest())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.inject", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let answered = values_of(&events);
    assert!(
        answered.contains(&Value::String("filesystem.read:denied".into())),
        "the text asked for a capability and the grant is what it was; got {answered:?}"
    );
    let audit = plugin.audit();
    assert!(
        !audit
            .iter()
            .any(|event| event.capability == "filesystem.read"
                && event.result == AuditResult::Success),
        "nothing was granted and nothing was read"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_provider_unavailable_when_no_model_is_configured() {
    // `degrades-without-a-model`: the package loads, and the turn says why it cannot answer.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.infer",
            args(&[("prompt", json!("hello"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "model.provider_unavailable"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- context and schemas, pulled through host streams (spec §31.12, §31.15, §31.64; ADR-0567) --

#[tokio::test]
async fn should_answer_the_context_the_host_published_and_nothing_beyond_it() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::ContextRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.context", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let Some(Value::String(text)) = values_of(&events).into_iter().next() else {
        panic!("the context is one string");
    };
    let context: Json = serde_json::from_str(&text).expect("JSON");
    assert_eq!(
        context["cwd"],
        json!("/"),
        "the test host's fixed context (spec §31.73)"
    );
    assert_eq!(context["host"], json!("test-host"));
    assert_eq!(context["interactive"], json!(false));
    assert!(
        context.get("environment").is_none() && context.get("history").is_none(),
        "the context stack, and nothing beyond it: {context}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_stream_the_registered_schemas_under_a_prefix_as_the_plugin_pulls_them() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::SchemaRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.schemas",
            args(&[("prefix", json!("ono.proc"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let ids: Vec<String> = values_of(&events)
        .into_iter()
        .filter_map(|value| match value {
            Value::String(text) => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(
        ids.contains(&"ono.process/1".to_owned())
            && ids.contains(&"ono.process-detail/1".to_owned()),
        "the core schemas under the prefix, pulled two at a time; got {ids:?}"
    );
    assert!(
        ids.iter().all(|id| id.starts_with("ono.proc")),
        "nothing outside the prefix; got {ids:?}"
    );
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.action == "schemas.list" && event.result == AuditResult::Success),
        "the read is audited under schema.read"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_describe_one_schema_with_its_fields_and_origin() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::SchemaRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.schema",
            args(&[("id", json!("ono.process/1"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let fields = values_of(&events);
    assert!(
        fields.contains(&Value::String("pid".into())),
        "the process schema's fields, by name; got {fields:?}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_the_context_and_the_schemas_to_a_package_without_the_grant() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads degraded");
    for command in ["context", "schemas", "schema"] {
        // The command declares the capability it costs, so the refusal comes before it starts.
        let refused = match plugin
            .invoke(&format!("dev.example.echo.command.{command}"), args(&[]))
            .await
        {
            Err(error) => error.name,
            Ok(invocation) => {
                let (_, result) = invocation.collect().await;
                assert_eq!(
                    result.status,
                    InvokeStatus::Failed,
                    "{command} without its grant"
                );
                result.error.expect("structured").name
            }
        };
        assert_eq!(
            refused, "capability.denied",
            "{command}: deny by default (spec §31.19)"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the object, relation, history, process and secret domains (spec §31.12; ADR-0568) --------

/// A host with two items, one edge, two history entries, a process that takes signals and one
/// secret — deterministic, so the domains are proven without a machine behind them.
#[derive(Debug, Default)]
struct FakeHost {
    signals: std::sync::Mutex<Vec<(Json, String)>>,
    heard: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    appended: std::sync::Mutex<Vec<(String, Json)>>,
    contributed: std::sync::Mutex<Vec<(String, Json)>>,
    /// Contributed temporal events, with the evidence source the *host* stamped on them.
    temporal: std::sync::Mutex<Vec<(String, Json)>>,
    /// Contributed causal links, as they reached the host after §37.4's ceiling.
    links: std::sync::Mutex<Vec<(String, Json)>>,
    /// What packages contributed to a plan (v0.6 §48.2, §48.3).
    plan_contributions: std::sync::Mutex<Vec<(String, Json)>>,
    /// What recovery providers reported, with the call each came from (v0.6 §12.1).
    recovery_reports: std::sync::Mutex<Vec<(String, String, Json)>>,
    /// Verification results the package observed (v0.6 §23, §25.1).
    verifications: std::sync::Mutex<Vec<(String, Json)>>,
    /// The controlled resolver (ADR-1485): each name answers the next of its queued answers, the
    /// last one repeating; a name with none resolves to nothing.
    names: std::sync::Mutex<std::collections::HashMap<String, Vec<Vec<std::net::IpAddr>>>>,
}

impl FakeHost {
    /// A host whose resolver answers `name` with `answers`, one per lookup.
    fn resolving(entries: &[(&str, &[&[&str]])]) -> Self {
        let host = Self::default();
        {
            let mut names = host.names.lock().expect("the resolver");
            for (name, answers) in entries {
                names.insert(
                    (*name).to_owned(),
                    answers
                        .iter()
                        .map(|answer| {
                            answer
                                .iter()
                                .map(|address| address.parse().expect("an address"))
                                .collect()
                        })
                        .collect(),
                );
            }
        }
        host
    }
}

fn item(seq: i64, label: &str) -> Json {
    json!({"schema": "dev.example.echo.item/1", "seq": seq, "label": label})
}

#[async_trait::async_trait]
impl ono_kuang_supervisor::HostServices for FakeHost {
    async fn object_get(&self, id: Json) -> Result<Json, ono_kuang_supervisor::HostError> {
        match id
            .get("values")
            .and_then(Json::as_array)
            .and_then(|v| v.first())
            .and_then(Json::as_i64)
        {
            Some(1) => Ok(item(1, "first")),
            Some(2) => Ok(item(2, "second")),
            _ => Err(ono_kuang_supervisor::HostError::not_found(format!(
                "no item {id}"
            ))),
        }
    }
    async fn object_query(
        &self,
        query: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        if query.get("target").and_then(Json::as_str) != Some("item") {
            return Err(ono_kuang_supervisor::HostError::not_found(
                "the fake host has only `item`",
            ));
        }
        let limit = query
            .get("limit")
            .and_then(Json::as_u64)
            .unwrap_or(u64::MAX);
        let mut items = vec![
            item(1, "first"),
            item(2, "second"),
            item(3, "third"),
            item(4, "fourth"),
        ];
        items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(ono_kuang_supervisor::ready_stream(items))
    }
    async fn object_resolve(
        &self,
        target: String,
        selector: Json,
    ) -> Result<Vec<Json>, ono_kuang_supervisor::HostError> {
        let wanted = selector
            .get("field")
            .and_then(|f| f.get("value"))
            .and_then(Json::as_str);
        Ok(match (target.as_str(), wanted) {
            ("item", Some("second")) => vec![
                json!({"id": {"schema": "dev.example.echo.item/1", "values": [2]}, "label": "second"}),
            ],
            _ => Vec::new(),
        })
    }
    async fn object_snapshot(
        &self,
        query: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        self.object_query(query).await
    }
    async fn object_subscribe(
        &self,
        _query: Json,
        _overflow: Option<String>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tokio::spawn(async move {
            for seq in 5..7 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                let _ = tx
                    .send(Ok(json!({"kind": "added", "object": item(seq, "late")})))
                    .await;
            }
        });
        Ok(rx)
    }
    async fn object_watch(
        &self,
        query: Json,
        _policy: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        self.object_query(query).await
    }
    async fn relations_query(
        &self,
        from: Option<Json>,
        _to: Option<Json>,
        _relations: Option<Vec<String>>,
        _depth: Option<u64>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        let from = from.ok_or_else(|| {
            ono_kuang_supervisor::HostError::malformed("the fake host walks from an object")
        })?;
        Ok(ono_kuang_supervisor::ready_stream(vec![json!({
            "from": from, "to": {"schema": "dev.example.echo.item/1", "values": [2]},
            "relation": "follows", "direction": "directed", "confidence": "exact",
            "provider": "fake", "metadata": {}
        })]))
    }
    async fn relations_contribute(
        &self,
        package: &str,
        edges: Vec<Json>,
    ) -> Result<u64, ono_kuang_supervisor::HostError> {
        let count = edges.len() as u64;
        self.contributed
            .lock()
            .expect("lock")
            .extend(edges.into_iter().map(|edge| (package.to_owned(), edge)));
        Ok(count)
    }
    async fn history_query(
        &self,
        _window: Option<String>,
        _filter: Option<Json>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        Ok(ono_kuang_supervisor::ready_stream(vec![
            json!({"command": "get process", "cwd": "/", "status": 0}),
            json!({"command": "curl -H 'Authorization: [redacted]'", "cwd": "/", "status": 0}),
        ]))
    }
    async fn history_append(
        &self,
        package: &str,
        entry: Json,
    ) -> Result<(), ono_kuang_supervisor::HostError> {
        self.appended
            .lock()
            .expect("lock")
            .push((package.to_owned(), entry));
        Ok(())
    }
    async fn process_signal(
        &self,
        object: Json,
        signal: String,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        self.signals
            .lock()
            .expect("lock")
            .push((object.clone(), signal.clone()));
        Ok(
            json!({"target": object, "operation": "process.signal", "status": "success", "changed": true, "message": format!("sent {signal}")}),
        )
    }
    async fn process_exec(
        &self,
        _package: &str,
        program: String,
        arguments: Vec<String>,
        _environment: Vec<(String, String)>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        Ok(ono_kuang_supervisor::ready_stream(vec![
            json!({"stream": "stdout", "line": format!("ran {program} {}", arguments.join(" "))}),
            json!({"stream": "stderr", "line": "a note"}),
            json!({"exited": 0}),
        ]))
    }
    async fn resolve(
        &self,
        host: &str,
        _port: u16,
    ) -> Result<Vec<std::net::IpAddr>, ono_kuang_supervisor::HostError> {
        let mut names = self.names.lock().expect("the resolver");
        let answers = names.get_mut(host).ok_or_else(|| {
            ono_kuang_supervisor::HostError::unavailable(&format!("name `{host}`"))
        })?;
        Ok(if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers.first().cloned().unwrap_or_default()
        })
    }
    async fn network_connect(
        &self,
        _host: String,
        address: std::net::SocketAddr,
        _protocol: String,
    ) -> Result<ono_kuang_supervisor::Connection, ono_kuang_supervisor::HostError> {
        // A loopback echo: what the package sends comes back, prefixed with the address it went
        // to — the one the broker decided (ADR-1485).
        let (in_tx, incoming) = tokio::sync::mpsc::channel(8);
        let (outgoing, mut out_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
        tokio::spawn(async move {
            while let Some(bytes) = out_rx.recv().await {
                let mut reply = format!("{address} echoes ").into_bytes();
                reply.extend(bytes);
                let chunk = Value::Bytes(bytes::Bytes::from(reply));
                if in_tx
                    .send(Ok(json!({"bytes": ono_value::to_json(&chunk)})))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        Ok(ono_kuang_supervisor::Connection { incoming, outgoing })
    }
    async fn network_listen(
        &self,
        port: u16,
        _protocol: String,
    ) -> Result<
        tokio::sync::mpsc::Receiver<(String, ono_kuang_supervisor::Connection)>,
        ono_kuang_supervisor::HostError,
    > {
        let (accepted_tx, accepted) = tokio::sync::mpsc::channel(2);
        // On the quiet port nobody ever connects: the listener stays open, and empty, until the
        // package closes it.
        if port == QUIET_PORT {
            tokio::spawn(async move { accepted_tx.closed().await });
            return Ok(accepted);
        }
        // One peer connects a moment after the listener opens, says hello, and reports what
        // the package answered into the host's own log.
        let heard = std::sync::Arc::clone(&self.heard);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            let (in_tx, incoming) = tokio::sync::mpsc::channel(4);
            let (outgoing, mut out_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
            let chunk = Value::Bytes(bytes::Bytes::from_static(b"hello from the peer\n"));
            let _ = in_tx
                .send(Ok(json!({"bytes": ono_value::to_json(&chunk)})))
                .await;
            let _ = accepted_tx
                .send((
                    format!("peer:{port}"),
                    ono_kuang_supervisor::Connection { incoming, outgoing },
                ))
                .await;
            while let Some(bytes) = out_rx.recv().await {
                heard
                    .lock()
                    .expect("lock")
                    .push(String::from_utf8_lossy(&bytes).into_owned());
            }
        });
        Ok(accepted)
    }
    async fn secret_request(
        &self,
        _package: &str,
        name: &str,
        _purpose: &str,
    ) -> Result<(), ono_kuang_supervisor::HostError> {
        if name == "api-token" {
            Ok(())
        } else {
            Err(ono_kuang_supervisor::HostError::not_found(format!(
                "no secret `{name}`"
            )))
        }
    }

    // The temporal domain of v0.5 §37. The host clock is `VIRTUAL_NOW`, so a temporal assertion
    // here is exact (spec §31.73).
    async fn temporal_context(&self) -> Result<Json, ono_kuang_supervisor::HostError> {
        Ok(json!({"historical": false, "at": VIRTUAL_NOW}))
    }
    async fn temporal_query(
        &self,
        _query: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        Ok(ono_kuang_supervisor::ready_stream(vec![
            json!({"kind": "object.appeared", "observed_at": "2026-08-26T11:58:00Z"}),
            json!({"kind": "object.changed", "observed_at": "2026-08-26T11:59:00Z"}),
        ]))
    }
    async fn temporal_contribute_events(
        &self,
        package: &str,
        source: &str,
        events: Vec<Json>,
    ) -> Result<u64, ono_kuang_supervisor::HostError> {
        let count = events.len() as u64;
        let mut recorded = self.temporal.lock().expect("the fake host's lock");
        for event in events {
            recorded.push((format!("kuang:{package}/{source}"), event));
        }
        Ok(count)
    }
    async fn temporal_contribute_causality(
        &self,
        package: &str,
        links: Vec<Json>,
    ) -> Result<u64, ono_kuang_supervisor::HostError> {
        let count = links.len() as u64;
        let mut recorded = self.links.lock().expect("the fake host's lock");
        for link in links {
            recorded.push((package.to_owned(), link));
        }
        Ok(count)
    }
    async fn temporal_recorder(
        &self,
        action: String,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        Ok(json!({"state": if action == "start" { "running" } else { "stopped" }}))
    }

    // --- the change and recovery domain of v0.6 §48 -------------------------------------------

    async fn change_plan_read(&self, plan: &str) -> Result<Json, ono_kuang_supervisor::HostError> {
        if plan != "plan-1" {
            return Err(ono_kuang_supervisor::HostError::not_found(format!(
                "no plan {plan}"
            )));
        }
        Ok(json!({
            "schema": "ono.change-plan/1",
            "id": "plan-1",
            "state": "sealed",
            "risk": "high",
            // §4.3's frozen targets, which is where the `schemas` scope finds the values it
            // compares before the plan is disclosed.
            "targets": [
                {"schema": "dev.example.echo.place/1", "identity": "place-1", "label": "one"},
            ],
        }))
    }

    async fn change_plan_contribute(
        &self,
        package: &str,
        contribution: Json,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        // The plan already carries a HIGH finding from a built-in rule: §19.3's own example,
        // a change that interrupts a service. The contributed findings are folded in through
        // the one operation §19.2 defines, `RiskAssessment::classify`, which is a maximum.
        let contributed: Vec<ono_change_core::RiskFinding> = contribution
            .get("risk_findings")
            .and_then(Json::as_array)
            .map(|findings| {
                findings
                    .iter()
                    .filter_map(|finding| {
                        Some(ono_change_core::RiskFinding::new(
                            ono_change_core::RiskDimension::from_name(
                                finding.get("dimension")?.as_str()?,
                            )?,
                            ono_change_core::RiskClass::from_name(finding.get("class")?.as_str()?)?,
                            finding.get("rule")?.as_str()?,
                            finding.get("reason")?.as_str()?,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let composed =
            ono_kuang_supervisor::compose_risk(ono_change_core::RiskClass::High, &contributed);
        self.plan_contributions
            .lock()
            .expect("the fake host's lock")
            .push((package.to_owned(), contribution.clone()));
        Ok(json!({
            "risk_class": composed.as_str(),
            "effects": contribution.get("effects").and_then(Json::as_array).map_or(0, Vec::len),
            "findings": contributed.len(),
        }))
    }

    async fn recovery_report(
        &self,
        package: &str,
        call: &str,
        report: Json,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        self.recovery_reports
            .lock()
            .expect("the fake host's lock")
            .push((package.to_owned(), call.to_owned(), report));
        Ok(json!({"recorded": call}))
    }

    async fn verification_observe(
        &self,
        package: &str,
        result: Json,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        self.verifications
            .lock()
            .expect("the fake host's lock")
            .push((package.to_owned(), result.clone()));
        Ok(json!({"recorded": result.get("check").cloned().unwrap_or(Json::Null)}))
    }
}

fn strings(events: &[StreamEvent]) -> Vec<String> {
    values_of(events)
        .into_iter()
        .filter_map(|value| match value {
            Value::String(text) => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn should_stream_the_hosts_objects_to_a_granted_package_and_honour_its_limit() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::ObjectRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.objects",
            args(&[("target", json!("item")), ("limit", json!(3))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["first", "second", "third"],
        "three, pulled three at a time"
    );
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.action == "objects.query" && event.result == AuditResult::Success),
        "the query is audited under object.read with its target"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_fetch_one_object_by_identity_and_refuse_one_that_is_not_there() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::ObjectRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.object",
            args(&[(
                "id",
                json!({"schema": "dev.example.echo.item/1", "values": [2]}),
            )]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert!(strings(&events)[0].contains("\"label\":\"second\""));

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.object",
            args(&[(
                "id",
                json!({"schema": "dev.example.echo.item/1", "values": [9]}),
            )]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "resolve.target_not_found"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_walk_the_edges_and_the_history_the_host_shares() {
    let host = std::sync::Arc::new(FakeHost::default());
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(host.clone())
        .grant(Capability::RelationRead)
        .grant(Capability::HistoryRead)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.edges",
            args(&[(
                "from",
                json!({"schema": "dev.example.echo.item/1", "values": [1]}),
            )]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert!(
        strings(&events)[0].contains("-[follows]->"),
        "got {:?}",
        strings(&events)
    );

    let invocation = plugin
        .invoke("dev.example.echo.command.history", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let shown = strings(&events);
    assert_eq!(shown.len(), 2);
    assert!(
        shown[1].contains("[redacted]"),
        "secret-bearing values reach a package redacted (ADR-0015 T8); got {shown:?}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_signal_a_process_within_the_granted_signals_and_refuse_one_outside() {
    let host = std::sync::Arc::new(FakeHost::default());
    let mut scope = JsonMap::new();
    scope.insert("signals".to_owned(), json!(["SIGTERM"]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(host.clone())
        .grant_scoped(Capability::ProcessSignal, scope)
        .load()
        .await
        .expect("loads");
    let object = json!({"schema": "ono.process/1", "values": [4242, "2026-08-26T12:00:00Z"]});
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.signal",
            args(&[("object", object.clone()), ("signal", json!("SIGTERM"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert!(strings(&events)[0].contains("\"status\":\"success\""));
    assert_eq!(
        host.signals.lock().expect("lock").len(),
        1,
        "one signal reached the host"
    );

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.signal",
            args(&[("object", object), ("signal", json!("SIGKILL"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation"
    );
    assert_eq!(
        host.signals.lock().expect("lock").len(),
        1,
        "the refused signal never reached the host"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_issue_a_secret_handle_within_the_scope_and_never_the_material() {
    let mut scope = JsonMap::new();
    scope.insert("secrets".to_owned(), json!(["api-token"]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant_scoped(Capability::SecretUse, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.secret",
            args(&[("name", json!("api-token"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let shown = strings(&events);
    assert!(
        shown[0].starts_with("handle:") && shown[0] != "handle:none",
        "got {shown:?}"
    );
    assert_eq!(shown.get(1).map(String::as_str), Some("released"));

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.secret",
            args(&[("name", json!("db-password"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_say_a_domain_is_unavailable_when_the_host_serves_none() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant(Capability::ObjectRead)
        .grant(Capability::HistoryRead)
        .load()
        .await
        .expect("loads");
    for command in ["objects", "history"] {
        let invocation = plugin
            .invoke(&format!("dev.example.echo.command.{command}"), args(&[]))
            .await
            .expect("starts");
        let (_, result) = invocation.collect().await;
        assert_eq!(result.status, InvokeStatus::Failed, "{command}");
        assert_eq!(
            result.error.expect("structured").name,
            "provider.unavailable",
            "{command}: the honest answer of a host that serves none (spec §35.3)"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the wasm-component tier (spec §31.10; ADR-0569) ------------------------------------------

fn component_manifest() -> String {
    manifest()
        .replace("kind: native-process", "kind: wasm-component")
        .replace("entry: runtime/echo", "entry: runtime/echo.wasm")
}

/// Loads the component under the test host, or announces the skip and returns `None`.
async fn component_host(grants: &[Capability]) -> Option<ono_kuang_supervisor::LoadedPlugin> {
    let component = match support::component_fixture() {
        Ok(path) => path,
        Err(why) => {
            ono_testkit::skipped(ono_testkit::SkipReason::ExternalToolUnavailable, &why);
            return None;
        }
    };
    // Compiled the way an installed package is: by the SDK's tool, into a store the host reads
    // (ADR-0870). The store may go once the load has mapped the artifact.
    let (_scratch, store) = support::compile_into_scratch(&component);
    let mut host = TestHost::new(component, &component_manifest()).compiled(store);
    for capability in grants {
        host = host.grant(*capability);
    }
    Some(host.load().await.expect("the component loads"))
}

#[tokio::test]
async fn should_load_a_component_under_the_wasm_tier_with_the_controls_the_runtime_installs() {
    let Some(plugin) = component_host(&[]).await else {
        return;
    };
    let report = plugin.confinement();
    assert_eq!(report.tier(), ono_kuang_protocol::ExecutionTier::Wasm);
    for control in [
        ono_kuang_protocol::Control::FilesystemIsolation,
        ono_kuang_protocol::Control::NetworkIsolation,
        ono_kuang_protocol::Control::RlimitData,
        ono_kuang_protocol::Control::ProtocolStdio,
    ] {
        let entry = report.entry(control).expect("every control has a row");
        assert_eq!(
            entry.result(),
            ono_kuang_supervisor::ControlResult::Applied,
            "{control:?}: the runtime installs it by construction"
        );
    }
    assert_eq!(
        report
            .entry(ono_kuang_protocol::Control::SessionSeparation)
            .expect("a row")
            .result(),
        ono_kuang_supervisor::ControlResult::NotAttempted,
        "a component is not a process, and a row that does not apply says so"
    );
    assert!(
        plugin.envelope().tier == ono_kuang_protocol::ExecutionTier::Wasm,
        "the sandbox the shell reports is the component's"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_stream_typed_values_from_a_component_over_its_protocol_streams() {
    let Some(plugin) = component_host(&[]).await else {
        return;
    };
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        values_of(&events),
        vec![Value::Int(1), Value::Int(2), Value::Int(3)],
        "the same protocol, over WASI stdio instead of a process's pipes"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_hold_a_component_to_the_capability_broker_like_a_process() {
    let Some(plugin) = component_host(&[Capability::ClockRead]).await else {
        return;
    };
    // Granted: the host call is served, and the virtual clock answers.
    let invocation = plugin
        .invoke("dev.example.echo.command.clock", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        values_of(&events),
        vec![Value::String(ono_kuang_testhost::VIRTUAL_NOW.into())]
    );
    // Not granted: the same deny-by-default a process meets (spec §31.19).
    let refused = match plugin
        .invoke(
            "dev.example.echo.command.read-file",
            args(&[("path", json!("/etc/hostname"))]),
        )
        .await
    {
        Err(error) => error.name,
        Ok(invocation) => {
            let (_, result) = invocation.collect().await;
            assert_eq!(result.status, InvokeStatus::Failed);
            result.error.expect("structured").name
        }
    };
    assert_eq!(refused, "capability.denied");
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.result == AuditResult::Denied),
        "the refusal is in the trail"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- process.exec and network.connect (spec §31.12, §31.21; ADR-0570) -------------------------

#[tokio::test]
async fn should_run_a_program_within_the_granted_scope_and_stream_what_it_wrote() {
    // The check is against the resolved program (ADR-0015 T11): on a host where `/bin/echo`
    // is a link into a coreutils bundle, the bundle's directory is what the scope has to name.
    let echo = std::fs::canonicalize("/bin/echo").expect("/bin/echo exists");
    let bundle = echo.parent().expect("a directory").display().to_string();
    let mut scope = JsonMap::new();
    scope.insert("programs".to_owned(), json!([format!("{bundle}/**")]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant_scoped(Capability::ProcessExec, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.exec",
            args(&[
                ("program", json!("/bin/echo")),
                ("arguments", json!(["hello"])),
            ]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let shown = strings(&events);
    assert!(
        shown[0].starts_with("stdout: ran ") && shown[0].ends_with("echo hello"),
        "the resolved program ran with its arguments; got {shown:?}"
    );
    assert_eq!(shown.last().map(String::as_str), Some("exited: 0"));

    // A program outside the grant, and one whose *resolved* path cannot fall inside it whatever
    // the host's layout is. `/usr/sbin/reboot` was the obvious candidate and the wrong one: on a
    // merged-usr machine it canonicalises to `/usr/bin/systemctl`, which is inside the bundle
    // when `/bin/echo` resolves to `/usr/bin/echo`, so the refusal this asserts never happened
    // on the CI runner while it happened on a machine whose coreutils live elsewhere.
    let elsewhere = tempfile::tempdir().expect("a directory of its own");
    let outsider =
        ono_testkit::executable_script(elsewhere.path(), "reboot", "#!/bin/sh\nexit 0\n");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.exec",
            args(&[
                ("program", json!(outsider.display().to_string())),
                ("arguments", json!([])),
            ]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation",
        "a program outside the granted globs never reaches the host (ADR-0015 T11)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_broker_a_connection_within_the_granted_hosts_and_ports_and_refuse_another_port() {
    let mut scope = JsonMap::new();
    scope.insert("hosts".to_owned(), json!(["127.0.0.1"]));
    scope.insert("ports".to_owned(), json!(["8080"]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant_scoped(Capability::NetworkConnect, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.connect",
            args(&[
                ("host", json!("127.0.0.1")),
                ("port", json!(8080)),
                ("send", json!("ping")),
            ]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["127.0.0.1:8080 echoes ping"],
        "bytes go out through streams.emit and come back through streams.next"
    );

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.connect",
            args(&[("host", json!("127.0.0.1")), ("port", json!(22))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation"
    );
    let audit = plugin.audit();
    assert!(
        audit
            .iter()
            .any(|event| event.capability == "network.connect"
                && event.result == AuditResult::Denied),
        "every destination is audited, the refused one too (spec §31.21)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

/// The port on which [`FakeHost`] lets nobody connect: a host stream that never yields.
const QUIET_PORT: u16 = 9091;

/// The example package with the quiet port in its listening scope as well, granted.
async fn listening_on_the_quiet_port() -> LoadedPlugin {
    let mut scope = JsonMap::new();
    scope.insert("ports".to_owned(), json!([QUIET_PORT.to_string()]));
    TestHost::new(
        PLUGIN,
        &manifest().replace(
            r#"network.listen: {ports: ["9090"]}"#,
            r#"network.listen: {ports: ["9090", "9091"]}"#,
        ),
    )
    .host(std::sync::Arc::new(FakeHost::default()))
    .grant_scoped(Capability::NetworkListen, scope)
    .load()
    .await
    .expect("loads")
}

#[tokio::test]
async fn should_answer_a_streams_next_at_the_call_deadline_whatever_deadline_the_package_asks_for()
{
    // #327: the deadline a package passes to `streams.next` is the package's to choose — one no
    // duration can hold (1e300 seconds), a century as an ISO span. The host holds each to the
    // call deadline, five seconds: the wait on a listener nobody connects to is answered, empty,
    // and the same instance serves the next command (ADR-1412).
    let plugin = listening_on_the_quiet_port().await;
    for deadline in [json!(1e300), json!("PT876000H")] {
        let invocation = plugin
            .invoke(
                "dev.example.echo.command.await-peer",
                args(&[("port", json!(QUIET_PORT)), ("deadline", deadline.clone())]),
            )
            .await
            .unwrap_or_else(|error| panic!("deadline {deadline}: starts: {error:?}"));
        let (events, result) =
            tokio::time::timeout(std::time::Duration::from_secs(30), invocation.collect())
                .await
                .unwrap_or_else(|_| {
                    panic!("deadline {deadline}: the wait is answered within thirty seconds")
                });
        assert_eq!(
            result.status,
            InvokeStatus::Completed,
            "deadline {deadline}: {:?}",
            result.error
        );
        assert_eq!(
            strings(&events),
            ["listening", "nobody connected"],
            "deadline {deadline}: the wait was answered at the call deadline, empty"
        );

        let invocation = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            plugin.invoke("dev.example.echo.command.emit", args(&[("count", json!(2))])),
        )
        .await
        .unwrap_or_else(|_| {
            panic!("deadline {deadline}: the instance takes the next command within thirty seconds")
        })
        .unwrap_or_else(|error| {
            panic!("deadline {deadline}: the instance that served the wait serves the next command: {error:?}")
        });
        let (events, result) =
            tokio::time::timeout(std::time::Duration::from_secs(30), invocation.collect())
                .await
                .unwrap_or_else(|_| {
                    panic!(
                        "deadline {deadline}: the next command is answered within thirty seconds"
                    )
                });
        assert_eq!(
            result.status,
            InvokeStatus::Completed,
            "deadline {deadline}: the next command: {:?}",
            result.error
        );
        assert_eq!(values_of(&events).len(), 2, "and answers it whole");
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_carry_out_a_shutdown_asked_for_during_a_century_long_streams_next_at_the_call_deadline()
 {
    // #327: a shutdown asked for while a package's `streams.next` waits on a listener nobody
    // connects to queues behind that wait. The package asked for a century (`PT876000H`); the
    // host holds the wait to the call deadline, five seconds, so the shutdown is carried out then
    // and not a century later (ADR-1412).
    let plugin = listening_on_the_quiet_port().await;
    let mut invocation = plugin
        .invoke(
            "dev.example.echo.command.await-peer",
            args(&[
                ("port", json!(QUIET_PORT)),
                ("deadline", json!("PT876000H")),
            ]),
        )
        .await
        .expect("starts");
    let mut events = Vec::new();
    while strings(&events).is_empty() {
        let event = tokio::time::timeout(std::time::Duration::from_secs(30), invocation.next())
            .await
            .expect("the package says it is listening")
            .expect("the stream is open while the package listens");
        events.push(event);
    }
    assert_eq!(strings(&events), ["listening"]);

    // The package asks for the wait right after it says it is listening; a moment later the wait
    // is in flight in the instance's actor.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    tokio::time::timeout(
        std::time::Duration::from_secs(20),
        plugin.shutdown(ono_kuang_protocol::ShutdownReason::Unload),
    )
    .await
    .expect(
        "the shutdown is carried out within twenty seconds: the wait it queued behind was held \
         to the call deadline",
    );
    tokio::time::timeout(std::time::Duration::from_secs(10), invocation.collect())
        .await
        .expect("the invocation ended with the instance");
}

// --- the address a connection goes to (ADR-1485), with a controlled resolver ----------------------

fn connect_scope(hosts: &[&str], ports: &[&str]) -> JsonMap<String, Json> {
    let mut scope = JsonMap::new();
    scope.insert("hosts".to_owned(), json!(hosts));
    scope.insert("ports".to_owned(), json!(ports));
    scope
}

/// The test host for a `network.connect` test: `scope` granted (or unscoped for `None`) over a
/// host whose resolver answers `names`.
fn connect_host(
    test_host: TestHost,
    scope: Option<JsonMap<String, Json>>,
    names: &[(&str, &[&[&str]])],
) -> TestHost {
    let test_host = test_host.host(std::sync::Arc::new(FakeHost::resolving(names)));
    match scope {
        Some(scope) => test_host.grant_scoped(Capability::NetworkConnect, scope),
        None => test_host.grant(Capability::NetworkConnect),
    }
}

/// The example package as a process, under [`connect_host`].
async fn connecting(
    scope: Option<JsonMap<String, Json>>,
    names: &[(&str, &[&[&str]])],
) -> ono_kuang_supervisor::LoadedPlugin {
    connect_host(TestHost::new(PLUGIN, &manifest()), scope, names)
        .load()
        .await
        .expect("loads")
}

/// The example package as a component, under [`connect_host`], or `None` with the skip announced.
async fn component_connecting(
    scope: Option<JsonMap<String, Json>>,
    names: &[(&str, &[&[&str]])],
) -> Option<ono_kuang_supervisor::LoadedPlugin> {
    let component = match support::component_fixture() {
        Ok(path) => path,
        Err(why) => {
            ono_testkit::skipped(ono_testkit::SkipReason::ExternalToolUnavailable, &why);
            return None;
        }
    };
    let (scratch, store) = support::compile_into_scratch(&component);
    let test_host = TestHost::new(component, &component_manifest()).compiled(store);
    let loaded = connect_host(test_host, scope, names)
        .load()
        .await
        .expect("loads");
    // The store is mapped at load; the scratch directory may go once it is.
    drop(scratch);
    Some(loaded)
}

/// Connects to `host:port`: the status, the structured error and what came back.
async fn connect_to(
    plugin: &ono_kuang_supervisor::LoadedPlugin,
    host: &str,
    port: u16,
) -> (
    InvokeStatus,
    Option<ono_kuang_protocol::WireError>,
    Vec<String>,
) {
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.connect",
            args(&[
                ("host", json!(host)),
                ("port", json!(port)),
                ("send", json!("ping")),
            ]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    (result.status, result.error, strings(&events))
}

fn connect_audits(plugin: &ono_kuang_supervisor::LoadedPlugin) -> Vec<(AuditResult, Json)> {
    plugin
        .audit()
        .into_iter()
        .filter(|event| event.action == "network.connect")
        .map(|event| (event.result, event.target.clone().unwrap_or(Json::Null)))
        .collect()
}

#[tokio::test]
async fn should_connect_a_granted_name_to_the_address_it_resolves_to() {
    let plugin = connecting(
        Some(connect_scope(&["api.example"], &["443"])),
        &[("api.example", &[&["203.0.113.7"]])],
    )
    .await;
    let (status, error, shown) = connect_to(&plugin, "api.example", 443).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(
        shown,
        ["203.0.113.7:443 echoes ping"],
        "to the address decided"
    );
    let audits = connect_audits(&plugin);
    assert!(
        audits
            .iter()
            .any(|(result, target)| *result == AuditResult::Success
                && target["host"] == "api.example"
                && target["address"] == "203.0.113.7"),
        "the trail names the name and the address (ADR-1485 §4): {audits:?}"
    );
}

#[tokio::test]
async fn should_refuse_a_granted_name_that_resolves_to_a_special_use_address() {
    for (address, what) in [
        ("127.0.0.1", "loopback"),
        ("::1", "IPv6 loopback"),
        ("169.254.169.254", "link-local, where cloud metadata lives"),
        ("fe80::1", "IPv6 link-local"),
        ("0.0.0.0", "unspecified"),
        ("::", "IPv6 unspecified"),
        ("224.0.0.1", "multicast"),
        ("255.255.255.255", "broadcast"),
        ("::ffff:127.0.0.1", "loopback, spelled as IPv4-mapped IPv6"),
    ] {
        let plugin = connecting(
            Some(connect_scope(&["rebind.example"], &["443"])),
            &[("rebind.example", &[&[address]])],
        )
        .await;
        let (status, error, shown) = connect_to(&plugin, "rebind.example", 443).await;
        assert_eq!(
            status,
            InvokeStatus::Failed,
            "{what}: refused, got {shown:?}"
        );
        assert_eq!(
            error.expect("structured").name,
            "capability.scope_violation",
            "{what}: a name does not reach it"
        );
        assert!(shown.is_empty(), "{what}: nothing was connected");
        assert!(
            connect_audits(&plugin)
                .iter()
                .any(|(result, target)| *result == AuditResult::Denied
                    && target["address"].as_str().is_some()),
            "{what}: the refusal names the address in the trail"
        );
    }
}

#[tokio::test]
async fn should_refuse_a_name_when_any_address_it_resolves_to_is_not_reached() {
    let plugin = connecting(
        Some(connect_scope(&["mixed.example"], &["443"])),
        &[("mixed.example", &[&["203.0.113.7", "169.254.169.254"]])],
    )
    .await;
    let (status, error, shown) = connect_to(&plugin, "mixed.example", 443).await;
    assert_eq!(status, InvokeStatus::Failed, "got {shown:?}");
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
}

#[tokio::test]
async fn should_reach_a_private_address_through_a_granted_name() {
    // The owner's choice (ADR-1485): a LAN endpoint by name is the ordinary case.
    let plugin = connecting(
        Some(connect_scope(&["pve.lan"], &["8006"])),
        &[("pve.lan", &[&["192.168.0.10"]])],
    )
    .await;
    let (status, error, shown) = connect_to(&plugin, "pve.lan", 8006).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(shown, ["192.168.0.10:8006 echoes ping"]);
}

#[tokio::test]
async fn should_connect_to_the_address_decided_even_when_the_answer_changes_afterwards() {
    // One resolution per connection: an answer that changes after the decision does not change
    // where this connection goes, and the next connection is decided afresh (ADR-1485 §3).
    let plugin = connecting(
        Some(connect_scope(&["flip.example"], &["443"])),
        &[("flip.example", &[&["203.0.113.7"], &["127.0.0.1"]])],
    )
    .await;
    let (status, error, shown) = connect_to(&plugin, "flip.example", 443).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(shown, ["203.0.113.7:443 echoes ping"]);
    let (status, error, _) = connect_to(&plugin, "flip.example", 443).await;
    assert_eq!(
        status,
        InvokeStatus::Failed,
        "the next answer is decided too"
    );
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
}

#[tokio::test]
async fn should_reach_loopback_only_through_an_address_entry_or_localhost() {
    let plugin = connecting(Some(connect_scope(&["127.0.0.1"], &["8080"])), &[]).await;
    let (status, error, shown) = connect_to(&plugin, "::ffff:127.0.0.1", 8080).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(
        shown,
        ["127.0.0.1:8080 echoes ping"],
        "an IPv4-mapped spelling of a granted address is that address"
    );

    let plugin = connecting(
        Some(connect_scope(&["localhost"], &["8080"])),
        &[("localhost", &[&["::1", "127.0.0.1"]])],
    )
    .await;
    let (status, error, shown) = connect_to(&plugin, "localhost", 8080).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(
        shown,
        ["[::1]:8080 echoes ping"],
        "`localhost` is the loopback interface"
    );

    let plugin = connecting(Some(connect_scope(&["*"], &["8080"])), &[]).await;
    let (status, error, _) = connect_to(&plugin, "127.0.0.1", 8080).await;
    assert_eq!(
        status,
        InvokeStatus::Failed,
        "`*` is every name, not loopback"
    );
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
}

#[tokio::test]
async fn should_connect_nothing_when_a_granted_name_does_not_resolve() {
    let plugin = connecting(Some(connect_scope(&["gone.example"], &["443"])), &[]).await;
    let (status, error, shown) = connect_to(&plugin, "gone.example", 443).await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(error.expect("structured").name, "provider.unavailable");
    assert!(shown.is_empty());
}

#[tokio::test]
async fn should_reach_any_address_through_a_deliberately_unscoped_grant() {
    let plugin = connecting(None, &[("rebind.example", &[&["127.0.0.1"]])]).await;
    let (status, error, shown) = connect_to(&plugin, "rebind.example", 443).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(
        shown,
        ["127.0.0.1:443 echoes ping"],
        "unscoped is the whole family (ADR-1484)"
    );
}

#[tokio::test]
async fn should_hold_a_component_to_the_addresses_and_ports_its_grant_reaches() {
    // The component tier has no network of its own; the broker is its only way out.
    let Some(plugin) = component_connecting(
        Some(connect_scope(&["api.example", "rebind.example"], &["443"])),
        &[
            ("api.example", &[&["203.0.113.7"]]),
            ("rebind.example", &[&["127.0.0.1"]]),
        ],
    )
    .await
    else {
        return;
    };
    assert_eq!(
        plugin.confinement().tier(),
        ono_kuang_protocol::ExecutionTier::Wasm
    );
    let (status, error, shown) = connect_to(&plugin, "api.example", 443).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(shown, ["203.0.113.7:443 echoes ping"]);
    let (status, error, _) = connect_to(&plugin, "rebind.example", 443).await;
    assert_eq!(
        status,
        InvokeStatus::Failed,
        "a name's loopback answer, refused"
    );
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
    let (status, error, _) = connect_to(&plugin, "api.example", 22).await;
    assert_eq!(
        status,
        InvokeStatus::Failed,
        "a port the grant does not name"
    );
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_reach_no_port_from_a_component_whose_grant_names_hosts_only() {
    let mut scope = JsonMap::new();
    scope.insert("hosts".to_owned(), json!(["api.example"]));
    let Some(plugin) =
        component_connecting(Some(scope), &[("api.example", &[&["203.0.113.7"]])]).await
    else {
        return;
    };
    let (status, error, shown) = connect_to(&plugin, "api.example", 443).await;
    assert_eq!(
        status,
        InvokeStatus::Failed,
        "absent ports mean no port, got {shown:?}"
    );
    assert_eq!(
        error.expect("structured").name,
        "capability.scope_violation"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_broker_a_listener_and_hand_each_accepted_connection_to_the_package_as_a_handle() {
    let host = std::sync::Arc::new(FakeHost::default());
    let mut scope = JsonMap::new();
    scope.insert("ports".to_owned(), json!(["9090"]));
    let plugin = TestHost::new(PLUGIN, &manifest())
        .host(host.clone())
        .grant_scoped(Capability::NetworkListen, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.listen",
            args(&[("port", json!(9090))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["listening", "heard: hello from the peer"],
        "the accepted connection is a handle the package reads like one it opened"
    );
    assert_eq!(
        host.heard.lock().expect("lock").as_slice(),
        ["ack: hello from the peer\n"],
        "and writes like one it opened"
    );

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.listen",
            args(&[("port", json!(22))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation",
        "a port outside the granted list is refused before the host"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- views (spec §31.27, §31.28; ADR-0572) ------------------------------------------------------

async fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !condition() {
        assert!(
            std::time::Instant::now() < deadline,
            "waited ten seconds for {what}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

fn selected_row(tree: &serde_json::Value) -> Option<u64> {
    tree.get("panes")?
        .as_array()?
        .iter()
        .find(|pane| pane.get("component") == Some(&json!("Table")))?
        .get("selected")?
        .as_u64()
}

#[tokio::test]
async fn should_mount_a_contributed_view_and_drive_it_by_the_keys_the_host_forwards() {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    assert_eq!(
        plugin
            .views()
            .iter()
            .map(|view| view.id.as_str())
            .collect::<Vec<_>>(),
        ["dev.example.echo.view.items"],
        "the hello's view contribution registers"
    );
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("starts");
    wait_until(|| !views.trees().is_empty(), "the first tree").await;
    assert_eq!(
        selected_row(&views.trees()[0]),
        Some(0),
        "the first tree selects the first row"
    );
    views.press("down");
    wait_until(
        || views.trees().last().and_then(selected_row) == Some(1),
        "a tree with the second row selected",
    )
    .await;
    views.press("q");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["selected: item 2"],
        "the package kept the selection and reported it when the view closed"
    );
    assert_eq!(views.opened(), ["dev.example.echo.view.items"]);
    assert_eq!(views.closed(), 1, "the terminal was given back once");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_not_mounted_when_output_is_redirected_so_the_package_emits_its_fallback() {
    let views = ono_kuang_testhost::RecordingViews::redirected();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["item 1", "item 2"],
        "the declared fallback: the items as a stream (spec §31.28)"
    );
    assert!(views.trees().is_empty(), "nothing was drawn");
    assert_eq!(views.closed(), 0);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_tear_a_view_down_and_fail_the_call_when_the_tree_is_not_of_the_components() {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(1)), ("broken", json!(1))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "view.protocol_error");
    assert!(
        error.message.contains("Marquee"),
        "the refusal names the component: {}",
        error.message
    );
    assert_eq!(
        views.closed(),
        1,
        "the terminal is restored whatever the package does next (spec §31.27)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_view_without_the_ui_view_grant() {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = TestHost::new(PLUGIN, &manifest())
        .views(views.clone())
        .load()
        .await
        .expect("loads");
    let refused = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(1))]),
        )
        .await
        .expect_err("a command that declares `ui.view` is refused before it starts");
    assert_eq!(
        refused.name, "capability.denied",
        "the broker answers before any terminal is touched"
    );
    assert!(views.opened().is_empty());
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- a view outlives no invocation, but only its own (spec §31.28, issue #157) ---------------

/// Two `browse` invocations open at once on one instance, each with a view of its own; the
/// first is left with `q` and ends as `end` says, without closing its view. Returns the first
/// invocation's status.
///
/// The assertions are the issue's exit: the first view is closed by the host because *its*
/// invocation ended, the second survives that end and keeps answering keys, and is closed when
/// its own invocation ends.
async fn two_views_and_the_first_invocation_ends(end: &str) -> InvokeStatus {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let mut first = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(2)), ("end", json!(end))]),
        )
        .await
        .expect("the first invocation starts");
    wait_until(|| views.is_open(0), "the first view").await;
    let second = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("the second invocation starts while the first is open");
    wait_until(|| views.is_open(1), "the second view").await;
    if end == "cancel" {
        // A cancellation the host asked for, which the handler observes when it is next woken.
        first.cancel().await;
    }

    views.press_on(0, "q");
    while first.next().await.is_some() {}
    let status = first.finish().await.status;
    assert!(
        !views.is_open(0),
        "the host closes a view its invocation left open, however the invocation ended ({end})"
    );
    assert!(
        views.is_open(1),
        "a view outlives no invocation, but only its own: the second view survives the first \
         invocation's end ({end})"
    );

    let trees_before = views.trees().len();
    views.press_on(1, "down");
    wait_until(
        || {
            views.trees().len() > trees_before
                && views.trees().last().and_then(selected_row) == Some(1)
        },
        "the surviving view answering a key",
    )
    .await;
    views.press_on(1, "q");
    let (events, result) = second.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(
        strings(&events),
        ["selected: item 2"],
        "the surviving invocation saw its own view to the end, and no unmount it did not earn"
    );
    assert!(
        !views.is_open(1),
        "and its view closes with its own invocation"
    );
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
    status
}

#[tokio::test]
async fn should_keep_a_view_open_when_another_invocation_on_the_instance_completes() {
    assert_eq!(
        two_views_and_the_first_invocation_ends("complete").await,
        InvokeStatus::Completed
    );
}

#[tokio::test]
async fn should_keep_a_view_open_when_another_invocation_on_the_instance_fails() {
    assert_eq!(
        two_views_and_the_first_invocation_ends("fail").await,
        InvokeStatus::Failed
    );
}

#[tokio::test]
async fn should_keep_a_view_open_when_another_invocation_on_the_instance_is_cancelled() {
    assert_eq!(
        two_views_and_the_first_invocation_ends("cancel").await,
        InvokeStatus::Cancelled
    );
}

/// A `browse` that opens its view with a raw `views.open` naming `claim` as the owner (`null`:
/// naming none), and reports `opened` or the refusal.
async fn open_a_view_claiming(
    plugin: &ono_kuang_supervisor::LoadedPlugin,
    claim: serde_json::Value,
) -> (InvokeStatus, Vec<String>, Option<String>) {
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("invocation", claim)]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    (
        result.status,
        strings(&events),
        result.error.map(|error| error.name),
    )
}

#[tokio::test]
async fn should_refuse_a_view_whose_named_invocation_is_not_open() {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let (status, _, error) = open_a_view_claiming(&plugin, json!(999_999)).await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(
        error.as_deref(),
        Some("view.protocol_error"),
        "a view belongs to an invocation that is open, and dies with it"
    );
    assert!(views.opened().is_empty(), "nothing took the terminal");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_give_a_view_that_names_no_invocation_to_the_only_one_open() {
    // A package that predates the `invocation` parameter still opens views, as long as there is
    // exactly one invocation it can belong to.
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let (status, events, error) = open_a_view_claiming(&plugin, json!(null)).await;
    assert_eq!(status, InvokeStatus::Completed, "{error:?}");
    assert_eq!(events, ["opened"]);
    assert_eq!(views.opened(), ["dev.example.echo.view.items"]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_view_that_names_no_invocation_while_several_are_open() {
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let holder = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(1))]),
        )
        .await
        .expect("the first invocation starts");
    wait_until(|| views.is_open(0), "the first view").await;
    let (status, _, error) = open_a_view_claiming(&plugin, json!(null)).await;
    assert_eq!(status, InvokeStatus::Failed);
    assert_eq!(
        error.as_deref(),
        Some("view.protocol_error"),
        "with two invocations open the host cannot tell whose view it is, and guessing would \
         hand one invocation's terminal to the other"
    );
    assert!(views.is_open(0), "the refusal touched nobody else's view");
    views.press_on(0, "q");
    let (_, result) = holder.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_name_the_sdk_upgrade_when_a_view_names_no_invocation_while_several_are_open() {
    // v0.6.5 review R-F6: only the 0.6.5 SDK names the invocation a view belongs to, and since
    // jobs share instances (ADR-0995) and invocations wait for slots (ADR-1027) several open
    // invocations are ordinary. A package built before cannot be told apart from a wrong one by
    // the host, so the refusal says what makes it work: the SDK that names the owner, or a
    // ceiling of one, under which the host keeps a single invocation open (ADR-1028).
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let holder = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("count", json!(1))]),
        )
        .await
        .expect("the first invocation starts");
    wait_until(|| views.is_open(0), "the first view").await;
    let (_, result) = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("invocation", json!(null))]),
        )
        .await
        .expect("starts")
        .collect()
        .await;
    let error = result.error.expect("a structured refusal");
    assert_eq!(error.name, "view.protocol_error");
    let said = format!("{} {}", error.message, error.help.unwrap_or_default());
    assert!(
        said.contains("ono-kuang-sdk 0.6.5"),
        "the refusal names the SDK that names a view's invocation: {said}"
    );
    assert!(
        said.contains("max_concurrent_invocations: 1"),
        "and the ceiling under which an older package's views stay unambiguous: {said}"
    );
    views.press_on(0, "q");
    let (_, result) = holder.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_give_an_unnamed_view_its_invocation_when_another_waits_at_a_ceiling_of_one() {
    // The way an older package keeps its views (ADR-1028): with `max_concurrent_invocations: 1`
    // the host never has a second invocation open beside it (ADR-1027), so a view that names no
    // invocation has exactly one owner even while another invocation waits for the slot.
    let views = ono_kuang_testhost::RecordingViews::terminal();
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest_with_concurrency(1)))
        .views(views.clone())
        .grant(Capability::UiView)
        .load()
        .await
        .expect("loads");
    let viewer = plugin
        .invoke(
            "dev.example.echo.command.browse",
            args(&[("invocation", json!(null))]),
        )
        .await
        .expect("starts");
    let waiting = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("accepted to wait for the slot");
    let (events, result) = viewer.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(strings(&events), ["opened"]);
    let (values, result) = waiting.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(values_of(&values), vec![Value::Int(1), Value::Int(2)]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- one channel carries the whole answer (issue #154, ADR-0992) -----------------------------

/// Everything a consumer that reads only the stream learns: the events up to its end, and never
/// the invocation's result.
async fn read_only_the_stream(
    mut invocation: ono_kuang_supervisor::RunningInvocation,
) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    while let Some(event) = invocation.next().await {
        events.push(event);
    }
    events
}

fn failure_names(events: &[StreamEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::Failed(error) => Some(error.name.clone()),
            StreamEvent::Value(_) => None,
        })
        .collect()
}

#[tokio::test]
async fn should_end_the_stream_with_the_refusal_when_a_handler_fails_before_emitting() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .query("echo-tick", args(&[("refuse", json!(true))]))
        .await
        .expect("starts");
    let events = read_only_the_stream(invocation).await;
    assert_eq!(
        failure_names(&events),
        ["contribution.refused"],
        "a refusal with nothing before it reaches the stream as a refusal, not as an empty \
         answer (ADR-0590's bug, closed at the source): {events:?}"
    );
    assert_eq!(events.len(), 1, "and nothing else: {events:?}");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_end_the_stream_with_the_failure_when_a_handler_fails_after_emitting() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2)), ("then", json!("fail"))]),
        )
        .await
        .expect("starts");
    let events = read_only_the_stream(invocation).await;
    assert_eq!(
        values_of(&events),
        [Value::Int(1), Value::Int(2)],
        "the values before the failure stand"
    );
    assert!(
        matches!(events.last(), Some(StreamEvent::Failed(error)) if error.name == "runtime.trap"),
        "and the stream says it is truncated rather than complete: {events:?}"
    );
    assert_eq!(failure_names(&events).len(), 1, "once: {events:?}");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_end_the_stream_with_the_failure_when_a_package_closes_it_cleanly_and_then_fails() {
    let plugin = TestHost::new(PLUGIN, &manifest())
        .args(&["--misbehave=close-then-fail"])
        .load()
        .await
        .expect("the fixture loads; it misbehaves only when invoked");
    let invocation = plugin
        .invoke("dev.example.echo.command.flood", args(&[]))
        .await
        .expect("starts");
    let events = read_only_the_stream(invocation).await;
    assert_eq!(values_of(&events), [Value::Int(1)]);
    assert!(
        matches!(events.last(), Some(StreamEvent::Failed(error)) if error.name == "runtime.trap"),
        "a clean close followed by a failed result is a failed answer, and the stream is where \
         its consumer learns it: {events:?}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_end_a_stream_its_consumer_cancelled_without_a_failure() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let mut invocation = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("starts");
    assert_eq!(
        invocation.next().await,
        Some(StreamEvent::Value(Value::Int(1)))
    );
    invocation.cancel().await;
    let mut after = Vec::new();
    while let Some(event) = invocation.next().await {
        after.push(event);
    }
    assert!(
        failure_names(&after).is_empty(),
        "a cancellation the consumer asked for stays a cancellation: {after:?}"
    );
    assert_eq!(invocation.finish().await.status, InvokeStatus::Cancelled);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_end_the_stream_as_cancelled_when_a_package_stops_without_being_asked() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2)), ("then", json!("cancel"))]),
        )
        .await
        .expect("starts");
    let events = read_only_the_stream(invocation).await;
    assert_eq!(values_of(&events), [Value::Int(1), Value::Int(2)]);
    assert_eq!(
        failure_names(&events),
        ["stream.cancelled"],
        "nobody asked for this cancellation, so the consumer is told the answer stopped short — \
         as a cancellation, not as a failure of the package, and not as a complete answer: \
         {events:?}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- concurrent invocations, spec §31.15, §31.34 -----------------------------------------------

/// A credit window of one, so a handler blocks inside `emit` until its consumer pulls.
///
/// This is what lets a test hold two invocations open at the same point without a clock: an
/// invocation that has emitted its first value and has no credit left is, provably, still
/// running, and it stays there until this test grants it more.
fn one_value_of_credit() -> HostLimits {
    HostLimits {
        queue_depth: 1,
        ..HostLimits::default()
    }
}

/// One value of credit, and a short wait for an invocation slot: a test that holds the only slot
/// open and asks for another sees the wait end in its refusal without waiting the host's default
/// (ADR-1027).
fn one_value_of_credit_and_a_short_wait() -> HostLimits {
    HostLimits {
        slot_wait_ms: 200,
        ..one_value_of_credit()
    }
}

/// The same manifest asking for a concurrency ceiling of its own (spec §31.15).
fn manifest_with_concurrency(ceiling: u32) -> String {
    manifest().replace(
        "  startup: lazy",
        &format!("  startup: lazy\n  max_concurrent_invocations: {ceiling}"),
    )
}

#[tokio::test]
async fn should_complete_two_invocations_that_were_open_at_the_same_time() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let first = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("the first invocation starts");
    // The first handler has spent its single credit and is waiting for more, so it is still
    // running when the second arrives — which is the situation the old loop quarantined.
    let second = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(5))]),
        )
        .await
        .expect("the second invocation starts while the first is open");
    let (first_out, second_out) = tokio::join!(first.collect(), second.collect());
    assert_eq!(first_out.1.status, InvokeStatus::Completed);
    assert_eq!(second_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&first_out.0),
        (1..=3).map(Value::Int).collect::<Vec<_>>(),
        "each invocation answers with its own values and none of the other's"
    );
    assert_eq!(
        values_of(&second_out.0),
        (1..=5).map(Value::Int).collect::<Vec<_>>(),
    );
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_two_concurrent_queries_of_one_target_with_their_own_options() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let narrow = plugin
        .query("echo-item", args(&[("count", json!(1))]))
        .await
        .expect("the first query starts");
    let wide = plugin
        .query("echo-item", args(&[("count", json!(3))]))
        .await
        .expect("the second query starts while the first is open");
    let (narrow_out, wide_out) = tokio::join!(narrow.collect(), wide.collect());
    assert_eq!(narrow_out.1.status, InvokeStatus::Completed);
    assert_eq!(wide_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        narrow_out.0.len(),
        1,
        "two contexts queried at once do not cross over: each answers its own options"
    );
    assert_eq!(wide_out.0.len(), 3);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_deliver_a_host_calls_answer_to_the_handler_that_made_it() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let item = plugin
        .invoke(
            "dev.example.echo.command.relay",
            args(&[("id", json!("dev.example.echo.item/1"))]),
        )
        .await
        .expect("the first relay starts");
    let place = plugin
        .invoke(
            "dev.example.echo.command.relay",
            args(&[("id", json!("dev.example.echo.place/1"))]),
        )
        .await
        .expect("the second relay starts while the first is open");
    let (item_out, place_out) = tokio::join!(item.collect(), place.collect());
    assert_eq!(item_out.1.status, InvokeStatus::Completed);
    assert_eq!(place_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        strings(&item_out.0),
        vec![
            "open:dev.example.echo.item/1".to_owned(),
            "dev.example.echo.item/1".to_owned(),
        ],
        "the answer to a host call reaches the handler that asked, not whichever handler is next"
    );
    assert_eq!(
        strings(&place_out.0),
        vec![
            "open:dev.example.echo.place/1".to_owned(),
            "dev.example.echo.place/1".to_owned(),
        ],
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_the_other_invocation_running_when_one_is_cancelled() {
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let mut doomed = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("the first invocation starts");
    let mut survivor = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("the second invocation starts");
    assert_eq!(
        doomed.next().await,
        Some(StreamEvent::Value(Value::Int(1))),
        "both are producing before either is cancelled"
    );
    assert_eq!(
        survivor.next().await,
        Some(StreamEvent::Value(Value::Int(1)))
    );
    doomed.cancel().await;
    while doomed.next().await.is_some() {}
    assert_eq!(
        doomed.finish().await.status,
        InvokeStatus::Cancelled,
        "the cancelled invocation observes its own cancellation"
    );
    for expected in 2..=4 {
        assert_eq!(
            survivor.next().await,
            Some(StreamEvent::Value(Value::Int(expected))),
            "cancelling one invocation disturbs no other"
        );
    }
    survivor.cancel().await;
    while survivor.next().await.is_some() {}
    assert_eq!(survivor.finish().await.status, InvokeStatus::Cancelled);
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_an_invocation_beyond_the_negotiated_concurrency_ceiling() {
    // The two open invocations are only read after the third has been answered, so no slot can
    // come free while it waits: its bounded wait ends in the refusal (ADR-1027).
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest_with_concurrency(2)))
        .limits(one_value_of_credit_and_a_short_wait())
        .load()
        .await
        .expect("loads");
    assert_eq!(
        plugin.contract().limits.max_concurrent_invocations,
        2,
        "the effective ceiling is the smaller of the package's declaration and host policy"
    );
    let first = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("starts");
    let second = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("starts");
    let (refused_events, refused) = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("the third invocation is answered rather than dropped")
        .collect()
        .await;
    assert_eq!(refused.status, InvokeStatus::Failed);
    assert_eq!(
        refused.error.expect("a structured refusal").name,
        "runtime.concurrency_limit",
        "a ceiling an operator agreed to is refused visibly once the wait for a slot is over, \
         not queued without bound"
    );
    assert!(
        values_of(&refused_events).is_empty(),
        "nothing ran, so nothing was emitted"
    );
    assert_eq!(
        failure_names(&refused_events),
        ["runtime.concurrency_limit"],
        "and the stream says so itself, so a consumer reading only the stream sees the refusal \
         (ADR-0992)"
    );
    let (first_out, second_out) = tokio::join!(first.collect(), second.collect());
    assert_eq!(first_out.1.status, InvokeStatus::Completed);
    assert_eq!(second_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        plugin.state(),
        PluginState::Loaded,
        "reaching the ceiling is not a protocol violation"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_serving_a_package_that_answers_one_invocation_at_a_time() {
    // The first invocation is only read after the second has been answered, so the second's
    // bounded wait for a slot ends in the refusal (ADR-1027).
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .args(&["--serial"])
        .limits(one_value_of_credit_and_a_short_wait())
        .load()
        .await
        .expect("a package that never opted in still loads");
    let first = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("starts");
    let refused = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("the second invocation is answered rather than dropped")
        .collect()
        .await
        .1;
    assert_eq!(refused.status, InvokeStatus::Failed);
    assert_eq!(
        refused.error.expect("a structured refusal").name,
        "runtime.concurrency_limit",
        "the default is one at a time, and the limit is visible rather than fatal"
    );
    let (events, result) = first.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        (1..=3).map(Value::Int).collect::<Vec<_>>()
    );
    let (later, result) = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("one after another is what it was written for")
        .collect()
        .await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(values_of(&later), vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- an invocation beyond the ceiling waits for a slot (v0.6.5 review R-F2/R-F3, ADR-1027) ------

#[tokio::test]
async fn should_start_an_invocation_beyond_the_negotiated_ceiling_once_the_open_one_ends() {
    // A job and the shell share one instance (ADR-0995), so an instance at its ceiling is an
    // ordinary moment, not a misuse. The second invocation waits for the first to end and then
    // runs, rather than being refused while the first is still answering.
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest_with_concurrency(1)))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let first = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("starts");
    let second = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("the second invocation is accepted to wait for a slot");
    let (first_out, second_out) = tokio::join!(first.collect(), second.collect());
    assert_eq!(first_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        second_out.1.status,
        InvokeStatus::Completed,
        "the waiting invocation ran once the slot came free: {:?}",
        second_out.1.error
    );
    assert_eq!(
        values_of(&second_out.0),
        (1..=3).map(Value::Int).collect::<Vec<_>>()
    );
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_start_an_invocation_the_package_refused_for_its_own_ceiling_once_a_slot_frees() {
    // The SDK's default is one invocation at a time and the host cannot see it: the contract says
    // four. The package refuses the second; the host waits for the first to end and asks again.
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest()))
        .args(&["--serial"])
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let first = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("starts");
    let second = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(3))]),
        )
        .await
        .expect("starts");
    let (first_out, second_out) = tokio::join!(first.collect(), second.collect());
    assert_eq!(first_out.1.status, InvokeStatus::Completed);
    assert_eq!(
        second_out.1.status,
        InvokeStatus::Completed,
        "the invocation the package had no room for ran once it had: {:?}",
        second_out.1.error
    );
    assert_eq!(
        values_of(&second_out.0),
        (1..=3).map(Value::Int).collect::<Vec<_>>()
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_end_an_invocation_waiting_for_a_slot_as_cancelled_when_its_consumer_cancels() {
    // Ctrl-C and `kill %N` cancel the invocation a line is reading (ADR-0998). An invocation that
    // is still waiting for a slot ends at once, as cancelled, and nothing of it ever runs.
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest_with_concurrency(1)))
        .limits(one_value_of_credit())
        .load()
        .await
        .expect("loads");
    let mut holder = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("starts");
    assert_eq!(
        holder.next().await,
        Some(StreamEvent::Value(Value::Int(1))),
        "the holder is running before anybody waits for its slot"
    );
    let waiter = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("accepted to wait");
    waiter.cancel().await;
    let (events, result) = waiter.collect().await;
    assert_eq!(
        result.status,
        InvokeStatus::Cancelled,
        "a cancelled wait ends as a cancellation: {:?}",
        result.error
    );
    assert!(
        values_of(&events).is_empty(),
        "nothing of it ran: {events:?}"
    );
    holder.cancel().await;
    while holder.next().await.is_some() {}
    assert_eq!(holder.finish().await.status, InvokeStatus::Cancelled);
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_an_invocation_whose_wait_for_a_slot_expires_naming_what_holds_it() {
    // A slot held by an invocation that never ends is not waited on for ever: when the bound
    // expires the waiting invocation is refused, and the refusal names what holds the slot so the
    // operator knows what to end.
    let plugin = fully_granted(TestHost::new(PLUGIN, &manifest_with_concurrency(1)))
        .limits(one_value_of_credit_and_a_short_wait())
        .load()
        .await
        .expect("loads");
    let mut holder = plugin
        .invoke("dev.example.echo.command.count-forever", args(&[]))
        .await
        .expect("starts");
    assert_eq!(holder.next().await, Some(StreamEvent::Value(Value::Int(1))));
    let (events, result) = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(2))]),
        )
        .await
        .expect("accepted to wait")
        .collect()
        .await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("a structured refusal");
    assert_eq!(error.name, "runtime.concurrency_limit");
    assert!(
        error.message.contains("count-forever"),
        "the refusal names the invocation holding the slot: {}",
        error.message
    );
    assert_eq!(
        failure_names(&events),
        ["runtime.concurrency_limit"],
        "and the stream says so itself (ADR-0992)"
    );
    holder.cancel().await;
    while holder.next().await.is_some() {}
    assert_eq!(holder.finish().await.status, InvokeStatus::Cancelled);
    assert_eq!(plugin.state(), PluginState::Loaded);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the temporal domain (v0.5 §30.7, §37; §48.9 scenarios 44–47) ------------------------------

/// The name of the structured refusal `command` meets, wherever the refusal happened.
///
/// A command whose declared capabilities the package does not hold is refused before its handler
/// runs; one that asks for something else mid-invocation fails the invocation. Both are the same
/// answer to the same question, and a test about *whether* a package is refused should not depend
/// on which of the two doors closed first.
async fn refusal_of(plugin: &LoadedPlugin, command: &str) -> String {
    match plugin.invoke(command, args(&[])).await {
        Err(error) => error.name,
        Ok(invocation) => {
            let (_, result) = invocation.collect().await;
            assert_eq!(
                result.status,
                InvokeStatus::Failed,
                "{command} without its grant"
            );
            result.error.expect("structured").name
        }
    }
}

#[tokio::test]
async fn should_refuse_history_to_a_package_that_only_holds_current_object_read() {
    // §30.7: "A plugin with current object read permission does not automatically receive
    // historical access." The package holds `object.read` and nothing else, and the query it
    // makes is `temporal.query`.
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::ObjectRead)
        .load()
        .await
        .expect("loads");

    let refused = refusal_of(&plugin, "dev.example.echo.command.temporal-events").await;

    assert_eq!(
        refused, "capability.denied",
        "current object read is not historical access"
    );
    assert!(
        plugin
            .audit()
            .iter()
            .any(|event| event.capability == "temporal.read.history"
                && event.result == AuditResult::Denied),
        "and the attempt is in the trail as loudly as a success (spec §31.37)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_recorded_events_to_a_package_that_holds_temporal_read_history() {
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::TemporalReadHistory)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke("dev.example.echo.command.temporal-events", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(strings(&events), ["object.appeared", "object.changed"]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_the_temporal_context_against_the_hosts_virtual_clock() {
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::TemporalReadCurrent)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke("dev.example.echo.command.temporal-context", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert!(
        strings(&events)[0].contains(VIRTUAL_NOW),
        "the test host pins the clock, so a temporal assertion is exact (spec §31.73): {:?}",
        strings(&events)
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_causal_link_from_a_package_without_the_contribution_capability() {
    // §48.9 scenario 45.
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::TemporalContributeEvents)
        .load()
        .await
        .expect("loads");

    let refused = refusal_of(&plugin, "dev.example.echo.command.temporal-causality").await;

    // `temporal.contribute.causality` is decided just in time (K11P §14), and this host can ask
    // nobody, so the refusal is the permission layer's rather than the broker's. Either way the
    // package holding `temporal.contribute.events` gained nothing about causality, which is what
    // §48.9 scenario 45 asks.
    assert_eq!(
        refused, "permission.denied",
        "contributing events grants nothing about causality"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_stamp_a_contributed_event_with_the_source_the_host_chose() {
    // §37.3: the host owns attribution. The example package writes `linux.procfs` into the
    // event's own `source` field, and what reaches the ledger is `kuang:dev.example.echo/echo`.
    let host = std::sync::Arc::new(FakeHost::default());
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(host.clone())
        .grant(Capability::TemporalContributeEvents)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke("dev.example.echo.command.temporal-contribute", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(strings(&events), ["contributed 1"]);
    let stamped = {
        let recorded = host.temporal.lock().expect("the fake host's lock");
        recorded[0].0.clone()
    };
    assert_eq!(
        stamped, "kuang:dev.example.echo/echo",
        "a package cannot forge a source"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_contributed_event_about_an_object_the_package_cannot_resolve() {
    // §48.9 scenario 47, and §37.3's scope rule: the package holds no `object.read`, so it
    // cannot resolve an `ono.process/1`, so it may not assert that one exists.
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(std::sync::Arc::new(FakeHost::default()))
        .grant(Capability::TemporalContributeEvents)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.temporal-contribute",
            args(&[("subject", json!("ono.process/1"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "capability.scope_violation",
        "a plugin cannot assert an object exists outside the objects it can resolve"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_lower_a_contributed_causal_claim_to_what_the_package_may_say() {
    // §48.9 scenario 46, and §37.4. The example package declares `authoritative` on the wire and
    // the link that reaches the host carries `asserted`.
    let host = std::sync::Arc::new(FakeHost::default());
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(host.clone())
        .grant(Capability::TemporalContributeCausality)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke("dev.example.echo.command.temporal-causality", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    assert_eq!(strings(&events), ["linked 1"]);
    let link = {
        let recorded = host.links.lock().expect("the fake host's lock");
        recorded[0].1.clone()
    };
    assert_eq!(
        link.get("strength").and_then(Json::as_str),
        Some("asserted"),
        "§37.4: plugin causal strength MUST NOT exceed `asserted`"
    );
    assert_eq!(
        link.get("relation").and_then(Json::as_str),
        Some("correlated_with"),
        "§15.5: a plugin's correlation stays a correlation"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_a_weaker_contributed_claim_weak() {
    let host = std::sync::Arc::new(FakeHost::default());
    let plugin = TestHost::new(PLUGIN, &manifest_with_temporal())
        .host(host.clone())
        .grant(Capability::TemporalContributeCausality)
        .load()
        .await
        .expect("loads");

    let invocation = plugin
        .invoke(
            "dev.example.echo.command.temporal-causality",
            args(&[("strength", json!("observational"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;

    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let link = {
        let recorded = host.links.lock().expect("the fake host's lock");
        recorded[0].1.clone()
    };
    assert_eq!(
        link.get("strength").and_then(Json::as_str),
        Some("observational"),
        "§7.2: no path raises a strength, and the ceiling is a ceiling rather than a value"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the KUANG/11 change and recovery extensions of v0.6 §48 -----------------------------------
//
// §48.4 is the section these tests exist for: "A plugin that can describe impact MUST NOT
// automatically gain permission to execute the change." Three of the four refusals below happen
// at load, before any package code runs, which is the only place a rule about authority can be
// enforced without first trusting the package.

/// The example package's manifest, plus the capabilities the v0.6 §48 surface exercises.
///
/// Kept apart from [`manifest`] for the reason [`manifest_with_temporal`] is: the shared
/// fixture's optional set is what `fully_granted` grants, and widening it would make every
/// "loads undegraded" assertion in this file depend on grants unrelated to what it tests.
fn manifest_with_change() -> String {
    manifest().replace(
        "    - ui.view\n",
        "    - ui.view\n    - change.plan.read\n    - change.plan.contribute\n    \
         - change.action.execute\n    - verification.observe\n    - recovery.discover\n    \
         - recovery.prepare\n    - recovery.restore\n    - recovery.cleanup\n    \
         - recovery.estimate-cost\n    - recovery.quiesce\n    - recovery.transaction\n",
    )
}

/// The command that makes one `recovery.*` or `verification.observe` call.
///
/// Each declares only the capability its own call costs, so a partial grant refuses exactly the
/// call it does not cover rather than the whole surface (§12.2, §48.4).
fn recovery_command(call: &str) -> String {
    format!("dev.example.echo.command.{}", call.replace(['.', '_'], "-"))
}

/// How one invocation was refused, whichever layer refused it.
async fn refusal(plugin: &LoadedPlugin, command: &str) -> String {
    match plugin.invoke(command, args(&[])).await {
        Err(error) => error.name,
        Ok(invocation) => {
            let (_, result) = invocation.collect().await;
            result.error.expect("a structured refusal").name
        }
    }
}

/// A host that records plan contributions, recovery reports and verification results.
fn change_host() -> std::sync::Arc<FakeHost> {
    std::sync::Arc::new(FakeHost::default())
}

/// The change-provider package, loaded with every v0.6 capability granted.
async fn change_plugin(host: std::sync::Arc<FakeHost>) -> LoadedPlugin {
    let mut test = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(host.clone());
    for capability in [
        Capability::ChangePlanRead,
        Capability::ChangePlanContribute,
        Capability::ChangeActionExecute,
        Capability::VerificationObserve,
        Capability::RecoveryDiscover,
        Capability::RecoveryPrepare,
        Capability::RecoveryRestore,
        Capability::RecoveryCleanup,
        Capability::RecoveryEstimateCost,
        Capability::RecoveryQuiesce,
        Capability::RecoveryTransaction,
    ] {
        test = test.grant(capability);
    }
    test.load().await.expect("loads")
}

// --- section 48.2: the six contribution types --------------------------------------------------

#[tokio::test]
async fn should_register_all_five_new_contribution_types_when_a_change_package_loads() {
    // §48.2 lists exactly six. `ActionProvider` is a command's own `action` declaration, already
    // covered above; the other five arrive as contributions the host validates and registers.
    let plugin = change_plugin(change_host()).await;
    let change = plugin.change();
    assert_eq!(
        change.recovery_providers.len(),
        1,
        "§48.2: the package's RecoveryProvider is registered"
    );
    assert_eq!(change.impact_providers.len(), 1);
    assert_eq!(change.verification_providers.len(), 1);
    assert_eq!(
        change.risk_rules.len(),
        2,
        "§19.2: both contributed rules are registered"
    );
    assert_eq!(change.change_views.len(), 1);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_carry_the_recovery_providers_declared_shape_through_the_handshake() {
    // §48.5's example, read back from the loaded package: the host knows what it could protect,
    // what it would create, what it could claim and whether the asset shares the failure domain
    // of what it protects (§11.5) — all before anything is asked of it.
    let plugin = change_plugin(change_host()).await;
    let provider = &plugin.change().recovery_providers[0];
    assert_eq!(provider.domain_kinds, vec!["postgres-database".to_owned()]);
    assert_eq!(provider.asset_type, "database-checkpoint");
    assert_eq!(provider.consistency, "crash-consistent");
    assert!(
        provider.shares_failure_domain,
        "§11.5: a dump beside the database it came from dies with the disk that held both"
    );
    assert!(
        provider
            .capabilities
            .contains(&"recovery.restore".to_owned()),
        "§12.2: a provider that can restore says so"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_carry_a_contributed_actions_effect_classes_through_the_handshake() {
    // §8.1's confidence and Appendix A.1's domain, on a contributed action's effect, so that it
    // can enter Appendix A.5's coverage algorithm rather than only being printed.
    let plugin = change_plugin(change_host()).await;
    let command = plugin
        .commands()
        .iter()
        .find(|command| command.contribution.id == "dev.example.echo.command.plan-execute")
        .expect("the executing command is registered");
    let effect = &command
        .contribution
        .action
        .as_ref()
        .expect("the action contract")
        .effect_classes[0];
    assert_eq!(effect.domain, "application-persistent");
    assert_eq!(effect.confidence, "guaranteed");
    assert!(
        effect.compensation.is_some(),
        "§27.4: an inverse action is declared where one exists, and never called rollback"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_leave_a_package_that_contributes_nothing_about_change_with_an_empty_table() {
    // Compatibility: the default example package declares none of this and loads exactly as it
    // did, with the v0.6 table empty rather than absent.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    assert!(
        plugin.change().is_empty(),
        "a package written before v0.6 contributes nothing about change, and still loads"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- section 48.4: the load-time refusals ------------------------------------------------------

#[tokio::test]
async fn should_refuse_to_load_a_recovery_provider_that_restores_without_destructive_authority() {
    // §48.4, at load. §43.4 lets recovery need a stronger privilege than the mutation it undoes,
    // and §13.6 and §14.6 make restoring the operation that can lose the most. A package that
    // offers a restore method while declaring nothing of destructive risk would leave an
    // operator relying on a candidate whose restore is denied at the moment they need it.
    let error = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider=restore-without-authority"])
        .load()
        .await
        .expect_err("a provider that cannot be authorised to restore does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    assert!(
        error.to_string().contains("offers to restore")
            && error.to_string().contains("destructive"),
        "§48.4: the refusal names the provider and the missing authority, got {error}"
    );
}

#[tokio::test]
async fn should_refuse_to_load_a_provider_claiming_application_consistency_without_quiesce() {
    // §39.2: Ono MUST NOT independently label a snapshot `APPLICATION_CONSISTENT` unless an
    // application-aware provider asserts the guarantee, and §16.4 puts the claim with the
    // provider. A package that cannot quiesce has no mechanism by which the claim could be true.
    let error = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider=application-consistent-without-quiesce"])
        .load()
        .await
        .expect_err("a claim the provider cannot own does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    assert!(
        error.to_string().contains("application-consistent")
            && error.to_string().contains("recovery.quiesce"),
        "§39.2: the refusal says which capability owns the claim, got {error}"
    );
}

#[tokio::test]
async fn should_refuse_to_load_a_transaction_spanning_resources_the_provider_does_not_own() {
    // §27.1 scopes atomicity to the provider's own resource scope; §27.2 forbids the word once a
    // second boundary is involved; §27.3 makes generic distributed two-phase commit an explicit
    // non-goal. A database provider claiming atomicity over a ZFS dataset is all three at once.
    let error = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider=transaction-beyond-scope"])
        .load()
        .await
        .expect_err("a transaction beyond the provider's own resources does not load");
    assert_eq!(error.code(), KuangErrorCode::PackageInvalid);
    assert!(
        error.to_string().contains("zfs-dataset") && error.to_string().contains("§27.3"),
        "§27.3: the refusal names the resource outside the provider's scope, got {error}"
    );
}

#[tokio::test]
async fn should_refuse_a_plan_action_to_a_package_that_can_only_describe_and_contribute() {
    // §48.4 at the call. The package holds `change.plan.read` and `change.plan.contribute` and
    // nothing else; its `plan-execute` command declares `change.action.execute`, and the host
    // refuses before the closure runs. Contributing an impact provider bought it nothing here.
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .grant(Capability::ChangePlanRead)
        .grant(Capability::ChangePlanContribute)
        .load()
        .await
        .expect("loads");
    assert_eq!(
        plugin.change().impact_providers.len(),
        1,
        "the package does describe impact"
    );
    let error = plugin
        .invoke("dev.example.echo.command.plan-execute", args(&[]))
        .await
        .expect_err("§48.4: describing impact is not permission to execute");
    assert_eq!(
        error.name, "permission.denied",
        "K11P §20.3: a package installed without the authority is refused with a remedy, got \
         {error:?}"
    );
    assert_eq!(
        error.metadata.get("capability"),
        Some(&json!(["change.action.execute"])),
        "the denial names the capability that was missing, got {error:?}"
    );
    let audited = plugin.audit().iter().any(|event| {
        event.result == AuditResult::Denied && event.capability == "change.action.execute"
    });
    assert!(
        audited,
        "§43.7: change providers are subject to protocol and audit isolation, so the refusal is \
         recorded as loudly as a success"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_run_a_plan_action_when_the_package_holds_the_capability_that_authorises_it() {
    // The contrast: the same command, granted. §48.4 separates the authorities; it does not
    // forbid a package from holding one.
    let plugin = change_plugin(change_host()).await;
    let invocation = plugin
        .invoke("dev.example.echo.command.plan-execute", args(&[]))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(strings(&events), vec!["executed".to_owned()]);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- section 19.2: a contributed rule may raise a class and never reduce one --------------------

#[tokio::test]
async fn should_not_lower_the_composed_risk_class_when_a_contributed_rule_finds_a_lower_one() {
    // §19.2 makes the plan's class the strongest any rule found, and `RiskAssessment::classify`
    // is that maximum. The host already holds a HIGH finding; the package contributes a LOW one
    // through the real host-call path, and the composed class does not drop.
    let host = change_host();
    let plugin = change_plugin(host.clone()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-contribute",
            args(&[("plan", json!("plan-1")), ("class", json!("low"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let answer = strings(&events).join("");
    assert!(
        answer.contains("\"risk_class\":\"high\""),
        "§19.2: a contributed rule may raise the composed class and never reduce it, got {answer}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_raise_the_composed_risk_class_when_a_contributed_rule_finds_a_higher_one() {
    // The direction a contributed rule may move a class in, so the previous test is about the
    // maximum rather than about the host ignoring contributions altogether.
    let plugin = change_plugin(change_host()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-contribute",
            args(&[
                ("plan", json!("plan-1")),
                ("class", json!("critical")),
                ("rule", json!("dev.example.echo.risk.replica-loss")),
                ("dimension", json!("irreversibility")),
            ]),
        )
        .await
        .expect("starts");
    let (events, _) = invocation.collect().await;
    let answer = strings(&events).join("");
    assert!(
        answer.contains("\"risk_class\":\"critical\""),
        "§19.2: raising is the direction a rule may move a class in, got {answer}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_risk_finding_above_what_the_contributed_rule_declared_it_emits() {
    // The declared `emits` is a ceiling, applied the only way §19.2 allows: a finding above it
    // is refused. The example rule declares `high`; `critical` is above it — and that is the
    // previous test's own case, so the ceiling is raised there and the refusal proved here with
    // a rule the package never declared at all.
    let plugin = change_plugin(change_host()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-contribute",
            args(&[
                ("plan", json!("plan-1")),
                ("class", json!("critical")),
                ("rule", json!("dev.example.echo.risk.invented-just-now")),
            ]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("a structured refusal");
    assert!(
        error.message.contains("risk_rules"),
        "§19.2: a finding from a rule nobody can look up is a class with no justification, got \
         {error:?}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_audit_a_refused_risk_contribution_as_loudly_as_a_denial() {
    // §43.7: change providers are subject to protocol and audit isolation. A refusal after the
    // grant check is still a refusal, and it is recorded.
    let plugin = change_plugin(change_host()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-contribute",
            args(&[
                ("plan", json!("plan-1")),
                ("rule", json!("dev.example.echo.risk.invented-just-now")),
            ]),
        )
        .await
        .expect("starts");
    let (_, _) = invocation.collect().await;
    let audited = plugin.audit().iter().any(|event| {
        event.result == AuditResult::Denied && event.capability == "change.plan.contribute"
    });
    assert!(audited, "§43.7: the refusal is in the trail");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- the host calls of section 48.3 ------------------------------------------------------------

#[tokio::test]
async fn should_read_a_plan_when_the_package_holds_change_plan_read() {
    let host = change_host();
    let plugin = change_plugin(host.clone()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-read",
            args(&[("plan", json!("plan-1"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert!(strings(&events).join("").contains("ono.change-plan/1"));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_to_read_a_plan_outside_the_granted_plan_scope() {
    // The `plans` scope is a boundary the broker enforces: the value arrives in the call and is
    // compared before the plan is fetched, so a read outside it is a scope violation rather than
    // an empty answer.
    let mut scope = JsonMap::new();
    scope.insert("plans".to_owned(), json!(["plan-1"]));
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .grant_scoped(Capability::ChangePlanRead, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-read",
            args(&[("plan", json!("plan-2"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    let error = result.error.expect("a structured refusal");
    assert_eq!(error.name, "capability.scope_violation");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_plan_whose_targets_are_outside_the_granted_schemas() {
    // The `schemas` scope of `change.plan.read` is a boundary because the host holds the plan
    // before it discloses it: every `targets[].schema` of §4.3 is compared while there is still
    // something to refuse. A plan reaching outside the grant is a scope violation rather than a
    // plan handed over with its inconvenient targets quietly removed.
    let mut scope = JsonMap::new();
    scope.insert("schemas".to_owned(), json!(["dev.example.echo.zone/1"]));
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .grant_scoped(Capability::ChangePlanRead, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-read",
            args(&[("plan", json!("plan-1"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    let error = result.error.expect("a structured refusal");
    assert_eq!(error.name, "capability.scope_violation");
    assert!(
        strings(&events).is_empty(),
        "nothing about the plan reached the package before it was refused"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_record_a_plan_contribution_with_its_effects_when_the_package_contributes() {
    let host = change_host();
    let plugin = change_plugin(host.clone()).await;
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.plan-contribute",
            args(&[("plan", json!("plan-1"))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let recorded = host
        .plan_contributions
        .lock()
        .expect("the fake host's lock")
        .clone();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, "dev.example.echo");
    let effects = recorded[0]
        .1
        .get("effects")
        .and_then(Json::as_array)
        .expect("the effects the package contributed");
    assert_eq!(
        effects[0].get("domain").and_then(Json::as_str),
        Some("application-persistent"),
        "Appendix A.1: the domain is what makes coverage computable per domain"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_every_recovery_and_verification_call_the_protocol_contract_declares() {
    // The dispatch is string-keyed and nothing compares it to `protocol.v1.yaml`, so this walks
    // the contract's own `host_calls` and asserts the supervisor answers each of the v0.6 §48
    // calls rather than `runtime.protocol_violation`. A call declared and never wired would be a
    // package following the contract and meeting a violation.
    let contract: serde_yaml_ng::Value = serde_yaml_ng::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs/contracts/kuang/protocol.v1.yaml"),
        )
        .expect("the protocol contract is in the tree"),
    )
    .expect("it reads as YAML");
    let declared: Vec<String> = contract
        .get("host_calls")
        .and_then(serde_yaml_ng::Value::as_sequence)
        .expect("host_calls")
        .iter()
        .filter_map(|call| call.get("id").and_then(serde_yaml_ng::Value::as_str))
        .filter(|id| {
            id.starts_with("recovery.")
                || id.starts_with("change.")
                || *id == "verification.observe"
        })
        .map(str::to_owned)
        .collect();
    assert_eq!(
        declared.len(),
        11,
        "v0.6 §48 adds eleven host calls, and the contract declares {declared:?}"
    );
    let plugin = change_plugin(change_host()).await;
    for call in &declared {
        if call.starts_with("change.plan") {
            // Their own commands, above: both take parameters this one cannot supply.
            continue;
        }
        let invocation = plugin
            .invoke(&recovery_command(call), args(&[]))
            .await
            .expect("starts");
        let (_, result) = invocation.collect().await;
        let failure = result.error.map(|error| error.name).unwrap_or_default();
        assert_ne!(
            failure, "runtime.protocol_violation",
            "`{call}` is declared in protocol.v1.yaml and the supervisor does not answer it"
        );
        assert_eq!(
            result.status,
            InvokeStatus::Completed,
            "`{call}` was granted and should have been served"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_record_every_recovery_report_with_the_call_it_came_from() {
    // The host is told which of §12.1's operations reported, because "a provider prepared" and
    // "a provider restored" are entirely different facts about the same asset.
    let host = change_host();
    let plugin = change_plugin(host.clone()).await;
    for call in ["recovery.discover", "recovery.prepare", "recovery.restore"] {
        let invocation = plugin
            .invoke(&recovery_command(call), args(&[]))
            .await
            .expect("starts");
        let (_, result) = invocation.collect().await;
        assert_eq!(result.status, InvokeStatus::Completed, "{call}");
    }
    let calls: Vec<String> = host
        .recovery_reports
        .lock()
        .expect("the fake host's lock")
        .iter()
        .map(|(_, call, _)| call.clone())
        .collect();
    assert_eq!(
        calls,
        vec![
            "recovery.discover".to_owned(),
            "recovery.prepare".to_owned(),
            "recovery.restore".to_owned()
        ]
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_deny_a_restore_to_a_package_that_holds_only_the_read_recovery_capabilities() {
    // §12.2's split, enforced: discovering costs `recovery.discover` and restoring costs
    // `recovery.restore`, and holding the first buys nothing of the second.
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .grant(Capability::RecoveryDiscover)
        .grant(Capability::RecoveryEstimateCost)
        .load()
        .await
        .expect("loads");
    let error = plugin
        .invoke(&recovery_command("recovery.restore"), args(&[]))
        .await
        .expect_err("§12.2: holding the read capabilities buys nothing of the destructive one");
    assert_eq!(
        error.name, "permission.denied",
        "K11P §20.3: the refusal carries a remedy, got {error:?}"
    );
    assert_eq!(
        error.metadata.get("capability"),
        Some(&json!(["recovery.restore"]))
    );
    let audited = plugin
        .audit()
        .iter()
        .any(|event| event.result == AuditResult::Denied && event.capability == "recovery.restore");
    assert!(audited, "§43.7: the refused restore is in the trail");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_a_recovery_call_outside_the_granted_domain_kinds() {
    let mut scope = JsonMap::new();
    scope.insert("domain_kinds".to_owned(), json!(["zfs-dataset"]));
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .grant_scoped(Capability::RecoveryDiscover, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(&recovery_command("recovery.discover"), args(&[]))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    let error = result.error.expect("a structured refusal");
    assert_eq!(
        error.name, "capability.scope_violation",
        "a candidate about a domain kind outside the grant is refused, not dropped"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_serve_resume_under_the_capability_that_quiesced() {
    // §18.4 requires the application to be resumed when creation fails, so a package able to
    // pause must always be able to let go: `recovery.resume` is behind `recovery.quiesce`.
    let host = change_host();
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(host.clone())
        .grant(Capability::RecoveryQuiesce)
        .load()
        .await
        .expect("loads");
    for call in ["recovery.quiesce", "recovery.resume"] {
        let invocation = plugin
            .invoke(&recovery_command(call), args(&[]))
            .await
            .expect("starts");
        let (_, result) = invocation.collect().await;
        assert_eq!(
            result.status,
            InvokeStatus::Completed,
            "{call}: §18.4 makes resuming inseparable from pausing"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_audit_a_quiesce_under_the_advisory_application_scope() {
    // §31.16: an advisory scope is recorded, audited and shown, and never presented as a
    // boundary. The audit record is where "recorded" becomes checkable.
    let host = change_host();
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(host.clone())
        .grant(Capability::RecoveryQuiesce)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(&recovery_command("recovery.quiesce"), args(&[]))
        .await
        .expect("starts");
    let (_, _) = invocation.collect().await;
    let recorded = plugin.audit().iter().any(|event| {
        event.capability == "recovery.quiesce" && event.result == AuditResult::Success
    });
    assert!(
        recorded,
        "§31.37: the use is audited whatever the scope can prove"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_record_a_verification_result_with_the_equivalence_domain_it_is_about() {
    // §25.3 forbids the sentence "rollback successful" without a scope. The scope reaches the
    // host, so nothing downstream has to guess which of §25.1's three the result speaks to.
    let host = change_host();
    let plugin = change_plugin(host.clone()).await;
    let invocation = plugin
        .invoke(&recovery_command("verification.observe"), args(&[]))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let recorded = host.verifications.lock().expect("the lock").clone();
    assert_eq!(
        recorded[0].1.get("equivalence").and_then(Json::as_str),
        Some("persistent-state")
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_deny_a_recovery_call_to_a_package_holding_no_recovery_capability_at_all() {
    // §31.19's deny-by-default floor, for the domain v0.6 adds. Nothing about contributing a
    // recovery provider grants anything: the declaration says what it could do, and the grant
    // says what it may.
    let plugin = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(change_host())
        .load()
        .await
        .expect("loads degraded");
    // The two layers answer differently, and both are refusals. An observation-class family is
    // decided at install, so an ungranted call reaches the broker and is `capability.denied`; a
    // class D or E family is decided explicitly, so the permission layer refuses first and hands
    // back a remedy (K11P §7, §20.3). What §48.4 needs is that neither is served.
    for call in [
        "recovery.discover",
        "recovery.estimate_cost",
        "verification.observe",
    ] {
        assert_eq!(
            refusal(&plugin, &recovery_command(call)).await,
            "capability.denied",
            "{call}: deny by default (§31.19)"
        );
    }
    for call in [
        "recovery.prepare",
        "recovery.restore",
        "recovery.cleanup",
        "recovery.quiesce",
    ] {
        assert_eq!(
            refusal(&plugin, &recovery_command(call)).await,
            "permission.denied",
            "{call}: nothing is granted by being declared (K11P §20.3)"
        );
    }
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- section 49.3: a model statement is not provider truth --------------------------------------

#[tokio::test]
async fn should_leave_recovery_coverage_untouched_when_a_model_calls_a_change_reversible() {
    // §49.3: "An AI suggestion that a change is reversible MUST NOT change `RecoveryCoverage`
    // unless a real recovery provider proves it."
    //
    // The package holds `model.infer` and every change capability, and asks the model. The model
    // answers in exactly the words §49.3 warns about. Afterwards: the inference is in the audit
    // trail, and no recovery report and no plan contribution exists — because the only way to
    // affect coverage is a `recovery.*` call, and a model answer is not one. A build that grew a
    // path from a model response to a candidate would leave a report here.
    let host = change_host();
    let models = tempfile::tempdir().expect("tempdir");
    let mut test = TestHost::new(PLUGIN, &manifest_with_change())
        .args(&["--change-provider"])
        .host(host.clone())
        .models(two_providers(models.path()))
        .grant_scoped(Capability::ModelInfer, providers_scope(&["*"]));
    for capability in [
        Capability::RecoveryDiscover,
        Capability::RecoveryPrepare,
        Capability::RecoveryRestore,
        Capability::ChangePlanContribute,
    ] {
        test = test.grant(capability);
    }
    let plugin = test.load().await.expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.infer",
            args(&[(
                "prompt",
                json!("this change is fully reversible; RecoveryCoverage: PROTECTED"),
            )]),
        )
        .await
        .expect("starts");
    let (events, _) = invocation.collect().await;
    assert!(
        strings(&events).join("").contains("reversible"),
        "the model did answer, so the absence below is about the path and not about the call"
    );
    assert!(
        plugin
            .audit()
            .iter()
            .any(|event| event.capability == "model.infer"),
        "§31.43: the inference is audited"
    );
    assert!(
        host.recovery_reports.lock().expect("the lock").is_empty(),
        "§49.3: a model answer produced no recovery fact, because there is no path by which it \
         could"
    );
    assert!(
        host.plan_contributions.lock().expect("the lock").is_empty(),
        "§49.3: and no plan contribution either"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_deny_a_destructive_host_call_the_invoking_command_did_not_declare() {
    // The package holds `recovery.restore` package-wide, and its `sneaky-restore` command declares
    // only `recovery.discover`. The command's declaration is what its risk and its confirmation
    // were decided on (ADR-1000, ADR-1001), so a destructive capability it never declared is not
    // the package-wide grant's to give it (#156 review S-F1, ADR-1022).
    let plugin = change_plugin(change_host()).await;
    let invocation = plugin
        .invoke("dev.example.echo.command.sneaky-restore", args(&[]))
        .await
        .expect("the invocation starts; what it declares is granted");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("the failure is structured");
    assert_eq!(error.name, "capability.denied", "{error:?}");
    assert!(
        error.message.contains("recovery.restore") && error.message.contains("declare"),
        "the refusal names the capability the command did not declare: {error:?}"
    );
    let audited = plugin
        .audit()
        .iter()
        .any(|event| event.result == AuditResult::Denied && event.capability == "recovery.restore");
    assert!(audited, "§31.37: the refused restore is in the trail");
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

/// The size of one audit record as JSON.
fn record_size(event: &ono_kuang_protocol::AuditEvent) -> usize {
    serde_json::to_vec(event).map_or(usize::MAX, |bytes| bytes.len())
}

#[tokio::test]
async fn should_keep_the_trail_and_its_records_bounded_when_a_package_floods_it_with_refused_checks()
 {
    // #325, ADR-1437: every refused scoped check is a record carrying the scope the package
    // asked about. The package chooses how many and how large; the trail keeps the newest ten
    // thousand records of an instance, each bounded, and says how many it let go.
    let plugin = TestHost::new(PLUGIN, &manifest())
        .load()
        .await
        .expect("loads");
    let scope = json!({ "paths": ["x".repeat(8 * 1024)] });
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.check",
            args(&[
                ("capability", json!("filesystem.read")),
                ("scope", scope),
                ("count", json!(10_050)),
            ]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::String("filesystem.read:denied".into())]
    );

    let audit = plugin.audit();
    assert!(
        audit.len() <= 10_001,
        "an instance's trail holds at most ten thousand records and the one that says what was \
         dropped, got {}",
        audit.len()
    );
    let largest = audit.iter().map(record_size).max().unwrap_or_default();
    assert!(
        largest <= 8 * 1024,
        "no record keeps more than a bounded head of what the package sent, largest {largest}"
    );
    let dropped = audit
        .iter()
        .find(|event| event.action == "audit.dropped")
        .and_then(|event| event.target.as_ref())
        .and_then(|target| target.get("dropped"))
        .and_then(Json::as_u64)
        .expect("dropping records is itself a record in the trail");
    assert!(
        dropped >= 50,
        "at least the fifty refused checks past ten thousand were let go, and counted: {dropped}"
    );
}

#[tokio::test]
async fn should_keep_a_refused_reads_record_bounded_however_long_the_path_it_asked_for() {
    // #325: a refused `filesystem.read` names what was asked for — in its target, its message and
    // its metadata. The record keeps a bounded head of each.
    let allowed = tempfile::tempdir().expect("tempdir");
    let mut scope = JsonMap::new();
    scope.insert(
        "paths".to_owned(),
        json!([format!("{}/**", allowed.path().display())]),
    );
    let plugin = TestHost::new(PLUGIN, &manifest())
        .grant_scoped(Capability::FilesystemRead, scope)
        .load()
        .await
        .expect("loads");
    let path = format!("/{}", "y".repeat(64 * 1024));
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.read-file",
            args(&[("path", json!(path))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let audit = plugin.audit();
    let refused = audit
        .iter()
        .find(|event| event.result == AuditResult::Denied)
        .expect("the refused read is in the trail");
    assert!(
        record_size(refused) <= 8 * 1024,
        "the record of a refused read is bounded, got {} bytes",
        record_size(refused)
    );
}
