//! A shutdown the shell does not wait out: `unload plugin` and a reload wait for an instance at
//! most the shell's grace period, and an instance whose actor is still serving a call is shut
//! down as soon as that call ends (issue #327, ADR-1412).
//!
//! The instance's actor answers one thing at a time. What holds it in the first test is the one
//! thing a test can hold without a timer: a just-in-time question the person has not answered
//! yet. The person is faked — a consent source that says when it has been asked and answers when
//! the test lets it — and the broker and the package are real. In the second, the shell itself
//! runs the package, and what holds the actor is a wait the package asked for on a listener
//! nobody connects to.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0913).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;
use support::example_binary;

use ono_kuang_protocol::{Manifest, PluginState, ShutdownReason};
use ono_kuang_supervisor::{ConsentAnswer, ConsentRequest, ConsentSource, LoadConfig, Supervisor};
use serde_json::json;

/// The example package declaring nothing about permissions, so running a program is a
/// just-in-time permission derived from its class (K11P §8.1, ADR-0600 §4).
const MANIFEST: &str = r#"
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
"#;

/// A person who has been asked and has not answered yet: says that the question arrived, then
/// waits until the test lets them answer.
#[derive(Debug)]
struct Pondering {
    asked: Mutex<mpsc::Sender<()>>,
    answer: Mutex<mpsc::Receiver<()>>,
}

impl ConsentSource for Pondering {
    fn consent(&self, request: &ConsentRequest) -> ConsentAnswer {
        let _ = self
            .asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(());
        // Bounded, so a test that fails before it lets the person answer does not leave a thread
        // the runtime would wait for at its end.
        let _ = self
            .answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv_timeout(Duration::from_secs(60));
        ConsentAnswer::required(request, "the test decides nothing")
    }
}

#[tokio::test]
async fn should_stop_waiting_for_a_shutdown_at_its_bound_and_still_end_the_instance_once_it_is_free()
 {
    let (asked, question_arrived) = mpsc::channel();
    let (let_answer, answer) = mpsc::channel();
    let manifest = Manifest::parse(MANIFEST).expect("the fixture manifest is valid");
    let mut config = LoadConfig::new(example_binary(), manifest);
    config.consent = Arc::new(Pondering {
        asked: Mutex::new(asked),
        answer: Mutex::new(answer),
    });
    let plugin = Supervisor::load(config)
        .await
        .expect("the example package loads");
    let mut arguments = serde_json::Map::new();
    arguments.insert("program".to_owned(), json!("/bin/true"));
    let invocation = plugin
        .invoke("dev.example.echo.command.exec", arguments)
        .await
        .expect("starts: a just-in-time family does not refuse the invocation");

    // From here the actor is serving the program's question, and stays there until the person
    // answers.
    tokio::task::spawn_blocking(move || question_arrived.recv_timeout(Duration::from_secs(60)))
        .await
        .expect("the wait for the question")
        .expect("the question is put to the person");

    let finished = tokio::time::timeout(
        Duration::from_secs(30),
        plugin.shutdown_within(ShutdownReason::Unload, Duration::from_millis(200)),
    )
    .await
    .expect("a bounded shutdown returns at its bound, not when the actor is free");
    assert!(
        !finished,
        "the actor is held by an unanswered question, so the shutdown cannot have finished yet"
    );

    let_answer.send(()).expect("the person answers");
    // A probe queues behind the shutdown that was delivered while the actor was held, so its
    // answer comes only after that shutdown has been carried out — and an instance that was
    // shut down answers no probe. No second shutdown is asked for.
    let probed = tokio::time::timeout(Duration::from_secs(30), plugin.probe())
        .await
        .expect("the instance ends once its actor is free");
    assert!(
        probed.is_err(),
        "the instance was shut down, so nothing answers the probe: {probed:?}"
    );
    drop(invocation);
    assert_eq!(
        plugin.state(),
        PluginState::Enabled,
        "the shutdown nobody waited for was still carried out: the instance is unloaded"
    );
}

/// The example package installed under `<home>/plugins`, free to ask for a listener on any port.
fn listening_package(home: &ono_testkit::Scratch) {
    home.write(
        "plugins/dev.example.echo/manifest.yaml",
        MANIFEST.replace(
            "    - process.exec\n",
            "    - process.exec\n    - network.listen: {ports: [\"*\"]}\n",
        ),
    );
    let entry = home.path().join("plugins/dev.example.echo/runtime/echo");
    std::fs::create_dir_all(entry.parent().expect("a parent")).expect("the runtime directory");
    ono_testkit::executable_copy(example_binary(), &entry);
}

#[test]
fn should_unload_a_package_within_the_grace_period_while_its_century_long_wait_is_in_flight() {
    // #327: a package asks `streams.next` to wait a century (`PT876000H`) for a peer nobody
    // sends. `unload plugin`, typed while that wait is in flight, returns within the shell's
    // grace period of two seconds, and the shell then ends — it waits neither a century nor
    // the call it interrupted (ADR-1412).
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a port")
        .local_addr()
        .expect("addr")
        .port();
    let home = ono_testkit::scratch();
    listening_package(&home);
    // The package's invocation is under way once the instance is active; it says it is listening
    // and asks for the wait at once, so a moment later the wait is in flight.
    let script = format!(
        "grant capability network.listen --plugin dev.example.echo --scope \"ports={port}\" | count\n\
         load plugin dev.example.echo\n\
         echo:await-peer --port {port} --deadline \"PT876000H\" | count &\n\
         while (get plugin | where id == \"dev.example.echo\" and state == \"active\" | count) == 0 {{ sleep 0.01 }}\n\
         sleep 0.3\n\
         let before = now()\n\
         unload plugin dev.example.echo | count\n\
         let took = now() - before\n\
         echo \"unloaded in $took\"\n\
         echo (took < 4s)\n"
    );
    let root = home.path();
    let run = ono_testkit::Shell::new()
        .args(["-c", script.as_str()])
        .env("HOME", root.join("home").display().to_string())
        .env("XDG_STATE_HOME", root.join("state").display().to_string())
        .env("XDG_CONFIG_HOME", root.join("config").display().to_string())
        .env("XDG_CACHE_HOME", root.join("cache").display().to_string())
        .env(
            "ONO_PLUGIN_PATH",
            root.join("plugins").display().to_string(),
        )
        .cwd(root)
        .timeout(Duration::from_secs(30))
        .try_run()
        .unwrap_or_else(|error| {
            panic!(
                "`unload plugin` returned and the shell ended within thirty seconds while the \
                 package's wait was in flight: {error}"
            )
        });
    run.assert_success();
    assert_eq!(
        run.stdout().trim().lines().last(),
        Some("true"),
        "`unload plugin` returned within the grace period (two seconds, and less than four \
         seconds with the shell's own work), not when the wait it interrupted was answered at the \
         call deadline: {:?}",
        run.output()
    );
}
