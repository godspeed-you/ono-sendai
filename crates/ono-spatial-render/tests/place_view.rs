//! What the compact textual place view says, asserted without a terminal (spec v0.4 §24.1,
//! §24.2, §3.6, §39.3).
//!
//! §43.5 makes renderer output a presentation test and never a semantic contract, so nothing here
//! asserts what a place *is*. What it does assert is that a line the reader takes as a statement
//! about the list above it is a statement about the list above it: §24.2 forbids the renderer
//! from implying an exit that is not one, and a bare count printed under the exits implies
//! exactly that.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_value::{FieldType, Provenance, RecordValue, SchemaId, Value};

mod support;
use support::schema;

/// The root place as `look` finds it on an ordinary host: six exits, and a neighbourhood whose
/// budget hid a great many of the places behind them.
fn root_view(hidden: i128) -> RecordValue {
    let group_schema = schema(
        "ono.place-group",
        &[
            ("label", FieldType::String),
            ("state", FieldType::String),
            ("count", FieldType::Int),
            ("detail", FieldType::String),
        ],
    );
    let neighborhood_schema = schema(
        "ono.spatial-neighborhood",
        &[("hidden_count", FieldType::Int)],
    );
    let view_schema = schema(
        "ono.place-view",
        &[
            ("label", FieldType::String),
            ("hostname", FieldType::String),
            ("groups", FieldType::list(FieldType::Any)),
            ("neighborhood", FieldType::Any),
        ],
    );

    let group = |label: &str, count: i128| {
        Value::Record(std::sync::Arc::new(
            RecordValue::builder(
                group_schema.clone(),
                Provenance::local("test", SchemaId::new("ono.place-group", 1)),
            )
            .set("label", Value::string(label))
            .expect("label")
            .set("state", Value::string("available"))
            .expect("state")
            .set("count", Value::Int(count))
            .expect("count")
            .set("detail", Value::Null)
            .expect("detail")
            .build(),
        ))
    };
    let neighborhood = Value::Record(std::sync::Arc::new(
        RecordValue::builder(
            neighborhood_schema,
            Provenance::local("test", SchemaId::new("ono.spatial-neighborhood", 1)),
        )
        .set("hidden_count", Value::Int(hidden))
        .expect("hidden_count")
        .build(),
    ));

    RecordValue::builder(
        view_schema,
        Provenance::local("test", SchemaId::new("ono.place-view", 1)),
    )
    .set("label", Value::string("SYSTEM"))
    .expect("label")
    .set("hostname", Value::string("testbox"))
    .expect("hostname")
    .set(
        "groups",
        Value::list(vec![
            group("COMPUTE", 4),
            group("NETWORK", 7),
            group("STORAGE", 4),
            group("CONTAINERS", 7),
            group("IDENTITY", 3),
            group("DEVICES", 215),
        ]),
    )
    .expect("groups")
    .set("neighborhood", neighborhood)
    .expect("neighborhood")
    .build()
}

#[test]
fn should_say_what_the_hidden_count_counts_when_the_view_bounded_the_neighborhood() {
    // §24.1 and §24.2 with §3.6. The hidden count belongs to the *neighbourhood* — the places
    // behind the exits that the view budget left out — and `look` prints it under the exits,
    // where a reader takes it for more of them. At the root that read as "this machine has 205
    // exits", which §24.2 forbids the renderer from implying.
    let lines = ono_spatial_render::place_view(&root_view(199), 100);
    let rendered = lines.join("\n");
    let hidden = lines
        .iter()
        .find(|line| line.contains("199"))
        .unwrap_or_else(|| panic!("the view discloses what it left out (§3.6), got {rendered}"));
    assert!(
        hidden.contains("neighbours"),
        "§24.2: the count says what it counts rather than reading as more exits, got {hidden:?} \
         in {rendered}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.contains("COMPUTE")).count(),
        1,
        "the exits themselves are unchanged, got {rendered}"
    );
}

#[test]
fn should_leave_the_disclosure_out_when_the_view_hid_nothing() {
    // The other half: a place whose neighbourhood fitted says nothing about what it hid, because
    // it hid nothing. A line that always appears is not a disclosure.
    let lines = ono_spatial_render::place_view(&root_view(0), 100);
    let rendered = lines.join("\n");
    assert!(
        !rendered.contains("not shown"),
        "nothing was hidden, so nothing is disclosed, got {rendered}"
    );
}

#[test]
fn should_keep_the_disclosure_inside_a_narrow_terminal() {
    // §39.3: the view stays usable at 40 columns, so the line that says what was hidden is
    // written to fit rather than truncated into nonsense.
    for width in [40usize, 80, 120] {
        let lines = ono_spatial_render::place_view(&root_view(199), width);
        let hidden = lines
            .iter()
            .find(|line| line.contains("199"))
            .unwrap_or_else(|| panic!("the disclosure survives at {width} columns"));
        assert!(
            hidden.chars().count() <= width,
            "§39.3: nothing is drawn past the right edge at {width} columns, got {hidden:?}"
        );
        assert!(
            hidden.contains("neighbours"),
            "§24.2: the count says what it counts at every width, got {hidden:?}"
        );
    }
}

#[test]
fn should_spell_its_own_prose_in_ascii_where_the_terminal_draws_no_unicode() {
    // Dogfood DF-18 (v0.7 §29.4, §46.6): at `TERM=dumb` or `LANG=C` the startup horizon and
    // `look` printed `199 more neighbours not shown — `near` lists them`. What the renderer writes
    // itself takes the ASCII spelling where the profile draws no Unicode; a value's own text is
    // the value's (ADR-1303).
    let ascii = ono_spatial_render::place_view_cells_in(
        &root_view(199),
        100,
        ono_spatial_render::Charset::Ascii,
    );
    let rendered: Vec<&str> = ascii.iter().map(ono_render::Cell::text).collect();
    assert!(
        rendered.iter().all(|line| line.is_ascii()),
        "every line the renderer wrote itself is ASCII: {rendered:#?}"
    );
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("199 more neighbours not shown - `near` lists them")),
        "{rendered:#?}"
    );
    let unicode = ono_spatial_render::place_view_cells_in(
        &root_view(199),
        100,
        ono_spatial_render::Charset::Unicode,
    );
    assert!(
        unicode
            .iter()
            .any(|cell| cell.text().contains("not shown \u{2014} `near`")),
        "a terminal that draws Unicode keeps the dash"
    );
}

/// A place with `count` landmarks, as `look` at the processes place of a busy host finds it.
fn dense_view(count: usize) -> RecordValue {
    let landmark_schema = schema(
        "ono.spatial-landmark",
        &[
            ("name", FieldType::String),
            ("reason", FieldType::String),
            ("evidence", FieldType::String),
        ],
    );
    let view_schema = schema(
        "ono.place-view",
        &[
            ("label", FieldType::String),
            ("hostname", FieldType::String),
            ("landmarks", FieldType::list(FieldType::Any)),
        ],
    );
    let landmarks = (0..count)
        .map(|index| {
            Value::Record(std::sync::Arc::new(
                RecordValue::builder(
                    landmark_schema.clone(),
                    Provenance::local("test", SchemaId::new("ono.spatial-landmark", 1)),
                )
                .set("name", Value::string(&format!("kworker/{index}")))
                .expect("name")
                .set("reason", Value::string("recently_changed"))
                .expect("reason")
                .set("evidence", Value::string("started 3m ago"))
                .expect("evidence")
                .build(),
            ))
        })
        .collect::<Vec<_>>();
    RecordValue::builder(
        view_schema,
        Provenance::local("test", SchemaId::new("ono.place-view", 1)),
    )
    .set("label", Value::string("PROCESSES"))
    .expect("label")
    .set("hostname", Value::string("testbox"))
    .expect("hostname")
    .set("landmarks", Value::list(landmarks))
    .expect("landmarks")
    .build()
}

#[test]
fn should_bound_a_dense_place_and_count_what_it_left_out() {
    // Dogfood DF-26 (v0.7 §44.1): `look` at the processes place printed 149 lines, almost all
    // landmarks of kernel threads. A section shows the first few and counts the rest; the value
    // keeps every one (`look | to json`).
    let lines = ono_spatial_render::place_view(&dense_view(140), 100);
    assert!(
        lines.len() < 30,
        "a dense place is bounded: {} lines",
        lines.len()
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("more landmarks not shown")),
        "and says how many it left out: {lines:#?}"
    );
    let few = ono_spatial_render::place_view(&dense_view(3), 100);
    assert!(
        !few.iter().any(|line| line.contains("not shown")),
        "a place with few landmarks shows them all: {few:#?}"
    );
}
