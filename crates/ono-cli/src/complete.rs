//! Completion over what the providers can actually answer (spec §15.1).
//!
//! `ono_command::complete` offers what the registry knows: verbs, targets, options, and the
//! closed sets a contract declares. Everything else is a *value* — the users on this machine, the
//! services of this host — and the registry deliberately knows nothing about those.
//! [`ono_command::ValueCompleter`] is the seam the contracts left for them, and this is the
//! implementation the shell installs in it (ADR-0252).
//!
//! Three rules make it safe to consult a provider from inside the line editor:
//!
//! * **it never blocks the prompt.** The query runs on a thread of its own and the keystroke
//!   waits `BUDGET` for it. Spec §34 gives the first completion 50 ms end to end, so the part
//!   that leaves the process gets less than that; a provider slower than the budget contributes
//!   nothing to *this* keystroke instead of freezing the line.
//! * **what it read is kept.** A target's objects are cached for `FRESH`, so the second Tab and
//!   every one after it answers from memory in under a millisecond. The first Tab for a target
//!   pays the provider's cold cost and may run out of budget before the answer lands — it is then
//!   in the cache, and the next keystroke has it. Warming every target at startup would be the
//!   other way to hide that, and it is exactly the eager work spec §34 and case `027` forbid.
//! * **it never runs a command.** A snapshot of a target is the same read `get <target>` would
//!   perform and nothing else: no mutation, no candidate executed, no side effect (ADR-0245 T4).

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use ono_command::{Candidate, CommandContract, Completions, ParameterSpec, ValueCompleter};
use ono_provider_api::{ProviderRegistry, Query};

/// The budgets v0.4.1 §36.2 states, where nobody supplied the shell's own.
///
/// `ProviderValues` is constructed from the settings in the running shell, so these are only what
/// a caller with no settings gets — a test, or a completer built before the configuration was
/// read. They are the specification's numbers rather than a third opinion (Appendix A).
const DEFAULT_SOFT: Duration = Duration::from_millis(50);
const DEFAULT_HARD: Duration = Duration::from_millis(150);

/// How long what a provider said is good enough to complete from.
///
/// Long enough that a burst of Tabs costs one query, short enough that a user who has just
/// created an account does not have to restart the shell to complete it.
const FRESH: Duration = Duration::from_secs(5);

/// How many objects a completion is willing to read, and how many candidates it offers.
///
/// A host with forty thousand objects under the cursor must not turn one Tab into a full
/// enumeration; the bound is the *query's*, so the provider stops producing rather than the
/// completer stopping reading.
const CEILING: usize = 500;
const OFFERED: usize = 50;

/// Completes a value selector from the providers this build has.
#[derive(Debug, Clone)]
pub struct ProviderValues {
    environment: Vec<(String, String)>,
    /// When a keystroke stops waiting and answers with what it has (§36.2).
    soft: Duration,
    /// When discovery stops, whatever it has found (§36.2).
    hard: Duration,
}

impl ProviderValues {
    /// A completer that asks the providers the given environment configures (ADR-0103, ADR-0112).
    ///
    /// Building the registry means constructing every provider, and two of them look for
    /// something on the machine. That happens here, on a thread of its own, so no keystroke pays
    /// for provider discovery inside a budget meant for the query.
    #[must_use]
    pub fn new(environment: Vec<(String, String)>) -> Self {
        let warm = environment.clone();
        std::thread::spawn(move || {
            let _ = providers(&warm);
            // The first provider read in a process is far more expensive than the rest: it pays
            // for the async runtime and for whatever the C library loads the first time an
            // account database is consulted. That cost is process-wide, not target-specific, so
            // paying it once here — on the cheapest purely local read there is — is what makes
            // the *first* Tab of any target as fast as the ones after it.
            let _ = read(
                &warm,
                "user",
                &["name".to_owned()],
                Instant::now() + DEFAULT_HARD,
            );
        });
        Self {
            environment,
            soft: DEFAULT_SOFT,
            hard: DEFAULT_HARD,
        }
    }

    /// The same completer, budgeted by what the shell's configuration says (§36.2, Appendix A).
    ///
    /// The soft budget is when a keystroke stops waiting; the hard one is when discovery stops.
    /// A hard budget below the soft one is raised to it, because "stop discovering before you may
    /// answer" is not a budget anybody meant.
    #[must_use]
    pub fn budgeted(mut self, soft: Duration, hard: Duration) -> Self {
        self.soft = soft;
        self.hard = hard.max(soft);
        self
    }

    /// The two budgets it is working to, soft first.
    #[must_use]
    pub fn budgets(&self) -> (Duration, Duration) {
        (self.soft, self.hard)
    }
}

impl ValueCompleter for ProviderValues {
    fn complete(
        &self,
        command: &CommandContract,
        parameter: &ParameterSpec,
        prefix: &str,
    ) -> Completions {
        // A selector of a target-less transform names a field, not an object; that is the
        // schema's business and the shell's `SelectorCompleter` answers it from the contracts.
        let Some(target) = command.target() else {
            return Completions::new(Vec::new());
        };
        // Every selector of the command, not only the one the *position* would bind: the binder
        // resolves a positional word by type, so `get user 0` is a uid and `get user root` is a
        // name, and completion has to be able to offer both. Offering only the first selector's
        // field would answer `get user ro<TAB>` with uids, which is the one answer that is wrong.
        let mut fields: Vec<String> = command
            .selectors()
            .iter()
            .map(|selector| selector.name().to_owned())
            .collect();
        if fields.is_empty() {
            fields.push(parameter.name().to_owned());
        }

        let (known, whole) = objects(&self.environment, target, &fields, self.soft, self.hard);
        let matching: Vec<String> = known
            .into_iter()
            .filter(|value| value.starts_with(prefix))
            .collect();
        // §36.2's marker: a set is incomplete when the soft budget answered before the
        // providers did, when the hard budget stopped the walk, or when a bound — the objects
        // read, the candidates offered — cut it (issue #178).
        let whole = whole && matching.len() <= OFFERED;
        let offered: Vec<Candidate> = matching
            .into_iter()
            .take(OFFERED)
            .map(|value| Candidate::value(value).with_doc(parameter.doc()))
            .collect();
        if whole {
            Completions::new(offered)
        } else {
            Completions::partial(offered)
        }
    }
}

/// What is known about `target`'s objects: from the cache when it is fresh, otherwise from the
/// providers, within the budget — and whether that is everything the providers hold.
fn objects(
    environment: &[(String, String)],
    target: &str,
    fields: &[String],
    soft: Duration,
    hard: Duration,
) -> (Vec<String>, bool) {
    if let Some((cached, capped)) = cached(target) {
        return (cached, !capped);
    }
    // One read of a target at a time (v0.7 §12.5, §40.5; ADR-1203). A keystroke that finds one
    // still running starts no second read beside it: it answers at once, with nothing yet and
    // marked partial — pending — and the read already running fills the cache when it ends. A
    // source that never answers therefore holds one thread, not one per Tab, and costs every
    // keystroke after the first nothing at all.
    let Some(reading) = Reading::start(target) else {
        return (Vec::new(), false);
    };

    let (answer, wait) = std::sync::mpsc::channel();
    let environment = environment.to_vec();
    let owned_target = target.to_owned();
    let owned_fields = fields.to_vec();
    let deadline = Instant::now() + hard;
    // Detached on purpose: if the provider is slower than the *soft* budget the keystroke is
    // already answered, and the thread ends by itself when the query does — leaving what it read
    // in the cache, which is what makes the next keystroke instant. The hard budget is where it
    // stops looking for more, which is §36.2's "at the hard budget it MUST stop additional
    // discovery work and return what it has".
    std::thread::spawn(move || {
        let _reading = reading;
        let (values, whole, capped) = read(&environment, &owned_target, &owned_fields, deadline);
        // Only a read that asked every provider is what the target holds; one the hard budget
        // stopped is how far this keystroke got. Keeping the second would make one impatient Tab
        // the shell's answer for the whole of `FRESH`, which is the opposite of what the cache is
        // for — and it is what made `get user <TAB>` offer nothing for five seconds after a
        // completion that ran out of budget (ADR-0550).
        if whole {
            remember(&owned_target, &values, capped);
        }
        let _ = answer.send((values, whole && !capped));
    });

    // A keystroke the soft budget answered before the providers did has nothing yet, and says
    // so rather than offering an empty set as the whole answer.
    wait.recv_timeout(soft)
        .unwrap_or_else(|_| (Vec::new(), false))
}

/// The values of `fields` that the providers for `target` report, whether it asked them all, and
/// whether a provider filled the `CEILING` the query set — and so may hold more.
///
/// The second half is `false` when the hard budget stopped the walk with providers left to ask,
/// or when there was no runtime to ask them on. What came back is then a fragment of the answer
/// rather than the answer, which is the difference between what a keystroke may show and what
/// the next keystroke may be told (§36.2).
fn read(
    environment: &[(String, String)],
    target: &str,
    fields: &[String],
    deadline: Instant,
) -> (Vec<String>, bool, bool) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return (Vec::new(), false, false);
    };
    let registry = providers(environment);
    runtime.block_on(async {
        let mut found: Vec<String> = Vec::new();
        let mut whole = true;
        let mut capped = false;
        for provider in registry.for_target(target) {
            // §36.2: "At the hard budget it MUST stop additional discovery work and return what
            // it has." One provider that has begun is allowed to finish — a read cannot be
            // interrupted halfway without leaving the value half-read — and no further provider
            // is asked.
            if Instant::now() >= deadline {
                whole = false;
                break;
            }
            if !provider.availability().is_available() {
                continue;
            }
            let Ok(stream) = provider.snapshot(&Query::target(target).limit(CEILING)) else {
                continue;
            };
            let read = stream.collect().await.into_values();
            // The query stops the provider at `CEILING`; a provider that filled it may hold more.
            if read.len() >= CEILING {
                capped = true;
            }
            for value in read {
                let Ok(record) = value.as_record() else {
                    continue;
                };
                for field in fields {
                    if let Some(text) = record.get(field).and_then(readable) {
                        found.push(text);
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        (found, whole, capped)
    })
}

/// A read of one target in flight; the target is free to be read again when this is dropped.
struct Reading {
    target: String,
}

impl Reading {
    /// Claims `target` for one read, or `None` while another read of it is still running.
    fn start(target: &str) -> Option<Self> {
        let mut reading = in_flight()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        reading.insert(target.to_owned()).then(|| Self {
            target: target.to_owned(),
        })
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        in_flight()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.target);
    }
}

/// The targets a read is running for.
fn in_flight() -> &'static Mutex<std::collections::BTreeSet<String>> {
    static IN_FLIGHT: OnceLock<Mutex<std::collections::BTreeSet<String>>> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| Mutex::new(std::collections::BTreeSet::new()))
}

/// What a provider last said about a target, while it is still fresh.
type Cache = Mutex<BTreeMap<String, (Instant, Vec<String>, bool)>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// What is cached for `target`, and whether that read filled the `CEILING`.
fn cached(target: &str) -> Option<(Vec<String>, bool)> {
    let held = cache().lock().ok()?;
    let (read_at, values, capped) = held.get(target)?;
    (read_at.elapsed() < FRESH).then(|| (values.clone(), *capped))
}

fn remember(target: &str, values: &[String], capped: bool) {
    if let Ok(mut held) = cache().lock() {
        held.insert(target.to_owned(), (Instant::now(), values.to_vec(), capped));
    }
}

/// The providers completion asks, built once.
///
/// Building a registry constructs every provider, and two of them look for something on the
/// machine — a container socket, a host-source file (ADR-0103, ADR-0112). Doing that per
/// keystroke would be paying for discovery over and over. This is the *synchronous* registry:
/// systemd and the login-session provider are reached with an `await` and registered separately
/// at startup, so no completion can end up waiting on a D-Bus round trip.
fn providers(environment: &[(String, String)]) -> &'static ProviderRegistry {
    static REGISTRY: OnceLock<ProviderRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| crate::providers::registry(environment.to_vec()))
}

/// How a value reads as a completion candidate, where it reads as one at all.
///
/// A name, a path or a number can be typed back into the line; a record, a list or an error
/// cannot, and offering their debug shape would be offering a line that does not parse.
fn readable(value: &ono_value::Value) -> Option<String> {
    match value {
        ono_value::Value::String(text) => Some(text.to_string()),
        ono_value::Value::Int(number) => Some(number.to_string()),
        ono_value::Value::Path(path) => Some(path.display().to_string()),
        _ => None,
    }
}

/// The answer of the shell's completer for `line` at `cursor`, as one `ono.completion/1` JSON
/// document — what `ono --complete` prints (issue #176, ADR-0945).
///
/// The record is built against the schema the contracts declare and written with `to json`'s
/// encoding, so a tool reads the fields `docs/reference/schemas.md` documents and nothing else.
#[must_use]
pub fn document(answer: &crate::repl::Answer, line: &str, cursor: usize) -> String {
    use std::sync::Arc;

    use ono_value::{MapValue, Value};

    let offset = |at: usize| Value::Int(i128::try_from(at).unwrap_or(i128::MAX));
    // Each candidate whole, as the completion pipeline gave it (ADR-1137): the three keys v0.6.1
    // named, and — additively, only where they are known — its display, its source and the types
    // its registry declares. A key nothing declares is absent, never invented (v0.7 §12.3, §13.4;
    // ADR-1201).
    let candidates = Value::list(answer.candidates.iter().map(|candidate| {
        let mut map = MapValue::default();
        map.insert("text".into(), Value::string(candidate.text()));
        map.insert("kind".into(), Value::string(candidate.kind().as_str()));
        map.insert(
            "doc".into(),
            candidate.doc().map_or(Value::Null, Value::string),
        );
        let known = [
            (
                "display",
                candidate.has_display().then(|| candidate.display()),
            ),
            ("source", candidate.source()),
            ("expected_type", candidate.expected_type()),
            ("result_type", candidate.result_type()),
        ];
        for (key, value) in known {
            if let Some(value) = value {
                map.insert(key.into(), Value::string(value));
            }
        }
        Value::Map(Arc::new(map))
    }));
    let fields = [
        ("line", Value::string(line)),
        ("cursor", offset(cursor)),
        ("start", offset(answer.span.start() as usize)),
        ("end", offset(answer.span.end() as usize)),
        ("complete", Value::Bool(answer.complete)),
        ("candidates", candidates),
    ];
    let record = ono_value::builtin_schemas()
        .get(&ono_value::SchemaId::new("ono.completion", 1))
        .and_then(|schema| {
            let provenance = ono_value::Provenance::local("ono.shell", schema.id().clone());
            let mut builder = ono_value::RecordValue::builder(schema, provenance);
            for (field, value) in &fields {
                builder = builder.set(field, value.clone()).ok()?;
            }
            Some(builder.build().into_value())
        });
    let value = record.unwrap_or_else(|| {
        let mut map = MapValue::default();
        for (field, value) in fields {
            map.insert(field.into(), value);
        }
        Value::Map(Arc::new(map))
    });
    // `to json`'s encoding includes its escapes: a candidate is a file's name, and the document is
    // read at a terminal as often as by a script, so DEL, C1 and the format characters are written
    // as `\u` escapes — the same value, and bytes nothing in a terminal acts on (v0.7 §27, §32.1;
    // ADR-1168).
    ono_value::escape_invisible_json(ono_value::to_json_data(&value).to_string())
}
