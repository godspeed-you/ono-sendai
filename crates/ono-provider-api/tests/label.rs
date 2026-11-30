//! What an object is called (spec §22.4, §33.1; ADR-0226).
//!
//! One label per object, read wherever a person reads it — a graph node, an `ActionResult`
//! target, an `ObjectRef`. These tests fix the labels of the canonical schemas as a person reads
//! them, whatever table or contract key produces them.

#![allow(
    clippy::expect_used,
    reason = "AGENTS.md §16: a test states its preconditions the same way a helper does"
)]

use std::net::IpAddr;
use std::sync::Arc;

use ono_provider_api::{ObjectRef, declared_label, endpoint_label, label_of};
use ono_value::{Provenance, RecordValue, Schema, SchemaId, Value, builtin_schemas};

fn schema(name: &str) -> Arc<Schema> {
    builtin_schemas()
        .get(&SchemaId::new(name, 1))
        .expect("a built-in contract")
}

fn record(name: &str, fields: &[(&str, Value)]) -> RecordValue {
    let schema = schema(name);
    let provenance = Provenance::local("test", schema.id().clone());
    let mut builder = RecordValue::builder(Arc::clone(&schema), provenance);
    for (field, value) in fields {
        builder = builder.set(field, value.clone()).expect("a declared field");
    }
    builder.build()
}

fn endpoint(address: Option<&str>, port: Option<u16>) -> RecordValue {
    let mut fields = Vec::new();
    if let Some(address) = address {
        let ip: IpAddr = address.parse().expect("an address");
        fields.push(("address", Value::Ip(ip)));
    }
    if let Some(port) = port {
        fields.push(("port", Value::Port(port)));
    }
    record("ono.endpoint", &fields)
}

#[test]
fn should_call_a_process_by_its_pid_and_name() {
    let process = record(
        "ono.process",
        &[("pid", Value::Int(921)), ("name", Value::string("nginx"))],
    );
    assert_eq!(label_of(&process), "process/921 nginx");
}

#[test]
fn should_call_a_unit_user_group_and_interface_by_its_name_alone() {
    for schema in ["ono.service", "ono.user", "ono.group", "ono.interface"] {
        let named = record(schema, &[("name", Value::string("nginx.service"))]);
        assert_eq!(label_of(&named), "nginx.service", "{schema}");
    }
}

#[test]
fn should_draw_a_wildcard_listening_socket_by_its_port() {
    let socket = record(
        "ono.socket",
        &[
            ("protocol", Value::string("tcp")),
            (
                "local",
                Value::Record(Arc::new(endpoint(Some("0.0.0.0"), Some(443)))),
            ),
        ],
    );
    assert_eq!(label_of(&socket), "tcp/:443", "spec §22.4 draws `tcp/:443`");
}

#[test]
fn should_draw_an_endpoint_as_its_address_and_port() {
    assert_eq!(
        endpoint_label(&endpoint(Some("10.4.2.11"), Some(5432))),
        "10.4.2.11:5432"
    );
    assert_eq!(
        endpoint_label(&endpoint(Some("0.0.0.0"), Some(443))),
        ":443"
    );
    let unix = record("ono.endpoint", &[("path", Value::string("/run/x.sock"))]);
    assert_eq!(endpoint_label(&unix), "/run/x.sock");
}

#[test]
fn should_call_a_file_by_its_path_and_a_mount_by_its_target() {
    let file = record("ono.file", &[("path", Value::string("/etc/hosts"))]);
    assert_eq!(label_of(&file), "/etc/hosts");
    let mount = record("ono.mount", &[("target", Value::string("/srv"))]);
    assert_eq!(label_of(&mount), "/srv");
}

#[test]
fn should_fall_back_to_the_kind_and_identity_where_no_short_form_is_known() {
    let unnamed = record("ono.service", &[]);
    assert_eq!(
        label_of(&unnamed),
        "service",
        "a service without a name is called by its kind"
    );
    let socket = record("ono.socket", &[("inode", Value::Int(77))]);
    assert_eq!(label_of(&socket), "socket/77");
    let gap = record("ono.temporal-gap", &[]);
    assert_eq!(
        declared_label(&gap),
        None,
        "a schema with no short form declares none"
    );
}

#[test]
fn should_label_an_object_reference_with_the_same_short_form() {
    let process = record(
        "ono.process",
        &[("pid", Value::Int(921)), ("name", Value::string("nginx"))],
    );
    let reference = ObjectRef::of(&process).expect("a process has an identity");
    assert_eq!(reference.label(), "process/921 nginx");
}
