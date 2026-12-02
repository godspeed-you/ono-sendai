//! v0.5 temporal and causal state in rendered results: a historical value shows its time, and a
//! hypothesis never looks like evidence (v0.7 §14.7, §25.1–§25.3, §46.4; ADR-1239).
//!
//! Each label is read off a field of the record it describes; the role it plays only adds colour,
//! so the rendering without colour reads the same words. Presentation snapshots, kept apart from
//! the data contracts (v0.7 §47).

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_render::{Cell, Layout, Node, Presentation, Theme};
use ono_temporal_render::{
    RenderOptions, causal_explanation, causal_explanation_cells, changes, changes_cells,
};
use ono_value::{RecordValue, Value};

mod support;
use support::{change, event, explanation, field_change, link, subject};

const DIM: &str = "\u{1b}[2;38;5;244m";
const EDGE: &str = "\u{1b}[38;5;38m";
const RESET: &str = "\u{1b}[0m";

fn drawn(cells: &[Cell], presentation: Presentation) -> Vec<String> {
    Layout::new(100).render_nodes_styled(
        &[Node::Text(cells.to_vec())],
        &Theme::default(),
        presentation,
    )
}

/// A service whose state changed between 12:17 and 12:25 — `running` is a value from the past.
fn window() -> Vec<RecordValue> {
    vec![change(
        "changed",
        "service/backup",
        "service",
        vec![field_change(
            "state",
            Value::string("running"),
            Value::string("failed"),
            "observed",
        )],
    )]
}

#[test]
fn should_show_the_time_of_a_historical_value() {
    let options = RenderOptions::default();
    let lines = changes(&window(), 100, &options);
    assert_eq!(
        lines.first().map(String::as_str),
        Some("since 2026-08-31 12:17:00  until 2026-08-31 12:25:00"),
        "§14.7: the earlier side of a change is a value from the past, and the view says when \
         that was: {lines:#?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("running -> failed")),
        "{lines:#?}"
    );

    // The instant plays the historical role its field is annotated with (ADR-1157).
    let rich = drawn(
        &changes_cells(&window(), 100, &options),
        Presentation::Terminal,
    );
    assert_eq!(
        rich[0],
        format!("since {DIM}2026-08-31 12:17:00{RESET}  until 2026-08-31 12:25:00")
    );

    // The session's zone is applied, as to every clock this crate prints.
    let shifted = RenderOptions {
        zone: jiff::tz::TimeZone::fixed(jiff::tz::offset(2)),
        ..RenderOptions::default()
    };
    assert_eq!(
        changes(&window(), 100, &shifted)[0],
        "since 2026-08-31 14:17:00  until 2026-08-31 14:25:00"
    );
}

#[test]
fn should_read_each_end_of_a_window_in_the_offset_it_falls_in_across_a_daylight_saving_change() {
    // ADR-1245: a zone, never one offset computed once. Daylight saving time starts at 12:20 UTC
    // on the last Monday of August in this zone — 2026-08-31, inside the window 12:17 … 12:25 —
    // so the window's start reads in standard time and its end an hour later in summer time.
    let summer_from_12_20 =
        jiff::tz::TimeZone::posix("XST0XDT-1,M8.5.1/12:20,M12.5.0").expect("a POSIX zone");
    let options = RenderOptions {
        zone: summer_from_12_20,
        ..RenderOptions::default()
    };
    assert_eq!(
        changes(&window(), 100, &options)[0],
        "since 2026-08-31 12:17:00  until 2026-08-31 13:25:00"
    );
}

#[test]
fn should_drop_the_time_label_whose_field_is_gone() {
    let undated: Vec<RecordValue> = window()
        .into_iter()
        .map(|record| {
            support::record(
                "ono.temporal-change",
                &record
                    .schema()
                    .fields()
                    .iter()
                    .map(|field| {
                        let value = if field.name() == "from_time" {
                            Value::Null
                        } else {
                            record.get(field.name()).cloned().unwrap_or(Value::Null)
                        };
                        (field.name(), value)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let lines = changes(&undated, 100, &RenderOptions::default());
    assert!(
        !lines.iter().any(|line| line.starts_with("since")),
        "no instant is shown that the record does not carry: {lines:#?}"
    );
}

/// A cause a registered rule found with authoritative evidence, beside a correlation the
/// recorder noticed — the hypothesis of §25.3.
fn hypothesis_beside_evidence() -> RecordValue {
    let exited = event(
        "e14031681200000000000000",
        "object.disappeared",
        "14:03:16.812",
        "process/1827",
        &[("subject", subject("process/1827", "process"))],
    );
    let edited = event(
        "e14030600000000000000001",
        "object.changed",
        "14:03:06.000",
        "/etc/nginx/nginx.conf",
        &[("subject", subject("/etc/nginx/nginx.conf", "file"))],
    );
    explanation(&[
        ("at", support::at("14:03:17.004")),
        (
            "cause",
            support::map(&[
                ("relation", Value::string("caused_by")),
                ("rule", Value::string("ono.systemd-job-result")),
                ("event", exited.clone()),
            ]),
        ),
        (
            "causal_chain",
            Value::list(vec![link(
                "caused_by",
                "ono.systemd-job-result",
                true,
                exited,
            )]),
        ),
        (
            "correlations",
            Value::list(vec![link(
                "correlated_with",
                "ono.config-change-to-service-failure",
                false,
                edited,
            )]),
        ),
    ])
}

#[test]
fn should_keep_a_hypothesis_apart_from_an_evidenced_edge() {
    let options = RenderOptions::default();
    let record = hypothesis_beside_evidence();
    let words = causal_explanation(&record, 100, &options);

    // The evidenced edge: its relation, and its evidence with the strength it carries.
    assert!(
        words
            .iter()
            .any(|line| line.trim() == "| caused  ono.systemd-job-result"),
        "{words:#?}"
    );
    assert!(
        words
            .iter()
            .any(|line| line.trim() == "linux.systemd-dbus   authoritative"),
        "{words:#?}"
    );
    // The hypothesis: an association in words, with its own evidence and its weaker strength.
    assert!(
        words
            .iter()
            .any(|line| line.trim() == "correlation only  ono.config-change-to-service-failure"),
        "{words:#?}"
    );
    assert!(
        words
            .iter()
            .any(|line| line.trim() == "evidence ono.recorder   correlated"),
        "§25.3: the correlation's evidence and strength stay visible in text: {words:#?}"
    );

    // Styling: the causal edge plays the observed-edge role; the correlation never does.
    let rich = drawn(
        &causal_explanation_cells(&record, 100, &options),
        Presentation::Terminal,
    );
    assert!(
        rich.iter()
            .any(|line| line.trim_start()
                == format!("| {EDGE}caused{RESET}  ono.systemd-job-result")),
        "the causal edge plays the observed-edge role: {rich:#?}"
    );
    let correlation = rich
        .iter()
        .find(|line| line.contains("correlation only"))
        .expect("the correlation note");
    assert!(
        correlation.contains(&format!("{DIM}correlation only{RESET}")),
        "{correlation:?}"
    );
    assert!(
        !correlation.contains(EDGE),
        "a weak correlation is never styled like a proven edge (§25.3): {correlation:?}"
    );

    // Every profile reads the same words.
    for presentation in [
        Presentation::Plain,
        Presentation::Pipe,
        Presentation::Redirect,
    ] {
        assert_eq!(
            drawn(
                &causal_explanation_cells(&record, 100, &options),
                presentation
            ),
            words,
            "{presentation:?}"
        );
    }
}
