//! What a `network.connect` grant reaches through the real binary: a scoped grant that names no
//! ports or no hosts reaches none (ADR-1484), and the broker decides the address a connection
//! goes to, not only the name it was asked for (ADR-1485).
//!
//! Every destination is a loopback listener the test owns and counts. Names that a resolver
//! turns into loopback addresses without any DNS (`localhost`, and numeric spellings such as
//! `127.1` that the C library reads as addresses) stand in for a name whose answer points
//! somewhere the grant never named; no external resolver or host is contacted.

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

// --- ADR-1485 ------------------------------------------------------------------------------------

#[test]
fn should_refuse_a_granted_name_that_resolves_to_a_loopback_address() {
    let home = plugin_home();
    for name in ["127.1", "2130706433", "0x7f.1"] {
        let destination = Destination::open();
        let run = granted_connect(
            &home,
            &[
                &format!("hosts={name}"),
                &format!("ports={}", destination.port),
            ],
            name,
            destination.port,
        );
        assert_not_reached(
            &run,
            &destination,
            &format!(
                "`{name}` is a name whose answer is loopback, which only an address entry reaches"
            ),
        );
        assert!(
            run.stderr().contains("127.0.0.1"),
            "the refusal names the address: {:?}",
            run.stderr()
        );
    }
}

#[test]
fn should_refuse_loopback_through_a_wildcard_host_entry() {
    let home = plugin_home();
    let destination = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=*", &format!("ports={}", destination.port)],
        "127.0.0.1",
        destination.port,
    );
    assert_not_reached(
        &run,
        &destination,
        "`*` names every name, not the machine's own services",
    );
}

#[test]
fn should_reach_loopback_through_an_address_entry_or_localhost() {
    let home = plugin_home();
    let by_address = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.0.0.1", &format!("ports={}", by_address.port)],
        "127.0.0.1",
        by_address.port,
    );
    assert_reached(&run, &by_address, "an address entry names the address");

    let mapped = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.0.0.1", &format!("ports={}", mapped.port)],
        "::ffff:127.0.0.1",
        mapped.port,
    );
    assert_reached(
        &run,
        &mapped,
        "an IPv4-mapped spelling of a granted address is that address",
    );

    let local = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=localhost", &format!("ports={}", local.port)],
        "localhost",
        local.port,
    );
    assert_reached(&run, &local, "`localhost` means the loopback interface");
}

#[test]
fn should_record_the_address_a_connection_went_to() {
    let home = plugin_home();
    let destination = Destination::open();
    let run = ono(
        &home,
        &format!(
            "grant capability network.connect --plugin dev.example.echo --scope hosts=localhost --scope ports={port} | count; load plugin dev.example.echo; echo:connect --host localhost --port {port} | count; get audit --plugin dev.example.echo | where action == \"network.connect\" | select target | to json",
            port = destination.port
        ),
    );
    run.assert_success();
    assert!(
        run.stdout().contains("\"host\":\"localhost\"")
            && run.stdout().contains("\"address\":\"127.0.0.1\""),
        "the trail names the name and the address (ADR-1485 §4): {:?}",
        run.output()
    );
}

#[test]
fn should_record_the_address_a_connection_was_refused_at() {
    // Review M-3: a destination that refuses the connection is still named in the trail.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = closed.local_addr().expect("an address").port();
    drop(closed);
    let home = plugin_home();
    let run = ono(
        &home,
        &format!(
            "grant capability network.connect --plugin dev.example.echo --scope hosts=127.0.0.1 --scope ports={port} | count; load plugin dev.example.echo; echo:connect --host 127.0.0.1 --port {port} | count; get audit --plugin dev.example.echo | where action == \"network.connect\" | where result == \"failed\" | select target | to json"
        ),
    );
    assert!(
        run.stdout().contains("\"address\":\"127.0.0.1\""),
        "the failed attempt names its address: {:?}",
        run.output()
    );
}

#[test]
fn should_name_the_grant_that_reaches_a_names_loopback_answer() {
    // A-3: a name the system resolves to loopback (Docker Desktop's `kubernetes.docker.internal`)
    // is reached by granting the name and the address together; the refusal says so.
    let home = plugin_home();
    let refused_at = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.1", &format!("ports={}", refused_at.port)],
        "127.1",
        refused_at.port,
    );
    assert!(
        run.stderr().contains("hosts=127.1,127.0.0.1"),
        "the remedy names the name and the address: {:?}",
        run.stderr()
    );
    let reached = Destination::open();
    let run = granted_connect(
        &home,
        &["hosts=127.1,127.0.0.1", &format!("ports={}", reached.port)],
        "127.1",
        reached.port,
    );
    run.assert_success();
    assert!(run.stdout().contains("pong"), "{:?}", run.output());
}
