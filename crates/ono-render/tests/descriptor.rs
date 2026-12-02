//! The `PresentationDescriptor` compiled at render time (v0.7 §3.2, §5.5, §5.7, §6; ADR-1131,
//! ADR-1156).
//!
//! One deterministic compilation of what already exists — an explicit user projection, a command
//! hint, the schema contract's presentation keys, the shape of the values — into the answers a
//! renderer needs. These tests fix the precedence, the determinism, and the two promises §6 makes
//! about what the descriptor may never do: lose an object's identity, or drop a safety or
//! uncertainty annotation because a view family was chosen.

#![allow(
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use std::sync::Arc;

use jiff::tz::TimeZone;
use ono_render::{
    Importance, Layout, PresentationDescriptor, Renderer, Request, Tier, Token, View, ViewFamily,
};
use ono_value::{
    Annotation, FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Unit, Value,
};

/// A process-like schema with a preferred family, a default view and three annotated fields.
fn schema() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.change", 1), "Change")
            .field(FieldDef::new("pid", FieldType::Int).required())
            .field(FieldDef::new("started", FieldType::Timestamp).nullable())
            .field(FieldDef::new("name", FieldType::String).required())
            .field(
                FieldDef::new("cpu", FieldType::Float)
                    .nullable()
                    .with_unit(Unit::Percent),
            )
            .field(
                FieldDef::new("risk", FieldType::enumeration(&["low", "high", "unknown"]))
                    .with_annotation(Annotation::Risk),
            )
            .field(
                FieldDef::new(
                    "confidence",
                    FieldType::enumeration(&["guaranteed", "expected", "possible", "unknown"]),
                )
                .with_annotation(Annotation::Proposed),
            )
            .field(
                FieldDef::new("as_of", FieldType::Timestamp)
                    .nullable()
                    .with_annotation(Annotation::Historical),
            )
            .field(
                FieldDef::new("status", FieldType::enumeration(&["ok", "failed"]))
                    .with_role("ok", "ui.success")
                    .with_role("failed", "ui.danger"),
            )
            .identity(["pid", "started"])
            .default_view(["pid", "name", "cpu"])
            .preferred_view("list")
            .build()
            .expect("a valid schema"),
    )
}

/// The same schema with no presentation keys at all.
fn bare() -> Arc<Schema> {
    Arc::new(
        Schema::builder(SchemaId::new("ono.test.bare", 1), "Bare")
            .field(FieldDef::new("id", FieldType::Int).required())
            .field(FieldDef::new("label", FieldType::String).nullable())
            .identity(["id"])
            .build()
            .expect("a valid schema"),
    )
}

fn record(schema: &Arc<Schema>, fields: &[(&str, Value)]) -> Value {
    let provenance = Provenance::local("test", schema.id().clone());
    let mut builder = RecordValue::builder(Arc::clone(schema), provenance);
    for (name, value) in fields {
        builder = builder.set(name, value.clone()).expect("a declared field");
    }
    Value::Record(Arc::new(builder.build()))
}

fn changes() -> Vec<Value> {
    let schema = schema();
    vec![
        record(
            &schema,
            &[
                ("pid", Value::Int(120)),
                ("name", Value::string("postgres")),
                ("cpu", Value::Float(4.0)),
                ("risk", Value::string("high")),
                ("confidence", Value::string("possible")),
                ("status", Value::string("failed")),
            ],
        ),
        record(
            &schema,
            &[
                ("pid", Value::Int(121)),
                ("name", Value::string("nginx")),
                ("risk", Value::string("low")),
                ("confidence", Value::string("guaranteed")),
                ("status", Value::string("ok")),
            ],
        ),
    ]
}

#[test]
fn should_compile_the_same_descriptor_from_the_same_inputs() {
    let values = changes();
    let request = Request::new().hint(ViewFamily::Tree);
    let first = PresentationDescriptor::compile(&values, &request);
    let second = PresentationDescriptor::compile(&values.clone(), &request.clone());
    assert_eq!(
        first, second,
        "v0.7 §3.2, §5.7: a descriptor is reproducible from its authoritative inputs"
    );
    for _ in 0..8 {
        assert_eq!(PresentationDescriptor::compile(&values, &request), first);
    }
}

#[test]
fn should_let_each_precedence_tier_win_over_the_tiers_below_it() {
    let values = changes();

    // Schema metadata over the shape fallback: the contract's family and default view.
    let schema_tier = PresentationDescriptor::compile(&values, &Request::new());
    assert_eq!(schema_tier.view(), ViewFamily::List);
    assert_eq!(schema_tier.view_tier(), Tier::Schema);
    assert_eq!(schema_tier.columns_tier(), Tier::Schema);
    assert_eq!(
        &schema_tier.summary_fields()[..3],
        ["pid", "name", "cpu"],
        "the default view leads"
    );

    // A command hint over the schema.
    let hinted = PresentationDescriptor::compile(&values, &Request::new().hint(ViewFamily::Tree));
    assert_eq!(hinted.view(), ViewFamily::Tree);
    assert_eq!(hinted.view_tier(), Tier::CommandHint);

    // An explicit user request over the hint.
    let asked = PresentationDescriptor::compile(
        &values,
        &Request::new()
            .hint(ViewFamily::Tree)
            .view(ViewFamily::Table)
            .columns(["name"]),
    );
    assert_eq!(asked.view(), ViewFamily::Table);
    assert_eq!(asked.view_tier(), Tier::UserProjection);
    assert_eq!(asked.summary_fields(), ["name"]);
    assert_eq!(asked.columns_tier(), Tier::UserProjection);

    // The shape of the values where nothing above says anything.
    let bare = bare();
    let shaped = PresentationDescriptor::compile(
        &[record(&bare, &[("id", Value::Int(1))])],
        &Request::new(),
    );
    assert_eq!(shaped.view(), ViewFamily::Table);
    assert_eq!(shaped.view_tier(), Tier::Shape);
    assert_eq!(shaped.summary_fields(), ["id", "label"]);
    assert_eq!(shaped.columns_tier(), Tier::Shape);
}

#[test]
fn should_treat_a_select_projection_as_the_users_own() {
    // `select` projects into `ono.selection/1`, whose fields are exactly what the user wrote
    // (v0.7 §6.6): that is a user projection, and nothing below it may add a column back.
    let selection = Arc::new(
        Schema::builder(SchemaId::new("ono.selection", 1), "Selection")
            .field(FieldDef::new("name", FieldType::Any).nullable())
            .field(FieldDef::new("pid", FieldType::Any).nullable())
            .default_view(["name", "pid"])
            .build()
            .expect("a valid schema"),
    );
    let descriptor = PresentationDescriptor::compile(
        &[record(&selection, &[("name", Value::string("x"))])],
        &Request::new(),
    );
    assert_eq!(descriptor.summary_fields(), ["name", "pid"]);
    assert_eq!(descriptor.columns_tier(), Tier::UserProjection);
}

#[test]
fn should_answer_presentation_questions_for_every_field() {
    let descriptor = PresentationDescriptor::compile(&changes(), &Request::new());
    assert_eq!(descriptor.identity_fields(), ["pid", "started"]);
    let pid = descriptor.field("pid").expect("pid is presented");
    assert_eq!(pid.importance(), Importance::Primary, "identity is primary");
    assert_eq!(pid.header(), "PID");
    let cpu = descriptor.field("cpu").expect("cpu is presented");
    assert_eq!(cpu.importance(), Importance::Secondary);
    assert_eq!(
        cpu.unit(),
        Some(Unit::Percent),
        "the unit style is the field's"
    );
    let status = descriptor
        .field("status")
        .expect("every field is described");
    assert_eq!(status.importance(), Importance::Detail);
    assert_eq!(
        status.token_of("failed"),
        Some(Token::Danger),
        "a role is a theme token (ADR-1133)"
    );
    assert_eq!(status.token_of("pending"), None);
    assert_eq!(
        descriptor.field_order().len(),
        8,
        "every declared field has a place in the order"
    );
}

#[test]
fn should_keep_object_identity_when_the_descriptor_drops_columns() {
    let values = changes();
    let narrow = PresentationDescriptor::compile(&values, &Request::new().columns(["name"]));
    assert_eq!(narrow.summary_fields(), ["name"]);
    assert_eq!(
        narrow.identity_fields(),
        ["pid", "started"],
        "v0.7 §6.4: a narrower projection never changes which fields identify the object"
    );
    // The descriptor reads the values and never rewrites them: the identity is still in the value.
    let pid = values[0].as_record().expect("a record").get("pid").cloned();
    assert_eq!(pid, Some(Value::Int(120)));
}

#[test]
fn should_keep_risk_proposed_and_historical_annotations_in_every_family() {
    let values = changes();
    for family in [ViewFamily::Table, ViewFamily::Record, ViewFamily::List] {
        let descriptor = PresentationDescriptor::compile(&values, &Request::new().view(family));
        for annotated in ["risk", "confidence", "as_of"] {
            assert!(
                descriptor
                    .summary_fields()
                    .iter()
                    .any(|field| field == annotated),
                "v0.7 §5.5: `{annotated}` survives the {} family: {:?}",
                family.name(),
                descriptor.summary_fields()
            );
        }
        let annotations: Vec<(String, Annotation, Token)> = descriptor
            .annotations()
            .iter()
            .map(|(name, kind, token)| (name.clone(), *kind, *token))
            .collect();
        assert_eq!(
            annotations,
            [
                ("risk".to_owned(), Annotation::Risk, Token::Risk),
                ("confidence".to_owned(), Annotation::Proposed, Token::Accent),
                ("as_of".to_owned(), Annotation::Historical, Token::Dim),
            ],
            "each annotation maps to its ADR-1133 role"
        );
    }

    // And the rendered table and list both carry them.
    let renderer = Renderer::in_zone(TimeZone::UTC);
    let table = Layout::new(200).render_view(&renderer, &values, View::Table);
    assert!(
        table[0].contains("RISK") && table[0].contains("CONFIDENCE"),
        "{table:?}"
    );
    // A risk class reads as the plan view spells it, in every family (ADR-1306).
    assert!(
        table[1].contains("HIGH") && table[1].contains("possible"),
        "{table:?}"
    );
    let list = Layout::new(200).render_view(&renderer, &values, View::List);
    assert!(
        list.iter()
            .any(|line| line.starts_with("risk") && line.contains("HIGH")),
        "{list:?}"
    );
    assert!(
        list.iter()
            .any(|line| line.starts_with("as_of") && line.contains("null")),
        "a historical coordinate that is unknown stays visible as null: {list:?}"
    );
}
