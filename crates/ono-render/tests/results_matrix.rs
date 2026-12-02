//! The §47 "Results" row, plain and rich: a scalar, a record, a list, nothing, a huge list and a
//! result that is mostly null or unknown, each drawn for a pipe and for a capable terminal
//! (v0.7 §8, §14.1–§14.3, §15.5, §33.2, §47; ADR-1158, ADR-1160, ADR-1171).
//!
//! Presentation snapshots, never a data contract (spec §35.5): the time zone is fixed, nothing
//! reads the clock, and the terminal is a capability record built from stated facts. A rich line
//! is compared with its escape sequences removed — the text the eye reads — and separately shown
//! to carry colour; the plain line is compared as written.

#![allow(
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{
    Layout, Preferences, Presentation, PresentationDescriptor, Renderer, Request,
    TerminalCapabilities, TerminalFacts, TerminalProfile, Theme,
};
use ono_value::{
    ByteSize, FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Unit, Value,
};

mod support;
use support::strip;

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
            .field(
                FieldDef::new(
                    "state",
                    FieldType::enumeration(&["running", "sleeping", "unknown"]),
                )
                .required(),
            )
            .identity(["pid"])
            .default_view(["pid", "name", "cpu", "memory", "state"])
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

/// A capable terminal, 80 by 24, stated as a capability record is (ADR-1141).
fn rich_profile() -> TerminalProfile {
    let facts = TerminalFacts {
        stdin_is_tty: true,
        stdout_is_tty: true,
        stderr_is_tty: true,
        interactive: true,
        size: Some((80, 24)),
    };
    TerminalProfile::derive(
        &TerminalCapabilities::detect(facts, &[("TERM", "xterm-256color"), ("LANG", "C.UTF-8")]),
        &Preferences::default(),
    )
}

/// What a pipe receives at 80 columns, and what the capable terminal shows, its rows bounded by
/// `max_rows` as a terminal's preview is.
fn both(values: &[Value], max_rows: Option<usize>) -> (Vec<String>, Vec<String>) {
    let descriptor = PresentationDescriptor::compile(values, &Request::new());
    let renderer = Renderer::in_zone(TimeZone::UTC);
    let mut pipe = Layout::new(80);
    let profile = rich_profile();
    let mut terminal = Layout::for_profile(&profile);
    if let Some(rows) = max_rows {
        pipe = pipe.max_rows(rows);
        terminal = terminal.max_rows(rows);
    }
    let plain = pipe
        .render_described_styled(
            &renderer,
            values,
            &descriptor,
            &Theme::default(),
            Presentation::Pipe,
        )
        .into_iter()
        .map(|line| line.trim_end().to_owned())
        .collect();
    let rich = terminal.render_described_styled(
        &renderer,
        values,
        &descriptor,
        &Theme::default().with_depth(profile.color_depth()),
        profile.stdout(),
    );
    (plain, rich)
}

/// Asserts the pipe's lines and the terminal's lines — read without their colour — and that the
/// terminal's carry colour while the pipe's carry no control byte at all.
fn assert_shape(
    what: &str,
    values: &[Value],
    max_rows: Option<usize>,
    plain: &[&str],
    rich: &[&str],
) {
    let (piped, painted) = both(values, max_rows);
    assert_eq!(piped, plain, "{what}: what a pipe reads (§8)");
    for line in &piped {
        assert!(
            !line.chars().any(char::is_control),
            "{what}: plain output carries no control byte (§8.3): {line:?}"
        );
    }
    let read: Vec<String> = painted
        .iter()
        .map(|line| strip(line).trim_end().to_owned())
        .collect();
    assert_eq!(
        read, rich,
        "{what}: what a capable terminal shows (§9, §14)"
    );
    assert!(
        painted.iter().any(|line| line.contains("\u{1b}[")),
        "{what}: the terminal's projection is coloured: {painted:?}"
    );
}

#[test]
fn should_render_a_scalar_plainly_and_richly() {
    assert_shape(
        "a scalar",
        &[Value::Int(42)],
        None,
        &["VALUE", "42"],
        &["VALUE", "42"],
    );
}

#[test]
fn should_render_one_record_as_a_row_plainly_and_as_a_record_richly() {
    // §14.2: one object at a capable terminal is a compact record, labelled by field.
    assert_shape(
        "a record",
        &[process(
            4242,
            "postgres",
            Some(4.2),
            Some(682_938_368),
            "running",
        )],
        None,
        &[
            " PID  NAME       CPU      MEMORY  STATE",
            "4242  postgres  4.2%  651.30 MiB  running",
        ],
        &[
            "pid    4242",
            "name   postgres",
            "cpu    4.2%",
            "memory 651.30 MiB",
            "state  running",
        ],
    );
}

#[test]
fn should_render_a_list_as_a_table_plainly_and_richly() {
    let table = [
        "PID  NAME     CPU      MEMORY  STATE",
        "  1  init    0.1%    7.63 MiB  sleeping",
        "  2  rustc  82.0%  815.50 MiB  running",
    ];
    assert_shape(
        "a list",
        &[
            process(1, "init", Some(0.1), Some(8_000_000), "sleeping"),
            process(2, "rustc", Some(82.0), Some(855_113_728), "running"),
        ],
        None,
        &table,
        &table,
    );
}

#[test]
fn should_say_there_is_nothing_plainly_and_richly() {
    assert_shape(
        "an empty result",
        &[],
        None,
        &["(no results)"],
        &["(no results)"],
    );
}

#[test]
fn should_bound_a_huge_list_and_say_so_plainly_and_richly() {
    // §15.5: the display is bounded and says how much exists; nothing of the result is lost.
    let values: Vec<Value> = (0..5000).map(Value::Int).collect();
    let preview = [
        "VALUE",
        "0",
        "1",
        "2",
        "3",
        "4",
        "showing 5 of 5000 values (4995 more hidden from display only)",
    ];
    assert_shape("a huge list", &values, Some(5), &preview, &preview);
}

#[test]
fn should_keep_null_and_unknown_visible_plainly_and_richly() {
    // §14.3, §2 invariant 11: null is not zero, empty or a state's word, in either projection.
    let table = [
        "PID  NAME   CPU  MEMORY  STATE",
        "  1  init  null    null  unknown",
        "  2        0.0%     0 B  unknown",
    ];
    assert_shape(
        "a null- and unknown-heavy result",
        &[
            process(1, "init", None, None, "unknown"),
            process(2, "", Some(0.0), Some(0), "unknown"),
        ],
        None,
        &table,
        &table,
    );
}
