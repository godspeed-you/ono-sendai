//! `map links --connections`: which of this host's connections reach a host this session links
//! to, on what evidence (v0.4 §14.5, §19.4, §43.3, issue #309, ADR-1098).
//!
//! Real peers — `ono --agent --listen` on their own loopback addresses, with homes and identities
//! of their own — and real TCP connections: the shell's own link to a peer, and one the test opens
//! to a listener it owns. Every peer on one machine shares the kernel's socket table and its boot,
//! so every peer holds the mirror of every connection and is proven to be this machine: a single
//! link shows the shell's wiring end to end, two that the map says "ambiguous" instead of picking
//! one.
//!
//! Those peers cannot show the evidence being weighed, because they always hold it. The second
//! half of the suite links far agents whose connection tables and boot the test writes
//! (`support::far_side`): the mirror held or not, the same service with another client, a
//! loopback mirror from another machine, and a partial table (review TST-1, ADR-1098). What no
//! test here proves is two real machines: a non-loopback 4-tuple is graded by the unit contract
//! in `correlate.rs`.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0925).
#![cfg(feature = "remote")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::{Scratch, scratch};
use serde_json::Value;

mod support;
use support::peers::{Peer, pin};

fn client_of(peers: &[&Peer]) -> Scratch {
    let home = scratch();
    for peer in peers {
        pin(&home, peer);
        peer.authorize(&home);
    }
    home
}

fn correlated_map(home: &Scratch, peers: &[&Peer]) -> Value {
    let links: Vec<String> = peers
        .iter()
        .map(|peer| format!("link host {} --transport tcp", peer.address))
        .collect();
    let run = support::ono_at_home(
        home,
        &format!("{}; map links --connections --json", links.join("; ")),
    );
    run.assert_success();
    support::json_lines(&run)
        .pop()
        .unwrap_or_else(|| panic!("map links writes one document, got {:?}", run.stdout()))
}

fn entries(map: &Value, subject: &str) -> Vec<Value> {
    map["correlations"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry["subject"] == subject)
        .collect()
}

fn reaching(map: &Value) -> Vec<Value> {
    map["edges"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|edge| edge["relation"] == "connection.reaches_host")
        .collect()
}

#[test]
fn should_correlate_a_connection_with_the_linked_host_whose_socket_mirrors_it() {
    // A real connection the test owns: a listener on 127.0.0.31 and a client connected to it.
    // The far agent's socket table holds the mirror, so the connection reaches that host on two
    // sides' evidence: `strong`, with the evidence on the edge.
    let far = Peer::start("127.0.0.30", &[]);
    let home = client_of(&[&far]);
    let listener = std::net::TcpListener::bind("127.0.0.31:0").expect("a listener");
    let port = listener.local_addr().expect("bound").port();
    let client = std::net::TcpStream::connect(("127.0.0.31", port)).expect("connected");
    let (_accepted, _) = listener.accept().expect("accepted");
    let ours = client.local_addr().expect("the client's end");

    let map = correlated_map(&home, &[&far]);
    let edges = reaching(&map);
    let wanted = format!("{ours}");
    let edge = edges
        .iter()
        .find(|edge| edge["evidence"]["local"] == wanted.as_str())
        .unwrap_or_else(|| panic!("the test's connection {wanted} is correlated, got {edges:#?}"));
    assert_eq!(
        edge["confidence"], "strong",
        "two sides observed it, got {edge}"
    );
    assert_eq!(edge["evidence"]["basis"], "two_sided");
    assert_eq!(edge["evidence"]["link"], far.address);
    assert_eq!(edge["evidence"]["remote"], format!("127.0.0.31:{port}"));
    assert!(
        edge["evidence"]["far_socket"].is_string(),
        "the edge names the far socket it mirrors, got {edge}"
    );
    assert_eq!(edge["provider"], "ono.link.correlate");
    let link_read = entries(&map, "link");
    assert_eq!(link_read[0]["status"], "read", "got {link_read:#?}");
}

#[test]
fn should_say_ambiguous_and_draw_nothing_when_two_linked_hosts_hold_the_same_evidence() {
    // Two peers on one kernel both hold the mirror of every connection: the evidence cannot tell
    // them apart, so the map says so, names both, and draws no edge for either.
    let one = Peer::start("127.0.0.32", &[]);
    let two = Peer::start("127.0.0.33", &[]);
    let home = client_of(&[&one, &two]);
    let listener = std::net::TcpListener::bind("127.0.0.34:0").expect("a listener");
    let port = listener.local_addr().expect("bound").port();
    let client = std::net::TcpStream::connect(("127.0.0.34", port)).expect("connected");
    let (_accepted, _) = listener.accept().expect("accepted");
    let ours = format!("{}", client.local_addr().expect("the client's end"));

    let map = correlated_map(&home, &[&one, &two]);
    assert!(
        !reaching(&map)
            .iter()
            .any(|edge| edge["evidence"]["local"] == ours.as_str()),
        "an ambiguous connection is not resolved by picking one"
    );
    let said = entries(&map, "connection");
    let ambiguous = said
        .iter()
        .find(|entry| {
            entry["connection"]
                .as_str()
                .is_some_and(|text| text.contains(&ours))
        })
        .unwrap_or_else(|| panic!("the connection is reported, got {said:#?}"));
    assert_eq!(ambiguous["status"], "ambiguous");
    let links = ambiguous["links"].as_array().cloned().unwrap_or_default();
    assert!(
        links.contains(&Value::from(one.address.clone()))
            && links.contains(&Value::from(two.address.clone())),
        "both candidates are named, got {ambiguous}"
    );
}

#[test]
fn should_report_a_far_side_that_refuses_its_socket_table_and_infer_nothing_from_it() {
    let far = Peer::start("127.0.0.35", &[]);
    let home = scratch();
    pin(&home, &far);
    far.authorize_without_observe(&home);

    let map = correlated_map(&home, &[&far]);
    assert!(
        reaching(&map).is_empty(),
        "nothing is inferred from a table not read"
    );
    let read = entries(&map, "link");
    assert_eq!(read[0]["status"], "not_permitted", "got {read:#?}");
}

#[test]
fn should_read_no_far_table_unless_correlation_is_asked_for() {
    let far = Peer::start("127.0.0.36", &[]);
    let home = client_of(&[&far]);
    let run = support::ono_at_home(
        &home,
        &format!(
            "link host {} --transport tcp; map links --json",
            far.address
        ),
    );
    run.assert_success();
    let map = support::json_lines(&run).pop().expect("the map");
    assert!(map["correlations"].is_null(), "got {}", map["correlations"]);
    assert!(reaching(&map).is_empty());
}

// --- A far side whose tables the test writes (review TST-1) ---------------------------------
//
// The suites above link real agents, and every real agent here reads this kernel's socket table:
// it always holds the mirror, so they cannot fail for the reason they exist. These link far
// agents whose connection tables are what the test says they are, and a connection the test
// owns, so the far side holding the mirror — or not — is the variable.

use std::net::{SocketAddr, TcpListener, TcpStream};

use support::far_side::{Boot, FarAgent, Tables};

/// A connection the test owns: a listener on `host` and a client connected to it.
struct Owned {
    /// The client's end — this host's local end of the connection.
    here: SocketAddr,
    /// The listener's end — the connection's remote end.
    there: SocketAddr,
    _streams: (TcpStream, TcpStream, TcpListener),
}

fn owned_connection(host: &str) -> Owned {
    let listener = TcpListener::bind((host, 0)).expect("a listener");
    let there = listener.local_addr().expect("bound");
    let client = TcpStream::connect(there).expect("connected");
    let (accepted, _) = listener.accept().expect("accepted");
    Owned {
        here: client.local_addr().expect("the client's end"),
        there,
        _streams: (client, accepted, listener),
    }
}

fn tables(sockets: Vec<(SocketAddr, SocketAddr)>, boot: Boot) -> Tables {
    Tables {
        sockets,
        padding: 0,
        boot,
    }
}

fn map_with(home: &Scratch, far: &[&FarAgent]) -> Value {
    let links: Vec<String> = far
        .iter()
        .map(|agent| format!("link host {} --transport tcp", agent.address))
        .collect();
    let run = support::ono_at_home(
        home,
        &format!("{}; map links --connections --json", links.join("; ")),
    );
    run.assert_success();
    support::json_lines(&run)
        .pop()
        .unwrap_or_else(|| panic!("map links writes one document, got {:?}", run.stdout()))
}

fn edge_from(map: &Value, here: SocketAddr) -> Option<Value> {
    reaching(map)
        .into_iter()
        .find(|edge| edge["evidence"]["local"] == here.to_string().as_str())
}

#[test]
fn should_draw_no_edge_when_the_far_side_does_not_hold_the_mirror() {
    // The far side is this machine (its boot is this kernel's), so a loopback mirror would be
    // evidence — and it holds none: the connection reaches nothing it can show.
    let ours = owned_connection("127.0.0.51");
    let unrelated: SocketAddr = "127.0.0.52:7000".parse().expect("an end");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.50",
        &client,
        tables(
            vec![(unrelated, "127.0.0.1:7001".parse().expect("an end"))],
            Boot::ThisMachine,
        ),
    );
    support::far_side::pin(&client, &far);

    let map = map_with(&client, &[&far]);
    assert_eq!(
        entries(&map, "link")[0]["status"],
        "read",
        "the far tables were read, got {}",
        map["correlations"]
    );
    assert!(
        edge_from(&map, ours.here).is_none(),
        "a far side that does not hold the mirror of {} → {} gives no edge, got {:#?}",
        ours.here,
        ours.there,
        reaching(&map)
    );
}

#[test]
fn should_not_take_the_same_service_with_another_client_as_two_sided_evidence() {
    // The far side serves the very endpoint this connection reaches — to a different client.
    let ours = owned_connection("127.0.0.54");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.53",
        &client,
        tables(
            vec![(ours.there, "127.0.0.1:1".parse().expect("an end"))],
            Boot::ThisMachine,
        ),
    );
    support::far_side::pin(&client, &far);

    let map = map_with(&client, &[&far]);
    assert!(
        edge_from(&map, ours.here).is_none(),
        "another client's socket on the same service is not this connection's mirror, got {:#?}",
        reaching(&map)
    );
}

#[test]
fn should_correlate_on_two_sides_when_the_far_side_holds_the_mirror() {
    let ours = owned_connection("127.0.0.56");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.55",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    support::far_side::pin(&client, &far);

    let map = map_with(&client, &[&far]);
    let edge = edge_from(&map, ours.here)
        .unwrap_or_else(|| panic!("the mirrored connection is correlated, got {map}"));
    assert_eq!(edge["confidence"], "strong", "got {edge}");
    assert_eq!(edge["evidence"]["basis"], "two_sided");
    assert_eq!(edge["evidence"]["remote"], ours.there.to_string());
    assert_eq!(
        edge["evidence"]["far_socket"],
        format!("{} → {}", ours.there, ours.here)
    );
}

#[test]
fn should_take_no_loopback_mirror_as_evidence_from_a_far_side_that_is_another_machine() {
    // Every machine has 127.0.0.1: a far side that runs another kernel and reports a loopback
    // socket reports its own, whatever its ports (ADR-1098).
    let ours = owned_connection("127.0.0.58");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.57",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::Elsewhere),
    );
    support::far_side::pin(&client, &far);

    let map = map_with(&client, &[&far]);
    assert!(
        edge_from(&map, ours.here).is_none(),
        "a loopback mirror on another machine is no evidence, got {:#?}",
        reaching(&map)
    );
}

#[test]
fn should_draw_no_strong_edge_while_another_links_table_is_partial() {
    // One link holds the mirror; the other's connection table holds more than the reader's
    // bound, so it is cut, and what it did not show — perhaps the same mirror — cannot be
    // excluded.
    let ours = owned_connection("127.0.0.61");
    let client = scratch();
    let holder = FarAgent::start(
        "127.0.0.59",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    let cut = FarAgent::start(
        "127.0.0.60",
        &client,
        Tables {
            sockets: Vec::new(),
            padding: ono_cli::spatial::correlate::MAX_SOCKETS + 1,
            boot: Boot::ThisMachine,
        },
    );
    support::far_side::pin(&client, &holder);
    support::far_side::pin(&client, &cut);

    let map = map_with(&client, &[&holder, &cut]);
    assert!(
        edge_from(&map, ours.here).is_none(),
        "no edge while another table is partial, got {:#?}",
        reaching(&map)
    );
    let said = entries(&map, "connection");
    let entry = said
        .iter()
        .find(|entry| {
            entry["connection"]
                .as_str()
                .is_some_and(|text| text.contains(&ours.here.to_string()))
        })
        .unwrap_or_else(|| panic!("the connection is reported, got {said:#?}"));
    assert_eq!(entry["status"], "ambiguous", "got {entry}");
    assert_eq!(
        entry["partial"],
        serde_json::json!([cut.address]),
        "the partial table is named, got {entry}"
    );
    let read = entries(&map, "link");
    let cut_read = read
        .iter()
        .find(|entry| entry["link"] == cut.address.as_str())
        .unwrap_or_else(|| panic!("the cut link is reported, got {read:#?}"));
    assert_eq!(cut_read["status"], "partial", "got {cut_read}");
}

// --- `follow host --resolve`: the request path of the exit (review R2R-1) ------------------
//
// v0.4.1 §34.3: "v0.4.1 MUST resolve any state where `follow <relation>` refuses because the
// relation is expensive while another unrelated command can acquire it but the user has no way
// to request it through `follow`." From a connection place, `follow host --resolve` correlates
// that one connection with the same reads and the same grading `map links --connections` uses.

/// What `follow <word>` said from the place of the test's connection `ours`, through `links`:
/// the error it raised as JSON (`code`, `message`, `help`, `details`), or `null` and the trail.
fn follow_from(home: &Scratch, links: &[&str], ours: &Owned, follow: &str) -> ono_testkit::Run {
    let links: Vec<String> = links
        .iter()
        .map(|address| format!("link host {address} --transport tcp"))
        .collect();
    let run = support::ono_at_home(
        home,
        &format!(
            "{}; enter process {}; follow socket :{}; {follow}",
            links.join("; "),
            std::process::id(),
            ours.here.port()
        ),
    );
    run.assert_success();
    run
}

fn refusal_of(home: &Scratch, links: &[&str], ours: &Owned, word: &str) -> Value {
    let run = follow_from(
        home,
        links,
        ours,
        &format!(
            "try {{ follow {word} }} catch e {{ $e | select code name message help metadata | to json }}"
        ),
    );
    let said: Value = serde_json::from_str(&support::last_line(&run))
        .unwrap_or_else(|_| panic!("`follow {word}` is refused, got {:?}", run.stdout()));
    let said = match said {
        Value::Array(mut rows) if rows.len() == 1 => rows.remove(0),
        other => other,
    };
    single_spaced(&said.to_string());
    said
}

/// A refusal or a diagnostic of these paths is prose: a run of spaces in it is a line
/// continuation lost in the source, not something a reader should see (review R3-2).
fn single_spaced(text: &str) {
    assert!(
        !text.contains("  "),
        "what the user is told has no run of spaces in it, got {text}"
    );
}

#[test]
fn should_follow_a_connection_to_the_linked_host_whose_far_side_mirrors_it() {
    let ours = owned_connection("127.0.0.66");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.65",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    support::far_side::pin(&client, &far);

    // The reviewer's reproduction: `look` at the connection first, then the request.
    for word in ["host", "hosts", "connection.reaches_host"] {
        let run = follow_from(
            &client,
            &[&far.address],
            &ours,
            &format!("look; follow {word} --resolve; trail --json"),
        );
        let trail: Value = serde_json::from_str(&support::last_line(&run))
            .unwrap_or_else(|_| panic!("the trail is written, got {:?}", run.stdout()));
        let step = trail
            .as_array()
            .and_then(|steps| steps.last())
            .cloned()
            .unwrap_or_else(|| panic!("a step was taken, got {trail}"));
        assert_eq!(step["movement"], "follow", "got {step}");
        assert_eq!(step["relation_id"], "connection.reaches_host", "got {step}");
        assert_eq!(
            step["host"], far.address,
            "`follow {word} --resolve` stands on the linked host's root, got {step}"
        );
        assert!(
            !step["scope_crossing"].is_null(),
            "the crossing is visible on the step (§14.5), got {step}"
        );
        let said = run.stderr();
        assert!(
            said.contains("strong") && said.contains("two_sided") && said.contains(&far.address),
            "the edge's confidence and evidence are said, got {said}"
        );
        for line in said
            .lines()
            .filter(|line| line.contains("reaches the linked host"))
        {
            single_spaced(line);
        }
    }
}

#[test]
fn should_refuse_to_follow_a_connection_two_linked_hosts_both_mirror_and_name_them() {
    let ours = owned_connection("127.0.0.69");
    let client = scratch();
    let one = FarAgent::start(
        "127.0.0.67",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    let two = FarAgent::start(
        "127.0.0.68",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    support::far_side::pin(&client, &one);
    support::far_side::pin(&client, &two);

    let said = refusal_of(
        &client,
        &[&one.address, &two.address],
        &ours,
        "host --resolve",
    );
    assert_eq!(said["name"], "spatial.ambiguous_selector", "got {said}");
    let text = said.to_string();
    assert!(
        text.contains(&one.address) && text.contains(&two.address),
        "both candidate links are named, got {said}"
    );
}

#[test]
fn should_say_no_linked_host_is_known_to_be_reached_when_no_far_side_holds_the_mirror() {
    let ours = owned_connection("127.0.0.71");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.70",
        &client,
        tables(
            vec![(
                "127.0.0.72:7000".parse().expect("an end"),
                "127.0.0.1:7001".parse().expect("an end"),
            )],
            Boot::ThisMachine,
        ),
    );
    support::far_side::pin(&client, &far);

    let said = refusal_of(&client, &[&far.address], &ours, "host --resolve");
    assert_eq!(said["name"], "spatial.no_relation", "got {said}");
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|text| text.contains("no linked host is known to be reached")),
        "got {said}"
    );
}

#[test]
fn should_say_not_permitted_when_the_far_side_refuses_its_tables_to_follow() {
    let far = Peer::start("127.0.0.73", &[]);
    let home = scratch();
    pin(&home, &far);
    far.authorize_without_observe(&home);
    let ours = owned_connection("127.0.0.74");

    let said = refusal_of(&home, &[&far.address], &ours, "host --resolve");
    assert_eq!(said["name"], "spatial.permission_denied", "got {said}");
    assert!(
        said.to_string().contains("not_permitted") && said.to_string().contains(&far.address),
        "the refusing link is named as not permitted, got {said}"
    );
}

#[test]
fn should_name_resolve_as_the_request_path_of_a_connections_hosts_exit() {
    // Without `--resolve` the exit stays unread and the refusal names the request that reads it
    // — which now works (v0.4.1 §34.3).
    let ours = owned_connection("127.0.0.76");
    let client = scratch();
    let far = FarAgent::start(
        "127.0.0.75",
        &client,
        tables(vec![(ours.there, ours.here)], Boot::ThisMachine),
    );
    support::far_side::pin(&client, &far);
    for word in ["host", "hosts", "connection.reaches_host"] {
        let said = refusal_of(&client, &[&far.address], &ours, word);
        assert_eq!(said["name"], "spatial.unsupported", "got {said}");
        assert!(
            said["help"]
                .as_str()
                .is_some_and(|help| help.contains(&format!("follow {word} --resolve"))),
            "the refusal names `--resolve`, got {said}"
        );
    }
}

#[test]
fn should_refuse_a_map_depth_or_a_correlation_it_cannot_draw_with_words_that_fit() {
    // Review COR-9: `--depth 0` is not a third hop, and `--connections` inside a link is not a
    // target that was not found.
    let home = scratch();
    let shallow = support::ono_at_home(
        &home,
        "try { map links --depth 0 } catch e { $e | select code message help | to json }",
    );
    shallow.assert_success();
    let said = support::last_line(&shallow);
    assert!(
        said.contains("is 1 or 2") && !said.contains("third hop"),
        "a depth below one is told what the depths are, got {said}"
    );
    let inside = support::ono_at_home(
        &home,
        "link host testbox --transport local; jump testbox; try { map links --connections } \
         catch e { $e | select code message | to json }",
    );
    inside.assert_success();
    let said = support::last_line(&inside);
    assert!(
        said.contains("spatial.unsupported") || said.contains("Ono-Sendai-E1009"),
        "a correlation asked for inside a link is unsupported there, got {said}"
    );
}
