//! The place view's semantic words with roles (v0.7 §7.4, §44.2, §2 invariant 12; ADR-1242): a
//! link that is not connected is a degraded link, and says so in its word first and its colour
//! second. Presentation snapshots, never a semantic contract (v0.4 §43.5).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_render::{Layout, Node, Presentation, Theme};
use ono_spatial_render::{place_view, place_view_cells};
use ono_value::{FieldType, Provenance, RecordValue, SchemaId, Value, builtin_schemas};

mod support;
use support::schema;

const WARNING: &str = "\u{1b}[38;5;179m";
const RESET: &str = "\u{1b}[0m";

/// A link of the root's link map, as `ono.link-place/1` carries it.
fn link(name: &str, state: Option<&str>) -> Value {
    let id = SchemaId::new("ono.link-place", 1);
    let schema = builtin_schemas()
        .get(&id)
        .expect("the contract is embedded");
    let mut builder = RecordValue::builder(schema, Provenance::local("test", id))
        .set("name", Value::string(name))
        .expect("name");
    if let Some(state) = state {
        builder = builder.set("state", Value::string(state)).expect("state");
    }
    Value::Record(std::sync::Arc::new(builder.build()))
}

fn root(links: Vec<Value>) -> RecordValue {
    let view = schema(
        "ono.place-view",
        &[
            ("label", FieldType::String),
            ("hostname", FieldType::String),
            ("links", FieldType::list(FieldType::Any)),
        ],
    );
    RecordValue::builder(
        view,
        Provenance::local("test", SchemaId::new("ono.place-view", 1)),
    )
    .set("label", Value::string("SYSTEM"))
    .expect("label")
    .set("hostname", Value::string("web01"))
    .expect("hostname")
    .set("links", Value::list(links))
    .expect("links")
    .build()
}

fn drawn(view: &RecordValue, presentation: Presentation) -> Vec<String> {
    Layout::new(80).render_nodes_styled(
        &[Node::Text(place_view_cells(view, 80))],
        &Theme::default(),
        presentation,
    )
}

#[test]
fn should_give_a_link_that_is_not_connected_the_warning_role() {
    let view = root(vec![
        link("prod/web02", Some("connected")),
        link("home/nas01", Some("disconnected")),
    ]);
    let words = place_view(&view, 80);
    assert!(
        words
            .iter()
            .any(|line| line == "   prod/web02     connected"),
        "{words:#?}"
    );
    assert!(
        words
            .iter()
            .any(|line| line == "   home/nas01     disconnected  never connected"),
        "{words:#?}"
    );
    let rich = drawn(&view, Presentation::Terminal);
    assert!(
        rich.iter().any(|line| line
            == &format!("   home/nas01     {WARNING}disconnected{RESET}  never connected")),
        "the word plays the role `link-place.v1.yaml` gives it: {rich:#?}"
    );
    assert!(
        rich.iter()
            .any(|line| line == "   prod/web02     connected"),
        "a connected link is routine and stays quiet (§44.2): {rich:#?}"
    );
    for presentation in [Presentation::Plain, Presentation::Redirect] {
        assert_eq!(drawn(&view, presentation), words, "{presentation:?}");
    }
}

#[test]
fn should_draw_no_state_a_link_does_not_carry() {
    let view = root(vec![link("home/nas01", None)]);
    let rich = drawn(&view, Presentation::Terminal);
    assert!(
        !rich.iter().any(|line| line.contains('\u{1b}')),
        "no state, no word and no role: {rich:#?}"
    );
}

#[test]
fn should_not_say_a_link_without_a_state_was_never_connected() {
    // A record that carries no state says nothing about the link's past: "never connected" is a
    // state the record did not give, and an unknown is never filled in (v0.2 §35.3, v0.7 §2
    // invariant 11).
    let view = root(vec![link("home/nas01", None)]);
    let words = place_view(&view, 80);
    let line = words
        .iter()
        .find(|line| line.contains("home/nas01"))
        .expect("the link is drawn");
    assert!(
        !line.contains("never connected"),
        "no state, no claim about it: {words:#?}"
    );
}
