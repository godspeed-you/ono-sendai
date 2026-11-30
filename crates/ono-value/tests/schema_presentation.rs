//! The presentation metadata a schema contract declares (v0.7 §5.4, §6.3; ADR-1131, ADR-1157).
//!
//! A schema says which view family draws its objects, the short label a person reads for one of
//! them, which semantic role a value of a field plays and which fields carry v0.4–v0.6 safety or
//! uncertainty state. The renderer compiles its descriptor from these keys, so they live in the
//! contract, never in a table beside it — and a key that names a field the schema does not have
//! is refused where the schema is built.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_core::ErrorCode;
use ono_value::{Annotation, FieldDef, FieldType, Schema, SchemaId, builtin_schemas};

fn contract(name: &str) -> std::sync::Arc<Schema> {
    builtin_schemas()
        .get(&SchemaId::new(name, 1))
        .expect("a built-in contract")
}

#[test]
fn should_read_the_view_family_a_schema_contract_prefers() {
    assert_eq!(
        contract("ono.change-plan").preferred_view(),
        Some("change-plan"),
        "v0.6 §20.2's plan view is the family `ono.change-plan/1` declares (ADR-1157)"
    );
    assert_eq!(
        contract("ono.process").preferred_view(),
        None,
        "a schema that names no family is drawn by the shape of its values"
    );
}

#[test]
fn should_read_the_object_label_a_schema_contract_declares() {
    let process = contract("ono.process");
    let labels: Vec<&str> = process.labels().iter().map(|label| &**label).collect();
    assert_eq!(
        labels,
        ["process/{pid} {name}", "{name}"],
        "ADR-0226's label is the schema's own short form, declared in the contract (ADR-1131)"
    );
}

#[test]
fn should_read_the_role_each_value_of_a_field_plays() {
    let schema = contract("ono.action-result");
    let status = schema
        .field("status")
        .expect("action-result declares status");
    assert_eq!(status.role_of("success"), Some("ui.success"));
    assert_eq!(status.role_of("skipped"), Some("ui.warning"));
    assert_eq!(status.role_of("failed"), Some("ui.danger"));
    assert_eq!(
        status.role_of("pending"),
        None,
        "a value the contract gives no role to plays none"
    );
}

#[test]
fn should_read_which_fields_carry_safety_and_uncertainty_state() {
    let plan = contract("ono.change-plan");
    assert_eq!(
        plan.field("risk").and_then(FieldDef::annotation),
        Some(Annotation::Risk)
    );
    assert_eq!(
        plan.field("protection_level")
            .and_then(FieldDef::annotation),
        Some(Annotation::Protection)
    );
    assert_eq!(
        contract("ono.proposed-effect")
            .field("confidence")
            .and_then(FieldDef::annotation),
        Some(Annotation::Proposed)
    );
    assert_eq!(
        plan.field("intent").and_then(FieldDef::annotation),
        None,
        "a field is an annotation only where its contract says so"
    );
}

#[test]
fn should_refuse_a_label_naming_a_field_the_schema_does_not_declare() {
    let error = Schema::builder(SchemaId::new("ono.test.thing", 1), "Thing")
        .field(FieldDef::new("name", FieldType::String))
        .label(["{name}", "thing/{pid}"])
        .build()
        .expect_err("`pid` is not a field of the schema (v0.7 §6.3)");
    assert_eq!(error.code(), ErrorCode::TypeUnknownField);
    assert!(error.message().contains("pid"), "{}", error.message());
}

#[test]
fn should_refuse_a_role_for_a_value_the_enum_does_not_declare() {
    let error = Schema::builder(SchemaId::new("ono.test.thing", 1), "Thing")
        .field(
            FieldDef::new("status", FieldType::enumeration(&["ok", "bad"]))
                .with_role("ok", "ui.success")
                .with_role("maybe", "ui.warning"),
        )
        .build()
        .expect_err("`maybe` is not a value of the enum");
    assert_eq!(error.code(), ErrorCode::TypeUnknownField);
    assert!(error.message().contains("maybe"), "{}", error.message());
}

#[test]
fn should_name_every_annotation_kind_as_the_contracts_spell_it() {
    for (word, kind) in [
        ("risk", Annotation::Risk),
        ("protection", Annotation::Protection),
        ("proposed", Annotation::Proposed),
        ("historical", Annotation::Historical),
        ("uncertain", Annotation::Uncertain),
    ] {
        assert_eq!(word.parse::<Annotation>().ok(), Some(kind));
        assert_eq!(kind.as_str(), word);
    }
    assert!("decorative".parse::<Annotation>().is_err());
}

#[test]
fn should_read_the_contracts_presentation_for_a_schema_transcribed_in_code() {
    // A provider may build a canonical schema in Rust, field for field (ono-provider-netlink
    // does). Its presentation is still the contract's: one source, not a copy (ADR-1157).
    let transcribed = std::sync::Arc::new(
        Schema::builder(SchemaId::new("ono.socket", 1), "Socket")
            .field(FieldDef::new("protocol", FieldType::String))
            .field(FieldDef::new("local", FieldType::Any))
            .field(FieldDef::new("inode", FieldType::Int))
            .identity(["inode"])
            .build()
            .expect("a valid schema"),
    );
    assert!(
        transcribed.labels().is_empty(),
        "the transcription declares none"
    );
    let presented = ono_value::presentation_of(&transcribed);
    assert_eq!(
        presented
            .labels()
            .iter()
            .map(|label| &**label)
            .collect::<Vec<_>>(),
        ["{protocol}/{local}", "socket/{local}"]
    );

    let own = std::sync::Arc::new(
        Schema::builder(SchemaId::new("dev.example.thing", 1), "Thing")
            .field(FieldDef::new("name", FieldType::String))
            .label(["{name}"])
            .build()
            .expect("a valid schema"),
    );
    assert!(
        std::sync::Arc::ptr_eq(&ono_value::presentation_of(&own), &own),
        "a schema that declares its presentation keeps it"
    );
}
