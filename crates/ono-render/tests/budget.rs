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
    // §38.2's shape: where the full set does not fit, CPU is removed — the narrow tier's field
    // set is three, and `memory` is the user's focus. At 40 columns the four columns, 42 cells
    // wide, do not fit; at 58 they do, and the tier leaves nothing out (ADR-1292).
    let values = tasks();
    let narrow = budget(&rich(40), &values, &["memory"]);
    assert_eq!(narrow.kept(), words(&["id", "name", "memory"]));
    assert_eq!(narrow.dropped_for_tier(), words(&["cpu"]));
    assert!(narrow.dropped_for_width().is_empty(), "{narrow:?}");
    assert_eq!(narrow.kept(), drawn(&rich(40), &values, &["memory"]));
    let fits = budget(&rich(58), &values, &["memory"]);
    assert_eq!(fits.kept(), words(&["id", "name", "cpu", "memory"]));
    assert!(fits.dropped_for_tier().is_empty(), "{fits:?}");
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

/// Every line the same layout draws.
fn drawing(layout: &Layout, values: &[Value]) -> Vec<String> {
    layout.render_described_styled(
        &Renderer::in_zone(TimeZone::UTC),
        values,
        &PresentationDescriptor::compile(values, &Request::new()),
        &Theme::default(),
        Presentation::Plain,
    )
}

/// A step whose `status` says, by its role, that it failed (ADR-1253).
fn checked_step(id: i128, target: &str, status: &str) -> Value {
    let schema = Arc::new(
        Schema::builder(SchemaId::new("ono.test.checked-step", 1), "CheckedStep")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(FieldDef::new("action", FieldType::String).required())
            .field(FieldDef::new("target", FieldType::Path).required())
            .field(FieldDef::new("owner", FieldType::String).nullable())
            .field(
                FieldDef::new("risk", FieldType::enumeration(&["LOW", "HIGH"]))
                    .with_annotation(Annotation::Risk),
            )
            .field(
                FieldDef::new("status", FieldType::enumeration(&["ok", "failed"]))
                    .with_role("ok", "ui.success")
                    .with_role("failed", "ui.danger"),
            )
            .identity(["id"])
            .default_view(["id", "action", "target", "owner", "status"])
            .label(["{action} {target}"])
            .build()
            .expect("a valid schema"),
    );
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
    .set("risk", Value::string("LOW"))
    .expect("risk")
    .set("status", Value::string(status))
    .expect("status");
    Value::Record(Arc::new(builder.build()))
}

#[test]
fn should_report_a_table_where_a_display_preview_draws_one_row_of_many() {
    // §15.5, ADR-1241: under a display preview the table holds the rows it shows and counts the
    // rest. One row shown of three is still a table with a preview line — not §14.2's compact
    // record of one object — and the report says what is drawn.
    let values = tasks();
    let layout = rich(120).max_rows(1);
    let lines = drawing(&layout, &values);
    assert!(
        lines.iter().any(|line| line.starts_with("showing 1 of 3")),
        "the drawing is a preview of a table: {lines:?}"
    );
    let budget = budget(&layout, &values, &[]);
    assert_eq!(budget.arrangement(), Arrangement::Table, "{budget:?}");
    assert_eq!(budget.kept(), drawn(&layout, &values, &[]), "{budget:?}");
}

#[test]
fn should_keep_a_column_holding_a_failure_in_the_report_as_in_the_drawing() {
    // ADR-1253: a column a shown row of which holds a failure ranks with safety state — never
    // dropped, never cut. The report keeps it where the drawing does.
    let values = vec![
        checked_step(1, "/etc/nginx/nginx.conf", "ok"),
        checked_step(
            2,
            "/var/lib/postgresql/16/main/postgresql.auto.conf",
            "failed",
        ),
        checked_step(3, "/srv/www", "ok"),
    ];
    for width in [40, 59, 60, 79, 80] {
        let budget = budget(&rich(width), &values, &[]);
        let headers = drawn(&rich(width), &values, &[]);
        assert!(
            headers.iter().any(|header| header == "status"),
            "{width}: the drawing keeps the failed status: {headers:?}"
        );
        assert_eq!(budget.kept(), headers, "{width}: {budget:?}");
        assert!(
            !budget.cut().iter().any(|cut| cut == "status"),
            "{width}: a failure is never cut: {budget:?}"
        );
    }
}

#[test]
fn should_report_stacked_where_a_cut_would_draw_two_rows_alike() {
    // §15.3, ADR-1246: where cutting would draw two different rows as the same line, the records
    // stack. The report says so rather than naming a table nobody sees.
    let values = vec![
        step(
            1,
            "/var/lib/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/x.conf",
            "LOW",
            "PROTECTED",
        ),
        step(
            1,
            "/var/lib/aaaaaaaaaaaaaaaaaaaaaabaaaaaaaaaaaaaaaaaaaaaa/x.conf",
            "LOW",
            "PROTECTED",
        ),
    ];
    let layout = rich(80);
    let lines = drawing(&layout, &values);
    let budget = budget(&layout, &values, &[]);
    assert!(
        !lines[0].starts_with("ID "),
        "the drawing stacks the two records: {lines:?}"
    );
    assert_eq!(budget.arrangement(), Arrangement::Stacked, "{budget:?}");
}
