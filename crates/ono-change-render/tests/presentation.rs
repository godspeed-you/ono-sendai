//! v0.6 safety state in the rendered plan: risk, protection, proposed effects and recovery assets
//! as words with roles (v0.7 §14.6, §14.8, §23.3–§23.5, §38.5, §46.4; ADR-1238).
//!
//! Every label here is read off a field of the record it describes and plays the role that field's
//! contract gives its value (ADR-1157, ADR-1133): a test removes the field and the label is gone.
//! The words carry the meaning, so the rendering with colour off reads exactly the same.
//!
//! These are presentation snapshots, kept apart from the data contracts (v0.7 §47).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_change_render::{Charset, plan_view, plan_view_cells, recovery_asset_cells};
use ono_render::{Cell, Layout, Node, Presentation, Theme};
use ono_value::{RecordValue, Value};

mod support;
use support::{action, nested, ready_asset, rewritten, s, sealed_nginx_plan};

const RISK: &str = "\u{1b}[1;38;5;209m";
const WARNING: &str = "\u{1b}[38;5;179m";
const UNKNOWN: &str = "\u{1b}[2;38;5;244m";
const SUCCESS: &str = "\u{1b}[38;5;78m";
const ACCENT: &str = "\u{1b}[1;38;5;38m";
const RESET: &str = "\u{1b}[0m";

/// §38.5's plan: sealed, moderate risk, partially protected, one unknown boundary.
fn section_38_5_plan() -> RecordValue {
    rewritten(
        &sealed_nginx_plan(),
        "protection_level",
        s("partially-protected"),
    )
}

/// One `ono.proposed-effect/1` of each §8.1 confidence class, with the values each one knows.
fn effect(object: &str, kind: &str, confidence: &str, before: Value, proposed: Value) -> Value {
    nested(
        "ono.proposed-effect",
        &[
            ("id", s(&format!("effect/{object}"))),
            ("object", s(object)),
            ("domain", s("filesystem-persistent")),
            ("kind", s(kind)),
            ("confidence", s(confidence)),
            ("before", before),
            ("proposed", proposed),
            ("explanation", s("the provider declared this effect")),
        ],
    )
}

/// A plan whose one action proposes four effects, one per confidence class.
fn proposing_plan() -> RecordValue {
    rewritten(
        &sealed_nginx_plan(),
        "actions",
        Value::list([action(
            1,
            "apply",
            "set mode of /srv/app.conf",
            Some("/srv/app.conf"),
            "pending",
            Value::list([
                effect(
                    "/srv/app.conf",
                    "modify",
                    "guaranteed",
                    s("0644"),
                    s("0600"),
                ),
                effect(
                    "app.service",
                    "interrupt",
                    "expected",
                    Value::Null,
                    Value::Null,
                ),
                effect("/srv/cache", "remove", "possible", Value::Null, Value::Null),
                effect(
                    "client sessions",
                    "unknown",
                    "unknown",
                    Value::Null,
                    Value::Null,
                ),
            ]),
        )]),
    )
}

fn drawn(cells: &[Cell], presentation: Presentation) -> Vec<String> {
    Layout::new(100).render_nodes_styled(
        &[Node::Text(cells.to_vec())],
        &Theme::default(),
        presentation,
    )
}

fn rich(cells: &[Cell]) -> Vec<String> {
    drawn(cells, Presentation::Terminal)
}

fn line_after<'a>(lines: &'a [String], heading: &str) -> &'a str {
    let index = lines
        .iter()
        .position(|line| line == heading)
        .unwrap_or_else(|| panic!("a `{heading}` section: {lines:#?}"));
    &lines[index + 1]
}

#[test]
fn should_render_risk_and_partial_protection_as_words() {
    let cells = plan_view_cells(&section_38_5_plan(), &[ready_asset()], 100, Charset::Ascii);
    let lines = rich(&cells);
    let words = plan_view(&section_38_5_plan(), &[ready_asset()], 100, Charset::Ascii);

    // §14.6, §38.5: the risk class is the word, and the risk role colours it.
    assert_eq!(line_after(&words, "risk"), "  MODERATE");
    assert_eq!(
        line_after(&lines, "risk"),
        format!("  {RISK}MODERATE{RESET}")
    );

    // §23.5: partial protection says partial, in the word §10.2 spells, playing the warning role
    // `change-plan.v1.yaml` gives `partially-protected`.
    assert!(
        line_after(&words, "protection").starts_with("  PARTIALLY_PROTECTED 1/2"),
        "{words:#?}"
    );
    assert!(
        line_after(&lines, "protection")
            .starts_with(&format!("  {WARNING}PARTIALLY_PROTECTED{RESET} 1/2")),
        "{lines:#?}"
    );

    // §38.5's unknown boundary: the impact block's unknown row, playing the unknown role.
    let unknown = lines
        .iter()
        .find(|line| line.trim_start().starts_with("unknown"))
        .expect("an unknown row");
    assert!(
        unknown.contains(&format!("{UNKNOWN}? ")),
        "the unknown boundary is marked unknown in words and role: {unknown:?}"
    );

    // §23.5: a validated recovery asset is compactly visible as validated.
    assert!(
        words
            .iter()
            .any(|line| line.trim() == "validated     5 of 5 checks passed"),
        "{words:#?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with(&format!("{SUCCESS}5 of 5 checks passed{RESET}"))),
        "{lines:#?}"
    );

    // §2.1, §38.5: nothing has happened, and it says so.
    assert_eq!(
        lines.last().map(String::as_str),
        Some(format!("{ACCENT}PLAN NOT EXECUTED{RESET}").as_str())
    );
}

#[test]
fn should_show_a_validated_recovery_asset_compactly() {
    let cells = recovery_asset_cells(&ready_asset(), 80, Charset::Ascii);
    let words: Vec<String> = cells.iter().map(|cell| cell.text().to_owned()).collect();
    assert!(
        words
            .iter()
            .any(|line| line == "  validated     5 of 5 checks passed"),
        "{words:#?}"
    );
    // A failed check makes it a warning and says how many passed.
    let mut validation = ready_asset()
        .get("validation")
        .cloned()
        .expect("the fixture is validated");
    if let Value::Map(map) = &mut validation {
        std::sync::Arc::make_mut(map).insert("restore_available".into(), Value::Bool(false));
    }
    let partly = rewritten(&ready_asset(), "validation", validation);
    let lines = rich(&recovery_asset_cells(&partly, 80, Charset::Ascii));
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with(&format!("{WARNING}4 of 5 checks passed{RESET}"))),
        "{lines:#?}"
    );
}

#[test]
fn should_mark_every_confidence_class() {
    let plan = proposing_plan();
    let words = plan_view(&plan, &[], 100, Charset::Ascii);
    let proposed: Vec<&String> = words
        .iter()
        .filter(|line| line.trim_start().starts_with("proposed"))
        .collect();
    assert_eq!(
        proposed,
        vec![
            "        proposed  ~ modify /srv/app.conf  0644 -> proposed 0600  GUARANTEED",
            "        proposed  ! interrupt app.service  EXPECTED",
            "        proposed  - remove /srv/cache  POSSIBLE",
            "        proposed  ? unknown client sessions  UNKNOWN",
        ],
        "§14.8: every proposed effect is marked proposed and keeps its §8.1 class: {words:#?}"
    );
    let lines = rich(&plan_view_cells(&plan, &[], 100, Charset::Ascii));
    for (class, colour) in [
        ("GUARANTEED", ACCENT),
        ("EXPECTED", ACCENT),
        ("POSSIBLE", ACCENT),
        ("UNKNOWN", UNKNOWN),
    ] {
        assert!(
            lines
                .iter()
                .any(|line| line.ends_with(&format!("{colour}{class}{RESET}"))),
            "{class} plays the role `proposed-effect.v1.yaml` gives it: {lines:#?}"
        );
    }
}

#[test]
fn should_drop_a_label_whose_source_field_is_gone() {
    // The plan without `risk`: no class is shown — the section says nothing was recorded.
    let plan = without(&section_38_5_plan(), "risk");
    let words = plan_view(&plan, &[], 100, Charset::Ascii);
    assert_eq!(line_after(&words, "risk"), "  no risk class was recorded");
    for class in ["MODERATE", "UNKNOWN", "LOW", "HIGH", "CRITICAL"] {
        assert!(
            !line_after(&words, "risk").contains(class),
            "no risk label survives its field"
        );
    }

    // The plan without `protection_level`: no level word, no mark.
    let plan = without(&section_38_5_plan(), "protection_level");
    let words = plan_view(&plan, &[], 100, Charset::Ascii);
    assert_eq!(
        line_after(&words, "protection"),
        "  no protection level was recorded"
    );

    // An effect without `confidence`: proposed, and no class.
    let plan = proposing_plan();
    let mut actions = plan.get("actions").cloned().expect("actions");
    if let Value::List(list) = &mut actions {
        let list = std::sync::Arc::make_mut(list);
        if let Some(Value::Record(action)) = list.first_mut() {
            let effects = action.get("proposed_effects").cloned().expect("effects");
            let stripped: Vec<Value> = match effects {
                Value::List(effects) => effects
                    .iter()
                    .map(|effect| match effect {
                        Value::Record(record) => {
                            Value::Record(std::sync::Arc::new(without(record, "confidence")))
                        }
                        other => other.clone(),
                    })
                    .collect(),
                _ => Vec::new(),
            };
            *action =
                std::sync::Arc::new(rewritten(action, "proposed_effects", Value::list(stripped)));
        }
    }
    let plan = rewritten(&plan, "actions", actions);
    let words = plan_view(&plan, &[], 100, Charset::Ascii);
    let proposed: Vec<&String> = words
        .iter()
        .filter(|line| line.trim_start().starts_with("proposed"))
        .collect();
    assert_eq!(proposed.len(), 4, "{words:#?}");
    for line in proposed {
        for class in ["GUARANTEED", "EXPECTED", "POSSIBLE", "UNKNOWN"] {
            assert!(
                !line.ends_with(class),
                "a class is never defaulted: {line:?}"
            );
        }
    }

    // An asset without `validation` is not called validated.
    let asset = without(&ready_asset(), "validation");
    let words: Vec<String> = recovery_asset_cells(&asset, 80, Charset::Ascii)
        .iter()
        .map(|cell| cell.text().to_owned())
        .collect();
    assert!(
        !words.iter().any(|line| line.contains("validated")),
        "{words:#?}"
    );
}

#[test]
fn should_read_the_same_without_colour() {
    let fixtures: Vec<Vec<Cell>> = vec![
        plan_view_cells(&section_38_5_plan(), &[ready_asset()], 100, Charset::Ascii),
        plan_view_cells(&proposing_plan(), &[], 100, Charset::Ascii),
        recovery_asset_cells(&ready_asset(), 80, Charset::Ascii),
    ];
    for cells in fixtures {
        let words: Vec<String> = cells.iter().map(|cell| cell.text().to_owned()).collect();
        let coloured = rich(&cells);
        assert!(
            coloured.iter().any(|line| line.contains('\u{1b}')),
            "the fixture has roles to colour"
        );
        let stripped: Vec<String> = coloured.iter().map(|line| strip(line)).collect();
        assert_eq!(
            stripped, words,
            "colour only supplements the words (§2 invariant 12)"
        );
        for presentation in [
            Presentation::Plain,
            Presentation::Pipe,
            Presentation::Redirect,
        ] {
            assert_eq!(
                drawn(&cells, presentation),
                words,
                "{presentation:?}: no colour and no marker — the words already say it"
            );
        }
    }
}

#[test]
fn should_keep_routine_lines_quiet() {
    // §44.2: a low-risk, protected plan with nothing unknown and nothing proposed has no word to
    // emphasise but the closing line.
    let plan = rewritten(
        &rewritten(&sealed_nginx_plan(), "risk", s("low")),
        "protection_level",
        s("protected"),
    );
    let cells = plan_view_cells(&plan, &[], 100, Charset::Ascii);
    let lines = rich(&cells);
    let risk = line_after(&lines, "risk");
    assert_eq!(
        risk, "  LOW",
        "a low risk is not painted as risk: {lines:#?}"
    );
    let protection = line_after(&lines, "protection");
    assert!(
        !protection.contains('\u{1b}'),
        "a protected plan's level is not emphasised: {protection:?}"
    );
}

/// `record` without `field`: the same schema id, every other field as it was.
fn without(record: &RecordValue, field: &str) -> RecordValue {
    let mut fields: Vec<(String, Value)> = Vec::new();
    for declared in record.schema().fields() {
        if declared.name() != field {
            fields.push((
                declared.name().to_owned(),
                record.get(declared.name()).cloned().unwrap_or(Value::Null),
            ));
        }
    }
    let borrowed: Vec<(&str, Value)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let id = record.schema().id().to_string();
    let name = id.rsplit_once('/').map_or(id.as_str(), |(name, _)| name);
    support::record(name, &borrowed)
}

/// `line` with the theme's colour sequences taken out.
fn strip(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("\u{1b}[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find('m').map_or(after.len(), |end| end + 1);
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}
