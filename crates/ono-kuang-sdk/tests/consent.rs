//! Just-in-time consent at the broker (K11P §14, §20.3, §33 Gates H–J, §34.7; ADR-0603), run
//! against the example plugin under the deterministic test host with a scripted consent source.
//!
//! Every test asserts an outcome at the protocol boundary: what the call answered, what the
//! source was asked, what the audit trail recorded. None of them knows how the broker asks.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_kuang_protocol::{AuditResult, Capability, InvokeStatus};
use ono_kuang_supervisor::{ConsentAnswer, ConsentDuration, ScriptedConsent};
use ono_kuang_testhost::TestHost;
use ono_value::Value;
use serde_json::{Map as JsonMap, Value as Json, json};

mod support;
use support::values_of;

const PLUGIN: &str = env!("CARGO_BIN_EXE_kuang-example-plugin");

/// A `kuang-package/2` manifest whose helper execution is a just-in-time permission, as the
/// Kubernetes reference provider declares it (K11P §8.2).
fn declared_manifest() -> String {
    r#"
format: kuang-package/2
package:
  id: dev.example.echo
  name: echo
  version: 0.1.0
  description: Emits what it is asked to emit.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: ">=11.2 <12"
  ono_language: ">=0.2"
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
    - process.exec
network:
  outbound: none
permissions:
  profiles:
    minimal: {title: Minimal, permissions: []}
    recommended: {title: Recommended, permissions: [clock]}
  requests:
    - id: clock
      kind: local-contribution
      title: Read the clock
      phase: automatic
      recommended: true
      grants:
        - capability: clock.read
    - id: login-helper
      kind: execute-helper
      title: Run an external login helper when a context requires it
      purpose: authenticate to the selected context
      phase: jit
      recommended: false
      grants:
        - capability: process.exec
          scope: runtime-derived
"#
    .to_owned()
}

/// A `kuang-package/1` manifest that declares nothing about permissions: `process.exec` is
/// derived as a just-in-time permission (K11P §8.1, ADR-0600 §4).
fn derived_manifest() -> String {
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
    - process.exec
network:
  outbound: none
"#
    .to_owned()
}

/// Two helper programs the tests may name: files that exist, so the broker resolves them to
/// themselves, in a directory the test owns rather than a system path that may be a symlink.
struct Helpers {
    _dir: tempfile::TempDir,
    a: String,
    b: String,
}

fn helpers() -> Helpers {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let mut made = Vec::new();
    for name in ["login-helper", "other-helper"] {
        let path = ono_testkit::executable_script(
            dir.path(),
            name,
            "#!/bin/sh\necho through the broker\n",
        );
        made.push(
            std::fs::canonicalize(&path)
                .expect("canonical")
                .to_string_lossy()
                .into_owned(),
        );
    }
    Helpers {
        _dir: dir,
        b: made.pop().expect("two"),
        a: made.pop().expect("two"),
    }
}

/// A host that runs nothing and answers a `process.exec` as a program that printed one line
/// and exited cleanly — the outside world, faked, so the broker in front of it is real.
#[derive(Debug)]
struct ExecHost;

#[async_trait::async_trait]
impl ono_kuang_supervisor::HostServices for ExecHost {
    async fn object_get(&self, id: Json) -> Result<Json, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost.object_get(id).await
    }
    async fn object_query(
        &self,
        query: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost.object_query(query).await
    }
    async fn object_resolve(
        &self,
        target: String,
        selector: Json,
    ) -> Result<Vec<Json>, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .object_resolve(target, selector)
            .await
    }
    async fn object_snapshot(
        &self,
        query: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost.object_snapshot(query).await
    }
    async fn object_subscribe(
        &self,
        query: Json,
        overflow: Option<String>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .object_subscribe(query, overflow)
            .await
    }
    async fn object_watch(
        &self,
        query: Json,
        policy: Json,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .object_watch(query, policy)
            .await
    }
    async fn relations_query(
        &self,
        from: Option<Json>,
        to: Option<Json>,
        relations: Option<Vec<String>>,
        depth: Option<u64>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .relations_query(from, to, relations, depth)
            .await
    }
    async fn relations_contribute(
        &self,
        package: &str,
        edges: Vec<Json>,
    ) -> Result<u64, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .relations_contribute(package, edges)
            .await
    }
    async fn history_query(
        &self,
        window: Option<String>,
        filter: Option<Json>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .history_query(window, filter)
            .await
    }
    async fn history_append(
        &self,
        package: &str,
        entry: Json,
    ) -> Result<(), ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .history_append(package, entry)
            .await
    }
    async fn process_signal(
        &self,
        object: Json,
        signal: String,
    ) -> Result<Json, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .process_signal(object, signal)
            .await
    }
    async fn process_exec(
        &self,
        _package: &str,
        _program: String,
        _arguments: Vec<String>,
        _environment: Vec<(String, String)>,
    ) -> Result<ono_kuang_supervisor::LiveStream, ono_kuang_supervisor::HostError> {
        Ok(ono_kuang_supervisor::ready_stream(vec![
            json!({"stream": "stdout", "line": "through the broker"}),
            json!({"exited": 0}),
        ]))
    }
    async fn network_connect(
        &self,
        host: String,
        address: std::net::SocketAddr,
        protocol: String,
    ) -> Result<ono_kuang_supervisor::Connection, ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .network_connect(host, address, protocol)
            .await
    }
    async fn network_listen(
        &self,
        port: u16,
        protocol: String,
    ) -> Result<
        tokio::sync::mpsc::Receiver<(String, ono_kuang_supervisor::Connection)>,
        ono_kuang_supervisor::HostError,
    > {
        ono_kuang_supervisor::NoHost
            .network_listen(port, protocol)
            .await
    }
    async fn secret_request(
        &self,
        package: &str,
        name: &str,
        purpose: &str,
    ) -> Result<(), ono_kuang_supervisor::HostError> {
        ono_kuang_supervisor::NoHost
            .secret_request(package, name, purpose)
            .await
    }
}

fn host(manifest: &str) -> TestHost {
    TestHost::new(PLUGIN, manifest).host(std::sync::Arc::new(ExecHost))
}

fn args(pairs: &[(&str, Json)]) -> JsonMap<String, Json> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn exec_args(program: &str) -> JsonMap<String, Json> {
    args(&[
        ("program", json!(program)),
        ("arguments", json!(["through", "the", "broker"])),
    ])
}

fn allow(duration: ConsentDuration) -> ConsentAnswer {
    ConsentAnswer::Allow {
        duration,
        scope: None,
    }
}

#[tokio::test]
async fn should_ask_at_the_call_and_run_the_helper_once_when_allowed_once() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Once)]);
    let plugin = host(&declared_manifest())
        .consent(consent.clone())
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts: a just-in-time family does not refuse the invocation");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{events:?}");
    assert!(
        values_of(&events).contains(&Value::String("stdout: through the broker".into())),
        "the helper ran through the broker: {events:?}"
    );
    let asked = consent.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].permission.id, "login-helper");
    assert_eq!(asked[0].capability, Capability::ProcessExec);
    assert_eq!(
        asked[0].program(),
        Some(helpers.a.as_str()),
        "the exact helper is named (K11P §14.2)"
    );
    assert_eq!(asked[0].arguments, vec!["through", "the", "broker"]);
    assert_eq!(
        asked[0].permission.purpose.as_deref(),
        Some("authenticate to the selected context")
    );

    // `once` is one evaluation: the next call asks again, and with nothing scripted it is refused.
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "permission.required"
    );
    assert_eq!(consent.asked().len(), 2);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_keep_a_session_answer_for_that_program_and_ask_again_for_another() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([
        allow(ConsentDuration::Session),
        allow(ConsentDuration::Session),
    ]);
    let plugin = host(&declared_manifest())
        .consent(consent.clone())
        .load()
        .await
        .expect("loads");
    for _ in 0..2 {
        let invocation = plugin
            .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
            .await
            .expect("starts");
        let (_, result) = invocation.collect().await;
        assert_eq!(result.status, InvokeStatus::Completed);
    }
    assert_eq!(
        consent.asked().len(),
        1,
        "a session answer covers the same program without asking again"
    );
    // Another program is another question (K11P §14.3, Gate I): the grant was scoped to
    // `/bin/echo`, never to process execution at large.
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.b))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let asked = consent.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].program(), Some(helpers.b.as_str()));
    let scope = asked[1]
        .scope
        .as_ref()
        .expect("the narrowest enforceable scope");
    assert_eq!(scope["programs"], json!([helpers.b.clone()]));
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_never_widen_an_always_answer_beyond_the_program_that_was_asked_about() {
    // A source that answers with a wider scope than it was asked about is narrowed back
    // (K11P §34.7): `always for this program` is never unrestricted `process.exec`.
    let helpers = helpers();
    let mut wide = JsonMap::new();
    wide.insert(
        "programs".to_owned(),
        json!([
            helpers.a.clone(),
            format!(
                "{}/**",
                std::path::Path::new(&helpers.a)
                    .parent()
                    .expect("a parent")
                    .display()
            )
        ]),
    );
    let consent = ScriptedConsent::answering([ConsentAnswer::Allow {
        duration: ConsentDuration::Always,
        scope: Some(wide),
    }]);
    let plugin = host(&declared_manifest())
        .consent(consent.clone())
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.b))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(
        result.status,
        InvokeStatus::Failed,
        "`/bin/true` was never consented to, whatever the source answered"
    );
    assert_eq!(
        consent.asked().len(),
        2,
        "another program is asked about again"
    );
    let allowed = plugin
        .audit()
        .into_iter()
        .find(|event| event.action == "permission.allow")
        .expect("the answer is audited");
    assert_eq!(
        allowed.scope,
        Some(json!({"programs": [helpers.a.clone()], "executables": ["login-helper"]})),
        "the grant is scoped to the resolved path and the executable name, and nothing wider"
    );
    assert_eq!(
        allowed.target,
        Some(json!({"permission": "login-helper", "duration": "always"}))
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_refuse_with_permission_denied_when_the_person_says_no() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([]);
    // The source is asked once and refuses as a person would.
    let refusing = std::sync::Arc::new(Refusing);
    let plugin = host(&declared_manifest())
        .consent(refusing)
        .load()
        .await
        .expect("loads");
    let _ = consent;
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "permission.denied");
    assert!(
        error.message.contains("login helper") && error.message.contains(&helpers.a),
        "the message leads with the permission and names the helper (K11P §24.4): {}",
        error.message
    );
    assert!(
        values_of(&events).is_empty(),
        "a denial is a failure, never an empty result (K11P §14.5)"
    );
    let audit = plugin.audit();
    let asked = audit
        .iter()
        .find(|event| event.action == "permission.ask")
        .expect("the question is audited");
    let denied = audit
        .iter()
        .find(|event| event.action == "permission.deny")
        .expect("the answer is audited");
    assert_eq!(denied.result, AuditResult::Denied);
    assert!(asked.correlation.is_some());
    assert_eq!(
        asked.correlation, denied.correlation,
        "one question and its answer share a correlation id (K11P §23.2)"
    );
    let call = audit
        .iter()
        .find(|event| event.action == "process.exec")
        .expect("the call itself is audited");
    assert_eq!(call.result, AuditResult::Denied);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[derive(Debug)]
struct Refusing;

impl ono_kuang_supervisor::ConsentSource for Refusing {
    fn consent(&self, request: &ono_kuang_supervisor::ConsentRequest) -> ConsentAnswer {
        ConsentAnswer::denied(
            request,
            "`set permission echo login-helper --decision allow` allows it",
        )
    }
}

#[tokio::test]
async fn should_answer_permission_required_with_the_remedy_when_nobody_can_be_asked() {
    let helpers = helpers();
    // No consent source: the default answers as a script must be answered (K11P §20.3, Gate J).
    let plugin = host(&declared_manifest()).load().await.expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(error.name, "permission.required");
    assert_eq!(error.metadata["plugin"], json!("dev.example.echo"));
    assert_eq!(error.metadata["permission"], json!("login-helper"));
    assert_eq!(error.metadata["capability"], json!("process.exec"));
    assert_eq!(
        error.metadata["requested_scope"]["program"],
        json!(helpers.a.clone())
    );
    assert_eq!(
        error.metadata["reason"],
        json!("authenticate to the selected context")
    );
    let remedy = error.metadata["remedy"].as_str().expect("a remedy");
    assert!(
        remedy.contains("process.exec") && remedy.contains(&format!("programs={}", helpers.a)),
        "the remedy is a command line for exactly this program: {remedy}"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_answer_ask_to_a_check_of_a_just_in_time_family_nobody_has_decided() {
    let plugin = host(&declared_manifest()).load().await.expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.check",
            args(&[("capability", json!("process.exec"))]),
        )
        .await
        .expect("starts");
    let (events, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert_eq!(
        values_of(&events),
        vec![Value::String("process.exec:ask".into())],
        "a check never prompts, and `ask` is not a grant (ADR-0603 §4)"
    );
    // A family nothing decides just in time is still `denied`.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.check",
            args(&[("capability", json!("filesystem.read"))]),
        )
        .await
        .expect("starts");
    let (events, _) = invocation.collect().await;
    assert_eq!(
        values_of(&events),
        vec![Value::String("filesystem.read:denied".into())]
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_never_ask_over_an_operator_deny() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Always)]);
    let plugin = host(&declared_manifest())
        .consent(consent.clone())
        .deny(Capability::ProcessExec)
        .load()
        .await
        .expect("loads");
    // The command declares `process.exec`, and an operator deny refuses the invocation itself
    // before any code of the package runs — and before anything could be asked.
    let refused = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect_err("refused at the invocation");
    assert_eq!(refused.name, "capability.denied");
    assert!(
        consent.asked().is_empty(),
        "an operator deny is never re-asked (K11P §14.1, ADR-0603 §1)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_derive_a_just_in_time_permission_for_a_package_that_declares_none() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Once)]);
    let plugin = host(&derived_manifest())
        .consent(consent.clone())
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed, "{:?}", result.error);
    let asked = consent.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].permission.id, "process-exec");
    assert_eq!(asked[0].permission.title, "Run external programs");
    assert!(asked[0].permission.derived);
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_not_ask_for_a_family_the_policy_already_grants() {
    let helpers = helpers();
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Once)]);
    let mut scope = JsonMap::new();
    scope.insert(
        "programs".to_owned(),
        json!([format!(
            "{}/**",
            std::path::Path::new(&helpers.a)
                .parent()
                .expect("a parent")
                .display()
        )]),
    );
    let plugin = host(&declared_manifest())
        .consent(consent.clone())
        .grant_scoped(Capability::ProcessExec, scope)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", exec_args(&helpers.a))
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Completed);
    assert!(
        consent.asked().is_empty(),
        "a standing grant is not a question (Gate H)"
    );
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

#[tokio::test]
async fn should_ask_the_source_of_an_invocation_that_waited_for_a_slot_while_another_arrived() {
    // ADR-1023 keeps an invocation's consent source for as long as the invocation is open, and
    // ADR-1027 lets an invocation beyond the ceiling wait for a slot. A waiting invocation is
    // open too: before, the next invocation to arrive dropped the waiting one's source, and when
    // the slot came free its just-in-time question went to the instance's source, which asks
    // nobody (v0.6.5 re-review F3).
    let helpers = helpers();
    let manifest = declared_manifest().replace(
        "  startup: lazy",
        "  startup: lazy\n  max_concurrent_invocations: 1",
    );
    let plugin = host(&manifest).load().await.expect("loads");
    let holder = plugin
        .invoke("dev.example.echo.command.count-forever", JsonMap::new())
        .await
        .expect("takes the only slot");
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Once)]);
    let asking = plugin
        .invoke_with_consent(
            "dev.example.echo.command.exec",
            exec_args(&helpers.a),
            Some(consent.clone()),
        )
        .await
        .expect("waits for the slot");
    let later = plugin
        .invoke(
            "dev.example.echo.command.emit",
            args(&[("count", json!(1))]),
        )
        .await
        .expect("waits behind it");
    holder.cancel().await;
    let _ = holder.finish().await;
    let (events, result) = asking.collect().await;
    assert_eq!(
        result.status,
        InvokeStatus::Completed,
        "the waiting invocation's own source answered its question: {events:?} {result:?}"
    );
    assert_eq!(consent.asked().len(), 1, "it was asked exactly once");
    let _ = later.finish().await;
    plugin
        .shutdown(ono_kuang_protocol::ShutdownReason::Unload)
        .await;
}

// --- ADR-1483: a runtime-derived permission is decided for the exact value at its use -----------

/// The declared manifest with two more runtime-derived permissions: the reference provider's
/// install-phase `cluster-access` and a just-in-time `object-lookup` over `object.read`.
fn derived_at_use_manifest() -> String {
    declared_manifest()
        .replace(
            "    - process.exec\n",
            "    - process.exec\n    - network.connect\n    - object.read\n",
        )
        .replace(
            "  requests:\n",
            "  requests:
    - id: cluster-access
      kind: external-observe
      title: Connect to clusters
      phase: install
      recommended: true
      grants:
        - capability: network.connect
          scope: runtime-derived
    - id: object-lookup
      kind: external-observe
      title: Look objects up
      phase: jit
      recommended: false
      grants:
        - capability: object.read
          scope: runtime-derived
",
        )
}

async fn run_connect(
    plugin: &ono_kuang_supervisor::LoadedPlugin,
    port: u16,
) -> ono_kuang_protocol::InvokeResult {
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.connect",
            args(&[("host", json!("127.0.0.1")), ("port", json!(port))]),
        )
        .await
        .expect("starts");
    invocation.collect().await.1
}

#[tokio::test]
async fn should_not_let_a_stored_grant_for_no_value_stand_for_a_runtime_derived_permission() {
    // What 0.9.0 stored for an install decision on `cluster-access`: no scope at all.
    let consent = ScriptedConsent::answering([]);
    let plugin = TestHost::new(PLUGIN, &derived_at_use_manifest())
        .grant_minted(Capability::NetworkConnect, None, "cluster-access")
        .consent(consent)
        .load()
        .await
        .expect("loads");
    let result = run_connect(&plugin, 8080).await;
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "permission.required",
        "undecided, so asked — and nobody answered (ADR-1483 §5)"
    );
    assert!(
        plugin
            .audit()
            .iter()
            .any(|event| event.action == "permission.ask"),
        "the use was asked about, not allowed"
    );
}

#[tokio::test]
async fn should_ask_an_install_phase_runtime_derived_permission_at_the_call_for_exactly_its_value()
{
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Session)]);
    let plugin = TestHost::new(PLUGIN, &derived_at_use_manifest())
        .consent(consent)
        .load()
        .await
        .expect("loads");
    // Allowed for 127.0.0.1:8080; the host serves no network, so the call then fails there —
    // after the decision, which is what this asserts.
    let first = run_connect(&plugin, 8080).await;
    assert_eq!(
        first.error.expect("the host has no network").name,
        "provider.unavailable"
    );
    let allowed = plugin
        .audit()
        .into_iter()
        .find(|event| event.action == "permission.allow")
        .expect("the answer is in the trail");
    assert_eq!(
        allowed.scope,
        Some(json!({"hosts": ["127.0.0.1"], "ports": ["8080"]})),
        "the answer covers exactly the destination shown"
    );
    let second = run_connect(&plugin, 9090).await;
    assert_eq!(
        second.error.expect("structured").name,
        "permission.required",
        "another port is another question (K11P §14.3)"
    );
}

#[tokio::test]
async fn should_refuse_without_asking_a_runtime_derived_use_that_names_no_value() {
    // `objects.get` names no `schemas` or `targets` value: an answer could only grant the family.
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Session)]);
    let plugin = TestHost::new(PLUGIN, &derived_at_use_manifest())
        .consent(consent)
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.object",
            args(&[("id", json!({"schema": "ono.process/1", "values": [1]}))]),
        )
        .await
        .expect("starts");
    let (_, result) = invocation.collect().await;
    assert_eq!(result.status, InvokeStatus::Failed);
    let error = result.error.expect("structured");
    assert_eq!(
        error.name, "permission.scope_unavailable",
        "K11308: {error:?}"
    );
    assert!(
        !plugin
            .audit()
            .iter()
            .any(|event| event.action == "permission.ask" || event.action == "permission.allow"),
        "nothing was asked and nothing was granted (ADR-1483 §3)"
    );
}

// --- review B-1, S-4: an explicit permission stays explicit, runtime-derived or not -------------

/// The declared manifest with explicit-phase, runtime-derived permissions over a family checked
/// only when an invocation starts (`provider.mutate`) and one checked at the host call
/// (`network.listen`).
fn explicit_derived_manifest() -> String {
    declared_manifest()
        .replace(
            "    - process.exec\n",
            "    - process.exec\n    - provider.mutate\n    - network.listen\n",
        )
        .replace(
            "  requests:\n",
            "  requests:
    - id: provider-change
      kind: external-change
      title: Change resources
      phase: explicit
      recommended: false
      grants:
        - capability: provider.mutate
          scope: runtime-derived
    - id: serve
      kind: host-change
      title: Accept connections
      phase: explicit
      recommended: false
      grants:
        - capability: network.listen
          scope: runtime-derived
",
        )
}

#[tokio::test]
async fn should_never_run_an_explicit_runtime_derived_permission_without_a_concrete_grant() {
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Always)]);
    let plugin = TestHost::new(PLUGIN, &explicit_derived_manifest())
        .consent(consent)
        .load()
        .await
        .expect("loads");
    let error = plugin
        .invoke("dev.example.echo.command.mutate", args(&[]))
        .await
        .expect_err("nothing decided it, so the mutation is refused, not run");
    assert_eq!(
        error.name, "permission.denied",
        "an explicit permission nobody enabled (K11305): {error:?}"
    );
    assert!(
        !plugin
            .audit()
            .iter()
            .any(|event| event.action == "permission.ask" || event.action == "permission.allow"),
        "an explicit permission is never asked at the call"
    );
}

#[tokio::test]
async fn should_not_ask_about_an_explicit_runtime_derived_permission_at_the_call() {
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Always)]);
    let plugin = TestHost::new(PLUGIN, &explicit_derived_manifest())
        .consent(consent)
        .load()
        .await
        .expect("loads");
    let result = match plugin
        .invoke(
            "dev.example.echo.command.listen",
            args(&[("port", json!(9090))]),
        )
        .await
    {
        Ok(invocation) => invocation.collect().await.1,
        Err(error) => {
            assert_eq!(
                error.name, "permission.denied",
                "refused before it runs, not asked: {error:?}"
            );
            assert!(
                !plugin
                    .audit()
                    .iter()
                    .any(|event| event.action == "permission.ask"),
                "nobody was asked"
            );
            return;
        }
    };
    assert_eq!(result.status, InvokeStatus::Failed);
    assert_eq!(
        result.error.expect("structured").name,
        "permission.denied",
        "refused, not asked (permissions.v1.yaml: this class is decided explicitly)"
    );
    assert!(
        !plugin
            .audit()
            .iter()
            .any(|event| event.action == "permission.ask"),
        "nobody was asked"
    );
}

// --- re-review N-1, R-1 ------------------------------------------------------------------------

#[tokio::test]
async fn should_run_an_explicit_runtime_derived_permission_once_a_concrete_grant_stands() {
    // N-1: decided with a concrete value, the command that declares the family runs.
    let mut listen = JsonMap::new();
    listen.insert("ports".to_owned(), json!(["9090"]));
    let plugin = TestHost::new(PLUGIN, &explicit_derived_manifest())
        .grant_minted(Capability::NetworkListen, Some(listen), "serve")
        .load()
        .await
        .expect("loads");
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.listen",
            args(&[("port", json!(9090))]),
        )
        .await
        .expect("the gate lets a command whose family holds a concrete grant start");
    let (_, result) = invocation.collect().await;
    let error = result.error.map(|error| error.name).unwrap_or_default();
    assert_ne!(
        error, "permission.denied",
        "decided, so not refused as undecided"
    );
    assert_ne!(error, "capability.denied");
    assert_ne!(
        error, "capability.scope_violation",
        "port 9090 is the one granted"
    );
}

/// A manifest whose install-phase, runtime-derived permission covers `process.read`, a family the
/// broker checks at no host call.
fn uncallable_derived_manifest() -> String {
    declared_manifest()
        .replace(
            "    - process.exec\n",
            "    - process.exec\n    - process.read\n",
        )
        .replace(
            "  requests:\n",
            "  requests:
    - id: process-view
      kind: external-observe
      title: See processes
      phase: install
      recommended: true
      grants:
        - capability: process.read
          scope: runtime-derived
",
        )
}

#[tokio::test]
async fn should_not_let_a_runtime_derived_family_no_call_decides_pass_the_gate_undecided() {
    // R-1: nothing would ever ask, so the command is refused rather than run undecided.
    let consent = ScriptedConsent::answering([allow(ConsentDuration::Always)]);
    let plugin = TestHost::new(PLUGIN, &uncallable_derived_manifest())
        .consent(consent)
        .load()
        .await
        .expect("loads");
    // Probed through the package's own check, which shares the gate's rule: `process.read` is
    // not something a call would ask about.
    let invocation = plugin
        .invoke(
            "dev.example.echo.command.check",
            args(&[("capability", json!("process.read"))]),
        )
        .await
        .expect("starts");
    let (events, _) = invocation.collect().await;
    let shown = support::values_of(&events)
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !shown.contains("ask"),
        "a family no call decides is never `ask`: {shown}"
    );
}
