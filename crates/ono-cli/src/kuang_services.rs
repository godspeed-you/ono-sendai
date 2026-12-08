//! The shell's side of the host API domains a package reaches through the supervisor
//! (spec §31.12; ADR-0568): objects from the session's providers, relations from the graph,
//! history from the history file, signals through the providers' `act`. The supervisor
//! checks the grant and audits; this module answers with the shell's own data, as JSON.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ono_kuang_supervisor::{HostError, HostServices, LiveStream, ready_stream};
use ono_provider_api::{Action, ObjectId, ProviderRegistry, Query, Selector};
use ono_value::{ErrorValue, SchemaId, Value, builtin_schemas, from_json, to_json};
use serde_json::{Value as Json, json};

/// What a history line is scrubbed of before a package sees it: the history file's own
/// patterns, plus a credential carried in a header or as a bare token (ADR-0015 T8).
const PACKAGE_REDACTIONS: &[&str] = &[
    r"(?i)--?(password|passwd|pass|token|secret|api[-_]?key|access[-_]?key|auth|credential)[=\s]+(\S+)",
    r"(?i)\b([A-Z0-9_]*(PASSWORD|TOKEN|SECRET|API_?KEY|CREDENTIAL)[A-Z0-9_]*)=(\S+)",
    r"(?i)(authorization:\s*(bearer|basic|token)\s+)(\S+)",
    r"(?i)\b(sk|pk|ghp|gho|xox[abp])[-_][A-Za-z0-9_-]{8,}",
];

/// The most entries one package keeps in its own history; the oldest go first (ADR-1015).
const PACKAGE_HISTORY_ENTRIES: usize = 1000;

/// The longest text a package's history entry may carry, in bytes (ADR-1015).
const PACKAGE_ENTRY_BYTES: usize = 4096;

/// What a loaded package's domain calls reach: the registry as it stood when the package was
/// loaded, and where the session's history file is.
#[derive(Clone)]
pub struct ShellHost {
    registry: ProviderRegistry,
    history: Option<PathBuf>,
    /// The package's own history, opened at its first `history.append` (ADR-1015).
    appended: Arc<std::sync::Mutex<Option<ono_history::History>>>,
    /// The package's own directory under the state root, where a program it runs through
    /// `process.exec` is given its working directory and `HOME` (spec §31.31, ADR-1410).
    private_dir: Option<PathBuf>,
}

impl std::fmt::Debug for ShellHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellHost")
            .field("history", &self.history)
            .finish_non_exhaustive()
    }
}

impl ShellHost {
    /// The services over `registry`, with the history at `history` when the session keeps one.
    #[must_use]
    pub fn new(registry: ProviderRegistry, history: Option<PathBuf>) -> Self {
        Self {
            registry,
            history,
            appended: Arc::default(),
            private_dir: None,
        }
    }

    /// The same services, running a package's programs in its own directory under the state
    /// root (spec §31.31, ADR-1410). Without one, `process.exec` runs nothing.
    #[must_use]
    pub fn with_private_dir(mut self, private_dir: Option<PathBuf>) -> Self {
        self.private_dir = private_dir;
        self
    }

    /// The target a schema's objects are asked for: the provider that advertises the schema
    /// names it. `ono.package-source/1` is `package-source`, `ono.socket/1` is `socket`.
    fn target_of(&self, schema: &SchemaId) -> Option<String> {
        self.registry
            .providers()
            .iter()
            .find(|provider| provider.schemas().iter().any(|known| known.id() == schema))
            .and_then(|provider| {
                provider
                    .targets()
                    .first()
                    .map(|target| (*target).to_owned())
            })
            .or_else(|| {
                schema
                    .to_string()
                    .strip_prefix("ono.")
                    .and_then(|rest| rest.split('/').next())
                    .map(str::to_owned)
            })
    }

    /// The record of `id`, from a snapshot narrowed to its identity.
    async fn record_of(&self, target: &str, id: &ObjectId) -> Result<Value, HostError> {
        let query = Query::target(target).with(Selector::identity(id.clone()));
        let collected = self
            .registry
            .snapshot(&query)
            .map_err(|error| host_error(&error))?
            .collect()
            .await;
        collected
            .values()
            .iter()
            .find(|value| match value {
                Value::Record(record) => ObjectId::of(record).as_ref() == Some(id),
                _ => false,
            })
            .cloned()
            .ok_or_else(|| {
                collected.errors().first().map_or_else(
                    || HostError::not_found(format!("`{id}` is not there to be read")),
                    host_error,
                )
            })
    }
}

/// A call whose argument is outside the record the contract declares (`runtime.schema_violation`).
fn schema_violation(message: impl Into<String>) -> HostError {
    HostError {
        code: ono_core::ErrorCode::KuangRuntimeSchemaViolation,
        message: message.into(),
    }
}

/// Where the packages' own histories are kept: beside the operator's, never in it (ADR-1015).
fn package_histories(history: &std::path::Path) -> PathBuf {
    history.with_file_name("history-packages")
}

/// What the host keeps of a package's entry, or why it keeps nothing (ADR-1015).
fn package_entry(
    entry: &Json,
) -> Result<
    (
        String,
        Option<ono_core::ExitStatus>,
        Option<std::time::Duration>,
    ),
    HostError,
> {
    let Some(fields) = entry.as_object() else {
        return Err(schema_violation(
            "a history entry is a record `{command, status?, duration_ms?}`",
        ));
    };
    for name in fields.keys() {
        match name.as_str() {
            "command" | "status" | "duration_ms" => {}
            "package" => {
                return Err(schema_violation(
                    "a history entry's `package` is set by the host to the package that appends \
                     it, and cannot be supplied (spec §31.7, ADR-1015)",
                ));
            }
            "id" | "at" | "cwd" | "session" => {
                return Err(schema_violation(format!(
                    "a history entry's `{name}` is set by the host and cannot be supplied"
                )));
            }
            other => {
                return Err(schema_violation(format!(
                    "`{other}` is not a field of a history entry; it has `command`, `status` and \
                     `duration_ms`"
                )));
            }
        }
    }
    let command = fields
        .get("command")
        .and_then(Json::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| schema_violation("a history entry names what was done in `command`"))?;
    if command.len() > PACKAGE_ENTRY_BYTES {
        return Err(schema_violation(format!(
            "a history entry's `command` is at most {PACKAGE_ENTRY_BYTES} bytes"
        )));
    }
    let status = match fields.get("status") {
        None | Some(Json::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|code| u8::try_from(code).ok())
                .map(ono_core::ExitStatus::from_code)
                .ok_or_else(|| schema_violation("a history entry's `status` is 0–255"))?,
        ),
    };
    let duration = match fields.get("duration_ms") {
        None | Some(Json::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .map(std::time::Duration::from_millis)
                .ok_or_else(|| {
                    schema_violation("a history entry's `duration_ms` is a count of milliseconds")
                })?,
        ),
    };
    Ok((command.to_owned(), status, duration))
}

/// The policy a package's own history is kept under: the operator's redaction and the package
/// boundary's wider net, nothing hidden, and a bound of its own (ADR-1015, ADR-0015 T8).
fn package_history_policy() -> ono_history::Policy {
    ono_history::Policy::default()
        .redacting(PACKAGE_REDACTIONS)
        .hide_leading_space(false)
        .max_entries(PACKAGE_HISTORY_ENTRIES)
}

/// A relation key as the spatial layer finds a place by it: an integer's digits, or the text.
fn key_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.to_string()),
        other => other.as_int().ok().map(|number| number.to_string()),
    }
}

impl ShellHost {
    /// The object of kind `kind` the canonical provider answers for under `key`, if any.
    async fn object_by_key(
        &self,
        kind: ono_spatial_core::SpatialType,
        key: &str,
    ) -> Option<ObjectId> {
        let (target, field) = crate::spatial::relations::target_of(kind)?;
        let value = key
            .parse::<i64>()
            .map_or_else(|_| Value::string(key), |number| Value::Int(number.into()));
        let query = Query::target(target).with(Selector::field(field, value.clone()));
        let collected = self.registry.snapshot(&query).ok()?.collect().await;
        collected.values().iter().find_map(|found| match found {
            Value::Record(record) if record.get(field) == Some(&value) => ObjectId::of(record),
            _ => None,
        })
    }

    /// One edge of a `relations.contribute` call, held to `ono.graph-edge/1` and to the
    /// relations `package` declared, or the reason it is refused (spec §31.26, ADR-1014).
    fn pushed_edge(
        &self,
        package: &str,
        edge: &Json,
    ) -> Result<crate::spatial::contributions::Pushed, HostError> {
        let Some(fields) = edge.as_object() else {
            return Err(schema_violation(
                "an edge is an `ono.graph-edge/1` record `{from, to, relation, confidence}`",
            ));
        };
        for name in fields.keys() {
            match name.as_str() {
                "from" | "to" | "relation" | "direction" | "confidence" | "metadata" => {}
                "provider" => {
                    return Err(schema_violation(
                        "an edge's `provider` is set by the host to the package that contributes \
                         it, and cannot be supplied (spec §31.26, §31.80)",
                    ));
                }
                other => {
                    return Err(schema_violation(format!(
                        "`{other}` is not a field of `ono.graph-edge/1`"
                    )));
                }
            }
        }
        let relation_id = fields
            .get("relation")
            .and_then(Json::as_str)
            .ok_or_else(|| schema_violation("an edge names its `relation`"))?;
        let relation = crate::spatial::contributions::relation_of(package, relation_id)
            .ok_or_else(|| {
                schema_violation(format!(
                    "`{relation_id}` is not a relation `{package}` contributes: a package's edges \
                     run along the relations its manifest declares in `contributions.relations` \
                     (spec §31.7, ADR-1014)"
                ))
            })?;
        match fields.get("direction").map(|value| value.as_str()) {
            None | Some(Some("directed")) => {}
            Some(Some("undirected")) => {
                return Err(schema_violation(format!(
                    "`{relation_id}` runs one way, from its source to its target"
                )));
            }
            Some(_) => {
                return Err(schema_violation(
                    "an edge's `direction` is `directed` or `undirected`",
                ));
            }
        }
        let claimed = match fields.get("confidence").and_then(Json::as_str) {
            Some("exact") => ono_spatial_core::Confidence::Exact,
            Some("inferred") => ono_spatial_core::Confidence::Inferred,
            _ => {
                return Err(schema_violation(
                    "an edge states its `confidence`, `exact` or `inferred` — required, never \
                     defaulted (spec §22.2)",
                ));
            }
        };
        let metadata = match fields.get("metadata") {
            None | Some(Json::Null) => serde_json::Map::new(),
            Some(Json::Object(metadata)) => metadata.clone(),
            Some(_) => return Err(schema_violation("an edge's `metadata` is a record")),
        };
        Ok(crate::spatial::contributions::Pushed {
            relation,
            source_key: self.end_key(fields.get("from"), "from", relation, relation.source)?,
            target_key: self.end_key(fields.get("to"), "to", relation, relation.target)?,
            confidence: crate::spatial::contributions::held_below_exact(claimed),
            metadata,
        })
    }

    /// The key one end of a contributed edge is found by: the end is an object id of the kind of
    /// place the relation runs between, carrying the identity field that kind is found by.
    fn end_key(
        &self,
        end: Option<&Json>,
        side: &str,
        relation: &ono_spatial_core::relation::RelationSpec,
        kind: ono_spatial_core::SpatialType,
    ) -> Result<String, HostError> {
        let schema_text = end
            .and_then(|end| end.get("schema"))
            .and_then(Json::as_str)
            .ok_or_else(|| {
                schema_violation(format!(
                    "an edge's `{side}` is an object id that names its `schema`"
                ))
            })?;
        let schema: SchemaId = schema_text
            .parse()
            .map_err(|_| schema_violation(format!("`{schema_text}` is not a schema id")))?;
        let (target, field) = crate::spatial::relations::target_of(kind).ok_or_else(|| {
            schema_violation(format!(
                "`{}` leads to a kind of place no target answers for",
                relation.id
            ))
        })?;
        if self.target_of(&schema).as_deref() != Some(target) {
            return Err(schema_violation(format!(
                "an edge's `{side}` is a `{schema}`, and `{}` runs between places that `{target}` \
                 answers for",
                relation.id
            )));
        }
        let end = end.unwrap_or(&Json::Null);
        let value = end.get(field).cloned().or_else(|| {
            let position = builtin_schemas()
                .get(&schema)?
                .identity()
                .iter()
                .position(|name| name.as_ref() == field)?;
            end.get("values")?.as_array()?.get(position).cloned()
        });
        value
            .and_then(|value| from_json(&value, builtin_schemas()).ok())
            .as_ref()
            .and_then(key_text)
            .ok_or_else(|| {
                schema_violation(format!(
                    "an edge's `{side}` names the `{field}` its `{schema}` is found by"
                ))
            })
    }
}

/// An `ErrorValue` as the wire carries it.
fn host_error(error: &ErrorValue) -> HostError {
    HostError {
        code: error.code(),
        message: error.message().to_owned(),
    }
}

/// An `ObjectId` from the wire: `{schema, values: [...]}` or `{schema, <identity field>: …}`.
fn object_id(json: &Json) -> Result<ObjectId, HostError> {
    let schema_text = json
        .get("schema")
        .and_then(Json::as_str)
        .ok_or_else(|| HostError::malformed("an object id names its `schema`"))?;
    let schema: SchemaId = schema_text
        .parse()
        .map_err(|_| HostError::malformed(format!("`{schema_text}` is not a schema id")))?;
    let registry = builtin_schemas();
    let decode = |value: &Json| from_json(value, registry).map_err(|error| host_error(&error));
    if let Some(values) = json.get("values").and_then(Json::as_array) {
        let values: Vec<Value> = values.iter().map(decode).collect::<Result<_, _>>()?;
        return Ok(ObjectId::new(schema, values));
    }
    let Some(definition) = registry.get(&schema) else {
        return Err(HostError::malformed(format!(
            "`{schema}` is not a schema this shell knows, so its identity fields cannot be named"
        )));
    };
    let mut values = Vec::new();
    for field in definition.identity() {
        let value = json.get(field.as_ref()).ok_or_else(|| {
            HostError::malformed(format!("an `{schema}` identity needs `{field}`"))
        })?;
        values.push(decode(value)?);
    }
    Ok(ObjectId::new(schema, values))
}

/// An `ObjectId` as the wire carries it.
fn object_id_json(id: &ObjectId) -> Json {
    json!({
        "schema": id.schema().to_string(),
        "values": id.values().iter().map(to_json).collect::<Vec<_>>(),
    })
}

/// A `Selector` from the wire: `{field: {name, value}}`, `{contains: {name, text}}` or
/// `{identity: <object id>}`.
fn selector(json: &Json) -> Result<Selector, HostError> {
    if let Some(field) = json.get("field") {
        let name = field
            .get("name")
            .and_then(Json::as_str)
            .ok_or_else(|| HostError::malformed("a field selector names its field"))?;
        let value = from_json(field.get("value").unwrap_or(&Json::Null), builtin_schemas())
            .map_err(|error| host_error(&error))?;
        return Ok(Selector::field(name, value));
    }
    if let Some(contains) = json.get("contains") {
        let name = contains
            .get("name")
            .and_then(Json::as_str)
            .ok_or_else(|| HostError::malformed("a contains selector names its field"))?;
        let text = contains
            .get("text")
            .and_then(Json::as_str)
            .unwrap_or_default();
        return Ok(Selector::contains(name, text));
    }
    if let Some(identity) = json.get("identity") {
        return Ok(Selector::identity(object_id(identity)?));
    }
    Err(HostError::malformed(
        "a selector is `{field}`, `{contains}` or `{identity}`",
    ))
}

/// A `Query` from the wire: `{target, selectors, options, limit}`.
fn query(json: &Json) -> Result<Query, HostError> {
    let target = json
        .get("target")
        .and_then(Json::as_str)
        .ok_or_else(|| HostError::malformed("a query names its `target`"))?;
    let mut query = Query::target(target);
    for item in json
        .get("selectors")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        query = query.with(selector(item)?);
    }
    if let Some(options) = json.get("options").and_then(Json::as_object) {
        for (name, value) in options {
            let value = from_json(value, builtin_schemas()).map_err(|error| host_error(&error))?;
            query = query.option(name.clone(), value);
        }
    }
    if let Some(limit) = json.get("limit").and_then(Json::as_u64) {
        query = query.limit(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    Ok(query)
}

/// Pumps a value stream into a live stream the supervisor pulls from.
fn pump_values(mut stream: ono_pipeline::ValueStream) -> LiveStream {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(async move {
        while let Some(event) = stream.recv().await {
            let item = match event {
                ono_pipeline::StreamEvent::Value(value) => Ok(to_json(&value)),
                ono_pipeline::StreamEvent::Failure(error) => Err(
                    ono_kuang_protocol::WireError::from_core(error.code(), error.message()),
                ),
            };
            if tx.send(item).await.is_err() {
                break;
            }
        }
    });
    rx
}

/// Pumps a value stream as `snapshot` events (spec §31.14).
fn pump_snapshots(mut stream: ono_pipeline::ValueStream) -> LiveStream {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(async move {
        while let Some(event) = stream.recv().await {
            let item = match event {
                ono_pipeline::StreamEvent::Value(value) => Ok(json!({
                    "kind": "snapshot",
                    "at": jiff::Timestamp::now().to_string(),
                    "object": to_json(&value),
                })),
                ono_pipeline::StreamEvent::Failure(error) => Err(
                    ono_kuang_protocol::WireError::from_core(error.code(), error.message()),
                ),
            };
            if tx.send(item).await.is_err() {
                break;
            }
        }
    });
    rx
}

/// Pumps a provider's event stream as `ObjectEvent`s on the wire.
fn pump_events(mut events: ono_provider_api::EventStream) -> LiveStream {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            let kind = match event.kind() {
                ono_provider_api::EventKind::Snapshot => "snapshot",
                ono_provider_api::EventKind::Added => "added",
                ono_provider_api::EventKind::Changed => "changed",
                ono_provider_api::EventKind::Removed => "removed",
            };
            let item = json!({
                "kind": kind,
                "object_id": object_id_json(event.object_id()),
                "schema": event.schema().to_string(),
                "at": event.at().to_string(),
                "sequence": event.sequence(),
                "value": event.value().map(|record| to_json(&Value::Record(Arc::clone(record)))),
                "changed_fields": event.changed_fields(),
            });
            if tx.send(Ok(item)).await.is_err() {
                break;
            }
        }
    });
    rx
}

#[async_trait::async_trait]
impl HostServices for ShellHost {
    async fn object_get(&self, id: Json) -> Result<Json, HostError> {
        let id = object_id(&id)?;
        let target = self.target_of(id.schema()).ok_or_else(|| {
            HostError::not_found(format!("no provider answers for `{}`", id.schema()))
        })?;
        let record = self.record_of(&target, &id).await?;
        Ok(to_json(&record))
    }

    async fn object_query(&self, query_json: Json) -> Result<LiveStream, HostError> {
        let query = query(&query_json)?;
        let stream = self
            .registry
            .snapshot(&query)
            .map_err(|error| host_error(&error))?;
        Ok(pump_values(stream))
    }

    async fn object_resolve(
        &self,
        target: String,
        selector_json: Json,
    ) -> Result<Vec<Json>, HostError> {
        let selector = selector(&selector_json)?;
        let found = self
            .registry
            .resolve(&target, &selector)
            .await
            .map_err(|error| host_error(&error))?;
        Ok(found
            .iter()
            .map(|reference| {
                json!({
                    "id": object_id_json(reference.id()),
                    "label": reference.label(),
                    "provider": reference.provenance().provider(),
                })
            })
            .collect())
    }

    async fn object_snapshot(&self, query_json: Json) -> Result<LiveStream, HostError> {
        let query = query(&query_json)?;
        let stream = self
            .registry
            .snapshot(&query)
            .map_err(|error| host_error(&error))?;
        Ok(pump_snapshots(stream))
    }

    async fn object_subscribe(
        &self,
        query_json: Json,
        _overflow: Option<String>,
    ) -> Result<LiveStream, HostError> {
        let query = query(&query_json)?;
        let events = self
            .registry
            .subscribe(&query)
            .map_err(|error| host_error(&error))?;
        Ok(pump_events(events))
    }

    async fn object_watch(&self, query_json: Json, policy: Json) -> Result<LiveStream, HostError> {
        let query = query(&query_json)?;
        let target = query.target_name().to_owned();
        let interval = policy.get("interval").and_then(Json::as_u64).map_or(
            std::time::Duration::from_secs(1),
            std::time::Duration::from_secs,
        );
        let stream = ono_command::watch_events(&self.registry, &target, query, interval)
            .map_err(|error| host_error(&error))?;
        Ok(pump_values(stream))
    }

    async fn relations_query(
        &self,
        from: Option<Json>,
        to: Option<Json>,
        relations: Option<Vec<String>>,
        _depth: Option<u64>,
    ) -> Result<LiveStream, HostError> {
        // One hop from an object: the traversal the contract offers. Inbound search from `to`
        // alone would be a walk of the whole graph, which is not offered either.
        let Some(from) = from else {
            return Err(HostError::malformed(
                "`relations.query` walks one hop from an object; name it in `from`",
            ));
        };
        let from = object_id(&from)?;
        let to = to.as_ref().map(object_id).transpose()?;
        let target = self.target_of(from.schema()).ok_or_else(|| {
            HostError::not_found(format!("no provider answers for `{}`", from.schema()))
        })?;
        let record = self.record_of(&target, &from).await?;
        let Value::Record(record) = record else {
            return Err(HostError::not_found(format!("`{from}` is not an object")));
        };
        let node = ono_graph::Node::of(&record).ok_or_else(|| {
            HostError::not_found(format!("`{from}` has no identity to walk from"))
        })?;
        let registry = Arc::new(self.registry.clone());
        let mut sources = ono_graph::kernel_relationships(Arc::clone(&registry));
        sources.push(Arc::new(ono_graph::ProcessUsers::new(registry)));
        let mut edges = Vec::new();
        for source in sources {
            if !source.subjects().iter().any(|subject| *subject == target) {
                continue;
            }
            let found = source.relationships(&node).await;
            for relationship in found.found() {
                let edge = relationship.edge();
                if relations
                    .as_ref()
                    .is_some_and(|wanted| !wanted.iter().any(|name| name == edge.relation()))
                {
                    continue;
                }
                if to.as_ref().is_some_and(|to| edge.to() != to) {
                    continue;
                }
                edges.push(json!({
                    "from": object_id_json(edge.from()),
                    "to": object_id_json(edge.to()),
                    "relation": edge.relation(),
                    "direction": match edge.direction() {
                        ono_graph::Direction::Directed => "directed",
                        ono_graph::Direction::Undirected => "undirected",
                    },
                    "confidence": match edge.confidence() {
                        ono_graph::Confidence::Exact => "exact",
                        _ => "inferred",
                    },
                    "provider": edge.provider(),
                    "metadata": to_json(&Value::Map(Arc::new(edge.metadata().clone()))),
                }));
            }
        }
        // The edges packages contributed from this object, read from the one store `map` and
        // `follow` read too (ADR-1014). The host never observed them, so none is exact, and
        // one whose far end nothing answers to is no edge (§36.2).
        for (package, pushed) in crate::spatial::contributions::pushed_edges() {
            if relations
                .as_ref()
                .is_some_and(|wanted| !wanted.iter().any(|name| name == pushed.relation.id))
            {
                continue;
            }
            let starts_here = crate::spatial::relations::target_of(pushed.relation.source)
                .filter(|(answering, _)| *answering == target)
                .and_then(|(_, field)| record.get(field))
                .and_then(key_text)
                .is_some_and(|key| key == pushed.source_key);
            if !starts_here {
                continue;
            }
            let Some(far) = self
                .object_by_key(pushed.relation.target, &pushed.target_key)
                .await
            else {
                continue;
            };
            if to.as_ref().is_some_and(|to| far != *to) {
                continue;
            }
            edges.push(json!({
                "from": object_id_json(&from),
                "to": object_id_json(&far),
                "relation": pushed.relation.id,
                "direction": "directed",
                "confidence": match pushed.confidence {
                    ono_spatial_core::Confidence::Exact => "exact",
                    _ => "inferred",
                },
                "provider": package,
                "metadata": Json::Object(pushed.metadata),
            }));
        }
        Ok(ready_stream(edges))
    }

    async fn relations_contribute(
        &self,
        package: &str,
        edges: Vec<Json>,
    ) -> Result<u64, HostError> {
        // All or none: one edge outside the contract refuses the call, and nothing of it is kept.
        let mut accepted = Vec::with_capacity(edges.len());
        let largest = crate::spatial::contributions::PUSHED_EDGE_BYTES;
        for edge in &edges {
            let bytes = serde_json::to_vec(edge).map_or(usize::MAX, |written| written.len());
            if bytes > largest {
                return Err(HostError {
                    code: ono_core::ErrorCode::ResourceItemLimit,
                    message: format!(
                        "an edge `{package}` contributes takes {bytes} bytes, and an edge takes at \
                         most {largest}; nothing of this call was kept (ADR-1031)"
                    ),
                });
            }
            accepted.push(self.pushed_edge(package, edge)?);
        }
        let bound = crate::spatial::contributions::PUSHED_EDGES;
        crate::spatial::contributions::keep(package, accepted)
            .map(|count| u64::try_from(count).unwrap_or(u64::MAX))
            .map_err(|held| HostError {
                code: ono_core::ErrorCode::ResourceItemLimit,
                message: format!(
                    "`{package}` would hold {held} contributed edges, and a package holds at most \
                     {bound} in a session; nothing of this call was kept (ADR-1014)"
                ),
            })
    }

    async fn history_query(
        &self,
        window: Option<String>,
        filter: Option<Json>,
    ) -> Result<LiveStream, HostError> {
        let Some(path) = self.history.as_ref() else {
            return Err(HostError::unavailable("history: the session keeps none"));
        };
        // The history file's own policy hides secret-bearing arguments; at the package boundary
        // the net is wider (ADR-0015 T8, ADR-0568): a credential in a header is as much a secret
        // as one in a flag.
        let policy = ono_history::Policy::default().redacting(PACKAGE_REDACTIONS);
        let mut entries = match ono_history::History::open(path, ono_history::Policy::default()) {
            Ok(history) => history.entries().to_vec(),
            Err(_) if !path.exists() => Vec::new(),
            Err(error) => {
                return Err(HostError {
                    code: ono_core::ErrorCode::ProviderUnavailable,
                    message: format!(
                        "the history at `{}` could not be read: {error}",
                        path.display()
                    ),
                });
            }
        };
        // The packages' own entries are read beside the operator's, each carrying its author
        // (ADR-1015); one that cannot be read costs that package's entries, not the answer.
        for file in std::fs::read_dir(package_histories(path))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|file| {
                file.extension()
                    .is_some_and(|extension| extension == "jsonl")
            })
        {
            if let Ok(history) = ono_history::History::open(&file, package_history_policy()) {
                entries.extend(history.entries().iter().cloned());
            }
        }
        entries.sort_by_key(ono_history::HistoryEntry::at);
        let since = window
            .as_deref()
            .and_then(|window| window.parse::<jiff::SignedDuration>().ok())
            .and_then(|span| jiff::Timestamp::now().checked_sub(span).ok());
        let contains = filter
            .as_ref()
            .and_then(|filter| filter.get("command_contains"))
            .and_then(Json::as_str)
            .map(str::to_owned);
        let shown: Vec<Json> = entries
            .iter()
            .filter(|entry| since.is_none_or(|since| entry.at() >= since))
            .filter(|entry| {
                contains
                    .as_deref()
                    .is_none_or(|needle| entry.command_text().contains(needle))
            })
            .map(|entry| {
                json!({
                    "id": entry.id(),
                    "at": entry.at().to_string(),
                    "command": policy.redact(entry.command_text()),
                    "cwd": entry.cwd().map(|cwd| cwd.display().to_string()),
                    "status": entry.exit_status().map(|status| status.code()),
                    "duration_ms": entry.duration().map(|duration| duration.as_millis()),
                    "session": entry.session(),
                    "package": entry.package(),
                })
            })
            .collect();
        Ok(ready_stream(shown))
    }

    async fn history_append(&self, package: &str, entry: Json) -> Result<(), HostError> {
        let Some(path) = self.history.as_ref() else {
            return Err(HostError::unavailable("history: the session keeps none"));
        };
        let (text, status, duration) = package_entry(&entry)?;
        // The id names a file, so it must be one: the supervisor hands over the id the manifest
        // declared, and a name that could leave the directory is refused rather than trusted.
        if package.is_empty()
            || package.starts_with('.')
            || !package
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(HostError::unavailable(&format!(
                "history for `{package}`: its id cannot name a file"
            )));
        }
        let unwritable = |error: &dyn std::fmt::Display| HostError {
            code: ono_core::ErrorCode::ProviderUnavailable,
            message: format!("the history of `{package}` could not be written: {error}"),
        };
        let mut appended = self
            .appended
            .lock()
            .map_err(|_| unwritable(&"an earlier append failed part-way"))?;
        if appended.is_none() {
            let file = package_histories(path).join(format!("{package}.jsonl"));
            *appended = Some(
                ono_history::History::open(&file, package_history_policy())
                    .map_err(|error| unwritable(&error))?,
            );
        }
        let Some(history) = appended.as_mut() else {
            return Err(unwritable(&"it was not opened"));
        };
        history.record_for(package, &text, status, duration);
        history.flush().map_err(|error| unwritable(&error))
    }

    async fn process_signal(&self, object: Json, signal: String) -> Result<Json, HostError> {
        let id = object_id(&object)?;
        let action = Action::new("process", "signal", id).with("signal", Value::string(&signal));
        let started = std::time::Instant::now();
        let outcome = self
            .registry
            .act(&action)
            .await
            .map_err(|error| host_error(&error))?;
        let status = match outcome.status() {
            ono_value::ActionStatus::Success => "success",
            ono_value::ActionStatus::Skipped => "skipped",
            ono_value::ActionStatus::Failed => "failed",
        };
        Ok(json!({
            "target": object,
            "operation": "ono.signal.send",
            "status": status,
            "changed": outcome.changed(),
            "message": outcome.message(),
            "error": outcome.error().map(|error| json!({"code": error.code().code(), "message": error.message()})),
            "duration_ms": started.elapsed().as_millis(),
        }))
    }

    async fn process_exec(
        &self,
        package: &str,
        program: String,
        arguments: Vec<String>,
        environment: Vec<(String, String)>,
    ) -> Result<LiveStream, HostError> {
        // The program runs under the confinement a native plugin runs under (v0.4.1 §16.1),
        // in a directory of its own, with the environment the package gave it and nothing
        // inherited (spec §31.20). Its output is lines; a byte stream is later work.
        //
        // That directory is also its `HOME`, so it is the package's private one under the state
        // root, as the instance's is — never a shared place someone else could have prepared
        // (issue #317, ADR-1410).
        let Some(private_dir) = self.private_dir.as_deref() else {
            return Err(HostError {
                code: ono_core::ErrorCode::ProviderUnavailable,
                message: "no private directory for the program: the session has no state \
                          directory (`XDG_STATE_HOME` or `HOME`)"
                    .to_owned(),
            });
        };
        let working_directory =
            ono_kuang_supervisor::working_directory(Some(private_dir), Path::new(&program));
        ono_kuang_supervisor::private_directory(&working_directory).map_err(|error| HostError {
            code: ono_core::ErrorCode::IoPermissionDenied,
            message: format!("the program was not started: {error}"),
        })?;
        let sandbox = ono_kuang_supervisor::native_process(
            256 * 1024 * 1024,
            ono_kuang_protocol::CpuBudget::Interactive,
            working_directory,
        );
        let mut command = tokio::process::Command::new(&program);
        command.args(&arguments).env_clear().envs(environment);
        let platform = ono_kuang_supervisor::NativePlatform::shared();
        let (mut child, _report) =
            ono_kuang_supervisor::spawn(&mut command, &sandbox, &platform, package).map_err(
                |error| HostError {
                    code: ono_core::ErrorCode::IoPermissionDenied,
                    message: error.to_string(),
                },
            )?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        // Recorded until it has been waited for, so a shell ending on a signal ends it too
        // (ADR-0959).
        let recorded = ono_core::children::Recorded::of(child.id());
        tokio::spawn(async move {
            let recorded = recorded;
            let out_tx = tx.clone();
            let out = tokio::spawn(async move {
                if let Some(stdout) = stdout {
                    let mut reader = tokio::io::BufReader::new(stdout);
                    while let Some(line) = next_bounded_line(&mut reader).await {
                        if out_tx
                            .send(Ok(json!({"stream": "stdout", "line": line})))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
            let err_tx = tx.clone();
            let err = tokio::spawn(async move {
                if let Some(stderr) = stderr {
                    let mut reader = tokio::io::BufReader::new(stderr);
                    while let Some(line) = next_bounded_line(&mut reader).await {
                        if err_tx
                            .send(Ok(json!({"stream": "stderr", "line": line})))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
            let _ = out.await;
            let _ = err.await;
            let exited = child.wait().await.ok().and_then(|status| status.code());
            // Cleared in the step right after the child is collected (review Z4).
            drop(recorded);
            let _ = tx.send(Ok(json!({"exited": exited}))).await;
        });
        Ok(rx)
    }

    async fn network_connect(
        &self,
        host: String,
        address: std::net::SocketAddr,
        protocol: String,
    ) -> Result<ono_kuang_supervisor::Connection, HostError> {
        if protocol != "tcp" {
            return Err(HostError::unavailable(&format!(
                "`{protocol}` connections: `tcp` is the brokered transport this build carries"
            )));
        }
        // To the address the broker decided, never to the name again (ADR-1485 §3).
        let stream = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            tokio::net::TcpStream::connect(address),
        )
        .await
        .map_err(|_| HostError {
            code: ono_core::ErrorCode::ProviderUnavailable,
            message: format!("`{host}` ({address}) did not answer within 10 s"),
        })?
        .map_err(|error| HostError {
            code: ono_core::ErrorCode::ProviderUnavailable,
            message: format!("`{host}` ({address}) could not be reached: {error}"),
        })?;
        Ok(brokered(stream))
    }

    async fn network_listen(
        &self,
        port: u16,
        protocol: String,
    ) -> Result<tokio::sync::mpsc::Receiver<(String, ono_kuang_supervisor::Connection)>, HostError>
    {
        if protocol != "tcp" {
            return Err(HostError::unavailable(&format!(
                "`{protocol}` listeners: `tcp` is the brokered transport this build carries"
            )));
        }
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|error| HostError {
                code: ono_core::ErrorCode::ProviderUnavailable,
                message: format!("port {port} could not be bound: {error}"),
            })?;
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tokio::spawn(async move {
            loop {
                let (stream, peer) = match listener.accept().await {
                    Ok(accepted) => accepted,
                    Err(_) => break,
                };
                let connection = brokered(stream);
                if tx.send((peer.to_string(), connection)).await.is_err() {
                    break;
                }
            }
        });
        Ok(rx)
    }

    async fn secret_request(
        &self,
        _package: &str,
        _name: &str,
        _purpose: &str,
    ) -> Result<(), HostError> {
        // There is nowhere for an operator to put a secret, and the one host call that would
        // consume a handle, `network.request`, is not served (ADR-0573): a handle would name
        // nothing usable. The environment is never a store (§31.20). The refusal says all of it
        // rather than issuing a handle (ADR-1016).
        Err(HostError {
            code: ono_core::ErrorCode::ProviderUnavailable,
            message: "this shell keeps no secret store: the operator has nowhere to put a \
                      secret, the environment is not one, and no host call this build serves \
                      would consume a handle, so none is issued (ADR-1016)"
                .to_owned(),
        })
    }
}

/// A socket the host holds, as the package sees it: chunks in, bytes out, nothing else.
fn brokered(stream: tokio::net::TcpStream) -> ono_kuang_supervisor::Connection {
    let (mut reader, mut writer) = stream.into_split();
    let (in_tx, incoming) = tokio::sync::mpsc::channel(64);
    let (outgoing, mut out_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            match reader.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let chunk = Value::Bytes(bytes::Bytes::copy_from_slice(&buffer[..count]));
                    if in_tx
                        .send(Ok(json!({"bytes": to_json(&chunk)})))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Some(bytes) = out_rx.recv().await {
            if writer.write_all(&bytes).await.is_err() {
                break;
            }
        }
        let _ = writer.shutdown().await;
    });
    ono_kuang_supervisor::Connection { incoming, outgoing }
}

/// The longest piece of one output line of a `process.exec` program the shell holds (#328,
/// ADR-1436): a longer line is delivered in pieces of this size, so a program that never ends a
/// line cannot fill the shell's memory.
const EXEC_LINE_MAX_BYTES: usize = 64 * 1024;

/// The next line `reader` holds, without its line end, holding at most [`EXEC_LINE_MAX_BYTES`] of
/// it; `None` at the end of the output. Bytes that are not UTF-8 are replaced, so one such byte
/// does not end the stream.
async fn next_bounded_line<R>(reader: &mut R) -> Option<String>
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    use tokio::io::AsyncBufReadExt as _;
    let mut line: Vec<u8> = Vec::new();
    while let Ok(available) = reader.fill_buf().await {
        if available.is_empty() {
            break;
        }
        let room = EXEC_LINE_MAX_BYTES - line.len();
        let window = &available[..available.len().min(room)];
        if let Some(end) = window.iter().position(|byte| *byte == b'\n') {
            line.extend_from_slice(&window[..end]);
            reader.consume(end + 1);
            return Some(decoded(line));
        }
        let taken = window.len();
        line.extend_from_slice(window);
        reader.consume(taken);
        if line.len() >= EXEC_LINE_MAX_BYTES {
            return Some(decoded(line));
        }
    }
    (!line.is_empty()).then(|| decoded(line))
}

/// A line's bytes as text, without a carriage return before its end, and with what is not UTF-8
/// replaced.
fn decoded(mut line: Vec<u8>) -> String {
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8(line)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}
