//! Golden plain output (v0.7 §8, §14.1–§14.4, §33.2, §47 "Results"; ADR-1158, ADR-1160).
//!
//! Plain text is a product surface: the canonical readable form of a result in a pipe, a file, a
//! log and a test fixture (§8.1). These goldens fix what a person reads for the shapes a result
//! comes in — a scalar, a record, a list, nothing, a great many values, and values that are mostly
//! unknown — at a known width, and the record-per-item form a width too narrow for a table gets.
//! They are presentation snapshots, never a data contract (spec §35.5): the time zone is fixed and
//! nothing reads the clock or the terminal.

#![allow(
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{Layout, NULL_TEXT, Presentation, Renderer, Theme, UNKNOWN_TEXT, View};
use ono_value::{
    ByteSize, Duration, FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Unit, Value,
};

fn schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.process", 1), "Process")
            .field(FieldDef::new("pid", FieldType::Int).required())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(
                FieldDef::new("cpu", FieldType::Float)
                    .nullable()
                    .with_unit(Unit::Percent),
            )
            .field(FieldDef::new("memory", FieldType::ByteSize).nullable())
            .field(FieldDef::new("uptime", FieldType::Duration).nullable())
            .field(
                FieldDef::new(
                    "state",
                    FieldType::enumeration(&["running", "sleeping", "unknown"]),
                )
                .required(),
            )
            .identity(["pid"])
            .default_view(["pid", "name", "cpu", "memory", "uptime", "state"])
            .build()
            .expect("a valid schema"),
    )
}

fn process(pid: i128, name: &str, cpu: Option<f64>, memory: Option<u128>, state: &str) -> Value {
    let schema = schema();
    let mut builder = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("pid", Value::Int(pid))
    .expect("pid")
    .set("name", Value::string(name))
    .expect("name")
    .set("state", Value::string(state))
    .expect("state");
    if let Some(cpu) = cpu {
        builder = builder.set("cpu", Value::Float(cpu)).expect("cpu");
    }
    if let Some(memory) = memory {
        builder = builder
            .set("memory", Value::ByteSize(ByteSize::from_bytes(memory)))
            .expect("memory");
    }
    Value::Record(Arc::new(builder.build()))
}

/// What a pipe or a file receives: the plain renderer, no colour, no marker.
fn plain(values: &[Value], view: View, width: usize) -> Vec<String> {
    Layout::new(width)
        .render_view_styled(
            &Renderer::in_zone(TimeZone::UTC),
            values,
            view,
            &Theme::default(),
            Presentation::Pipe,
        )
        .into_iter()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

fn assert_plain(lines: &[String]) {
    for line in lines {
        assert!(
            !line.chars().any(char::is_control),
            "v0.7 §8.3: plain output carries no control byte: {line:?}"
        );
    }
}

#[test]
fn should_render_a_scalar_as_its_value() {
    let lines = plain(&[Value::Int(42)], View::Table, 60);
    assert_plain(&lines);
    assert_eq!(lines, ["VALUE", "42"]);
}

#[test]
fn should_render_a_record_with_its_default_view() {
    let lines = plain(
        &[process(
            120,
            "postgres",
            Some(4.0),
            Some(682_970_000),
            "running",
        )],
        View::Table,
        60,
    );
    assert_plain(&lines);
    assert_eq!(
        lines,
        [
            "PID  NAME       CPU      MEMORY  UPTIME  STATE",
            "120  postgres  4.0%  651.33 MiB    null  running",
        ]
    );
}

#[test]
fn should_render_a_list_as_one_record_per_value() {
    let lines = plain(
        &[
            process(1, "init", Some(0.1), Some(9_000_000), "sleeping"),
            process(120, "postgres", None, None, "running"),
        ],
        View::List,
        60,
    );
    assert_plain(&lines);
    assert_eq!(
        lines,
        [
            "pid    1",
            "name   init",
            "cpu    0.1%",
            "memory 8.58 MiB",
            "uptime null",
            "state  sleeping",
            "",
            "pid    120",
            "name   postgres",
            "cpu    null",
            "memory null",
            "uptime null",
            "state  running",
        ]
    );
}

#[test]
fn should_say_so_when_there_is_nothing_to_render() {
    let lines = plain(&[], View::Table, 60);
    assert_eq!(lines, ["(no results)"]);
}

#[test]
fn should_bound_a_huge_list_at_a_display_and_say_how_much_exists() {
    let values: Vec<Value> = (0..5000).map(Value::Int).collect();
    let lines: Vec<String> = Layout::new(80).max_rows(1000).render_view(
        &Renderer::in_zone(TimeZone::UTC),
        &values,
        View::Table,
    );
    assert_plain(&lines);
    assert_eq!(
        lines.len(),
        1002,
        "a header, a thousand values and the note"
    );
    assert_eq!(lines[1].trim_end(), "0");
    assert_eq!(lines[1000].trim_end(), "999");
    assert_eq!(
        lines[1001], "showing 1000 of 5000 values (4000 more hidden from display only)",
        "v0.7 §15.5: the preview says what exists and that only the display left it out"
    );

    let unbounded = plain(&values, View::Table, 60);
    assert_eq!(
        unbounded.len(),
        5001,
        "without a bound every value is written"
    );
}

#[test]
fn should_keep_null_and_unknown_apart_from_everything_that_looks_like_them() {
    let values = vec![
        process(1, "init", None, None, "unknown"),
        process(2, "", Some(0.0), Some(0), "running"),
    ];
    let lines = plain(&values, View::Table, 60);
    assert_plain(&lines);
    assert_eq!(
        lines,
        [
            "PID  NAME   CPU  MEMORY  UPTIME  STATE",
            "  1  init  null    null    null  unknown",
            "  2        0.0%     0 B    null  running",
        ],
        "v0.7 §14.3: null is not zero, not empty and not the word a state carries"
    );
}

#[test]
fn should_spell_null_and_unknown_one_way_each() {
    let renderer = Renderer::in_zone(TimeZone::UTC);
    assert_eq!(NULL_TEXT, "null");
    assert_eq!(UNKNOWN_TEXT, "unknown");
    assert_eq!(renderer.cell(&Value::Null).text(), NULL_TEXT);
    for lookalike in [Value::Int(0), Value::string(""), Value::Bool(false)] {
        assert_ne!(
            renderer.cell(&lookalike).text(),
            NULL_TEXT,
            "v0.7 §14.3: {lookalike:?} is a value, and must not read as null"
        );
    }
    assert_ne!(
        NULL_TEXT, UNKNOWN_TEXT,
        "a null value and an unknown state read differently"
    );
}

#[test]
fn should_render_quantities_with_their_units() {
    let renderer = Renderer::in_zone(TimeZone::UTC);
    let size = Value::ByteSize(ByteSize::from_bytes(1_288_490_188));
    assert_eq!(renderer.cell(&size).text(), "1.20 GiB");
    let span = Value::Duration(Duration::from_nanoseconds(358_920_000_000_000));
    assert_eq!(renderer.cell(&span).text(), "4d 03h");
    let lines = plain(
        &[process(7, "x", Some(24.837), None, "running")],
        View::Table,
        60,
    );
    assert!(
        lines[1].contains("24.8%"),
        "a percent-unit field reads as a percentage: {lines:?}"
    );
    // The typed value underneath is unchanged: the canonical form still carries every byte.
    assert_eq!(
        ono_value::canonical_text(&size).expect("a canonical text"),
        "1288490188B"
    );
}

#[test]
fn should_stack_records_when_the_width_cannot_hold_a_table() {
    let lines = plain(
        &[process(
            120,
            "postgres",
            Some(4.0),
            Some(682_970_000),
            "running",
        )],
        View::Table,
        20,
    );
    assert_plain(&lines);
    assert_eq!(
        lines,
        [
            "pid    120",
            "name   postgres",
            "cpu    4.0%",
            "memory 651.33 MiB",
            "uptime null",
            "state  running",
        ],
        "v0.7 §8.4: a record per item rather than columns cut beyond recognition"
    );
    for line in &lines {
        assert!(line.chars().count() <= 20, "{line:?}");
    }
}

#[test]
fn should_align_a_table_when_the_width_is_known() {
    let lines = plain(
        &[
            process(1, "init", Some(0.1), Some(9_000_000), "sleeping"),
            process(1820, "postgres", Some(44.0), Some(3_435_973_837), "running"),
        ],
        View::Table,
        80,
    );
    assert_plain(&lines);
    let header = &lines[0];
    let name_at = header.find("NAME").expect("a NAME column");
    for row in &lines[1..] {
        assert_eq!(
            row.chars().nth(name_at - 1),
            Some(' '),
            "every row starts the NAME column at the header's column: {lines:?}"
        );
    }
    assert!(
        lines[1].starts_with("   1"),
        "numbers end at the same column: {lines:?}"
    );
}

#[test]
// REASON: product defect, staged in docs/STATE.md (Deferred): `Layout::render_tree_styled` cuts a
// tree's line to the width and only then paints it, and a plain terminal's null marker is written
// by the painting — so `memory: null` at 20 columns is drawn `memory: null ...`, 25 cells, with
// the marker inside the truncation. Un-ignore when the cut counts the marker.
#[ignore = "product defect: a plain terminal's tree overflows its width where a null is cut"]
fn should_keep_a_plain_tree_inside_its_width_where_a_null_is_cut() {
    // v0.7 §15.3, §33.6: a tree a plain terminal draws stays inside the width it was laid out at,
    // and a cut value carries the one truncation marker at its end.
    // A process of the contract's schema with only its pid and name known: its long null fields
    // (`virtual_mem`, `pid_namespace`) are cut at these widths.
    let schemas = ono_value::builtin_schemas();
    let schema = schemas
        .get(&"ono.process/1".parse().expect("a schema id"))
        .expect("the process schema");
    let record = RecordValue::builder(
        Arc::clone(&schema),
        Provenance::local("test", schema.id().clone()),
    )
    .set("pid", Value::Int(4242))
    .expect("pid")
    .set("name", Value::string("init"))
    .expect("name")
    .build();
    let values = vec![Value::Record(Arc::new(record))];
    for width in [20, 24, 30] {
        let lines = Layout::new(width).render_view_styled(
            &Renderer::in_zone(TimeZone::UTC),
            &values,
            View::Tree,
            &Theme::default(),
            Presentation::Plain,
        );
        for line in &lines {
            assert!(
                ono_render::display_width(line) <= width,
                "{width} columns: {line:?} is {} cells",
                ono_render::display_width(line)
            );
            assert!(
                !line.contains("...") || line.ends_with("..."),
                "{width} columns: the marker is the cut's end: {line:?}"
            );
        }
    }
}
