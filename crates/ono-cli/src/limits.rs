//! The effective runtime limits of v0.4.1 §55.1 and Appendix A, read from the one place they are
//! declared.
//!
//! §12.4 asks for a centralized `Limits` a diagnostic command or a test fixture can print, and
//! §52.2 says why it matters: *"A number such as `max_connections = 32` MUST not be independently
//! typed into five files if one contract can generate the others."*
//!
//! So this module holds no numbers. Every figure comes from [`crate::settings::CATALOGUE`], which
//! is the shell's declaration of what a limit is and what it defaults to, and
//! `docs/contracts/hardening/limits.yaml` is the machine-readable copy the gate compares against it.
//! What lives here are the typed readings the components need — a
//! [`ono_pipeline::MaterializationLimits`] for the pipeline, a
//! [`HistoryLimits`] for the retained results — and the rows `inspect limits` shows.

use ono_pipeline::MaterializationLimits;
use std::sync::Arc;

use ono_value::{ByteSize, Provenance, RecordValue, Schema, SchemaId, Value};

use crate::settings::{CATALOGUE, SettingType, Settings};

/// Every key whose effective value `inspect limits` reports (§54.3).
///
/// The prefix rather than a list: a key added to the catalogue under `limits.` is a limit, and a
/// diagnostic that had to be told about it separately would be the second copy §52.2 forbids.
pub const PREFIX: &str = "limits.";

/// The number a `limits.*` key carries, in its base unit, or its declared default.
///
/// A key the catalogue does not declare cannot be read: the catalogue is the declaration, so a
/// missing key is a programming error rather than a configuration one, and answering zero for it
/// would turn a typo into "no values permitted" (§22.2).
#[must_use]
pub fn magnitude(settings: &Settings, key: &str) -> u64 {
    let declared = CATALOGUE
        .iter()
        .find(|setting| setting.key == key)
        .map(|setting| setting.default_value());
    let effective = settings
        .effective(key)
        .map(|resolved| resolved.value.clone())
        .or(declared);
    match effective {
        Some(Value::Int(number)) => u64::try_from(number).unwrap_or(0),
        Some(Value::ByteSize(size)) => u64::try_from(size.bytes()).unwrap_or(u64::MAX),
        _ => 0,
    }
}

/// What one materializing stage may collect (§22.2).
#[must_use]
pub fn materialization(settings: &Settings) -> MaterializationLimits {
    MaterializationLimits::new(
        magnitude(settings, "limits.materialize_items"),
        magnitude(settings, "limits.materialize_bytes"),
    )
}

/// The two completion budgets of v0.4.1 §36.2, in the order the specification states them.
///
/// > Interactive completion MUST have a hard wall-clock work budget. … At the soft budget,
/// > completion MAY return a partial set marked incomplete. At the hard budget it MUST stop
/// > additional discovery work and return what it has.
///
/// Read from the catalogue rather than declared beside it: ADR-0456 recorded that
/// `limits.completion_soft_ms` and `limits.completion_hard_ms` were declared, range-checked and
/// read by nobody while `complete.rs` carried a 40 ms constant of its own, and that `enforced_by:
/// ono-cli` overstated the truth by one increment. This is that increment (ADR-0498).
#[must_use]
pub fn completion(settings: &Settings) -> (std::time::Duration, std::time::Duration) {
    let soft = magnitude(settings, "limits.completion_soft_ms");
    let hard = magnitude(settings, "limits.completion_hard_ms").max(soft);
    (
        std::time::Duration::from_millis(soft),
        std::time::Duration::from_millis(hard),
    )
}

/// What every capture inside one shell command may retain together (§23.4).
#[must_use]
pub fn command_capture_bytes(settings: &Settings) -> u64 {
    magnitude(settings, "limits.command_capture_bytes")
}

/// What the retained result history of §24.1 may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryLimits {
    /// How many results `@-1` … `@-N` can reach.
    pub results: usize,
    /// How many values of one result are retained.
    pub items_per_result: usize,
    /// How many bytes of one result are retained.
    pub bytes_per_result: u64,
    /// How many bytes the whole history may hold before oldest-first eviction.
    pub bytes_total: u64,
    /// How old a result may grow before it expires (v0.7 §31.1).
    pub max_age: std::time::Duration,
}

impl HistoryLimits {
    /// The limits in force for `settings`.
    #[must_use]
    pub fn of(settings: &Settings) -> Self {
        Self {
            results: usize::try_from(magnitude(settings, "limits.history_results"))
                .unwrap_or(usize::MAX),
            items_per_result: usize::try_from(magnitude(
                settings,
                "limits.history_items_per_result",
            ))
            .unwrap_or(usize::MAX),
            bytes_per_result: magnitude(settings, "limits.history_bytes_per_result"),
            bytes_total: magnitude(settings, "limits.history_bytes_total"),
            max_age: std::time::Duration::from_millis(magnitude(
                settings,
                "limits.history_result_age_ms",
            )),
        }
    }
}

/// Appendix A's defaults, for a context that has no settings to read.
impl Default for HistoryLimits {
    fn default() -> Self {
        Self::of(&Settings::new())
    }
}

/// The effective non-secret limits, as objects (§54.3).
///
/// One row per declared `limits.*` key, carrying what the shell will actually enforce rather than
/// a second table of the same numbers: the key, the effective value and its byte magnitude, the
/// declared type, the configuration layer that set it, the permitted range and the one-line
/// description. Every one of them comes from [`CATALOGUE`], which `spec-check` compares against
/// `docs/contracts/hardening/limits.yaml` in both directions, so a user reading this and a test reading
/// the registry are reading one thing.
///
/// The registry's `unit` and `enforced_by` are deliberately **not** here:
/// [`SettingSpec`](crate::settings::SettingSpec) has neither field. `unit` is a rendering hint the
/// declared type already implies for a byte size, and `enforced_by` names a crate, which is a fact
/// about the product rather than about this session's configuration. §54.3 asks what the shell
/// will enforce; who enforces it is `docs/contracts/hardening/limits.yaml` and, for a boundary,
/// `security_boundaries.yaml` (ADR-0547).
#[must_use]
pub fn rows(settings: &Settings) -> Vec<Value> {
    // `ono.limit/1` is a built-in schema (ADR-0930), so a row is a record of it, as the contract
    // declares `inspect limits` to stream (issue #149). A build whose schema did not load still
    // answers, with untagged rows, rather than with nothing.
    let schema = ono_value::builtin_schemas().get(&SchemaId::new("ono.limit", 1));
    crate::settings::carried()
        .filter(|setting| setting.key.starts_with(PREFIX))
        .map(|setting| {
            let effective = settings.effective(setting.key);
            let fields = [
                ("key", Value::string(setting.key)),
                (
                    "value",
                    effective.map_or_else(|| setting.default_value(), |r| r.value.clone()),
                ),
                (
                    "bytes",
                    match setting.ty {
                        SettingType::ByteSize => {
                            Value::Int(i128::from(magnitude(settings, setting.key)))
                        }
                        _ => Value::Null,
                    },
                ),
                ("type", Value::string(setting.ty.name())),
                (
                    "layer",
                    Value::string(effective.map_or("default", |r| r.layer.name())),
                ),
                (
                    "min",
                    setting
                        .range
                        .map_or(Value::Null, |range| numeric(setting.ty, range.min)),
                ),
                (
                    "max",
                    setting
                        .range
                        .map_or(Value::Null, |range| numeric(setting.ty, range.max)),
                ),
                ("description", Value::string(setting.description)),
            ];
            schema
                .as_ref()
                .and_then(|schema| limit_record(schema, &fields))
                .unwrap_or_else(|| {
                    let mut row = ono_value::MapValue::new();
                    for (name, value) in fields {
                        row.insert(name.into(), value);
                    }
                    Value::Map(std::sync::Arc::new(row))
                })
        })
        .collect()
}

/// One `ono.limit/1` record, or `None` if a field does not fit the schema.
fn limit_record(schema: &Arc<Schema>, fields: &[(&str, Value)]) -> Option<Value> {
    let provenance = Provenance::local("ono.config", schema.id().clone());
    let mut builder = RecordValue::builder(Arc::clone(schema), provenance);
    for (name, value) in fields {
        builder = builder.set(name, value.clone()).ok()?;
    }
    Some(builder.build().into_value())
}

/// A bound in the unit its setting is declared in, so a byte ceiling reads as a byte size.
fn numeric(ty: SettingType, magnitude: i128) -> Value {
    match ty {
        SettingType::ByteSize => {
            Value::ByteSize(ByteSize::from_bytes(u128::try_from(magnitude).unwrap_or(0)))
        }
        _ => Value::Int(magnitude),
    }
}
