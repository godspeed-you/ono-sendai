//! The compact provenance indicator of v0.7 §14.5 and the link scope of §24.4 (ADR-1240).
//!
//! Provenance stays collapsed: no column of it, and every field of it reachable through `inspect`.
//! Where it matters for trust, one line under the rows says so — and only then, so routine local
//! output stays quiet (§44.2). It matters in two cases, each read off the values' own provenance:
//!
//! - **the rows come from more than one link** — two rows from two hosts can have the same cells,
//!   and nothing else on the screen tells them apart (§24.4);
//! - **an adapter read the rows off a program's text** — the values are as good as that program's
//!   output and the decoder that parsed it (v0.3), which is a fact a reader weighs.

use std::collections::BTreeSet;

use ono_value::{Link, Value};

/// The line, where the values' provenance carries something a reader should weigh.
///
/// ```
/// use ono_value::{Provenance, RecordValue, Schema, SchemaId, Value};
/// let schema = std::sync::Arc::new(
///     Schema::builder(SchemaId::new("ono.test", 1), "Test").build().expect("a schema"),
/// );
/// let local = RecordValue::builder(schema.clone(), Provenance::local("t", schema.id().clone()));
/// let remote = RecordValue::builder(
///     schema.clone(),
///     Provenance::remote("t", "web01", schema.id().clone()),
/// );
/// let values = [local.build().into_value(), remote.build().into_value()];
/// assert_eq!(
///     ono_render::provenance_note(&values).as_deref(),
///     Some("provenance: from 2 links (local, web01); see `inspect`"),
/// );
/// ```
#[must_use]
pub fn provenance_note(values: &[Value]) -> Option<String> {
    // Each distinct link and adapter is written down once; a value that repeats one allocates
    // nothing, so a huge result costs what its distinct provenance costs (v0.7 §30.4).
    let mut links: BTreeSet<String> = BTreeSet::new();
    let mut adapters: BTreeSet<String> = BTreeSet::new();
    let mut seen_adapters: Vec<&ono_value::AdapterTrace> = Vec::new();
    for value in values {
        let Ok(record) = value.as_record() else {
            continue;
        };
        let provenance = record.provenance();
        let link = match provenance.link() {
            Link::Local => "local",
            Link::Remote(host) => host,
        };
        if !links.contains(link) {
            links.insert(link.to_owned());
        }
        if let Some(adapter) = provenance.adapter()
            && !seen_adapters.contains(&adapter)
        {
            seen_adapters.push(adapter);
            adapters.insert(format!(
                "adapted from {} by {} ({}, {})",
                adapter.executable().display(),
                adapter.adapter(),
                adapter.decoder(),
                adapter.stability()
            ));
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if links.len() > 1 {
        parts.push(format!(
            "from {} links ({})",
            links.len(),
            links.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    parts.extend(adapters);
    if parts.is_empty() {
        return None;
    }
    Some(crate::sanitise(&format!(
        "provenance: {}; see `inspect`",
        parts.join("; ")
    )))
}
