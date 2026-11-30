//! What an object is called.
//!
//! Spec §22.4 and §33.1 write objects as `nginx.service`, `process/921 nginx`, `tcp/:443` and
//! `/etc/nginx/nginx.conf` — one short form per kind of object, not one generic form for all of
//! them. The form is declared per schema, once, in the schema contract's `default_view.label`
//! (ADR-1131, ADR-1157), and read here; every renderer and every
//! [`ObjectRef`](crate::ObjectRef) uses it, so an object is called the same thing in a graph, in
//! an `ActionResult` target and wherever else a person reads it (ADR-0226).

use ono_value::{RecordValue, Value, canonical_text};

/// The text spec §22.4 draws for `record`: `nginx.service`, `process/921 nginx`, `tcp/:443`.
///
/// ```
/// use ono_provider_api::label_of;
/// use ono_value::{RecordValue, Value, builtin_schemas, Provenance, SchemaId};
/// use std::sync::Arc;
///
/// let schema = builtin_schemas().get(&SchemaId::new("ono.service", 1)).expect("the contract");
/// let record = RecordValue::builder(
///     Arc::clone(&schema),
///     Provenance::local("test", schema.id().clone()),
/// )
/// .set("name", Value::string("nginx.service"))?
/// .build();
/// assert_eq!(label_of(&record), "nginx.service");
/// # Ok::<(), ono_value::ErrorValue>(())
/// ```
#[must_use]
pub fn label_of(record: &RecordValue) -> String {
    declared_label(record).unwrap_or_else(|| generic(record))
}

/// The short form `record`'s schema declares, or `None` where it declares none.
///
/// The forms are the schema contract's `default_view.label` templates (ADR-0226 as amended by
/// ADR-1131, ADR-1157): `process/{pid} {name}`, `{protocol}/{local}`, tried in order, the first
/// whose every field is known winning. A schema that declares templates none of which this record
/// can fill is still called by its kind — `service` for a unit without a name. A schema that
/// declares none — a plugin's, an adapter's, a remote fixture's — has no short form, and the caller
/// falls back to whatever suits the place the label is read: `<kind>/<identity>` for a node that
/// stands alone, the default view's first distinguishing column for a reference printed beside its
/// identity (ADR-0226).
#[must_use]
pub fn declared_label(record: &RecordValue) -> Option<String> {
    let presented = ono_value::presentation_of(record.schema());
    let templates = presented.labels();
    if templates.is_empty() {
        return None;
    }
    Some(
        templates
            .iter()
            .find_map(|template| interpolate(record, template))
            .unwrap_or_else(|| generic(record)),
    )
}

/// `template` with each `{field}` replaced by what `record` holds there, or `None` where one of
/// them is unknown.
fn interpolate(record: &RecordValue, template: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}')?;
        out.push_str(&placeholder(record.get(&after[..close])?)?);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// What one placeholder reads as, or `None` where the value says nothing.
///
/// A nested record stands for its own short form, so a socket's `{local}` is its endpoint's
/// label, and an endpoint that cannot be named leaves the socket to its next form. An unspecified
/// address reads as nothing, because spec §22.4 draws a listening socket as `tcp/:443`: what
/// matters about it is the port, and `0.0.0.0` is the absence of a restriction rather than an
/// address anything is reachable at.
fn placeholder(value: &Value) -> Option<String> {
    match value {
        Value::Null | Value::Error(_) => None,
        Value::Record(nested) => Some(short_form(nested)).filter(|label| !label.is_empty()),
        Value::Ip(address) if address.is_unspecified() => Some(String::new()),
        other => canonical_text(other).ok(),
    }
}

/// The label for an object whose schema this crate has no special form for: the schema's short
/// name and the first identity value, which is always enough to tell two of them apart.
fn generic(record: &RecordValue) -> String {
    let short = record
        .schema_id()
        .name()
        .strip_prefix("ono.")
        .unwrap_or_else(|| record.schema_id().name())
        .to_owned();
    // The first identity value that says something. A schema whose declared identity a record
    // cannot fill names a fallback that can (ADR-0553), and `socket/null` is not a name for
    // anything.
    let identity = record
        .schema()
        .identity_for(record)
        .iter()
        .filter(|field| &***field != "provider")
        .filter_map(|field| record.get(field))
        .filter(|value| !value.is_null())
        .find_map(|value| canonical_text(value).ok());
    match identity {
        Some(identity) => format!("{short}/{identity}"),
        None => short,
    }
}

/// `10.4.2.11:5432`, `:443` for a wildcard bind, or the path of a Unix socket.
///
/// Public because a renderer that draws an endpoint on its own draws it the same way. Empty where
/// the endpoint says nothing a person could read.
pub fn endpoint_text(value: &Value) -> String {
    value.as_record().map(endpoint_label).unwrap_or_default()
}

/// The same, for an endpoint already in hand as a record: its schema's short form.
pub fn endpoint_label(endpoint: &RecordValue) -> String {
    short_form(endpoint)
}

/// The first of `record`'s declared forms it can fill, or nothing at all.
fn short_form(record: &RecordValue) -> String {
    ono_value::presentation_of(record.schema())
        .labels()
        .iter()
        .find_map(|template| interpolate(record, template))
        .unwrap_or_default()
}
