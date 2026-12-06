//! The shell's configuration: a declared, typed catalogue of settings and the layered values
//! ADR-0010 fixes, each carrying the provenance spec §30 asks for.
//!
//! Configuration is a record of declared settings, not a bag of strings. Every key has a type
//! and a built-in default; every layer that sets it — the system file, the user file, an `ONO_*`
//! variable, a `set config` in the running shell — pushes a typed value on top of the earlier
//! ones, and `get config` reports the effective value with the layer, file and line that set it.
//! A key nothing declares is `type.unknown_field`; a value of the wrong type is `type.mismatch`
//! and leaves the earlier layer's value in force (ADR-0094).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use ono_core::ErrorCode;
use ono_value::{ByteSize, Duration, ErrorValue, Provenance, RecordValue, SchemaId, Value};

/// Which of ADR-0010's five layers a value came from, in override order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// The built-in default.
    Default,
    /// `/etc/ono/config.ono`.
    System,
    /// The user's `config.ono`, or the one file `ONO_CONFIG` / `--config` names.
    User,
    /// An `ONO_*` environment variable.
    Environment,
    /// `set config` in the running shell, or an option of the invocation.
    Invocation,
}

impl Layer {
    /// The name `config-setting.v1` uses.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Layer::Default => "default",
            Layer::System => "system",
            Layer::User => "user",
            Layer::Environment => "environment",
            Layer::Invocation => "invocation",
        }
    }
}

/// The type a setting is declared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingType {
    /// A whole number.
    Int,
    /// `true` or `false`.
    Bool,
    /// Text.
    String,
    /// A byte size such as `64MiB`.
    ByteSize,
    /// A span of time such as `24h`, `5m` or `100ms`.
    ///
    /// v0.5 §33 spells its retention, checkpoint and flush settings as durations, and a
    /// duration written as an integer of milliseconds would put the unit in the key name
    /// instead of the type. The value model already carries `Duration`, so the catalogue
    /// carries it too.
    Duration,
}

impl SettingType {
    /// The name `config-setting.v1` reports in `type`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            SettingType::Int => "int",
            SettingType::Bool => "bool",
            SettingType::String => "string",
            SettingType::ByteSize => "bytesize",
            SettingType::Duration => "duration",
        }
    }

    /// Whether a value already has this type.
    fn accepts(self, value: &Value) -> bool {
        matches!(
            (self, value),
            (SettingType::Int, Value::Int(_))
                | (SettingType::Bool, Value::Bool(_))
                | (SettingType::String, Value::String(_))
                | (SettingType::ByteSize, Value::ByteSize(_) | Value::Int(_))
                | (SettingType::Duration, Value::Duration(_))
        )
    }

    /// Reads a bare word as this type, the way a typed parameter reads one (ADR-0070).
    fn read_word(self, word: &str) -> Option<Value> {
        let word = word.trim();
        match self {
            SettingType::Int => word.parse().ok().map(Value::Int),
            SettingType::Bool => match word {
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                _ => None,
            },
            SettingType::String => Some(Value::string(word)),
            SettingType::ByteSize => ByteSize::parse(word)
                .ok()
                .map(Value::ByteSize)
                .or_else(|| word.parse().ok().map(Value::Int)),
            SettingType::Duration => Duration::parse(word).ok().map(Value::Duration),
        }
    }
}

/// The built-in default of a setting, spelled so the catalogue can be a constant.
#[derive(Debug, Clone, Copy)]
enum DefaultValue {
    Int(i128),
    Bool(bool),
    Str(&'static str),
    Bytes(u128),
    Nanos(i128),
}

impl DefaultValue {
    fn value(self) -> Value {
        match self {
            DefaultValue::Int(number) => Value::Int(number),
            DefaultValue::Bool(flag) => Value::Bool(flag),
            DefaultValue::Str(text) => Value::string(text),
            DefaultValue::Bytes(bytes) => Value::ByteSize(ByteSize::from_bytes(bytes)),
            DefaultValue::Nanos(nanoseconds) => {
                Value::Duration(Duration::from_nanoseconds(nanoseconds))
            }
        }
    }
}

/// The inclusive range a numeric setting's value must lie in (v0.4.1 §55.2).
///
/// Both bounds are in the setting's base units — bytes for a `ByteSize`, milliseconds for a
/// duration — as Appendix A requires: "Limits MUST be expressed internally in integer base units
/// and rendered in human-readable units separately."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The smallest permitted value.
    pub min: i128,
    /// The largest permitted value.
    pub max: i128,
}

impl Range {
    /// Whether `magnitude` lies inside the range.
    #[must_use]
    pub const fn admits(self, magnitude: i128) -> bool {
        magnitude >= self.min && magnitude <= self.max
    }
}

/// One declared setting.
#[derive(Debug, Clone, Copy)]
pub struct SettingSpec {
    /// The dotted key, e.g. `render.table.max_rows`.
    pub key: &'static str,
    /// The declared type; an assignment of another type is refused.
    pub ty: SettingType,
    /// One line for `help` and completion.
    pub description: &'static str,
    default: DefaultValue,
    /// The permitted range for a numeric setting, where one is declared (v0.4.1 §55.2).
    ///
    /// `None` means the setting is not range-checked, which is the state every key predating
    /// v0.4.1 §55 is in. A `limits.*` key always declares one: §55.2 makes the check mandatory
    /// there, and its binding sentence is that a security-sensitive limit must not silently
    /// become unlimited because a value failed to parse.
    pub range: Option<Range>,
}

impl SettingSpec {
    /// The built-in default.
    #[must_use]
    pub fn default_value(&self) -> Value {
        self.default.value()
    }

    /// The `ONO_*` variable that sets this key (ADR-0010): mechanical, so nothing needs a table.
    #[must_use]
    pub fn environment_variable(&self) -> String {
        format!("ONO_{}", self.key.to_ascii_uppercase().replace('.', "_"))
    }
}

/// Every setting this build declares (spec §30, ADR-0094).
///
/// A key is declared here or it does not exist: `set config` refuses anything else. Which ones a
/// component actually reads is stated per entry, so the catalogue never promises an effect
/// nothing has.
pub const CATALOGUE: &[SettingSpec] = &[
    SettingSpec {
        key: "prompt.path",
        ty: SettingType::String,
        description: "How the prompt shows the working directory (v0.2 §30, ADR-1200): `smart` shortens the leading components of a long path, `full` shows it whole, `name` shows its last component; home is `~` in each, and any other word reads as `smart`. Width pressure shortens it further (v0.7 §10.3).",
        default: DefaultValue::Str("smart"),
        range: None,
    },
    SettingSpec {
        key: "prompt.vcs",
        ty: SettingType::Bool,
        description: "Whether the prompt carries the source-control segment of spec §4.2 — `git:<branch>`, read from the checkout's own files (ADR-0250).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "theme.name",
        ty: SettingType::String,
        description: "Which theme paints the semantic tokens of spec §44: a theme this build ships (`ono`, `neon`), or the name of a `themes/<name>.toml` beside the configuration (spec §30, ADR-0332).",
        default: DefaultValue::Str("ono"),
        range: None,
    },
    SettingSpec {
        key: "render.table.max_rows",
        ty: SettingType::Int,
        description: "How many rows a table shows at a terminal before a `showing N of M values` note says the rest were left out of the display only (spec §13.3, ADR-1159); a pipe or a file gets every row; 0 shows every row.",
        default: DefaultValue::Int(1000),
        range: None,
    },
    // --- presentation, v0.7 §28.2, ADR-1129 (ADR-1142) -------------------------------------
    // The `--plain`, `--no-color` and `--color` flags are invocation-layer spellings of the first
    // two, and `NO_COLOR` is an environment-layer `render.color = never`. Every one is read by
    // `crate::terminal`, which derives the TTY presentation profile from them (ADR-1141).
    SettingSpec {
        key: "render.tty",
        ty: SettingType::String,
        description: "How rich terminal output is (v0.7 §4.6, §28.2): `auto` is rich where the terminal can and plain where it cannot, `rich` is rich wherever the terminal can be driven (`--rich`; a dumb terminal still wins), `plain` is conservative formatting with no colour and no output repainted in place, the line editor kept (`--plain`; ADR-1165).",
        default: DefaultValue::Str("auto"),
        range: None,
    },
    SettingSpec {
        key: "render.color",
        ty: SettingType::String,
        description: "Whether human output is coloured (v0.7 §4.6, §28.2): `auto` where a person reads a capable terminal, `always` even into a pipe but never at a dumb terminal (`--color=always`), `never` (`--no-color`, `--color=never`, or `NO_COLOR` in the environment).",
        default: DefaultValue::Str("auto"),
        range: None,
    },
    SettingSpec {
        key: "render.unicode",
        ty: SettingType::String,
        description: "Whether box drawing and symbols are drawn (v0.7 §28.2): `auto` when the locale promises UTF-8 and the terminal is not dumb (ADR-0166), `on`, or `off` for ASCII spellings.",
        default: DefaultValue::Str("auto"),
        range: None,
    },
    SettingSpec {
        key: "render.density",
        ty: SettingType::String,
        description: "How much a rich terminal puts on one screen (v0.7 §9.4, §28.2; ADR-1175): `normal`, or `compact`, which shows a rich table's compact field set — identity, safety state and the best-ranked fields, four at most — at any width. Plain output, pipes and files are not affected.",
        default: DefaultValue::Str("normal"),
        range: None,
    },
    SettingSpec {
        key: "render.progress",
        ty: SettingType::String,
        description: "Whether an operation that counts its steps — `apply` preparing protection, applying and verifying — shows how far it is while it runs, on standard error and only where that is a terminal (v0.7 §18.3, §28.2; ADR-1186): `auto` draws a transient line redrawn in place at a terminal that can be driven and none elsewhere, `on` also writes it as plain lines at a plain or dumb terminal, `off` never. The line is a count and a time, never a percentage, and it is gone before the result is shown.",
        default: DefaultValue::Str("auto"),
        range: None,
    },
    // The Deck's settings belong to its tier (ADR-1453): a core build has no Deck to set.
    #[cfg(feature = "deck")]
    SettingSpec {
        key: "deck.fallback",
        ty: SettingType::String,
        description: "What `ono deck` does where the Deck cannot start — standard output redirected, `TERM` dumb, `render.tty` plain, a terminal smaller than 60×16, or a Deck already running (v0.8 §5.2; ADR-1454): `shell` continues as the normal interactive shell after one diagnostic line, `exit` ends with status 2. Standard input that is not a terminal always ends with status 2.",
        default: DefaultValue::Str("shell"),
        range: None,
    },
    #[cfg(feature = "deck")]
    SettingSpec {
        key: "deck.auxiliary",
        ty: SettingType::String,
        description: "The side view the Deck opens with on a terminal wide enough for one (v0.8 §8; ADR-1454): `context`, `history`, `help`, `jobs`, `provenance` or `none`. F2 or Alt-V switches it while the Deck runs; nothing about the layout is saved.",
        default: DefaultValue::Str("context"),
        range: None,
    },
    #[cfg(feature = "deck")]
    SettingSpec {
        key: "deck.live.max_fps",
        ty: SettingType::Int,
        description: "How many frames a second a live view in the Deck is painted at most (v0.9 §12.3, §32.3; ADR-1475): lower it for a slow or remote terminal. A presentation ceiling, never a sampling rate: the source and the pipeline go on at their own pace, and a view that is not focused is painted at half this rate. From 1 to the safe ceiling of 60.",
        default: DefaultValue::Int(30),
        range: Some(Range { min: 1, max: 60 }),
    },
    #[cfg(feature = "deck")]
    SettingSpec {
        key: "deck.live.max_records",
        ty: SettingType::Int,
        description: "How many records a live append view in the Deck keeps for scrolling back (v0.9 §8.6, §22.2, §32.4; ADR-1473). Older records are let go and the view says so; that is the view's own truncation, never a gap in the source. Changes no provider, recorder or result history. From 10 to the hard ceiling of 100000.",
        default: DefaultValue::Int(10_000),
        range: Some(Range {
            min: 10,
            max: 100_000,
        }),
    },
    #[cfg(feature = "deck")]
    SettingSpec {
        key: "deck.live.max_bytes",
        ty: SettingType::ByteSize,
        description: "How many bytes, estimated, a live append view in the Deck keeps for scrolling back (v0.9 §8.6, §22.2, §32.4; ADR-1473); with `deck.live.max_records`, the first reached wins. From 64 KiB to the hard ceiling of 256 MiB.",
        default: DefaultValue::Bytes(16_777_216),
        range: Some(Range {
            min: 65_536,
            max: 268_435_456,
        }),
    },
    SettingSpec {
        key: "render.reduced_motion",
        ty: SettingType::Bool,
        description: "Whether the shell avoids motion it does not need (v0.7 §29.3; ADR-1186): progress is then written once per step as plain lines rather than redrawn in place with a running clock. The rich renderer animates nothing either way; `spatial.reduced_motion` is the setting in effect for the spatial views.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "completion.guidance",
        ty: SettingType::Bool,
        description: "Whether the second Tab draws the Guidance Surface — a bounded region of typed candidates and the registry facts about the command being written — at a terminal that can be driven, or v0.6's plain listing; the candidates are the same either way (v0.7 §13, §28.2; ADR-1202).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "render.result_footer",
        ty: SettingType::Bool,
        description: "Whether the interactive shell ends a retained result of records with one dim line naming it — `2 Process values  result 17 (@-1)` — at a terminal only; a pipe, a file and a script never get it (v0.7 §38.1, ADR-1196).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "safety.confirm.remote_destructive",
        ty: SettingType::Bool,
        description: "Whether a destructive command inside a link frame asks first (spec §17.4, §30). Recorded; confirmation is not interactive yet.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "safety.confirm.bulk_threshold",
        ty: SettingType::Int,
        description: "How many targets a mutation may touch before it asks first (spec §17.4, §30). Recorded; confirmation is not interactive yet.",
        default: DefaultValue::Int(100),
        range: None,
    },
    // --- the spatial interface, spec v0.4 §47 ------------------------------------------------
    // §47 calls these eleven required and spells out each default. "Disabling `spatial.enabled`
    // MUST leave the typed shell and ordinary commands functional."
    SettingSpec {
        key: "spatial.enabled",
        ty: SettingType::Bool,
        description: "Whether the spatial interface is active (spec v0.4 §47). Disabling it leaves the typed shell and every ordinary command working.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "spatial.startup_horizon",
        ty: SettingType::Bool,
        description: "Whether an interactive session opens with the compact spatial horizon (spec v0.4 §5, §53).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "spatial.follow_cwd",
        ty: SettingType::String,
        description: "How `cd` and the current place stay related (spec v0.4 §30.3). `storage-only`: a directory change moves the storage place and nothing else.",
        default: DefaultValue::Str("storage-only"),
        range: None,
    },
    SettingSpec {
        key: "spatial.map.mode",
        ty: SettingType::String,
        description: "How `map` renders: `auto`, `text` or `fullscreen` (spec v0.4 §23, §47).",
        default: DefaultValue::Str("auto"),
        range: None,
    },
    SettingSpec {
        key: "spatial.map.live",
        ty: SettingType::Bool,
        description: "Whether a map subscribes to change by default (spec v0.4 §25.1). Motion always means real change, never decoration.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    // §23.3's last line: "Key bindings MUST be configurable. Semantic actions are normative;
    // exact single-key choices MAY be remapped." §47 lists no key for it, so this is the one the
    // shell declares — a list of `<action>=<key…>` overrides on top of §23.3's own table.
    SettingSpec {
        key: "spatial.map.keys",
        ty: SettingType::String,
        description: "Key bindings for the full-screen map, as `<action>=<key>` entries separated by commas — `close=q, enter=Enter` (spec v0.4 §23.3). Empty leaves §23.3's table in force.",
        default: DefaultValue::Str(""),
        range: None,
    },
    SettingSpec {
        key: "spatial.map.node_budget",
        ty: SettingType::Int,
        description: "How many nodes a map may draw before it clusters, and above which it refuses with `spatial.map_too_large` (spec v0.4 §8.2, §34.2).",
        default: DefaultValue::Int(100),
        range: None,
    },
    SettingSpec {
        key: "spatial.look.change_window",
        ty: SettingType::String,
        description: "How far back `look`'s change section and the change landmarks reach (spec v0.4 §24.3, §26).",
        default: DefaultValue::Str("5m"),
        range: None,
    },
    SettingSpec {
        key: "spatial.tombstone.lifetime",
        ty: SettingType::String,
        description: "How long a place that went away stays reachable as a tombstone (spec v0.4 §10.3). \"Short-lived\" is the contract: long enough that `back` onto a process that has just exited arrives, short enough that no place returns from the dead mid-investigation.",
        default: DefaultValue::Str("1m"),
        range: None,
    },
    SettingSpec {
        key: "spatial.live.interval",
        ty: SettingType::String,
        description: "How often a live view re-reads a source that does not announce its own changes (spec v0.4 §25.1, §25.3). Polling is explicit, never invisible.",
        default: DefaultValue::Str("500ms"),
        range: None,
    },
    SettingSpec {
        key: "spatial.landmarks.enabled",
        ty: SettingType::Bool,
        description: "Whether the landmark engine runs at all (spec v0.4 §26).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "spatial.reduced_motion",
        ty: SettingType::Bool,
        description: "Suppresses transition animation in live views while live updates continue (spec v0.4 §39.4). The views of this build draw no transition — a frame changes only when the system did (§25.2) — so there is nothing for it to switch off yet.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "spatial.remote_search",
        ty: SettingType::String,
        description: "Whether discovery reaches across links (spec v0.4 §9.3, §35.4). `explicit`: never until asked, and `jump` opens no connection because a name resembles a known place.",
        default: DefaultValue::Str("explicit"),
        range: None,
    },
    SettingSpec {
        key: "spatial.trail.persist",
        ty: SettingType::Bool,
        description: "Whether the navigation trail survives a restart (spec v0.4 §46.1). Off by default for privacy and stale identity; pins persist regardless.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    // §26.3: "Thresholds MUST be inspectable and configurable." `docs/contracts/spatial/landmarks.yaml`
    // names the setting behind each threshold; these are those settings, and `spec-check` holds
    // the two defaults together (ADR-0128).
    SettingSpec {
        key: "spatial.landmarks.high_cpu",
        ty: SettingType::Int,
        description: "The CPU percentage at or above which an object is a `high_cpu` landmark (spec v0.4 §26.3).",
        default: DefaultValue::Int(80),
        range: None,
    },
    SettingSpec {
        key: "spatial.landmarks.high_memory",
        ty: SettingType::Int,
        description: "The share of the host's memory, in percent, that makes a `high_memory` landmark (spec v0.4 §26.3); a cgroup's memory limit is not read.",
        default: DefaultValue::Int(25),
        range: None,
    },
    SettingSpec {
        key: "spatial.landmarks.restart_loop",
        ty: SettingType::Int,
        description: "Restarts within the change window that make a `restarting` landmark rather than a `recently_changed` one (spec v0.4 §26.3).",
        default: DefaultValue::Int(3),
        range: None,
    },
    SettingSpec {
        key: "spatial.landmarks.connection_spike",
        ty: SettingType::Int,
        description: "New connections within the change window that make a `connection_spike` landmark (spec v0.4 §26.3).",
        default: DefaultValue::Int(100),
        range: None,
    },
    SettingSpec {
        key: "spatial.landmarks.storage_pressure",
        ty: SettingType::Int,
        description: "The used share of a filesystem, in percent, that makes a `storage_pressure` landmark (spec v0.4 §26.3).",
        default: DefaultValue::Int(90),
        range: None,
    },
    // --- the hardening limits of v0.4.1 §55.1 and Appendix A (ADR-0456) ----------------------
    // Every one of these is declared with a range, because §55.2 makes the check mandatory here
    // and its binding sentence is that a security-sensitive agent limit must never silently
    // become unlimited because a value failed to parse. `docs/contracts/hardening/limits.yaml` holds
    // the same thirteen rows, and `resource_limits.rs` compares the two in both directions.
    SettingSpec {
        key: "history.exclude_sensitive_results",
        ty: SettingType::Bool,
        description: "Whether a result holding a secret the history policy names is left out of result retention, so `@-N` answers `result.not_retained` for it, rather than kept with the secret redacted (v0.7 §17.4, ADR-1193).",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "history.strict_durability",
        ty: SettingType::Bool,
        description: "Whether a command history that cannot be opened or written ends the interactive shell with status 74 instead of a warning (v0.7 §45.6, ADR-1195).",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "limits.materialize_items",
        ty: SettingType::Int,
        description: "How many values one global operation may hold at once (v0.4.1 §22.2, Appendix A). Zero permits none; it is not unlimited.",
        default: DefaultValue::Int(100_000),
        range: Some(Range {
            min: 0,
            max: 1000000000,
        }),
    },
    SettingSpec {
        key: "limits.materialize_bytes",
        ty: SettingType::ByteSize,
        description: "How many bytes one global operation may hold at once, counted with the estimator of v0.4.1 §21.2 (§22.2, Appendix A). Both ceilings apply; the first reached wins.",
        default: DefaultValue::Bytes(134_217_728),
        range: Some(Range {
            min: 0,
            max: 1099511627776,
        }),
    },
    SettingSpec {
        key: "limits.command_capture_bytes",
        ty: SettingType::ByteSize,
        description: "How many bytes every capture inside one shell command may retain together (v0.4.1 §23.4, Appendix A) — a ceiling across nested captures, not an allowance each may spend in full.",
        default: DefaultValue::Bytes(268_435_456),
        range: Some(Range {
            min: 0,
            max: 1099511627776,
        }),
    },
    SettingSpec {
        key: "limits.history_results",
        ty: SettingType::Int,
        description: "How many recent pipeline results `@-1` … `@-N` can reach (v0.4.1 §24.1, Appendix A). Supersedes the count of spec §20.2.",
        default: DefaultValue::Int(16),
        range: Some(Range { min: 0, max: 4096 }),
    },
    SettingSpec {
        key: "limits.history_items_per_result",
        ty: SettingType::Int,
        description: "How many values of one result are retained for reuse (v0.4.1 §24.1, Appendix A). Retention only: the emitted output is never truncated to fit.",
        default: DefaultValue::Int(10_000),
        range: Some(Range {
            min: 0,
            max: 100000000,
        }),
    },
    SettingSpec {
        key: "limits.history_bytes_per_result",
        ty: SettingType::ByteSize,
        description: "How many bytes of one result are retained (v0.4.1 §24.1, Appendix A). A single value larger than this is not retained, and still flows through the pipeline.",
        default: DefaultValue::Bytes(16_777_216),
        range: Some(Range {
            min: 0,
            max: 68719476736,
        }),
    },
    SettingSpec {
        key: "limits.history_bytes_total",
        ty: SettingType::ByteSize,
        description: "How many bytes the whole result history may hold before oldest-first eviction (v0.4.1 §24.1, §24.2, Appendix A). `history.result_cache`, the name spec §30's example used, is read as a retired name for this key (ADR-0933).",
        default: DefaultValue::Bytes(67_108_864),
        range: Some(Range {
            min: 0,
            max: 274877906944,
        }),
    },
    SettingSpec {
        key: "limits.history_result_age_ms",
        ty: SettingType::Int,
        description: "How old a retained result may grow, in milliseconds, before `@-N` answers `result.expired` for it (v0.7 §31.1, ADR-1191). Zero keeps nothing reusable.",
        default: DefaultValue::Int(86_400_000),
        range: Some(Range {
            min: 0,
            max: 2_592_000_000,
        }),
    },
    SettingSpec {
        key: "limits.completion_soft_ms",
        ty: SettingType::Int,
        description: "When completion stops waiting for a provider and answers with what it has, in milliseconds (v0.4.1 §36.2, Appendix A).",
        default: DefaultValue::Int(50),
        range: Some(Range { min: 1, max: 60000 }),
    },
    SettingSpec {
        key: "limits.completion_hard_ms",
        ty: SettingType::Int,
        description: "When completion stops asking further providers, whatever it has found, in milliseconds (v0.4.1 §36.2, Appendix A).",
        default: DefaultValue::Int(150),
        range: Some(Range { min: 1, max: 60000 }),
    },
    SettingSpec {
        key: "limits.orientation_objects",
        ty: SettingType::Int,
        description: "How many objects one orientation reads from a provider target before it counts the rest instead (v0.4.1 §34.4, Appendix A).",
        default: DefaultValue::Int(128),
        range: Some(Range {
            min: 1,
            max: 1000000,
        }),
    },
    SettingSpec {
        key: "limits.orientation_ceiling",
        ty: SettingType::Int,
        description: "How many objects one orientation reads from a provider target whose count it cannot keep true, before it stops and says so (v0.4.1 §34.4, Appendix A).",
        default: DefaultValue::Int(16384),
        range: Some(Range {
            min: 1,
            max: 100000000,
        }),
    },
    SettingSpec {
        key: "limits.remote_connections",
        ty: SettingType::Int,
        description: "Concurrent authenticated connections one listening agent accepts (v0.4.1 §12.1, Appendix A). The listening agent enforces it, read from `config.ono` and the environment like every setting (ADR-1042).",
        default: DefaultValue::Int(32),
        range: Some(Range { min: 1, max: 65536 }),
    },
    SettingSpec {
        key: "limits.remote_pending_handshakes",
        ty: SettingType::Int,
        description: "Connections that may be mid-negotiation at once (v0.4.1 §12.2, Appendix A). The listening agent enforces it, read from `config.ono` and the environment like every setting (ADR-1042).",
        default: DefaultValue::Int(16),
        range: Some(Range { min: 1, max: 65536 }),
    },
    SettingSpec {
        key: "limits.remote_connections_per_client",
        ty: SettingType::Int,
        description: "Concurrent connections one authenticated fingerprint may hold (v0.4.1 §12.3, Appendix A). The listening agent enforces it, read from `config.ono` and the environment like every setting (ADR-1042).",
        default: DefaultValue::Int(4),
        range: Some(Range { min: 1, max: 65536 }),
    },
    SettingSpec {
        key: "limits.remote_handshake_timeout_ms",
        ty: SettingType::Int,
        description: "How long TLS and protocol negotiation may take, in milliseconds (v0.4.1 §12.2, Appendix A). The listening agent enforces it, read from `config.ono` and the environment like every setting (ADR-1042).",
        default: DefaultValue::Int(10_000),
        range: Some(Range {
            min: 100,
            max: 600000,
        }),
    },
    // --- the temporal settings of v0.5 §33 ----------------------------------------------------
    // Declared here and in `docs/contracts/temporal/temporal.yaml`, which
    // `xtask/src/temporal.rs::check` compares against this catalogue on key, type and default in
    // both directions (§36.4). Ranges are deliberately absent: v0.4.1 §55.2 makes range checking
    // mandatory for the `limits.*` family, whose values are security boundaries, and these are
    // not that family (ADR-0625).
    SettingSpec {
        key: "temporal.recording.enabled",
        ty: SettingType::Bool,
        description: "Whether the recorder persists system history across sessions (v0.5 §10.2, §33). Disabled by default, and §10.2 makes that a contract: a shell that retains history without being asked is surveillance.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "temporal.retention.max_age",
        ty: SettingType::Duration,
        description: "The oldest data the temporal ledger keeps (v0.5 §10.4, §33). Raising it bounds future history and resurrects none.",
        default: DefaultValue::Nanos(86_400_000_000_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.retention.max_size",
        ty: SettingType::ByteSize,
        description: "The size ceiling of the temporal ledger; retention removes the oldest eligible data when either this or the age ceiling is exceeded (v0.5 §10.4, §33).",
        default: DefaultValue::Bytes(536_870_912),
        range: None,
    },
    SettingSpec {
        key: "temporal.checkpoint.interval",
        ty: SettingType::Duration,
        description: "How often the recorder writes a checkpoint for its configured scopes (v0.5 §10.4, §33). A checkpoint bounds reconstruction cost, so this is the trade between store size and how long `at` takes to answer.",
        default: DefaultValue::Nanos(300_000_000_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.flush.interval",
        ty: SettingType::Duration,
        description: "How long an event may sit unflushed (v0.5 §10.4, §33). It bounds what a crash loses, and §44.1 makes that loss a coverage gap rather than a silence.",
        default: DefaultValue::Nanos(2_000_000_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.session.max_events",
        ty: SettingType::Int,
        description: "The bound on the in-memory session ledger that exists even without the recorder (v0.5 §10.7, §33). The ledger is discarded at session end.",
        default: DefaultValue::Int(100_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.timeline.default_window",
        ty: SettingType::Duration,
        description: "How far back a bare `timeline` reaches in present context (v0.5 §11.3, §33). In historical context the window centres on the active instant instead (§11.8).",
        default: DefaultValue::Nanos(1_800_000_000_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.timeline.default_depth",
        ty: SettingType::Int,
        description: "How many causal hops `why` follows before it stops and says there is more (v0.5 §16.7, §33).",
        default: DefaultValue::Int(3),
        range: None,
    },
    SettingSpec {
        key: "temporal.why.max_candidates",
        ty: SettingType::Int,
        description: "How many candidate events one causal query considers before it stops and reports that it stopped (v0.5 §33).",
        default: DefaultValue::Int(1000),
        range: None,
    },
    SettingSpec {
        key: "temporal.remote.clock_uncertainty_warn",
        ty: SettingType::Duration,
        description: "The clock-offset estimate above which a remote event's ordering is rendered as uncertain rather than asserted (v0.5 §24.4, §33).",
        default: DefaultValue::Nanos(100_000_000),
        range: None,
    },
    SettingSpec {
        key: "temporal.record.process_argv",
        ty: SettingType::Bool,
        description: "Whether the recorder persists full process argv (v0.5 §30.4, §33). Off by default because argv carries secrets; turning it on changes what the ledger contains.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "temporal.ui.show_source_tags",
        ty: SettingType::Bool,
        description: "Whether a rendered event carries its source tag (v0.5 §33, §45.2). On by default: the source is how a reader tells an observation from a composition.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    // ---------------------------------------------------------------------------------------
    // v0.6 §53's reference configuration, exactly as §53 prints it. The seventeen keys and their
    // defaults are held to `ono_change_protection::settings::ChangeSettings::defaults()` by
    // `xtask/src/change.rs::check_settings`, because §53's closing line — configuration MUST NOT
    // silently weaken explicit plan requirements — is only checkable if the two agree.
    // ---------------------------------------------------------------------------------------
    SettingSpec {
        key: "change.default_protection",
        ty: SettingType::String,
        description: "The protection mode a plan runs under when it asks for none (v0.6 §17.1, §17.2, §53). `off`, `prefer`, `require` or `maximize`. A plan may ask for more and never for less (§53).",
        default: DefaultValue::Str("prefer"),
        range: None,
    },
    SettingSpec {
        key: "change.default_strategy",
        ty: SettingType::String,
        description: "The execution strategy a plan takes when it states none (v0.6 §28.4, §53). `sequential`, `batch <n>`, `canary <n>` or `parallel <n>`.",
        default: DefaultValue::Str("sequential"),
        range: None,
    },
    SettingSpec {
        key: "change.high_risk_requires_ack",
        ty: SettingType::Bool,
        description: "Whether a HIGH plan needs an explicit acknowledgement before it applies (v0.6 §19.4, §53). §40.3 makes the acknowledgement a flag, so a script never waits for it.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "change.critical_risk_requires_ack",
        ty: SettingType::Bool,
        description: "Whether a CRITICAL plan needs an explicit acknowledgement before it applies (v0.6 §19.4, §53).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "change.allow_opaque_actions",
        ty: SettingType::Bool,
        description: "Whether §6.3's escape may be used on this host at all (v0.6 §6.2, §6.3, §53). Off by default: an arbitrary external command has no declared effects, and Appendix A.7 caps a plan that carries one at partially protected.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "change.bulk.warn_targets",
        ty: SettingType::Int,
        description: "The target count above which a plan's scope is called out (v0.6 §28.3, §53).",
        default: DefaultValue::Int(10),
        range: None,
    },
    SettingSpec {
        key: "change.bulk.high_risk_targets",
        ty: SettingType::Int,
        description: "The target count above which a plan's scope is HIGH risk (v0.6 §28.3, §53), and therefore needs §19.4's acknowledgement.",
        default: DefaultValue::Int(50),
        range: None,
    },
    SettingSpec {
        key: "recovery.retention",
        ty: SettingType::Duration,
        description: "How long a recovery asset is kept after a plan verified (v0.6 §37.1, §53). §37.2 exempts the assets of a failed plan from it entirely.",
        default: DefaultValue::Nanos(86_400_000_000_000),
        range: None,
    },
    SettingSpec {
        key: "recovery.max_auto_snapshot_count",
        ty: SettingType::Int,
        description: "How many automatic recovery assets one plan may propose (v0.6 §38.3, §53).",
        default: DefaultValue::Int(32),
        range: None,
    },
    SettingSpec {
        key: "recovery.min_filesystem_free",
        ty: SettingType::String,
        description: "The free-space floor automatic protection stays above (v0.6 §38.3, §53, Appendix D.3). A share such as `10%` or a quantity such as `2GiB`; below it, protection fails closed rather than worsening exhaustion.",
        default: DefaultValue::Str("10%"),
        range: None,
    },
    SettingSpec {
        key: "providers.pushdown",
        ty: SettingType::Bool,
        description: "Whether a `where` directly after a provider-backed command hands the provider the comparisons it declared it can evaluate natively (ADR-0980). The pipeline decides the whole predicate either way; switching this off makes every provider produce all of its records again.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.prefer_read_only_snapshots",
        ty: SettingType::Bool,
        description: "Whether recovery snapshots are made read-only where the mechanism allows it (v0.6 §14.5, §53). A writable recovery point is not the state that was captured.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.zfs.enabled",
        ty: SettingType::Bool,
        description: "Whether the ZFS recovery provider is registered at all (v0.6 §53). Switching it off is an operator saying do not ask; a provider whose tool is merely absent stays registered and reports why (§12.2).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.zfs.prefer_selective_restore",
        ty: SettingType::Bool,
        description: "Whether recovery prefers reading the wanted objects out of a snapshot over rolling the dataset back (v0.6 §13.5, §53). Appendix C.1 orders the methods least-destructive first, and this is that order applied.",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.zfs.allow_destructive_rollback",
        ty: SettingType::Bool,
        description: "Whether a rollback that destroys newer snapshots, bookmarks or clones may be planned (v0.6 §13.6, §53). Off by default, and §56.1 keeps what it would destroy enumerated whatever this says.",
        default: DefaultValue::Bool(false),
        range: None,
    },
    SettingSpec {
        key: "recovery.btrfs.enabled",
        ty: SettingType::Bool,
        description: "Whether the Btrfs recovery provider is registered at all (v0.6 §53).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.btrfs.prefer_read_only_snapshots",
        ty: SettingType::Bool,
        description: "Whether Btrfs recovery snapshots are created read-only (v0.6 §14.5, §53).",
        default: DefaultValue::Bool(true),
        range: None,
    },
    SettingSpec {
        key: "recovery.btrfs.root_recovery",
        ty: SettingType::String,
        description: "How root recovery is carried out by default (v0.6 §14.6, §53, Appendix D.9). `online-selective`, `offline-replacement` or `next-boot`.",
        default: DefaultValue::Str("next-boot"),
        range: None,
    },
    // An extension after §53's seventeen: §53 does not print it, and Appendix H's profiles need a
    // key to be selected by. Held to `ChangeSettings` through `plans.yaml` like the keys above.
    SettingSpec {
        key: "change.profile",
        ty: SettingType::String,
        description: "The Appendix H profile the change settings are tightened by: `none`, `interactive`, `cautious`, `fleet` or `scripted` (v0.6 Appendix H, ADR-0810). An extension to §53. A profile only tightens: it raises protection, retention, the free-space floor and the risk gate, disables opaque actions, and never loosens a stricter setting or a plan's own requirement (H.5).",
        default: DefaultValue::Str("none"),
        range: None,
    },
];

/// The words a string setting accepts, where it accepts only some (ADR-1142).
///
/// A presentation setting is a choice between named behaviours, and a word nothing reads would
/// be a setting that silently does nothing: it is refused as `type.mismatch` like a value of the
/// wrong type, and the earlier layer stays in force.
#[must_use]
pub fn words(key: &str) -> Option<&'static [&'static str]> {
    Some(match key {
        "render.tty" => ono_render::TtyPreference::WORDS,
        "render.color" => ono_render::ColorPreference::WORDS,
        "render.unicode" => ono_render::UnicodePreference::WORDS,
        "render.density" => ono_render::Density::WORDS,
        "render.progress" => ono_render::ProgressPreference::WORDS,
        #[cfg(feature = "deck")]
        "deck.fallback" => &["shell", "exit"],
        #[cfg(feature = "deck")]
        "deck.auxiliary" => &["context", "history", "help", "jobs", "provenance", "none"],
        _ => return None,
    })
}

/// The declaration of `key`, if there is one.
#[must_use]
pub fn spec(key: &str) -> Option<&'static SettingSpec> {
    CATALOGUE.iter().find(|setting| setting.key == key)
}

/// A key the catalogue no longer declares, and the key that replaced it (issue #175, ADR-0933).
///
/// v0.6.1 §32: a configuration that parsed yesterday does not stop the shell starting, so a
/// retired name is read as its replacement — in a file, at the prompt, in its `ONO_*` variable
/// and in `get config` — and noticed once per session, naming the key to write instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retired {
    /// The name that is no longer declared.
    pub key: &'static str,
    /// The declared key that holds its value now.
    pub replacement: &'static str,
}

/// Every retired setting name.
pub const RETIRED: &[Retired] = &[Retired {
    key: "history.result_cache",
    replacement: "limits.history_bytes_total",
}];

impl Retired {
    /// The `ONO_*` variable the retired name had, by ADR-0010's mechanical mapping.
    #[must_use]
    pub fn environment_variable(&self) -> String {
        format!("ONO_{}", self.key.to_ascii_uppercase().replace('.', "_"))
    }

    /// What the shell says when it meets the retired name.
    #[must_use]
    pub fn notice(&self) -> String {
        format!(
            "`{}` is a retired name for `{}`, which holds its value now; write `{}` instead \
             (ADR-0933)",
            self.key, self.replacement, self.replacement
        )
    }
}

/// The retirement `key` names, if it is a retired name.
#[must_use]
pub fn retired(key: &str) -> Option<&'static Retired> {
    RETIRED.iter().find(|retired| retired.key == key)
}

/// The settings this build carries: the catalogue, without the keys of a tier it was compiled
/// without (#127, ADR-0911). The full build carries every one.
pub fn carried() -> impl Iterator<Item = &'static SettingSpec> {
    CATALOGUE
        .iter()
        .filter(|setting| crate::absent::carries_setting(setting.key))
}

/// One value a layer gave a setting, with where it came from.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The typed value.
    pub value: Value,
    /// The layer that set it.
    pub layer: Layer,
    /// The file, for the system and user layers.
    pub source: Option<PathBuf>,
    /// The line within `source`.
    pub line: Option<u32>,
}

/// Where the configuration being read comes from, while a file is being evaluated.
#[derive(Debug, Clone)]
pub struct Reading {
    /// The layer the file belongs to.
    pub layer: Layer,
    /// The file.
    pub path: PathBuf,
}

/// The layered settings of one session.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Per key, every layer's value in override order; the last is the effective one.
    layers: BTreeMap<&'static str, Vec<Resolved>>,
    /// What went wrong while loading, as values (`get config --problems`).
    problems: Vec<Value>,
    /// The file being evaluated right now, so `set config` in it knows its layer and line.
    reading: Option<Reading>,
    /// The retired names this session has met, so each is noticed once (ADR-0933).
    retired_seen: Vec<&'static str>,
    /// Notices not yet said, oldest first.
    notices: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    /// Every setting at its built-in default.
    #[must_use]
    pub fn new() -> Self {
        let layers = CATALOGUE
            .iter()
            .map(|setting| {
                (
                    setting.key,
                    vec![Resolved {
                        value: setting.default_value(),
                        layer: Layer::Default,
                        source: None,
                        line: None,
                    }],
                )
            })
            .collect();
        Self {
            layers,
            problems: Vec::new(),
            reading: None,
            retired_seen: Vec::new(),
            notices: Vec::new(),
        }
    }

    /// The key `key` stands for: itself, or the replacement of a retired name — which is noticed
    /// the first time this session meets it (ADR-0933).
    pub fn canonical<'k>(&mut self, key: &'k str) -> &'k str {
        let Some(retired) = retired(key) else {
            return key;
        };
        if !self.retired_seen.contains(&retired.key) {
            self.retired_seen.push(retired.key);
            self.notices.push(retired.notice());
        }
        retired.replacement
    }

    /// The notices not yet said, which the caller says now.
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Marks the start of reading a configuration file.
    pub fn begin_file(&mut self, layer: Layer, path: PathBuf) {
        self.reading = Some(Reading { layer, path });
    }

    /// Marks the end of reading a configuration file.
    pub fn end_file(&mut self) {
        self.reading = None;
    }

    /// The file being read right now, if any.
    #[must_use]
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Records a load-time problem, so it stays available after it was printed (ADR-0010).
    pub fn note_problem(&mut self, error: &ErrorValue) {
        self.problems.push(error.clone().into_value());
    }

    /// The load-time problems, as values.
    #[must_use]
    pub fn problems(&self) -> &[Value] {
        &self.problems
    }

    /// The effective value of `key`.
    #[must_use]
    pub fn effective(&self, key: &str) -> Option<&Resolved> {
        self.layers.get(key).and_then(|stack| stack.last())
    }

    /// Every setting's key with its effective value, in catalogue order.
    pub fn effective_values(&self) -> impl Iterator<Item = (&'static str, &Value)> {
        self.layers
            .iter()
            .filter_map(|(key, stack)| stack.last().map(|resolved| (*key, &resolved.value)))
    }

    /// The effective value of an integer setting.
    #[must_use]
    pub fn int(&self, key: &str) -> Option<i128> {
        match self.effective(key).map(|resolved| &resolved.value) {
            Some(Value::Int(number)) => Some(*number),
            _ => None,
        }
    }

    /// The effective value of a boolean setting.
    #[must_use]
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.effective(key).map(|resolved| &resolved.value) {
            Some(Value::Bool(state)) => Some(*state),
            _ => None,
        }
    }

    /// The effective value of a string setting.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.effective(key).map(|resolved| &resolved.value) {
            Some(Value::String(text)) => Some(text.as_ref()),
            _ => None,
        }
    }

    /// Sets `key` at `layer`, from a bare word or a value.
    ///
    /// Returns whether the effective value changed.
    ///
    /// # Errors
    ///
    /// `type.unknown_field` for a key the catalogue does not declare; `type.mismatch` for a value
    /// the declared type does not admit. Neither changes anything.
    pub fn assign(
        &mut self,
        key: &str,
        given: Given,
        layer: Layer,
        source: Option<PathBuf>,
        line: Option<u32>,
    ) -> Result<bool, ErrorValue> {
        let key = self.canonical(key);
        if let Some(tier) = crate::absent::tier_of_setting(key).filter(|tier| !tier.is_built()) {
            return Err(crate::absent::not_in_build(key, tier));
        }
        let setting = spec(key).ok_or_else(|| {
            let error = ErrorValue::new(
                ErrorCode::TypeUnknownField,
                format!("there is no setting `{key}`"),
            );
            match closest(key) {
                Some(near) => error.with_help(format!(
                    "did you mean `{near}`? `get config` lists every setting"
                )),
                None => error.with_help("`get config` lists every setting"),
            }
        })?;
        let value = match given {
            Given::Word(word) => setting
                .ty
                .read_word(&word)
                .ok_or_else(|| mismatch(setting, &format!("`{word}`")))?,
            Given::Value(value) => {
                if !setting.ty.accepts(&value) {
                    return Err(mismatch(setting, &format!("a {}", value.type_name())));
                }
                match (setting.ty, value) {
                    (SettingType::ByteSize, Value::Int(bytes)) => {
                        Value::ByteSize(ByteSize::from_bytes(u128::try_from(bytes).unwrap_or(0)))
                    }
                    (_, value) => value,
                }
            }
        };
        if let (Some(accepted), Value::String(text)) = (words(setting.key), &value)
            && !accepted.contains(&text.as_ref())
        {
            return Err(ErrorValue::new(
                ErrorCode::TypeMismatch,
                format!(
                    "`{}` is one of {}, and `{text}` is not one",
                    setting.key,
                    accepted.join(", ")
                ),
            )
            .with_help(format!(
                "`{}` keeps its current value (ADR-1142)",
                setting.key
            )));
        }
        // v0.4.1 §55.2: numeric limits are range-checked here rather than at each read site, so
        // one check covers the file, the environment and `set config` at the prompt. Nothing is
        // stored when it fails, which is what keeps the earlier layer in force.
        if let Some(range) = setting.range
            && !magnitude_of(&value).is_some_and(|number| range.admits(number))
        {
            return Err(out_of_range(setting, range, &value));
        }
        let stack = self.layers.entry(setting.key).or_default();
        let changed = stack.last().is_none_or(|current| current.value != value);
        // A layer sets a key once; a later assignment at the same layer replaces the earlier one
        // rather than stacking a history nobody asked for.
        stack.retain(|resolved| resolved.layer != layer);
        stack.push(Resolved {
            value,
            layer,
            source,
            line,
        });
        stack.sort_by_key(|resolved| resolved.layer);
        Ok(changed)
    }

    /// Reads every `ONO_*` variable that names a declared setting (ADR-0010, layer 4).
    ///
    /// A variable that does not parse as the setting's type is a problem, reported and recorded,
    /// and the earlier layer's value stays in force.
    pub fn apply_environment(
        &mut self,
        variables: &BTreeMap<OsString, OsString>,
        report: &mut dyn FnMut(&ErrorValue),
    ) {
        // `NO_COLOR` first, so `ONO_RENDER_COLOR`, read below at the same layer, wins when both
        // are set: the shell's own variable is the more specific statement (ADR-1142).
        self.apply_no_color(variables);
        // A retired name's variable first, so the replacement's own variable, read below at the
        // same layer, wins when both are set (ADR-0933).
        for retired in RETIRED {
            let name = retired.environment_variable();
            let Some(raw) = variables.get(OsStr::new(&name)) else {
                continue;
            };
            let word = raw.to_string_lossy().into_owned();
            if let Err(error) = self.assign(
                retired.key,
                Given::Word(word),
                Layer::Environment,
                None,
                None,
            ) {
                let error = error.with_help(format!("set by the environment variable `{name}`"));
                report(&error);
                self.note_problem(&error);
            }
        }
        // A variable for a setting this build does not carry is not this shell's to read: the
        // environment may well have been set up for the full build (ADR-0911).
        for setting in carried() {
            let name = setting.environment_variable();
            let Some(raw) = variables.get(OsStr::new(&name)) else {
                continue;
            };
            let word = raw.to_string_lossy().into_owned();
            if let Err(error) = self.assign(
                setting.key,
                Given::Word(word),
                Layer::Environment,
                None,
                None,
            ) {
                let error = error.with_help(format!("set by the environment variable `{name}`"));
                report(&error);
                self.note_problem(&error);
            }
        }
    }

    /// Reads `NO_COLOR` as the environment layer's `render.color = never` (ADR-1129, ADR-1147).
    ///
    /// The convention (no-color.org) is that the variable counts when it is present *and not
    /// empty*; an exported empty `NO_COLOR` leaves colour as it was. It is applied even where
    /// `--no-config` leaves the rest of the environment layer out: it is an accessibility
    /// convention a person set for every program, not configuration of this one (ADR-1142).
    pub fn apply_no_color(&mut self, variables: &BTreeMap<OsString, OsString>) {
        if variables
            .get(OsStr::new("NO_COLOR"))
            .is_some_and(|value| !value.is_empty())
        {
            let _ = self.assign(
                "render.color",
                Given::Word("never".to_owned()),
                Layer::Environment,
                None,
                None,
            );
        }
    }

    /// The `ono.config-setting/1` records `get config` streams.
    ///
    /// `selector` is an exact key or a dotted prefix such as `safety.`; none means every setting.
    /// With `overridden`, every layer's value is a row, effective last.
    ///
    /// # Errors
    ///
    /// `type.unknown_field` when an exact key matches nothing.
    pub fn records(
        &self,
        selector: Option<&str>,
        overridden: bool,
    ) -> Result<Vec<Value>, ErrorValue> {
        let matches = |key: &str| match selector {
            None => true,
            Some(prefix) if prefix.ends_with('.') => key.starts_with(prefix),
            Some(exact) => key == exact,
        };
        let mut rows = Vec::new();
        for setting in carried() {
            if !matches(setting.key) {
                continue;
            }
            let Some(stack) = self.layers.get(setting.key) else {
                continue;
            };
            let shown: Vec<&Resolved> = if overridden {
                stack.iter().collect()
            } else {
                stack.last().into_iter().collect()
            };
            for resolved in shown {
                rows.push(record(setting, resolved)?);
            }
        }
        if rows.is_empty()
            && let Some(key) = selector
            && !key.ends_with('.')
        {
            let error = ErrorValue::new(
                ErrorCode::TypeUnknownField,
                format!("there is no setting `{key}`"),
            );
            return Err(match closest(key) {
                Some(near) => error.with_help(format!("did you mean `{near}`?")),
                None => error.with_help("`get config` lists every setting"),
            });
        }
        Ok(rows)
    }
}

/// What an assignment was given: a bare word, read as the declared type, or a value, which must
/// already have it (ADR-0070's rule for typed parameters).
#[derive(Debug, Clone)]
pub enum Given {
    /// A bare word.
    Word(String),
    /// An evaluated value.
    Value(Value),
}

/// The number a numeric setting's value carries, in its base unit.
fn magnitude_of(value: &Value) -> Option<i128> {
    match value {
        Value::Int(number) => Some(*number),
        Value::ByteSize(size) => i128::try_from(size.bytes()).ok(),
        Value::Duration(span) => Some(span.nanoseconds()),
        _ => None,
    }
}

/// The refusal a limit outside its declared range carries (v0.4.1 §55.2).
///
/// It names the key, what was given and the range it is outside, because a diagnostic that says
/// only "invalid" leaves the user to guess which end they were on. The earlier layer's value
/// stays in force, which is the existing config-layer rule (ADR-0010) and is what keeps §55.2's
/// binding sentence true: a limit that failed to parse never becomes unlimited, it stays what it
/// was.
fn out_of_range(setting: &SettingSpec, range: Range, value: &Value) -> ErrorValue {
    let Range { min, max } = range;
    ErrorValue::new(
        ErrorCode::TypeMismatch,
        format!(
            "`{}` accepts {min} to {max} {}, and {value} is outside that",
            setting.key,
            match setting.ty {
                SettingType::ByteSize => "bytes",
                _ => "inclusive",
            }
        ),
    )
    .with_help(format!(
        "`{}` keeps its current value; v0.4.1 §55.2 range-checks every limit, and a limit that \
         fails the check never becomes unlimited",
        setting.key
    ))
    .with_metadata("setting", Value::string(setting.key))
    .with_metadata("min", Value::Int(min))
    .with_metadata("max", Value::Int(max))
}

fn mismatch(setting: &SettingSpec, what: &str) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::TypeMismatch,
        format!(
            "`{}` is {}, and {what} is not one",
            setting.key,
            with_article(setting.ty)
        ),
    )
    .with_help(format!(
        "`{}` is declared as {}; the setting keeps its current value",
        setting.key,
        setting.ty.name()
    ))
}

fn with_article(ty: SettingType) -> &'static str {
    match ty {
        SettingType::Int => "an int",
        SettingType::Bool => "a bool",
        SettingType::String => "a string",
        SettingType::ByteSize => "a bytesize",
        SettingType::Duration => "a duration",
    }
}

/// The declared key nearest to `key`, for a suggestion.
fn closest(key: &str) -> Option<&'static str> {
    carried()
        .map(|setting| (crate::resolve::edit_distance(key, setting.key), setting.key))
        .filter(|(distance, _)| *distance <= key.len().div_ceil(3).max(1))
        .min()
        .map(|(_, near)| near)
}

fn record(setting: &SettingSpec, resolved: &Resolved) -> Result<Value, ErrorValue> {
    let schema = ono_value::builtin_schemas()
        .get(&SchemaId::new("ono.config-setting", 1))
        .ok_or_else(|| {
            ErrorValue::new(
                ErrorCode::ProviderSchemaViolation,
                "the `ono.config-setting/1` schema is not built in",
            )
        })?;
    let provenance =
        Provenance::local("ono.config", schema.id().clone()).from_source(resolved.layer.name());
    let built = RecordValue::builder(schema, provenance)
        .set("key", Value::string(setting.key))?
        .set("value", resolved.value.clone())?
        .set("type", Value::string(setting.ty.name()))?
        .set("layer", Value::string(resolved.layer.name()))?
        .set(
            "source",
            resolved
                .source
                .as_ref()
                .map_or(Value::Null, |path| Value::Path(path.as_path().into())),
        )?
        .set(
            "line",
            resolved
                .line
                .map_or(Value::Null, |line| Value::Int(i128::from(line))),
        )?
        .set("default_value", setting.default_value())?
        .set("description", Value::string(setting.description))?
        .build();
    Ok(built.into_value())
}
