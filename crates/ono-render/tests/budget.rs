//! The width budget the layout reports is the one it draws by (v0.7 §5.8, §9.4, §14.2,
//! §15.2–§15.4; ADR-1171, ADR-1267).
//!
//! Every expectation is checked against what the same layout draws, so a report that drifted from
//! the drawing fails here rather than misleading a person reading `inspect presentation`.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{
    Arrangement, Density, Layout, Presentation, PresentationDescriptor, Renderer, Request, Theme,
    WidthBudget,
};
use ono_value::{
    Annotation, ByteSize, FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Unit,
    Value,
};

/// A task of §38.1's shape: identity `id` and `started`, labelled by `name`.
fn task_schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.task", 1), "Task")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(FieldDef::new("started", FieldType::Timestamp).nullable())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(
                FieldDef::new("cpu", FieldType::Float)
                    .nullable()
                    .with_unit(Unit::Percent),
            )
            .field(FieldDef::new("memory", FieldType::ByteSize).nullable())
            .identity(["id", "started"])
            .default_view(["id", "name", "cpu", "memory"])
            .label(["task/{id} {name}", "{name}"])
            .build()
            .expect("a valid schema"),
    )
}

fn task(id: i128, name: &str, cpu: f64, memory: u128) -> Value {
    let schema = task_schema();
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("id", Value::Int(id))
    .expect("id")
    .set("name", Value::string(name))
    .expect("name")
    .set("cpu", Value::Float(cpu))
    .expect("cpu")
    .set("memory", Value::ByteSize(ByteSize::from_bytes(memory)))
    .expect("memory");
    Value::Record(Arc::new(builder.build()))
}

fn tasks() -> Vec<Value> {
    vec![
        task(3647, "claude-desktop", 18.1, 3_446_711_746),
        task(2_573_964, "rustc", 82.0, 855_113_728),
        task(1_719_281, "postgres", 4.2, 682_938_368),
    ]
}

fn step_schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.step", 1), "Step")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(FieldDef::new("action", FieldType::String).required())
            .field(FieldDef::new("target", FieldType::Path).required())
            .field(FieldDef::new("owner", FieldType::String).nullable())
            .field(FieldDef::new("note", FieldType::String).nullable())
            .field(
                FieldDef::new("risk", FieldType::enumeration(&["LOW", "HIGH"]))
                    .with_annotation(Annotation::Risk),
            )
            .field(
                FieldDef::new(
                    "protection",
                    FieldType::enumeration(&["PROTECTED", "PARTIALLY_PROTECTED"]),
                )
                .with_annotation(Annotation::Protection),
            )
            .field(FieldDef::new("status", FieldType::enumeration(&["ok"])))
            .identity(["id"])
            .default_view(["id", "action", "target", "owner", "note", "status"])
            .label(["{action} {target}"])
            .build()
            .expect("a valid schema"),
    )
}

fn step(id: i128, target: &str, risk: &str, protection: &str) -> Value {
    let schema = step_schema();
    let builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("id", Value::Int(id))
    .expect("id")
    .set("action", Value::string("restart"))
    .expect("action")
    .set(
        "target",
        Value::Path(std::path::PathBuf::from(target).into()),
    )
    .expect("target")
    .set("owner", Value::string("operations"))
    .expect("owner")
    .set("note", Value::Null)
    .expect("note")
    .set("risk", Value::string(risk))
    .expect("risk")
    .set("protection", Value::string(protection))
    .expect("protection")
    .set("status", Value::string("ok"))
    .expect("status");
    Value::Record(Arc::new(builder.build()))
}

fn steps() -> Vec<Value> {
    vec![
        step(1, "/etc/nginx/nginx.conf", "LOW", "PROTECTED"),
        step(
            2,
            "/var/lib/postgresql/16/main/postgresql.auto.conf",
            "HIGH",
            "PARTIALLY_PROTECTED",
        ),
        step(3, "/srv/www", "LOW", "PROTECTED"),
    ]
}

fn rich(width: usize) -> Layout {
    Layout::new(width).rich(false, Density::Normal)
}

fn budget(layout: &Layout, values: &[Value], focus: &[&str]) -> WidthBudget {
    layout.budget(
        &Renderer::in_zone(TimeZone::UTC),
        values,
        &PresentationDescriptor::compile(values, &Request::new().focus(focus.iter().copied())),
        &Theme::default(),
        Presentation::Plain,
    )
}

/// The headers the same layout draws, lower-cased as the descriptor names its fields.
fn drawn(layout: &Layout, values: &[Value], focus: &[&str]) -> Vec<String> {
    layout
        .render_described_styled(
            &Renderer::in_zone(TimeZone::UTC),
            values,
            &PresentationDescriptor::compile(values, &Request::new().focus(focus.iter().copied())),
            &Theme::default(),
            Presentation::Plain,
        )
        .first()
        .map(|line| line.split_whitespace().map(str::to_lowercase).collect())
        .unwrap_or_default()
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn should_keep_every_column_of_a_wide_rich_table() {
    let values = tasks();
    let budget = budget(&rich(120), &values, &["memory"]);
    assert_eq!(budget.arrangement(), Arrangement::Table);
    assert_eq!(budget.kept(), words(&["id", "name", "cpu", "memory"]));
    assert!(budget.dropped_for_tier().is_empty() && budget.dropped_for_width().is_empty());
    assert!(budget.cut().is_empty(), "nothing is cut: {budget:?}");
}

#[test]
fn should_say_the_width_tier_left_a_column_out() {
    // §38.2: at 58 columns CPU is removed — the narrow tier's field set is three, and `memory` is
    // the user's focus.
    let values = tasks();
    let budget = budget(&rich(58), &values, &["memory"]);
    assert_eq!(budget.kept(), words(&["id", "name", "memory"]));
    assert_eq!(budget.dropped_for_tier(), words(&["cpu"]));
    assert!(budget.dropped_for_width().is_empty(), "{budget:?}");
    assert_eq!(budget.kept(), drawn(&rich(58), &values, &["memory"]));
}

#[test]
fn should_say_the_width_dropped_and_cut_columns() {
    // ADR-1171: at 80 columns the full tier keeps every field, the plain columns then go for
    // width, and the label's long path is cut, marked, rather than dropped.
    let values = steps();
    let budget = budget(&rich(80), &values, &[]);
    assert_eq!(budget.arrangement(), Arrangement::Table);
    assert_eq!(
        budget.kept(),
        words(&["id", "action", "target", "risk", "protection"])
    );
    assert!(budget.dropped_for_tier().is_empty(), "{budget:?}");
    assert_eq!(
        budget.dropped_for_width(),
        words(&["owner", "note", "status"])
    );
    assert_eq!(budget.cut(), words(&["target"]));
    assert_eq!(budget.kept(), drawn(&rich(80), &values, &[]));
}

#[test]
fn should_report_the_columns_it_draws_at_every_width() {
    // The report and the drawing are one decision: at every width the kept columns are the
    // headers drawn, and identity and safety state are never among the dropped.
    let values = steps();
    for width in [40, 59, 60, 79, 80, 120, 200] {
        let budget = budget(&rich(width), &values, &[]);
        if budget.arrangement() == Arrangement::Table {
            assert_eq!(budget.kept(), drawn(&rich(width), &values, &[]), "{width}");
        }
        for protected in ["id", "risk", "protection"] {
            assert!(
                budget.kept().iter().any(|kept| kept == protected),
                "{width}: `{protected}` is kept: {budget:?}"
            );
        }
    }
}

#[test]
fn should_name_a_compact_record_and_a_stacked_table() {
    // §14.2: one object at a rich terminal is a compact record; §15.4: records whose protected
    // fields alone do not fit stack rather than scroll.
    let one = &tasks()[..1];
    assert_eq!(
        budget(&rich(80), one, &[]).arrangement(),
        Arrangement::Record
    );
    let wide = vec![
        step(1, "/x", "HIGH", "PARTIALLY_PROTECTED"),
        step(2, "/y", "LOW", "PARTIALLY_PROTECTED"),
    ];
    assert_eq!(
        budget(&rich(24), &wide, &[]).arrangement(),
        Arrangement::Stacked
    );
}

#[test]
fn should_keep_every_column_of_the_plain_projection_and_name_what_it_cuts() {
    // ADR-0073: the plain table drops nothing; it cuts the widest column first.
    let values = steps();
    let budget = budget(&Layout::new(100), &values, &[]);
    assert_eq!(budget.arrangement(), Arrangement::Table);
    assert!(budget.dropped_for_tier().is_empty() && budget.dropped_for_width().is_empty());
    assert_eq!(budget.kept(), drawn(&Layout::new(100), &values, &[]));
    assert_eq!(budget.cut(), words(&["target"]), "{budget:?}");
    assert_eq!(Arrangement::Lines.name(), "lines");
}
