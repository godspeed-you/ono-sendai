//! What a just-in-time consent answer grants: exactly the values the person was shown, and
//! nothing the text of those values would match if it were read as a pattern (K11P §14.3;
//! issue #323, ADR-1411).
//!
//! The broker is the real one and the package is the SDK's example package, genuinely loaded; the
//! only thing faked is the person, by a consent source that answers what the test wrote down and
//! remembers what it was asked. Every test asserts what the source was asked and how the calls
//! ended — outcomes at the protocol boundary, not how the broker stores a grant.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0913).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;
use std::sync::Arc;
use support::example_binary;

use ono_kuang_protocol::{InvokeResult, Manifest, ShutdownReason};
use ono_kuang_supervisor::{
    ConsentAnswer, ConsentDuration, LoadConfig, LoadedPlugin, ScriptedConsent, Supervisor,
};
use serde_json::{Value as Json, json};

/// The example package, with running a program, using a secret and connecting to a host each
/// decided just in time — the three kinds of value a person is asked about: a path, a name, and a
/// name beside a port.
const MANIFEST: &str = r#"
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
    - secret.use
    - network.connect
network:
  outbound: brokered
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
    - id: run-helper
      kind: execute-helper
      title: Run a helper program
      purpose: do what the test asks
      phase: jit
      recommended: false
      grants:
        - capability: process.exec
          scope: runtime-derived
    - id: use-secret
      kind: secret-use
      title: Use a secret without seeing its value
      phase: jit
      recommended: false
      grants:
        - capability: secret.use
          scope: runtime-derived
    - id: reach-host
      kind: external-observe
      title: Connect to a host
      phase: jit
      recommended: false
      grants:
        - capability: network.connect
          scope: runtime-derived
"#;

/// The example package under the real broker, with `consent` answering for the person.
async fn load(consent: Arc<ScriptedConsent>) -> LoadedPlugin {
    let manifest = Manifest::parse(MANIFEST).expect("the fixture manifest is valid");
    let mut config = LoadConfig::new(example_binary(), manifest);
    config.consent = consent;
    Supervisor::load(config)
        .await
        .expect("the example package loads")
}

/// Runs `command` with `arguments` to its end.
async fn run(plugin: &LoadedPlugin, command: &str, arguments: Json) -> InvokeResult {
    let Json::Object(arguments) = arguments else {
        panic!("arguments are a record");
    };
    let invocation = plugin
        .invoke(&format!("dev.example.echo.command.{command}"), arguments)
        .await
        .expect("starts: a just-in-time family does not refuse the invocation");
    invocation.collect().await.1
}

fn session_answer() -> ConsentAnswer {
    ConsentAnswer::Allow {
        duration: ConsentDuration::Session,
        scope: None,
    }
}

/// The error a run ended with, by its dotted name.
fn failure_of(result: &InvokeResult) -> Option<String> {
    result.error.as_ref().map(|error| error.name.clone())
}

#[tokio::test]
async fn should_grant_only_the_literal_program_when_consent_is_given_to_a_path_with_glob_characters()
 {
    let scratch = ono_testkit::scratch();
    let root = scratch.path().display().to_string();
    // Neither exists, so the broker checks each exactly as written; the first, read as a glob,
    // would cover the second.
    let consented = format!("{root}/*/helper");
    let other = format!("{root}/sub/helper");
    let consent = ScriptedConsent::answering([session_answer()]);
    let plugin = load(Arc::clone(&consent)).await;
    let exec = |program: &str| json!({"program": program, "arguments": []});

    run(&plugin, "exec", exec(&consented)).await;
    run(&plugin, "exec", exec(&consented)).await;
    assert_eq!(
        consent.asked().len(),
        1,
        "a session answer covers the program the person was shown, without asking again"
    );

    let refused = run(&plugin, "exec", exec(&other)).await;
    let asked = consent.asked();
    assert_eq!(
        asked.len(),
        2,
        "`{other}` was never shown to anyone, so it is a new question, whatever `{consented}` \
         would match as a pattern"
    );
    assert_eq!(asked[1].program(), Some(other.as_str()));
    assert_eq!(
        failure_of(&refused).as_deref(),
        Some("permission.required"),
        "with nobody left to answer, the program that was not consented to does not run"
    );
    plugin.shutdown(ShutdownReason::Unload).await;
}

#[tokio::test]
async fn should_never_ask_about_or_grant_a_name_that_carries_a_pattern_character() {
    // A secret named `*` and a host ending in `*` would each be stored as a pattern over every
    // name they prefix; the question is not put, so no answer can mint that grant.
    let cases = [
        (
            "secret",
            json!({"name": "*"}),
            json!({"name": "api-token"}),
            "secrets",
        ),
        (
            "connect",
            json!({"host": "api.example.com*", "port": 443, "send": "ping"}),
            json!({"host": "api.example.com.elsewhere.example", "port": 443, "send": "ping"}),
            "hosts",
        ),
    ];
    for (command, patterned, plain, key) in cases {
        let consent = ScriptedConsent::answering([session_answer(), session_answer()]);
        let plugin = load(Arc::clone(&consent)).await;

        let refused = run(&plugin, command, patterned.clone()).await;
        assert!(
            consent.asked().is_empty(),
            "`{command}` with {patterned}: nobody is asked about a value a grant could only \
             store as a pattern; asked {:?}",
            consent.asked()
        );
        assert_eq!(
            failure_of(&refused).as_deref(),
            Some("permission.required"),
            "`{command}` with {patterned}: refused, and the refusal says it needs a deliberate \
             decision"
        );

        run(&plugin, command, plain.clone()).await;
        let asked = consent.asked();
        assert_eq!(
            asked.len(),
            1,
            "`{command}` with {plain}: nothing was granted for the pattern, so this is asked about"
        );
        assert!(
            asked[0].uses.iter().any(|(used, _)| used == key),
            "the question is about the `{key}` the call uses: {:?}",
            asked[0].uses
        );
        plugin.shutdown(ShutdownReason::Unload).await;
    }
}
