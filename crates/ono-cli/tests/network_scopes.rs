//! What a `network.connect` grant reaches through the real binary: a scoped grant that names no
//! ports or no hosts reaches none (ADR-1484), while a grant naming both, or no scope at all,
//! reaches what it says. Every destination is a loopback listener the test owns and counts.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0913).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;
use ono_testkit::{Scratch, scratch};
use support::{Destination, ono_with_packages_at_home as ono};

/// The example package under `<scratch>/plugins`, asking for `network.connect` unscoped, so the
/// operator's grant is the only scope there is.
fn plugin_home() -> Scratch {
    let home = scratch();
    home.write(
        "plugins/dev.example.echo/manifest.yaml",
        r#"format: kuang-package/1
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
    - network.connect
network:
  outbound: none
"#,
    );
    let binary = ono_testkit::ono_binary()
        .parent()
        .expect("the target directory")
        .join("kuang-example-plugin");
    let entry = home.path().join("plugins/dev.example.echo/runtime/echo");
    std::fs::create_dir_all(entry.parent().expect("a parent")).expect("the runtime directory");
    ono_testkit::executable_copy(&binary, &entry);
    home
}

/// Grants `network.connect` with `scopes` (each `key=values`) and connects to `host:port` in the
/// same session.
fn granted_connect(home: &Scratch, scopes: &[&str], host: &str, port: u16) -> ono_testkit::Run {
    let scope: String = scopes
        .iter()
        .map(|scope| format!(" --scope \"{scope}\""))
        .collect();
    ono(
        home,
        &format!(
            "grant capability network.connect --plugin dev.example.echo{scope} | count; load plugin dev.example.echo; echo:connect --host \"{host}\" --port {port} --send ping | to json"
        ),
    )
}

fn assert_reached(run: &ono_testkit::Run, destination: &Destination, why: &str) {
    run.assert_success();
    assert!(
        run.stdout().contains("pong"),
        "{why}: the bytes came back; got {:?}",
        run.output()
    );
    assert!(destination.reached() >= 1, "{why}: the destination saw it");
}

fn assert_not_reached(run: &ono_testkit::Run, destination: &Destination, why: &str) {
    assert!(
        run.stderr().contains("Ono-Sendai-K11302"),
        "{why}: refused as outside the grant (capability.scope_violation); got {:?}",
        run.output()
    );
    assert!(
        !run.stdout().contains("pong"),
        "{why}: nothing came back; got {:?}",
        run.output()
    );
    assert_eq!(destination.reached(), 0, "{why}: nothing was connected");
}

// --- ADR-1484 ------------------------------------------------------------------------------------

#[test]
fn should_reach_no_port_when_an_operator_grant_names_hosts_only() {
    let home = plugin_home();
    let destination = Destination::open();
    let run = granted_connect(&home, &["hosts=127.0.0.1"], "127.0.0.1", destination.port);
    assert_not_reached(
        &run,
        &destination,
        "capabilities.v1.yaml: absent ports mean no port",
    );
}

#[test]
fn should_reach_no_host_when_an_operator_grant_names_ports_only() {
    let home = plugin_home();
    let destination = Destination::open();
    let run = granted_connect(
        &home,
        &[&format!("ports={}", destination.port)],
        "127.0.0.1",
        destination.port,
    );
    assert_not_reached(&run, &destination, "a port is not a destination");
}

#[test]
fn should_reach_the_named_port_a_range_or_every_port_and_nothing_else() {
    let home = plugin_home();
    let exact = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.0.0.1", &format!("ports={}", exact.port)],
        "127.0.0.1",
        exact.port,
    );
    assert_reached(&run, &exact, "the exact port");

    let ranged = Destination::open();
    let run = granted_connect(
        &home,
        &[
            "hosts=127.0.0.1",
            &format!("ports={}-{}", ranged.port, ranged.port),
        ],
        "127.0.0.1",
        ranged.port,
    );
    assert_reached(&run, &ranged, "a range bounded on both sides by the port");

    let any = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.0.0.1", "ports=*"],
        "127.0.0.1",
        any.port,
    );
    assert_reached(&run, &any, "`*` names every port, deliberately");

    let outside = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.0.0.1", &format!("ports={}", exact.port)],
        "127.0.0.1",
        outside.port,
    );
    assert_not_reached(&run, &outside, "a port the grant does not name");
}

#[test]
fn should_reach_any_destination_with_a_deliberately_unscoped_grant() {
    let home = plugin_home();
    let destination = Destination::open();
    let run = granted_connect(&home, &[], "127.0.0.1", destination.port);
    assert_reached(
        &run,
        &destination,
        "an unscoped grant of a package that asks unscoped is the whole family (ADR-1484)",
    );
}
