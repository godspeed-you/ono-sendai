//! Contract drift between `docs/contracts/` and the implementation (spec §36.5).
//!
//! The registries are the public contract (spec §27), and a contract nobody checks is a
//! description of what someone once intended. This module is the check: every command's verb,
//! target, capability and schema must resolve; every schema must be internally consistent; every
//! argument mode must agree with the grammar of ADR-0009; and the error taxonomy must be
//! identical in the registry and in `ono-core`.
//!
//! A registry describes the whole product, not the part that exists today (ADR-0012), so a
//! `planned` entry may point at a schema a later phase will write. Anything `stable` may not.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_yaml_ng::Value as Yaml;

pub use crate::scan::Problem;

/// Checks every registry under `root/docs/contracts` against every other.
///
/// Returns an empty vector when the contracts agree. Missing registries are not an error: they
/// arrive with the phase that needs them (AGENTS.md §14).
#[must_use]
pub fn check_contracts(root: &Path) -> Vec<Problem> {
    let spec = root.join("docs").join("contracts");
    if !spec.is_dir() {
        return Vec::new();
    }

    let mut problems = Vec::new();
    let mut documents: BTreeMap<PathBuf, Yaml> = BTreeMap::new();

    for path in yaml_files(&spec) {
        let relative = relative(root, &path);
        match std::fs::read_to_string(&path) {
            Ok(text) if text.trim().is_empty() => problems.push(Problem {
                location: relative,
                detail: "the contract is empty; an empty contract promises nothing and hides that \
                         it promises nothing"
                    .to_owned(),
            }),
            Ok(text) => match serde_yaml_ng::from_str::<Yaml>(&text) {
                Ok(document) => {
                    documents.insert(path, document);
                }
                Err(error) => problems.push(Problem {
                    location: relative,
                    detail: format!("is not valid YAML: {error}"),
                }),
            },
            Err(error) => problems.push(Problem {
                location: relative,
                detail: format!("cannot be read: {error}"),
            }),
        }
    }

    let verbs = names_in(&documents, &spec.join("verbs.yaml"), "verbs", "verb");
    let targets = names_in(&documents, &spec.join("targets.yaml"), "targets", "name");
    let capabilities = names_in(
        &documents,
        &spec.join("capabilities.yaml"),
        "provider_capabilities",
        "id",
    );
    let language = spec.join("language.yaml");
    let expression_heads = expression_heads(&documents, &language);
    if expression_heads.as_ref().is_some_and(BTreeSet::is_empty) {
        problems.push(Problem {
            location: relative(root, &language),
            detail: "declares no expression-mode heads, so the argument mode of every command \
                     would be cross-checked against an empty set and nothing could disagree \
                     (ADR-0009)"
                .to_owned(),
        });
    }

    let schemas = collect_schemas(root, &spec, &documents, &mut problems);
    let deferred = collect_deferred(root, &spec, &schemas, &mut problems);
    check_commands(
        root,
        &documents,
        &verbs,
        &targets,
        &capabilities,
        &schemas,
        &deferred,
        expression_heads.as_ref(),
        &mut problems,
    );
    problems.extend(check_expression_options(root, &documents, &spec));
    problems.extend(check_declared_options(root, &documents));
    problems.extend(check_error_registry(root));
    problems.extend(check_adapter_packs(root));
    problems.extend(check_spatial_registry(root));
    problems.extend(check_spatial_implementation(root));
    problems.extend(check_provider_claims(root));
    problems.extend(check_provider_temporal_claims(root));
    problems.extend(check_provider_pushdown_claims(root));
    problems.extend(check_identity_tokens(root));
    problems.extend(check_kuang_contracts(root));
    problems.extend(check_hardening_contracts(root));
    problems.extend(check_acquisitions(root));

    problems.sort_by(|a, b| (&a.location, &a.detail).cmp(&(&b.location, &b.detail)));
    problems
}

/// Checks that every option a command declares is named somewhere the shell can read it
/// (ADR-0233).
///
/// A capability a provider does not declare cannot be used, and `check_commands` has always said
/// so. The opposite direction had no referee: a command could advertise `--keep-grants` in its
/// help, its completion and its reference page while no code ever looked at the word, and the
/// user found out by the answer being wrong rather than by being refused.
///
/// What a static check can prove is the necessary condition: an option no implementation *names*
/// cannot be honoured. Only the crate sources count — `crates/*/src` and `xtask/src` — because a
/// test naming an option proves the test knows about it, not the shell. Both spellings count,
/// bare (`"tree"`, as a provider query reads it) and with dashes (`"--problems"`, as a builtin
/// reads its words).
fn check_declared_options(root: &Path, documents: &BTreeMap<PathBuf, Yaml>) -> Vec<Problem> {
    let mut sources = String::new();
    for crate_root in [root.join("crates"), root.join("xtask")] {
        collect_rust_sources(&crate_root, &mut sources);
    }

    let mut problems = Vec::new();
    for (path, document) in documents {
        if !path
            .parent()
            .is_some_and(|parent| parent.ends_with("commands"))
        {
            continue;
        }
        let location = relative(root, path);
        for command in sequence(document, "commands") {
            let stability = string_at(command, "stability").unwrap_or_default();
            if stability == "planned"
                || string_at(command, "phase").is_some_and(|phase| phase == "planned")
            {
                continue;
            }
            let id = string_at(command, "id").unwrap_or_default();
            for option in sequence(command, "options") {
                let Some(name) = string_at(option, "name") else {
                    continue;
                };
                if sources.contains(&format!("\"{name}\""))
                    || sources.contains(&format!("\"--{name}\""))
                {
                    continue;
                }
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` declares the option `--{name}`, and no crate source names it. An                          option nothing reads is help text for behaviour that does not exist:                          implement it, or take it out of the contract (ADR-0233)"
                    ),
                });
            }
        }
    }
    problems
}

/// Appends the text of every `src/` Rust file under `directory` to `into`.
fn collect_rust_sources(directory: &Path, into: &mut String) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect_rust_sources(&path, into);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && path
                .components()
                .any(|component| component.as_os_str() == "src")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            into.push_str(&text);
            into.push('\n');
        }
    }
}

/// Checks that the predicate options of `language.yaml` are exactly the ones the parser reads
/// as expressions (ADR-0138).
///
/// A words-mode head may declare one option whose value is an expression rather than the next
/// word — `find place --where pid > 1`. The parser holds that table statically so the editor can
/// classify a line without a registry (ADR-0009), which means two places can disagree about what
/// `--where` means. They may not: help and completion would describe a language the parser does
/// not implement.
fn check_expression_options(
    root: &Path,
    documents: &BTreeMap<PathBuf, Yaml>,
    spec: &Path,
) -> Vec<Problem> {
    let path = spec.join("language.yaml");
    let Some(document) = documents.get(&path) else {
        return Vec::new();
    };
    let location = relative(root, &path);
    let mut problems = Vec::new();
    let mut declared: BTreeSet<(String, String)> = BTreeSet::new();

    for mode in sequence(document, "argument_modes") {
        for entry in sequence(mode, "option_values") {
            let (Some(head), Some(option)) = (string_at(entry, "head"), string_at(entry, "option"))
            else {
                problems.push(Problem {
                    location: location.clone(),
                    detail: "an `option_values` entry needs both a `head` and an `option`"
                        .to_owned(),
                });
                continue;
            };
            if !ono_parser::ArgMode::option_takes_expression(&head, &option) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{head} --{option}` is declared to take an expression, and the parser \
                         reads its value as a word (ADR-0138)"
                    ),
                });
            }
            declared.insert((head, option));
        }
    }

    for (head, option) in ono_parser::ArgMode::expression_options() {
        if !declared.contains(&((*head).to_owned(), (*option).to_owned())) {
            problems.push(Problem {
                location: location.clone(),
                detail: format!(
                    "the parser reads `{head} --{option}` as an expression, and `language.yaml` \
                     declares no `option_values` entry for it (ADR-0138)"
                ),
            });
        }
    }
    problems
}

/// Checks every first-party adapter pack under `docs/contracts/adapters/first-party/`.
///
/// Spec v0.3 §1.44 wants the pack format machine-validated; `ono_adapter::validate` is the
/// validator the shell itself uses, so what passes here is what loads. A pack file that the
/// binary does not bundle is a contract nobody keeps, and is reported as such.
#[must_use]
pub fn check_adapter_packs(root: &Path) -> Vec<Problem> {
    let adapters = root.join("docs").join("contracts").join("adapters");
    let first_party = adapters.join("first-party");
    if !first_party.is_dir() {
        return Vec::new();
    }
    let fixtures = adapters.join("fixtures");
    let bundled: BTreeSet<&str> = ono_adapter::first_party()
        .iter()
        .map(ono_adapter::AdapterPack::id)
        .collect();
    let mut problems = Vec::new();

    for path in yaml_files(&first_party) {
        let location = relative(root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let pack = match ono_adapter::AdapterPack::parse(&text) {
            Ok(pack) => pack,
            Err(error) => {
                problems.push(Problem {
                    location,
                    detail: format!("does not parse as an adapter pack: {error}"),
                });
                continue;
            }
        };
        if !bundled.contains(pack.id()) {
            problems.push(Problem {
                location: location.clone(),
                detail: format!(
                    "pack `{}` is not bundled by `ono-adapter`; add it to FIRST_PARTY so the \
                     shell keeps the promise the file makes",
                    pack.id()
                ),
            });
        }
        for problem in ono_adapter::validate(&pack, ono_value::builtin_schemas(), &fixtures)
            .into_iter()
            .chain(ono_adapter::conformance::check_pack(&pack, &fixtures))
        {
            problems.push(Problem {
                location: format!("{location} ({})", problem.location),
                detail: problem.detail,
            });
        }
    }
    problems
}

/// Checks `docs/contracts/errors.yaml` against the taxonomy in `ono-core`.
///
/// This is the one part of spec §36.5 that can be checked exactly today, because the taxonomy
/// exists in both places. The registry is read as data and the implementation is read through
/// `ono_core::ErrorCode`, so neither can drift without the gate noticing.
#[must_use]
pub fn check_error_registry(root: &Path) -> Vec<Problem> {
    let path = root.join("docs").join("contracts").join("errors.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        return Vec::new();
    };
    let location = relative(root, &path);
    let mut problems = Vec::new();

    let mut registered: BTreeMap<String, (String, String)> = BTreeMap::new();
    for entry in sequence(&document, "errors") {
        let Some(code) = string_at(entry, "code") else {
            problems.push(Problem {
                location: location.clone(),
                detail: "an error entry has no `code`".to_owned(),
            });
            continue;
        };
        registered.insert(
            code,
            (
                string_at(entry, "name").unwrap_or_default(),
                string_at(entry, "kind").unwrap_or_default(),
            ),
        );
    }

    for code in ono_core::ErrorCode::ALL {
        match registered.remove(code.code()) {
            None => problems.push(Problem {
                location: location.clone(),
                detail: format!(
                    "`{}` ({}) is implemented but the registry does not define it; spec §43 \
                     requires codes to be stable, which starts with them being written down",
                    code.code(),
                    code.name()
                ),
            }),
            Some((name, kind)) => {
                if name != code.name() {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!(
                            "`{}` is `{name}` in the registry and `{}` in the implementation",
                            code.code(),
                            code.name()
                        ),
                    });
                }
                if kind != code.kind().as_str() {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!(
                            "`{}` has kind `{kind}` in the registry and `{}` in the \
                             implementation (ADR-0006 fixes the mapping)",
                            code.code(),
                            code.kind().as_str()
                        ),
                    });
                }
            }
        }
    }

    for (code, (name, _)) in registered {
        problems.push(Problem {
            location: location.clone(),
            detail: format!(
                "the registry defines `{code}` ({name}) but nothing implements it; a code a \
                 script can match on must exist in the code that raises it"
            ),
        });
    }

    problems
}

/// Every schema id declared under `docs/contracts/schemas/`, checked for internal consistency.
fn collect_schemas(
    root: &Path,
    spec: &Path,
    documents: &BTreeMap<PathBuf, Yaml>,
    problems: &mut Vec<Problem>,
) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let directory = spec.join("schemas");

    for (path, document) in documents {
        // `deferred.yaml` lives beside the schemas because it is about them, but it declares
        // none of its own.
        if !path.starts_with(&directory) || path.ends_with("deferred.yaml") {
            continue;
        }
        let location = relative(root, path);
        let Some(id) = string_at(document, "id") else {
            problems.push(Problem {
                location,
                detail: "a schema file has no `id`".to_owned(),
            });
            continue;
        };

        // `ono.process/1` must live in `process.v1.yaml`, so a reader can find a schema from its
        // id without grepping, and two files cannot quietly declare the same one.
        let expected = schema_file_name(&id);
        let actual = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if expected.as_deref() != Some(actual.as_str()) {
            problems.push(Problem {
                location: location.clone(),
                detail: format!(
                    "declares `{id}`, which belongs in `{}`",
                    expected.unwrap_or_else(|| "<unparsable id>".to_owned())
                ),
            });
        }

        let fields: BTreeSet<String> = mapping_keys(document, "fields");
        if fields.is_empty() {
            problems.push(Problem {
                location: location.clone(),
                detail: format!("`{id}` declares no fields"),
            });
        }

        for (name, field) in mapping_entries(document, "fields") {
            if string_at(field, "doc").is_none_or(|doc| doc.trim().is_empty()) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "field `{name}` of `{id}` has no `doc`; help is generated from here \
                         (spec §36.2), so an undocumented field is a blank in a help page"
                    ),
                });
            }
            if string_at(field, "type").is_none() {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!("field `{name}` of `{id}` has no `type`"),
                });
            }
        }

        for column in string_sequence(document, "identity") {
            if !fields.contains(&column) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` is identified by `{column}`, which is not one of its fields"
                    ),
                });
            }
        }
        for column in string_sequence(document, "identity_fallback") {
            if !fields.contains(&column) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` falls back to `{column}` to identify what its declared identity \
                         cannot, and `{column}` is not one of its fields"
                    ),
                });
            }
        }
        check_presentation(document, &id, &fields, &location, problems);
        for column in default_view_columns(document) {
            if !fields.contains(&column) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "the default view of `{id}` shows `{column}`, which is not one of its \
                         fields"
                    ),
                });
            }
        }

        if !ids.insert(id.clone()) {
            problems.push(Problem {
                location,
                detail: format!("`{id}` is declared by more than one file"),
            });
        }
    }

    ids
}

/// Schemas a command already advertises and a later phase will write (ADR-0012).
///
/// The debt is enumerated rather than tolerated: a reference to a schema nobody has written is a
/// promise, and a promise nobody wrote down is one nobody will keep. An entry that names a schema
/// which now exists is reported too, so the list cannot quietly rot into permanence.
fn collect_deferred(
    root: &Path,
    spec: &Path,
    schemas: &BTreeSet<String>,
    problems: &mut Vec<Problem>,
) -> BTreeMap<String, String> {
    let path = spec.join("schemas").join("deferred.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return BTreeMap::new();
    };
    let location = relative(root, &path);
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        problems.push(Problem {
            location,
            detail: "is not valid YAML".to_owned(),
        });
        return BTreeMap::new();
    };

    let mut listed = BTreeMap::new();
    for entry in sequence(&document, "deferred") {
        let Some(id) = string_at(entry, "id") else {
            problems.push(Problem {
                location: location.clone(),
                detail: "a deferred entry has no `id`".to_owned(),
            });
            continue;
        };
        let Some(phase) = string_at(entry, "phase") else {
            problems.push(Problem {
                location: location.clone(),
                detail: format!("`{id}` is deferred without naming the phase that will write it"),
            });
            continue;
        };
        if schemas.contains(&id) {
            problems.push(Problem {
                location: location.clone(),
                detail: format!(
                    "`{id}` is listed as deferred but now exists; remove the entry so the list \
                     keeps meaning what it says"
                ),
            });
        }
        listed.insert(id, phase);
    }
    listed
}

/// The value of a field every command must declare, reporting the omission when it is absent.
///
/// The cross-checks below all used to read `!value.is_empty() && …`, which silently passed any
/// command that left the field out — the one case where the registry says nothing and `help`,
/// completion and the parser have to guess. The field is part of the contract, so its absence is
/// drift like any other (spec §27, ADR-0012).
fn required(
    command: &Yaml,
    field: &str,
    id: &str,
    location: &str,
    problems: &mut Vec<Problem>,
) -> String {
    if let Some(value) = string_at(command, field) {
        return value;
    }
    problems.push(Problem {
        location: location.to_owned(),
        detail: format!(
            "`{id}` declares no `{field}`. Every command declares one (ADR-0012); a command that \
             leaves it out is checked against nothing"
        ),
    });
    String::new()
}

#[expect(
    clippy::too_many_arguments,
    reason = "each registry is a distinct input to the cross-check; bundling them into a struct would name the same things twice"
)]
fn check_commands(
    root: &Path,
    documents: &BTreeMap<PathBuf, Yaml>,
    verbs: &BTreeSet<String>,
    targets: &BTreeSet<String>,
    capabilities: &BTreeSet<String>,
    schemas: &BTreeSet<String>,
    deferred: &BTreeMap<String, String>,
    expression_heads: Option<&BTreeSet<String>>,
    problems: &mut Vec<Problem>,
) {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();

    for (path, document) in documents {
        if !path
            .parent()
            .is_some_and(|parent| parent.ends_with("commands"))
        {
            continue;
        }
        let location = relative(root, path);

        for command in sequence(document, "commands") {
            let Some(id) = string_at(command, "id") else {
                problems.push(Problem {
                    location: location.clone(),
                    detail: "a command entry has no `id`".to_owned(),
                });
                continue;
            };
            let stability = string_at(command, "stability").unwrap_or_default();
            let planned = stability == "planned"
                || string_at(command, "phase").is_some_and(|phase| phase == "planned");

            if let Some(previous) = seen.insert(id.clone(), location.clone()) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` is already claimed by {previous}; a stable id resolving to two \
                         commands is `resolve.ambiguous` waiting to happen (spec §40.4)"
                    ),
                });
            }

            let verb = required(command, "verb", &id, &location, problems);
            if !verb.is_empty() && !verbs.contains(&verb) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` uses the verb `{verb}`, which `verbs.yaml` does not define; \
                         spec §7 keeps the verb registry small and curated on purpose"
                    ),
                });
            }
            // A transform operates on whatever the pipeline carries and names no target, which
            // the registry writes as `target: null` (spec §53, ADR-0012). Writing nothing at all
            // is a different thing and is reported: an absent key is a question nobody answered.
            let target = required(command, "target", &id, &location, problems);
            if !target.is_empty() && target != "null" && !targets.contains(&target) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` uses the target `{target}`, which `targets.yaml` does not define"
                    ),
                });
            }
            if let Some(capability) = string_at(command, "provider_capability")
                && !capability.is_empty()
                && capability != "null"
                && !capabilities.contains(&capability)
            {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` requires the provider capability `{capability}`, which \
                         `capabilities.yaml` does not define"
                    ),
                });
            }

            if !planned {
                for field in ["input", "output"] {
                    for referenced in schema_ids_in(&string_at(command, field).unwrap_or_default())
                    {
                        if !schemas.contains(&referenced) && !deferred.contains_key(&referenced) {
                            problems.push(Problem {
                                location: location.clone(),
                                detail: format!(
                                    "`{id}` advertises `{referenced}` as its `{field}`, and no \
                                     schema declares it. Write the schema, or list it in \
                                     `docs/contracts/schemas/deferred.yaml` with the phase that will \
                                     (ADR-0012)"
                                ),
                            });
                        }
                    }
                }
            }

            let mode = required(command, "argument_mode", &id, &location, problems);
            let should_be_expression = expression_heads.is_some_and(|heads| heads.contains(&verb));
            if !mode.is_empty()
                && expression_heads.is_some()
                && (mode == "expression") != should_be_expression
            {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` declares `argument_mode: {mode}` for the head `{verb}`, which \
                         ADR-0009 parses in {} mode; completion and help would describe a \
                         language the parser does not implement",
                        if should_be_expression {
                            "expression"
                        } else {
                            "words"
                        }
                    ),
                });
            }

            if !planned && string_sequence(command, "examples").is_empty() {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` advertises no example; spec §50 requires documented examples to \
                         parse and execute, which needs there to be one"
                    ),
                });
            }
        }
    }
}

// --- reading the registries -----------------------------------------------------------------

fn names_in(
    documents: &BTreeMap<PathBuf, Yaml>,
    path: &Path,
    key: &str,
    field: &str,
) -> BTreeSet<String> {
    documents
        .get(path)
        .map(|document| {
            sequence(document, key)
                .into_iter()
                .filter_map(|entry| string_at(entry, field))
                .collect()
        })
        .unwrap_or_default()
}

/// The heads `language.yaml` parses in expression mode, or `None` when there is no
/// `language.yaml` to read.
///
/// `argument_modes` is a sequence of modes, each naming itself and the heads it claims
/// (ADR-0009); the expression mode's `heads` is the list ADR-0009 fixes. Reading it as anything
/// else yields an empty set, and every check fed from here then passes whatever it is given.
fn expression_heads(documents: &BTreeMap<PathBuf, Yaml>, path: &Path) -> Option<BTreeSet<String>> {
    let document = documents.get(path)?;
    Some(
        sequence(document, "argument_modes")
            .into_iter()
            .filter(|mode| string_at(mode, "name").as_deref() == Some("expression"))
            .flat_map(|mode| string_sequence(mode, "heads"))
            .collect(),
    )
}

/// The schema ids mentioned in a type expression such as `stream<ono.process/1>`.
fn schema_ids_in(declaration: &str) -> Vec<String> {
    declaration
        .split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '/' || c == '_' || c == '-'))
        .filter(|piece| piece.contains('/') && piece.starts_with("ono."))
        .map(str::to_owned)
        .collect()
}

/// `ono.process/1` lives in `process.v1.yaml`.
fn schema_file_name(id: &str) -> Option<String> {
    let (name, version) = id.split_once('/')?;
    let short = name.strip_prefix("ono.").unwrap_or(name);
    Some(format!("{}.v{version}.yaml", short.replace('.', "-")))
}

fn sequence<'a>(document: &'a Yaml, key: &str) -> Vec<&'a Yaml> {
    document
        .get(key)
        .and_then(Yaml::as_sequence)
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn string_at(document: &Yaml, key: &str) -> Option<String> {
    document
        .get(key)
        .and_then(Yaml::as_str)
        .map(str::to_owned)
        .or_else(|| {
            document
                .get(key)
                .filter(|value| value.is_null())
                .map(|_| "null".to_owned())
        })
}

fn string_sequence(document: &Yaml, key: &str) -> Vec<String> {
    sequence(document, key)
        .into_iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// The presentation keys of a schema contract, refused where they name what does not exist
/// (v0.7 §6.3, ADR-1131, ADR-1157): a label template naming a field the schema lacks, a role for a
/// value the field cannot hold or a role that is no theme token (ADR-1133), an annotation no
/// earlier contract defines, and a view family nothing draws.
fn check_presentation(
    document: &Yaml,
    id: &str,
    fields: &BTreeSet<String>,
    location: &str,
    problems: &mut Vec<Problem>,
) {
    let mut refuse = |detail: String| {
        problems.push(Problem {
            location: location.to_owned(),
            detail,
        });
    };
    if let Some(view) = document.get("default_view") {
        for template in string_sequence(view, "label") {
            for name in ono_value::label_fields(&template) {
                if !fields.contains(name) {
                    refuse(format!(
                        "the label `{template}` of `{id}` names `{name}`, which is not one of its \
                         fields (v0.7 §6.3)"
                    ));
                }
            }
        }
        if let Some(family) = string_at(view, "view")
            && ono_render::ViewFamily::from_name(&family).is_none()
        {
            refuse(format!(
                "`{id}` asks to be drawn as `{family}`, and no view family has that name"
            ));
        }
    }
    for (name, field) in mapping_entries(document, "fields") {
        let values = string_sequence(field, "values");
        for (value, token) in mapping_entries(field, "roles") {
            if !values.is_empty() && !values.contains(&value) {
                refuse(format!(
                    "field `{name}` of `{id}` gives `{value}` a role, and `{value}` is not one of \
                     its values"
                ));
            }
            let token = token.as_str().unwrap_or_default();
            if ono_render::Token::from_name(token).is_none() {
                refuse(format!(
                    "field `{name}` of `{id}` gives `{value}` the role `{token}`, which is not a \
                     theme token (ADR-1133)"
                ));
            }
        }
        if let Some(annotation) = string_at(field, "annotation")
            && annotation.parse::<ono_value::Annotation>().is_err()
        {
            refuse(format!(
                "field `{name}` of `{id}` is annotated `{annotation}`, which no earlier contract \
                 defines"
            ));
        }
    }
}

fn default_view_columns(document: &Yaml) -> Vec<String> {
    document
        .get("default_view")
        .map(|view| string_sequence(view, "columns"))
        .unwrap_or_default()
}

fn mapping_entries<'a>(document: &'a Yaml, key: &str) -> Vec<(String, &'a Yaml)> {
    document
        .get(key)
        .and_then(Yaml::as_mapping)
        .map(|mapping| {
            mapping
                .iter()
                .filter_map(|(name, value)| Some((name.as_str()?.to_owned(), value)))
                .collect()
        })
        .unwrap_or_default()
}

fn mapping_keys(document: &Yaml, key: &str) -> BTreeSet<String> {
    mapping_entries(document, key)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn yaml_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_yaml(directory, &mut files);
    files.sort();
    files
}

fn collect_yaml(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_yaml(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "yaml")
        {
            files.push(path);
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Checks that every example a command advertises actually parses.
///
/// Spec §36.5 lists "docs examples stop parsing" as a contract-drift failure, and spec §50 makes
/// executable examples a release requirement for every advertised capability. An example nobody
/// runs is documentation that has quietly become fiction, and this is the cheapest moment to
/// catch it — before anyone has typed it.
#[must_use]
pub fn check_examples(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("commands");
    let mut problems = Vec::new();

    for path in yaml_files(&directory) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        let location = relative(root, &path);

        for command in sequence(&document, "commands") {
            let id = string_at(command, "id").unwrap_or_default();
            // `unprivileged_examples` vouches that an example of a `conditional` command needs no
            // privilege, so the conformance suite runs it (ADR-0967). The marker names a
            // documented example, and only a `conditional` command has anything to vouch for: a
            // command whose privilege is `none` runs anyway, one whose privilege is `required`
            // cannot be vouched out of it.
            let examples = string_sequence(command, "examples");
            let privilege = string_at(command, "privilege").unwrap_or_default();
            for vouched in string_sequence(command, "unprivileged_examples") {
                if !examples.contains(&vouched) {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!(
                            "`{id}` vouches for `{vouched}` under `unprivileged_examples`, and \
                             documents no such example"
                        ),
                    });
                }
                if privilege != "conditional" {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!(
                            "`{id}` vouches for `{vouched}` under `unprivileged_examples`, and its \
                             privilege is `{privilege}` rather than `conditional`; the marker is \
                             for a command whose need for privilege depends on the invocation"
                        ),
                    });
                }
            }
            for example in examples {
                let parsed = ono_parser::parse(&example);
                if !parsed.has_errors() && parsed.is_complete() {
                    continue;
                }
                let complaint = parsed.diagnostics().first().map_or_else(
                    || "the line is unfinished".to_owned(),
                    |diagnostic| format!("{}: {}", diagnostic.code().code(), diagnostic.message()),
                );
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!("`{id}` documents an example that does not parse — `{example}` — {complaint}"),
                });
            }
        }
    }
    problems
}

/// Checks the spatial registry of spec v0.4 §41 — `docs/contracts/spatial/`.
///
/// §41.3 makes these four documents the source of `help spatial`, completion, map legends, SDK
/// enums and conformance tests, and §41's Intent says why: without machine contracts, the
/// renderer, the providers, the parser and the documentation drift into different definitions of
/// the world. This is the check that they agree with each other — every space's parent resolves,
/// every type comes from the one vocabulary, every schema exists, every landmark threshold names
/// a setting the subsystem declares. ADR-0126 puts the files here; ADR-0128 fixes their shape.
///
/// A missing directory is not a failure: registries arrive with the phase that needs them
/// (AGENTS.md §14).
#[must_use]
pub fn check_spatial_registry(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("spatial");
    if !directory.is_dir() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let mut read = |name: &str| -> Option<(String, Yaml)> {
        let path = directory.join(name);
        let location = relative(root, &path);
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_yaml_ng::from_str::<Yaml>(&text) {
                Ok(document) => Some((location, document)),
                // A parse failure is already reported by the generic sweep in `check_contracts`.
                Err(_) => None,
            },
            Err(error) => {
                problems.push(Problem {
                    location,
                    detail: format!(
                        "spec v0.4 §41 requires this registry and it cannot be read: {error}"
                    ),
                });
                None
            }
        }
    };

    let schemas = schema_ids(root);
    let subsystem = read("spatial.yaml");
    let spaces = read("spaces.yaml");
    let relations = read("relations.yaml");
    let landmarks = read("landmarks.yaml");

    let (
        Some((_, subsystem)),
        Some((spaces_at, spaces)),
        Some((relations_at, relations)),
        Some((landmarks_at, landmarks)),
    ) = (subsystem, spaces, relations, landmarks)
    else {
        return problems;
    };

    let types: BTreeSet<String> = subsystem
        .get("object_types")
        .map(|value| {
            string_sequence(value, "aggregates")
                .into_iter()
                .chain(string_sequence(value, "objects"))
                .collect()
        })
        .unwrap_or_default();
    let confidence: BTreeSet<String> = string_sequence(&subsystem, "confidence")
        .into_iter()
        // §41.2's own example spells this one, and it means "exact where the provider observed
        // the edge, the provider's own claim otherwise".
        .chain(std::iter::once("exact_or_provider_declared".to_owned()))
        .collect();
    let directions: BTreeSet<String> = string_sequence(&subsystem, "directions")
        .into_iter()
        .collect();
    let cost_classes: BTreeSet<String> = sequence(&subsystem, "cost_classes")
        .into_iter()
        .filter_map(|entry| string_at(entry, "name"))
        .collect();
    let settings: BTreeMap<String, Yaml> = sequence(&subsystem, "settings")
        .into_iter()
        .filter_map(|entry| Some((string_at(entry, "key")?, entry.clone())))
        .collect();

    problems.extend(check_spaces(&spaces_at, &spaces, &types, &schemas));
    problems.extend(check_relations(
        &relations_at,
        &relations,
        &types,
        &confidence,
        &directions,
        &cost_classes,
    ));
    problems.extend(check_landmarks(&landmarks_at, &landmarks, &settings));
    problems
}

/// Checks the spatial registry against the implementation that serves it.
///
/// The registry-internal checks of [`check_spatial_registry`] say the four documents agree with
/// each other; this one says they agree with `ono-spatial-core`, which is the half that keeps a
/// contract from becoming a description of what someone once intended. It is the same rule
/// `crates/ono-cli/tests/provider_conformance.rs` applies to `docs/contracts/providers/`: drift in either
/// direction is a failure (ADR-0126, ADR-0128).
#[must_use]
pub fn check_spatial_implementation(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("spatial");
    if !directory.is_dir() {
        return Vec::new();
    }
    let read = |name: &str| -> Option<(String, Yaml)> {
        let path = directory.join(name);
        let text = std::fs::read_to_string(&path).ok()?;
        let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
        Some((relative(root, &path), document))
    };
    let (
        Some((subsystem_at, subsystem)),
        Some((spaces_at, spaces)),
        Some((relations_at, relations)),
    ) = (
        read("spatial.yaml"),
        read("spaces.yaml"),
        read("relations.yaml"),
    )
    else {
        return Vec::new();
    };

    let mut problems = check_vocabularies(&subsystem_at, &subsystem);
    problems.extend(check_geography(&spaces_at, &spaces));
    problems.extend(check_relation_table(&relations_at, &relations));
    problems
}

/// Every schema id declared under `docs/contracts/schemas/`.
fn schema_ids(root: &Path) -> BTreeSet<String> {
    yaml_files(&root.join("docs").join("contracts").join("schemas"))
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
            string_at(&document, "id")
        })
        .collect()
}

/// Holds `spaces.yaml` and the table in `ono_spatial_core::space` to each other, field for field.
///
/// The canonical geography exists twice — once as the contract §41.1 requires, once as the table
/// the shell navigates — and the whole point of §41 is that those two are one thing. Comparing
/// only the ids would let a space become non-enterable in the code while the registry still
/// promised `enter`, which is exactly the kind of drift that reaches a user as a lie.
fn check_geography(location: &str, document: &Yaml) -> Vec<Problem> {
    let mut problems = Vec::new();
    let declared: BTreeMap<String, &Yaml> = sequence(document, "spaces")
        .into_iter()
        .filter_map(|space| Some((string_at(space, "id")?, space)))
        .collect();
    let implemented: BTreeMap<&str, &ono_spatial_core::CanonicalSpace> = ono_spatial_core::spaces()
        .iter()
        .map(|space| (space.id, space))
        .collect();

    problems.extend(drift(
        location,
        "spaces.yaml",
        &declared.keys().cloned().collect(),
        &implemented.keys().map(|id| (*id).to_owned()).collect(),
    ));

    for (id, space) in &declared {
        let Some(implemented) = implemented.get(id.as_str()) else {
            continue;
        };
        let fields: [(&str, String, String); 6] = [
            (
                "label",
                string_at(space, "label").unwrap_or_default(),
                implemented.label.to_owned(),
            ),
            (
                "parent",
                string_at(space, "parent").unwrap_or_default(),
                implemented.parent.unwrap_or("null").to_owned(),
            ),
            (
                "object_type",
                string_at(space, "object_type").unwrap_or_default(),
                implemented.object_type.as_str().to_owned(),
            ),
            (
                "member_type",
                string_at(space, "member_type").unwrap_or_default(),
                implemented
                    .member_type
                    .map_or_else(|| "null".to_owned(), |kind| kind.as_str().to_owned()),
            ),
            (
                "schema",
                string_at(space, "schema").unwrap_or_default(),
                implemented.schema.unwrap_or("null").to_owned(),
            ),
            (
                "status",
                string_at(space, "status").unwrap_or_else(|| "stable".to_owned()),
                implemented.status.as_str().to_owned(),
            ),
        ];
        for (field, declared, served) in fields {
            if declared != served {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` declares `{field}: {declared}` and `ono-spatial-core` serves \
                         `{served}`"
                    ),
                });
            }
        }
        if space.get("enterable").and_then(Yaml::as_bool) != Some(implemented.enterable) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` and `ono-spatial-core` disagree about whether the place is a \
                     destination; `enterable` is what `enter` and completion read (§41.1)"
                ),
            });
        }
        for (field, declared, served) in [
            (
                "commands",
                string_sequence(space, "commands"),
                implemented
                    .commands
                    .iter()
                    .map(|command| (*command).to_owned())
                    .collect::<Vec<_>>(),
            ),
            (
                "summary_fields",
                string_sequence(space, "summary_fields"),
                implemented
                    .summary_fields
                    .iter()
                    .map(|field| (*field).to_owned())
                    .collect::<Vec<_>>(),
            ),
        ] {
            if declared != served {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` declares `{field}: {declared:?}` and `ono-spatial-core` serves \
                         `{served:?}`"
                    ),
                });
            }
        }
    }
    problems
}

/// Holds `relations.yaml` and `ono_spatial_core::relations()` to each other, field for field.
///
/// A relation is a name a user types (§6.4) and a legend a map draws (§22); both are generated
/// from the registry (§41.3), so a label that differs between the file and the table would put a
/// word in the help that `follow` does not accept.
fn check_relation_table(location: &str, document: &Yaml) -> Vec<Problem> {
    let mut problems = Vec::new();
    let declared: BTreeMap<String, &Yaml> = sequence(document, "relations")
        .into_iter()
        .filter_map(|relation| Some((string_at(relation, "id")?, relation)))
        .collect();
    let implemented: BTreeMap<&str, &ono_spatial_core::RelationSpec> =
        ono_spatial_core::relations()
            .iter()
            .map(|relation| (relation.id, relation))
            .collect();

    problems.extend(drift(
        location,
        "relations.yaml",
        &declared.keys().cloned().collect(),
        &implemented.keys().map(|id| (*id).to_owned()).collect(),
    ));

    for (id, relation) in &declared {
        let Some(implemented) = implemented.get(id.as_str()) else {
            continue;
        };
        let fields: [(&str, String, String); 9] = [
            (
                "source",
                string_at(relation, "source").unwrap_or_default(),
                implemented.source.as_str().to_owned(),
            ),
            (
                "target",
                string_at(relation, "target").unwrap_or_default(),
                implemented.target.as_str().to_owned(),
            ),
            (
                "direction",
                string_at(relation, "direction").unwrap_or_default(),
                implemented.direction.as_str().to_owned(),
            ),
            (
                "canonical_label",
                string_at(relation, "canonical_label").unwrap_or_default(),
                implemented.canonical_label.to_owned(),
            ),
            (
                "inverse_label",
                string_at(relation, "inverse_label").unwrap_or_default(),
                implemented.inverse_label.to_owned(),
            ),
            (
                "canonical_group",
                string_at(relation, "canonical_group").unwrap_or_default(),
                implemented.canonical_group.to_owned(),
            ),
            (
                "inverse_group",
                string_at(relation, "inverse_group").unwrap_or_default(),
                implemented.inverse_group.to_owned(),
            ),
            (
                "confidence",
                string_at(relation, "confidence").unwrap_or_default(),
                implemented.confidence.as_str().to_owned(),
            ),
            (
                "cost_class",
                string_at(relation, "cost_class").unwrap_or_default(),
                implemented.cost_class.as_str().to_owned(),
            ),
        ];
        for (field, declared, served) in fields {
            if declared != served {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` declares `{field}: {declared}` and `ono-spatial-core` serves \
                         `{served}`"
                    ),
                });
            }
        }
    }
    problems
}

/// The fourteen landmark reasons spec v0.4 §3.7 requires, in the order it lists them.
///
/// "Built-in landmark reasons MUST include" — the set is closed for built-ins, because a reason
/// the renderer cannot name is a highlight with no explanation, and §3.7 requires a landmark to
/// always expose its reason.
const LANDMARK_REASONS: [&str; 14] = [
    "high_cpu",
    "high_memory",
    "failed",
    "restarting",
    "recently_changed",
    "public_listener",
    "privileged",
    "storage_pressure",
    "connection_spike",
    "new_object",
    "removed_object",
    "security_boundary",
    "remote_boundary",
    "user_pinned",
];

fn check_spaces(
    location: &str,
    document: &Yaml,
    types: &BTreeSet<String>,
    schemas: &BTreeSet<String>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let spaces = sequence(document, "spaces");
    let ids: BTreeSet<String> = spaces
        .iter()
        .filter_map(|space| string_at(space, "id"))
        .collect();
    let mut seen = BTreeSet::new();
    let mut roots = Vec::new();

    for space in spaces {
        let Some(id) = string_at(space, "id") else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: "a space has no `id` (spec v0.4 §41.1)".to_owned(),
            });
            continue;
        };
        if !seen.insert(id.clone()) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!("`{id}` is declared twice; space ids identify a place"),
            });
        }
        for required in ["label", "object_type", "commands", "summary_fields"] {
            if space.get(required).is_none_or(Yaml::is_null) {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!("`{id}` declares no `{required}` (spec v0.4 §41.1)"),
                });
            }
        }
        if space.get("enterable").and_then(Yaml::as_bool).is_none() {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` must declare `enterable` as a boolean; it is what tells `enter` and \
                     completion whether the place is a destination (spec v0.4 §41.1)"
                ),
            });
        }
        if !string_sequence(space, "commands")
            .iter()
            .any(|c| c == "look")
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` must list `look` among its commands; `look` describes the place a \
                     user stands in, so every place supports it (spec v0.4 §6.1)"
                ),
            });
        }
        match space.get("parent") {
            None => problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares no `parent`; the root's is null, but the field is not \
                     optional (spec v0.4 §41.1)"
                ),
            }),
            Some(parent) if parent.is_null() => roots.push(id.clone()),
            Some(parent) => {
                let parent = parent.as_str().unwrap_or_default();
                if !ids.contains(parent) {
                    problems.push(Problem {
                        location: location.to_owned(),
                        detail: format!(
                            "`{id}` names `{parent}` as its canonical parent and no space with \
                             that id is declared; a dangling parent makes `up` \
                             non-deterministic (spec v0.4 §11.3)"
                        ),
                    });
                }
            }
        }
        for field in ["object_type", "member_type"] {
            if let Some(name) = space.get(field).and_then(Yaml::as_str)
                && !types.contains(name)
            {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` declares `{field}: {name}`, which is not in the `object_types` \
                         vocabulary of spatial.yaml"
                    ),
                });
            }
        }
        if let Some(schema) = space.get("schema").and_then(Yaml::as_str)
            && !schemas.contains(schema)
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` is built from `{schema}` and no schema with that id is declared \
                     under docs/contracts/schemas/"
                ),
            });
        }
    }

    if roots.len() != 1 {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "exactly one space has no parent — the root every session starts at (spec v0.4 \
                 §7.1, §46.1); found {roots:?}"
            ),
        });
    }
    problems
}

fn check_relations(
    location: &str,
    document: &Yaml,
    types: &BTreeSet<String>,
    confidence: &BTreeSet<String>,
    directions: &BTreeSet<String>,
    cost_classes: &BTreeSet<String>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();

    for relation in sequence(document, "relations") {
        let Some(id) = string_at(relation, "id") else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: "a relation has no `id` (spec v0.4 §41.2)".to_owned(),
            });
            continue;
        };
        if !seen.insert(id.clone()) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!("`{id}` is declared twice; relation ids are unique"),
            });
        }
        for required in [
            "source",
            "target",
            "direction",
            "canonical_label",
            "inverse_label",
            "canonical_group",
            "inverse_group",
            "confidence",
        ] {
            if relation.get(required).is_none_or(Yaml::is_null) {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!("`{id}` declares no `{required}` (spec v0.4 §41.2)"),
                });
            }
        }
        for field in ["source", "target"] {
            if let Some(name) = relation.get(field).and_then(Yaml::as_str)
                && !types.contains(name)
            {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` connects `{field}: {name}`, which is not in the `object_types` \
                         vocabulary of spatial.yaml; §42.3 forbids an edge end that resolves to \
                         nothing"
                    ),
                });
            }
        }
        if let Some(direction) = relation.get("direction").and_then(Yaml::as_str)
            && !directions.contains(direction)
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares `direction: {direction}`, which is not one of the \
                     directions spatial.yaml fixes (spec v0.4 §41.2, §22)"
                ),
            });
        }
        if let Some(value) = relation.get("confidence").and_then(Yaml::as_str)
            && !confidence.contains(value)
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares `confidence: {value}`, which is not one of the values spec \
                     v0.4 §11.5 fixes"
                ),
            });
        }
        if let Some(class) = relation.get("cost_class").and_then(Yaml::as_str)
            && !cost_classes.contains(class)
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares `cost_class: {class}`, which is not one of the classes spec \
                     v0.4 §32.1 fixes"
                ),
            });
        }
    }
    problems
}

fn check_landmarks(
    location: &str,
    document: &Yaml,
    settings: &BTreeMap<String, Yaml>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let declared: BTreeSet<String> = sequence(document, "landmarks")
        .into_iter()
        .filter_map(|entry| string_at(entry, "reason"))
        .collect();

    for required in LANDMARK_REASONS {
        if !declared.contains(required) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{required}` is one of the built-in landmark reasons spec v0.4 §3.7 \
                     requires and the registry does not declare it"
                ),
            });
        }
    }
    for reason in &declared {
        if !LANDMARK_REASONS.contains(&reason.as_str()) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{reason}` is not one of the fourteen built-in reasons of spec v0.4 §3.7; a \
                     further reason comes from a KUANG/11 package and identifies its source \
                     (§26.5) rather than joining the built-ins"
                ),
            });
        }
    }

    for entry in sequence(document, "landmarks") {
        let reason = string_at(entry, "reason").unwrap_or_default();
        let Some(threshold) = entry.get("threshold").filter(|value| !value.is_null()) else {
            continue;
        };
        for required in ["metric", "comparison", "default", "setting"] {
            if threshold.get(required).is_none_or(Yaml::is_null) {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "the threshold of `{reason}` declares no `{required}`; spec v0.4 §26.3 \
                         requires thresholds to be inspectable and configurable"
                    ),
                });
            }
        }
        let Some(key) = threshold.get("setting").and_then(Yaml::as_str) else {
            continue;
        };
        match settings.get(key) {
            None => problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the threshold of `{reason}` is configured by `{key}`, which spatial.yaml \
                     does not declare as a setting (spec v0.4 §26.3, §47)"
                ),
            }),
            Some(setting) => {
                let declared = setting.get("default");
                let used = threshold.get("default");
                if declared != used {
                    problems.push(Problem {
                        location: location.to_owned(),
                        detail: format!(
                            "the threshold of `{reason}` defaults to {used:?} and `{key}` \
                             defaults to {declared:?}; one threshold cannot have two defaults"
                        ),
                    });
                }
            }
        }
    }
    problems
}

/// Checks the closed vocabularies of `spatial.yaml` against the types that implement them.
///
/// This is the drift check that `docs/contracts/providers/` gets from
/// `crates/ono-cli/tests/provider_conformance.rs`, in the direction the spatial registry needs
/// it: a name the registry knows and the implementation does not is a space, relation or
/// landmark nothing can serve, and a name the implementation knows and the registry does not is
/// undocumented surface. §41.3 generates help, completion, map legends and SDK enums from these
/// lists, so the two cannot be allowed to disagree (ADR-0126, ADR-0128).
fn check_vocabularies(location: &str, subsystem: &Yaml) -> Vec<Problem> {
    use ono_spatial_core::neighborhood::{Completeness, Freshness, PermissionState};
    use ono_spatial_core::{
        Confidence, CostClass, Direction, IdentityTier, LandmarkReason, Movement, ScopeKind,
        SpatialType,
    };

    let mut problems = Vec::new();
    let object_types: BTreeSet<String> = subsystem
        .get("object_types")
        .map(|value| {
            string_sequence(value, "aggregates")
                .into_iter()
                .chain(string_sequence(value, "objects"))
                .collect()
        })
        .unwrap_or_default();

    let vocabularies: [(&str, BTreeSet<String>, Vec<&'static str>); 10] = [
        (
            "object_types",
            object_types,
            SpatialType::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "identity_tiers",
            vocabulary(subsystem, "identity_tiers"),
            IdentityTier::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "scope_kinds",
            vocabulary(subsystem, "scope_kinds"),
            ScopeKind::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "movements",
            vocabulary(subsystem, "movements"),
            Movement::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "confidence",
            vocabulary(subsystem, "confidence"),
            Confidence::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "directions",
            vocabulary(subsystem, "directions"),
            Direction::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "permission_states",
            vocabulary(subsystem, "permission_states"),
            PermissionState::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "freshness_states",
            vocabulary(subsystem, "freshness_states"),
            Freshness::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "completeness",
            vocabulary(subsystem, "completeness"),
            Completeness::ALL.iter().map(|v| v.as_str()).collect(),
        ),
        (
            "cost_classes",
            vocabulary(subsystem, "cost_classes"),
            CostClass::ALL.iter().map(|v| v.as_str()).collect(),
        ),
    ];

    for (what, declared, implemented) in vocabularies {
        let implemented: BTreeSet<String> =
            implemented.into_iter().map(ToOwned::to_owned).collect();
        problems.extend(drift(location, what, &declared, &implemented));
    }

    // The geography and the relation vocabulary themselves, not only the names they are built
    // from: this is what makes `docs/contracts/spatial/spaces.yaml` and the table in
    // `ono_spatial_core::space` one thing rather than two that happen to agree today.
    problems.extend(drift(
        location,
        "landmarks.yaml reasons",
        &LANDMARK_REASONS
            .iter()
            .map(|reason| (*reason).to_owned())
            .collect(),
        &LandmarkReason::ALL
            .iter()
            .map(|reason| reason.as_str().to_owned())
            .collect(),
    ));

    problems
}

/// Both directions of drift between a declaration and an implementation.
fn drift(
    location: &str,
    what: &str,
    declared: &BTreeSet<String>,
    implemented: &BTreeSet<String>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for name in declared.difference(implemented) {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`{what}` declares `{name}` and `ono-spatial-core` does not implement it; a \
                 declared name nothing serves is a promise nobody keeps"
            ),
        });
    }
    for name in implemented.difference(declared) {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`ono-spatial-core` implements `{name}` and `{what}` does not declare it; a \
                 served name no file declares is undocumented surface"
            ),
        });
    }
    problems
}

/// The names one vocabulary declares in `spatial.yaml`, whether it spells them as a plain list or
/// as a list of documented entries.
fn vocabulary(document: &Yaml, key: &str) -> BTreeSet<String> {
    let flat: BTreeSet<String> = string_sequence(document, key).into_iter().collect();
    if !flat.is_empty() {
        return flat;
    }
    sequence(document, key)
        .into_iter()
        .filter_map(|entry| string_at(entry, "name").or_else(|| string_at(entry, "id")))
        .collect()
}

/// Checks the §42 spatial claims every provider that feeds the spatial index must declare.
///
/// §42 lists eight required claims and gives no vocabulary for most of them; ADR-0132 fixes the
/// shape and this function enforces it. The checks that matter are the ones a reader cannot make
/// by eye:
///
/// - a provider may claim a **weaker** identity tier than the types it serves allow, never a
///   stronger one — a claim is a promise about every object the provider exposes, so the ceiling
///   is the weakest of them (§10.1, §42.1);
/// - the declared canonical-parent chain is exactly the chain `ono_spatial_core::parent_rules`
///   and the geography implement, so `up` cannot mean one thing in the contract and another in
///   the shell (§11.3);
/// - every relation named is one `relations.yaml` declares and one that actually touches a type
///   the provider serves (§32, §42.3);
/// - denied information has somewhere to go: a provider that can be refused declares
///   `permission_denied` or `unknown`, because §42.4 forbids a false empty collection;
/// - every landmark metric is a field of a schema the provider declares (§26, §42).
#[must_use]
pub fn check_provider_claims(root: &Path) -> Vec<Problem> {
    let providers = root.join("docs").join("contracts").join("providers");
    if !providers.is_dir() {
        return Vec::new();
    }
    let mut problems = Vec::new();

    let subsystem = std::fs::read_to_string(
        root.join("docs")
            .join("contracts")
            .join("spatial")
            .join("spatial.yaml"),
    )
    .ok()
    .and_then(|text| serde_yaml_ng::from_str::<Yaml>(&text).ok());
    let Some(subsystem) = subsystem else {
        return problems;
    };
    let claims_block = subsystem
        .get("provider_claims")
        .cloned()
        .unwrap_or_default();
    let required = string_sequence(&claims_block, "required");
    let freshness: BTreeSet<String> = vocabulary(&claims_block, "freshness");
    let relations: BTreeSet<String> = ono_spatial_core::relations()
        .iter()
        .map(|relation| relation.id.to_owned())
        .collect();
    let fields = schema_fields(root);

    for path in yaml_files(&providers) {
        let location = relative(root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for provider in sequence(&document, "providers") {
            let id = string_at(provider, "id").unwrap_or_default();
            let served: BTreeSet<ono_spatial_core::SpatialType> =
                string_sequence(provider, "targets")
                    .iter()
                    .flat_map(|target| ono_spatial_core::types_of_target(target))
                    .copied()
                    .collect();
            let Some(claims) = provider.get("spatial") else {
                if !served.is_empty() {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!(
                            "`{id}` serves the spatial object types {}, so spec v0.4 §42 requires \
                             a `spatial:` block with its eight claims",
                            names(&served)
                        ),
                    });
                }
                continue;
            };
            if served.is_empty() {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` declares §42 spatial claims but none of its targets names a \
                         spatial object type, so nothing it serves reaches the spatial index"
                    ),
                });
                continue;
            }
            for key in &required {
                if claims.get(key.as_str()).is_none() {
                    problems.push(Problem {
                        location: location.clone(),
                        detail: format!("`{id}` declares no `{key}` among its §42 spatial claims"),
                    });
                }
            }
            problems.extend(check_identity_claim(&location, &id, claims, &served));
            problems.extend(check_parent_claim(&location, &id, claims, &served));
            problems.extend(check_relation_claim(
                &location, &id, claims, &served, &relations,
            ));
            problems.extend(check_state_claims(&location, &id, claims, &freshness));
            problems.extend(check_metric_claim(
                &location, &id, claims, provider, &fields,
            ));
        }
    }
    problems
}

/// Checks that a target two providers claim says which of them a record belongs to (ADR-0559).
///
/// `ono.package/1` is identified by `provider + name` precisely because "a machine can carry more
/// than one package database and a name alone does not say which one answered". Where two
/// providers claim one target whose schema identifies by `provider`, an action on a record has to
/// reach the provider the record names, and the registry can only do that if each of them
/// declares the token its records give — and if no two of them declare the same one.
///
/// A target one provider claims needs no token: the field is a note on the record rather than a
/// choice between answerers, and `ono.service/1` is that case.
#[must_use]
pub fn check_identity_tokens(root: &Path) -> Vec<Problem> {
    let providers = root.join("docs").join("contracts").join("providers");
    if !providers.is_dir() {
        return Vec::new();
    }
    let identified: BTreeSet<String> = schema_identity_by_provider(root);
    let mut claims: BTreeMap<String, Vec<(String, String, Option<String>)>> = BTreeMap::new();
    for path in yaml_files(&providers) {
        let location = relative(root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for provider in sequence(&document, "providers") {
            let id = string_at(provider, "id").unwrap_or_default();
            let token = string_at(provider, "identity_token");
            let by_provider = string_sequence(provider, "schemas")
                .iter()
                .any(|schema| identified.contains(schema));
            if !by_provider {
                continue;
            }
            for target in string_sequence(provider, "targets") {
                claims.entry(target).or_default().push((
                    id.clone(),
                    location.clone(),
                    token.clone(),
                ));
            }
        }
    }

    let mut problems = Vec::new();
    for (target, entries) in claims {
        if entries.len() < 2 {
            continue;
        }
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (id, location, token) in &entries {
            let Some(token) = token else {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` is one of {} providers of `{target}`, whose schema identifies an \
                         object by `provider`, and it declares no `identity_token`. Without one \
                         the registry cannot send an action to the provider a record names, and \
                         the first available one would act on it (ADR-0559)",
                        entries.len()
                    ),
                });
                continue;
            };
            if let Some(other) = seen.insert(token.clone(), id.clone()) {
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "`{id}` and `{other}` both claim `{target}` and both declare the identity \
                         token `{token}`, so a record naming it says nothing about which of them \
                         made it (ADR-0559)"
                    ),
                });
            }
        }
    }
    problems
}

/// The ids of the schemas whose identity begins with, or contains, a `provider` field.
fn schema_identity_by_provider(root: &Path) -> BTreeSet<String> {
    let schemas = root.join("docs").join("contracts").join("schemas");
    let mut identified = BTreeSet::new();
    for path in yaml_files(&schemas) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        let Some(id) = string_at(&document, "id") else {
            continue;
        };
        if string_sequence(&document, "identity")
            .iter()
            .any(|field| field == "provider")
        {
            identified.insert(id);
        }
    }
    identified
}

/// The spatial types, as a reader-friendly list.
fn names(types: &BTreeSet<ono_spatial_core::SpatialType>) -> String {
    types
        .iter()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// §42.1: the claimed tier may be weaker than every served type allows, never stronger.
fn check_identity_claim(
    location: &str,
    id: &str,
    claims: &Yaml,
    served: &BTreeSet<ono_spatial_core::SpatialType>,
) -> Vec<Problem> {
    use ono_spatial_core::IdentityTier;
    let Some(text) = string_at(claims, "identity_strategy") else {
        return Vec::new();
    };
    let Some(claimed) = IdentityTier::from_name(&text) else {
        return vec![Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` claims the identity strategy `{text}`, which is not one of the three \
                 tiers of spec v0.4 §10.1"
            ),
        }];
    };
    // `IdentityTier` is ordered strongest first, so the weakest ceiling is the largest value.
    let Some(ceiling) = served.iter().map(|kind| kind.identity_tier()).max() else {
        return Vec::new();
    };
    if claimed < ceiling {
        return vec![Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` claims `{claimed}` identity, but it serves {} and the weakest of those \
                 allows only `{ceiling}`. A provider may claim a weaker identity than its types \
                 allow, never a stronger one (spec v0.4 §10.1, §42.1)",
                names(served)
            ),
        }];
    }
    Vec::new()
}

/// §11.3: the declared chain `up` follows is the chain the shell follows.
fn check_parent_claim(
    location: &str,
    id: &str,
    claims: &Yaml,
    served: &BTreeSet<ono_spatial_core::SpatialType>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let Some(declared) = claims.get("canonical_parent") else {
        return problems;
    };
    let entries: BTreeMap<String, Vec<String>> = declared
        .as_mapping()
        .map(|mapping| {
            mapping
                .iter()
                .filter_map(|(key, value)| {
                    let key = key.as_str()?.to_owned();
                    let chain = value
                        .as_sequence()
                        .map(|list| {
                            list.iter()
                                .filter_map(|entry| entry.as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default();
                    Some((key, chain))
                })
                .collect()
        })
        .unwrap_or_default();

    let expected: BTreeMap<String, Vec<String>> = served
        .iter()
        .map(|kind| (kind.as_str().to_owned(), parent_chain(*kind)))
        .collect();

    for (kind, chain) in &expected {
        match entries.get(kind) {
            Some(declared) if declared == chain => {}
            Some(declared) => problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares the canonical parent of a {kind} as {declared:?}; `up` \
                     follows {chain:?} (spec v0.4 §11.3)"
                ),
            }),
            None => problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` serves {kind} objects but declares no canonical parent for them \
                     (spec v0.4 §42)"
                ),
            }),
        }
    }
    for kind in entries.keys() {
        if !expected.contains_key(kind) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares a canonical parent for {kind}, which none of its targets \
                     names (spec v0.4 §42)"
                ),
            });
        }
    }
    problems
}

/// The chain `up` follows for `kind`: its canonical-parent relations, then the collection space
/// it falls back to (§11.3).
fn parent_chain(kind: ono_spatial_core::SpatialType) -> Vec<String> {
    ono_spatial_core::parent_rules(kind)
        .iter()
        .map(|rule| rule.relation.to_owned())
        .chain(ono_spatial_core::space::collection_for(kind).map(|space| space.id.to_owned()))
        .collect()
}

/// §32, §42.3: a declared relation exists and touches a type the provider serves.
fn check_relation_claim(
    location: &str,
    id: &str,
    claims: &Yaml,
    served: &BTreeSet<ono_spatial_core::SpatialType>,
    relations: &BTreeSet<String>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for name in string_sequence(claims, "relationships") {
        if !relations.contains(&name) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` claims the relation `{name}`, which \
                     docs/contracts/spatial/relations.yaml does not declare"
                ),
            });
            continue;
        }
        let Some(spec) = ono_spatial_core::relation::spec(&name) else {
            continue;
        };
        if !served
            .iter()
            .any(|kind| kind.is_a(spec.source) || kind.is_a(spec.target))
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` claims the relation `{name}`, which runs between {} and {}; it \
                     serves neither (spec v0.4 §42.3)",
                    spec.source, spec.target
                ),
            });
        }
    }
    problems
}

/// §35.2, §42.4, §32.1: the state, freshness and cost vocabularies.
fn check_state_claims(
    location: &str,
    id: &str,
    claims: &Yaml,
    freshness: &BTreeSet<String>,
) -> Vec<Problem> {
    use ono_spatial_core::{CostClass, neighborhood::PermissionState};
    let mut problems = Vec::new();

    if let Some(declared) = string_at(claims, "freshness")
        && !freshness.contains(&declared)
    {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` claims the freshness strategy `{declared}`, which \
                 docs/contracts/spatial/spatial.yaml does not declare"
            ),
        });
    }
    if let Some(declared) = string_at(claims, "cost_class")
        && CostClass::from_name(&declared).is_none()
    {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` claims the cost class `{declared}`, which is not one of the classes of \
                 spec v0.4 §32.1"
            ),
        });
    }
    if claims.get("events").is_some_and(|value| !value.is_bool()) {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!("`{id}` must answer `events` with a boolean (spec v0.4 §42)"),
        });
    }

    let states = string_sequence(claims, "permissions");
    if states.is_empty() {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` names no permission state it can report; §42.4 requires denied \
                 information to have somewhere to go other than an empty collection"
            ),
        });
    }
    for state in &states {
        if PermissionState::from_name(state).is_none() {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` claims the permission state `{state}`, which is not one of the six \
                     of spec v0.4 §35.2"
                ),
            });
        }
    }
    problems
}

/// §26, §42: a landmark metric is a field of a schema the provider declares.
fn check_metric_claim(
    location: &str,
    id: &str,
    claims: &Yaml,
    provider: &Yaml,
    fields: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let known: BTreeSet<&String> = string_sequence(provider, "schemas")
        .iter()
        .filter_map(|schema| fields.get(schema))
        .flatten()
        .collect();
    let metrics = string_sequence(claims, "landmark_metrics");
    if metrics.is_empty() {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!(
                "`{id}` names no landmark-relevant metric; §42 requires the claim, and §26 \
                 builds every landmark rule from one"
            ),
        });
    }
    for metric in &metrics {
        if !known.contains(metric) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` claims the landmark metric `{metric}`, which is not a field of any \
                     schema it declares"
                ),
            });
        }
    }
    problems
}

/// The field names of every schema under `docs/contracts/schemas/`, by schema id.
fn schema_fields(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    yaml_files(&root.join("docs").join("contracts").join("schemas"))
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
            Some((
                string_at(&document, "id")?,
                mapping_keys(&document, "fields"),
            ))
        })
        .collect()
}

// --- KUANG/11 contracts ↔ the runtime that serves them (spec §36.5, §31.7) ---------------------

/// A minimal `kuang-package/1` manifest, into which one section is probed.
///
/// It carries exactly the sections spec §31.7 makes mandatory, so a probe of any other section
/// fails on the probed key and on nothing else.
const PROBE_MANIFEST: &str = "\
format: kuang-package/1
package:
  id: dev.example.probe
  name: probe
  version: 0.1.0
  description: A manifest the contract check probes with.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: \">=11.1 <12\"
  ono_language: \">=0.2\"
  platforms: [linux-amd64]
roles: [provider]
network:
  outbound: none
";

/// A name no manifest section declares, used to make the parser list the ones it accepts.
const PROBE_KEY: &str = "zz-probe-key";

/// Holds `docs/contracts/kuang/` against `crates/ono-kuang-*` (spec §36.5).
///
/// The seven KUANG/11 contracts are the public surface of the extension runtime, and until this
/// existed they reached `spec-check` only through the generic sweep — which proves they are
/// non-empty valid YAML and nothing else. Every other registry under `docs/contracts/` is held against
/// the code that serves it; this is that check for the last one.
///
/// Five of the seven can be compared exactly today: the capability families, the error taxonomy,
/// the lifecycle states, the manifest's closed sections, and the field names a contribution
/// declares (ADR-0587). `protocol.v1.yaml` and `assistants.v1.yaml` describe surfaces this build
/// implements in part; checking them is later work rather than a check that would pass by not
/// looking.
#[must_use]
pub fn check_kuang_contracts(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("kuang");
    if !directory.is_dir() {
        return Vec::new();
    }
    let read = |name: &str| -> Option<(String, Yaml)> {
        let path = directory.join(name);
        let text = std::fs::read_to_string(&path).ok()?;
        let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
        Some((relative(root, &path), document))
    };
    let mut problems = Vec::new();
    if let Some((location, document)) = read("capabilities.v1.yaml") {
        problems.extend(check_kuang_capabilities(&location, &document));
    }
    if let Some((location, document)) = read("errors.v1.yaml") {
        problems.extend(check_kuang_errors(&location, &document));
    }
    if let Some((location, document)) = read("lifecycle.v1.yaml") {
        problems.extend(check_kuang_lifecycle(&location, &document));
    }
    if let Some((location, document)) = read("manifest.v1.yaml") {
        problems.extend(check_kuang_manifest(&location, &document));
    }
    if let Some((location, document)) = read("contributions.v1.yaml") {
        problems.extend(check_kuang_contributions(&location, &document));
    }
    if let Some((location, document)) = read("permissions.v1.yaml") {
        problems.extend(check_kuang_permissions(&location, &document));
    }
    problems
}

/// The permission layer's class table against the runtime that classifies (K11P §7, ADR-0600).
///
/// A family the contract classifies differently from `consent_class`, `minimum_risk`,
/// `default_kind` or `family_title` is the drift a user would meet as a prompt that says one
/// thing and a broker that does another; and a family either side forgets is a capability with
/// no human projection at all.
fn check_kuang_permissions(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::{
        Capability, ConsentClass, PermissionKind, PermissionPhase, PermissionRisk, ScopeTemplate,
        consent_class, default_kind, family_title, minimum_risk,
    };

    let mut problems = Vec::new();
    let problem = |detail: String| Problem {
        location: location.to_owned(),
        detail,
    };
    let declared_words = |key: &str| -> BTreeSet<String> {
        sequence(document, key)
            .into_iter()
            .filter_map(|entry| string_at(entry, "id"))
            .collect()
    };
    for (key, runtime) in [
        (
            "kinds",
            PermissionKind::ALL
                .iter()
                .map(|kind| kind.id().to_owned())
                .collect::<BTreeSet<_>>(),
        ),
        (
            "phases",
            PermissionPhase::ALL
                .iter()
                .map(|phase| phase.id().to_owned())
                .collect(),
        ),
        (
            "risks",
            PermissionRisk::ALL
                .iter()
                .map(|risk| risk.id().to_owned())
                .collect(),
        ),
        (
            "classes",
            ConsentClass::ALL
                .iter()
                .map(|class| class.id().to_owned())
                .collect(),
        ),
    ] {
        let declared = declared_words(key);
        for word in declared.difference(&runtime) {
            problems.push(problem(format!(
                "`{key}` declares `{word}` and the runtime has no such value"
            )));
        }
        for word in runtime.difference(&declared) {
            problems.push(problem(format!(
                "the runtime carries the {key} value `{word}` and the contract declares it nowhere"
            )));
        }
    }

    let mut classified = BTreeSet::new();
    for family in sequence(document, "families") {
        let Some(id) = string_at(family, "id") else {
            continue;
        };
        classified.insert(id.clone());
        let Some(capability) = Capability::from_id(&id) else {
            problems.push(problem(format!(
                "`{id}` is classified and `ono_kuang_protocol::Capability` has no such family"
            )));
            continue;
        };
        let expect = |field: &str, actual: String| -> Option<Problem> {
            let declared = string_at(family, field)?;
            (declared != actual).then(|| {
                problem(format!(
                    "`{id}` declares {field} `{declared}` and the runtime derives `{actual}`"
                ))
            })
        };
        problems.extend(expect(
            "class",
            consent_class(capability, None).id().to_owned(),
        ));
        problems.extend(expect(
            "risk",
            minimum_risk(capability, None).id().to_owned(),
        ));
        problems.extend(expect(
            "kind",
            default_kind(capability, None).id().to_owned(),
        ));
        problems.extend(expect("title", family_title(capability).to_owned()));
        let bounded = Some(ScopeTemplate::PackageContributions);
        problems.extend(expect(
            "bounded_class",
            consent_class(capability, bounded.as_ref()).id().to_owned(),
        ));
        problems.extend(expect(
            "bounded_risk",
            minimum_risk(capability, bounded.as_ref()).id().to_owned(),
        ));
        problems.extend(expect(
            "bounded_kind",
            default_kind(capability, bounded.as_ref()).id().to_owned(),
        ));
    }
    for capability in Capability::ALL {
        if !classified.contains(capability.id()) {
            problems.push(problem(format!(
                "the runtime classifies `{}` and the contract's `families` table does not list it",
                capability.id()
            )));
        }
    }
    problems
}

/// The fields a contribution declares, against the wire shapes that carry them.
///
/// This check exists because its absence cost something. `contributions.v1.yaml` gave a command
/// contribution `selectors` and `options` from the day it was written, and
/// `CommandContribution` had neither; the contract and the code disagreed for a whole tranche
/// while every other registry under `docs/contracts/` was held against its implementation, and a
/// package that wrote the documented field had it silently dropped. A published field name that
/// nothing reads is the exact drift spec §36.5 names (ADR-0587).
///
/// The comparison is over serde's own field names, taken from a fully populated instance, so it
/// sees what the wire sees rather than what a struct definition looks like. `provider` is the one
/// documented field that is deliberately absent from both shapes: the host sets it at
/// registration and a package may not send it (spec §31.64).
fn check_kuang_contributions(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::{CommandContribution, ParameterContribution, TargetContribution};

    let parameter = ParameterContribution {
        name: "example".to_owned(),
        declared_type: "int".to_owned(),
        doc: "An example.".to_owned(),
        repeatable: false,
        optional_value: false,
        default: Some(serde_json::Value::from(1)),
    };
    let command = CommandContribution {
        id: "dev.example.p.command.c".to_owned(),
        verb: "get".to_owned(),
        target: "thing".to_owned(),
        summary: "A thing.".to_owned(),
        input: Some("null".to_owned()),
        output: "stream<int>".to_owned(),
        capabilities: vec!["clock.read".to_owned()],
        argument_mode: "expression".to_owned(),
        selectors: vec![parameter.clone()],
        options: vec![parameter.clone()],
        risk: Some("read".to_owned()),
        examples: vec!["get thing".to_owned()],
        // The non-default, for the same reason `answer` below is: an absent `action` is not on
        // the wire, and the check is about the fields that are (ADR-0595).
        action: Some(ono_kuang_protocol::ActionContribution::default()),
    };
    let target = TargetContribution {
        name: "thing".to_owned(),
        schema: "dev.example.p.thing/1".to_owned(),
        summary: "A thing.".to_owned(),
        identity_doc: "Its id.".to_owned(),
        options: vec![parameter.clone()],
        // Deliberately the non-default: `answer` is skipped when it is `bounded`, so a fixture
        // that took the default would carry no field and this check would pass over it.
        answer: ono_kuang_protocol::Answer::Unbounded,
        // Likewise non-default (ADR-0596, ADR-0597).
        roles: vec!["workload".to_owned()],
        parent: Some("dev.example.p.container/1".to_owned()),
    };
    // `provider` is documented and deliberately not a wire field; `origin` is not documented at
    // all, for the same reason (spec §31.64: the host sets both).
    let host_set = ["provider"];
    [
        ("command", wire_fields(&command)),
        ("target", wire_fields(&target)),
        ("parameter", wire_fields(&parameter)),
    ]
    .into_iter()
    .flat_map(|(section, carried)| {
        let Some(block) = document.get(section) else {
            return vec![Problem {
                location: location.to_owned(),
                detail: format!("declares no `{section}` block, and the wire carries one"),
            }];
        };
        let declared: BTreeSet<String> = mapping_keys(block, "fields")
            .into_iter()
            .filter(|field| !host_set.contains(&field.as_str()))
            .collect();
        let mut problems = Vec::new();
        for field in declared.difference(&carried) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{section}.{field}` is published as part of a contribution and no field of \
                     the wire shape carries it, so a package that declares it is ignored"
                ),
            });
        }
        for field in carried.difference(&declared) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the wire shape of a {section} contribution carries `{field}` and \
                     `{section}.fields` does not document it"
                ),
            });
        }
        problems
    })
    .collect()
}

/// The field names serde puts on the wire for one value.
fn wire_fields<T: serde::Serialize>(value: &T) -> BTreeSet<String> {
    serde_json::to_value(value)
        .ok()
        .and_then(|json| {
            json.as_object()
                .map(|fields| fields.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// §31.16's families, their risk, elevation and scope keys, against `Capability`.
fn check_kuang_capabilities(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::Capability;

    let mut problems = Vec::new();
    let mut declared = BTreeSet::new();
    for family in sequence(document, "families") {
        let Some(id) = string_at(family, "id") else {
            continue;
        };
        declared.insert(id.clone());
        let Some(capability) = Capability::from_id(&id) else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` is declared as a capability family and `ono_kuang_protocol::Capability` \
                     has no such variant"
                ),
            });
            continue;
        };
        let kebab = |text: &str| text.to_lowercase();
        if let Some(risk) = string_at(family, "risk")
            && kebab(&format!("{:?}", capability.risk())) != risk
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares risk `{risk}` and the runtime carries `{}`",
                    kebab(&format!("{:?}", capability.risk()))
                ),
            });
        }
        if let Some(elevation) = string_at(family, "elevation")
            && kebab(&format!("{:?}", capability.elevation())) != elevation
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` declares elevation `{elevation}` and the runtime carries `{}`",
                    kebab(&format!("{:?}", capability.elevation()))
                ),
            });
        }
        let served: BTreeSet<&str> = capability.scope_keys().iter().map(|key| key.name).collect();
        let scope = family
            .get("scope")
            .and_then(Yaml::as_mapping)
            .map(|mapping| {
                mapping
                    .iter()
                    .filter_map(|(key, value)| key.as_str().map(|key| (key, value)))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for (key, shape) in &scope {
            let Some(declared_key) = capability
                .scope_keys()
                .iter()
                .find(|declared| declared.name == *key)
            else {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}` declares the scope key `{key}` and the runtime's family has none"
                    ),
                });
                continue;
            };
            if let Some(enforcement) = string_at(shape, "enforcement")
                && format!("{:?}", declared_key.enforcement).to_lowercase() != enforcement
            {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "`{id}.{key}` declares enforcement `{enforcement}` and the runtime \
                         enforces it as `{}`",
                        format!("{:?}", declared_key.enforcement).to_lowercase()
                    ),
                });
            }
        }
        for key in served {
            if !scope.iter().any(|(declared, _)| *declared == key) {
                problems.push(Problem {
                    location: location.to_owned(),
                    detail: format!(
                        "the runtime scopes `{id}` by `{key}` and the contract declares no such key"
                    ),
                });
            }
        }
    }
    for capability in Capability::ALL {
        if !declared.contains(capability.id()) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the runtime carries the capability family `{}` and the contract declares it \
                     nowhere",
                    capability.id()
                ),
            });
        }
    }
    problems
}

/// §31.79's taxonomy against `KuangErrorCode`.
fn check_kuang_errors(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::KuangErrorCode;

    let mut problems = Vec::new();
    let mut declared = BTreeSet::new();
    for entry in sequence(document, "errors") {
        let (Some(code), Some(name)) = (string_at(entry, "code"), string_at(entry, "name")) else {
            continue;
        };
        declared.insert(name.clone());
        let Some(known) = KuangErrorCode::from_name(&name) else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!("`{name}` is declared and `KuangErrorCode` has no such condition"),
            });
            continue;
        };
        if known.code() != code {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{name}` is declared as `{code}` and the runtime renders it `{}`",
                    known.code()
                ),
            });
        }
        if let Some(kind) = string_at(entry, "kind")
            && format!("{:?}", known.kind()).to_lowercase() != kind
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{name}` is declared kind `{kind}` and the runtime classifies it `{}`",
                    format!("{:?}", known.kind()).to_lowercase()
                ),
            });
        }
    }
    for code in KuangErrorCode::ALL {
        if !declared.contains(code.name()) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the runtime raises `{}` and the contract declares it nowhere",
                    code.name()
                ),
            });
        }
    }
    problems
}

/// §31.8's states against `PluginState`.
fn check_kuang_lifecycle(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::PluginState;

    let mut problems = Vec::new();
    let mut declared: BTreeSet<String> = BTreeSet::new();
    for state in sequence(document, "states") {
        let Some(id) = string_at(state, "id") else {
            continue;
        };
        declared.insert(id.clone());
        let Some(known) = PluginState::ALL.iter().find(|known| known.as_str() == id) else {
            continue;
        };
        if let Some(Yaml::Bool(ran)) = state.get("code_has_run")
            && *ran != known.code_has_run()
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` is declared with `code_has_run: {ran}` and the runtime answers `{}` \
                     (spec §31.8)",
                    known.code_has_run()
                ),
            });
        }
    }
    let served: BTreeSet<String> = PluginState::ALL
        .iter()
        .map(|state| state.as_str().to_owned())
        .collect();
    for state in declared.difference(&served) {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!("`{state}` is a declared package state and `PluginState` has none"),
        });
    }
    for state in served.difference(&declared) {
        problems.push(Problem {
            location: location.to_owned(),
            detail: format!("`PluginState` carries `{state}` and the contract declares it nowhere"),
        });
    }
    problems
}

/// §31.7's closed sections against the fields the package parser accepts.
///
/// The parser is the authority on its own field names, and it is asked rather than mirrored: a
/// section probed with a key nothing declares answers with the list of keys it does accept, so
/// the comparison needs no second copy of the manifest shape to go stale.
fn check_kuang_manifest(location: &str, document: &Yaml) -> Vec<Problem> {
    let mut problems = Vec::new();
    for section in sequence(document, "sections") {
        let Some(name) = string_at(section, "name") else {
            continue;
        };
        let declared: BTreeSet<String> = section
            .get("fields")
            .and_then(Yaml::as_mapping)
            .map(|mapping| {
                mapping
                    .keys()
                    .filter_map(|key| key.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if declared.is_empty() {
            continue;
        }
        let Some(accepted) = manifest_section_fields(&name) else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the contract declares `{name}` as a closed section and the package parser \
                     does not model it, so an unknown key in it cannot fail closed (spec §31.7)"
                ),
            });
            continue;
        };
        for field in declared.difference(&accepted) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{name}.{field}` is declared and the package parser refuses it as an unknown \
                     field"
                ),
            });
        }
        for field in accepted.difference(&declared) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "the package parser accepts `{name}.{field}` and the contract declares it \
                     nowhere"
                ),
            });
        }
    }
    problems
}

/// Which keys the package parser accepts in `section`, asked of the parser itself.
///
/// `None` when the section is not a closed struct — the parser then has no list to give, which
/// is itself the finding above.
fn manifest_section_fields(section: &str) -> Option<BTreeSet<String>> {
    let mut manifest: Yaml = serde_yaml_ng::from_str(PROBE_MANIFEST).ok()?;
    let mapping = manifest.as_mapping_mut()?;
    let key = Yaml::String(section.to_owned());
    let entry = mapping
        .entry(key)
        .or_insert_with(|| Yaml::Mapping(serde_yaml_ng::Mapping::new()));
    if !entry.is_mapping() {
        *entry = Yaml::Mapping(serde_yaml_ng::Mapping::new());
    }
    entry
        .as_mapping_mut()?
        .insert(Yaml::String(PROBE_KEY.to_owned()), Yaml::Number(1.into()));
    let document = serde_yaml_ng::to_string(&manifest).ok()?;
    let error = ono_kuang_protocol::Manifest::parse(&document).err()?;
    let message = error.message();
    // serde writes "expected one of `a`, `b`" for three or more and "expected `a` or `b`" for
    // two; the backticked names are the same either way.
    let listed = message.split(", expected ").nth(1)?;
    let fields: BTreeSet<String> = listed
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    (!fields.is_empty()).then_some(fields)
}

/// Holds `docs/contracts/hardening/` against the runtime that serves it (v0.4.1 §52.2, §52.3).
///
/// §52.1 asks for the hardening policy data as machine-readable registries rather than prose-only
/// constants, and §52.2 for one source of truth behind the runtime defaults, the generated
/// documentation and the tests. A registry nothing is compared against is a second copy that
/// agrees today; this is the comparison.
///
/// Today the directory holds one registry, `kuang_confinement_controls.yaml`. The other six of
/// §52.1 arrive with the phases that need them, and a missing registry is not an error
/// (AGENTS.md §14).
#[must_use]
pub fn check_hardening_contracts(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("hardening");
    if !directory.is_dir() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let read = |name: &str| -> Option<(String, Yaml)> {
        let path = directory.join(name);
        let text = std::fs::read_to_string(&path).ok()?;
        // The generic sweep already reports a file that is not valid YAML, with the parse error.
        let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
        Some((relative(root, &path), document))
    };

    if let Some((location, document)) = read("kuang_confinement_controls.yaml") {
        problems.extend(check_confinement_controls(&location, &document));
    }
    if let Some((location, document)) = read("streaming_classification.yaml") {
        problems.extend(check_streaming_classification(root, &location, &document));
    }
    if let Some((location, document)) = read("limits.yaml") {
        problems.extend(check_limits_registry(&location, &document));
    }
    if let Some((location, document)) = read("cost_classes.yaml") {
        problems.extend(check_cost_classes(&location, &document));
    }
    if let Some((location, document)) = read("remote_trust.yaml") {
        problems.extend(check_remote_trust_boundaries(root, &location, &document));
    }
    problems.extend(check_security_boundaries(root));
    problems.extend(check_dispatch_paths(root));
    problems.extend(check_refusals(root));
    problems.extend(check_registry_inventory(root));
    problems.extend(check_remote_limits(root));
    problems.extend(check_authorization_fixtures(root));
    problems.extend(crate::perf::check_registries(root));
    // v0.7's recorded relative baseline holds against the tolerance it states (ADR-1386).
    problems.extend(crate::perf::relative::check(root));
    problems
}

/// Holds the `boundary` each of v0.4.1 §51.3's six remote trust concepts carries against §6.1.
///
/// The registry was written before the inventory existed and said so in its header: *"§6.1's
/// inventory is owed by its own issue; this is the join key."* This is the join.
fn check_remote_trust_boundaries(root: &Path, location: &str, document: &Yaml) -> Vec<Problem> {
    let declared = declared_boundaries(root);
    if declared.is_empty() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for row in sequence(document, "concepts") {
        // `boundary: null` is how a concept says it is metadata rather than a boundary.
        let Some(boundary) = string_at(row, "boundary").filter(|value| value != "null") else {
            continue;
        };
        if !declared.contains(&boundary) {
            let id = string_at(row, "concept").unwrap_or_else(|| "a concept".to_owned());
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "`{id}` belongs to the boundary `{boundary}`, which \
                     `docs/contracts/hardening/security_boundaries.yaml` does not declare (v0.4.1 §6.1)"
                ),
            });
        }
    }
    problems
}

/// v0.4.1 §34.2's four acquisition classes against the implementation that reports them.
///
/// §34.2: *"The class MUST be machine-readable."* A registry that drifted from the enum would be
/// machine-readable and wrong, which is worse than a comment — §34.3's request path and §33.3's
/// refusal both key off the class, so a caller acting on the registry would be acting on a name
/// the shell does not use.
fn check_cost_classes(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_spatial_core::{AcquisitionCost, CostClass};

    let mut problems = Vec::new();
    let problem = |detail: String| Problem {
        location: location.to_owned(),
        detail,
    };

    let mut declared = BTreeSet::new();
    for entry in sequence(document, "classes") {
        let Some(id) = string_at(entry, "id") else {
            problems.push(problem("a cost class row names no `id`".to_owned()));
            continue;
        };
        declared.insert(id.clone());
        let Some(class) = AcquisitionCost::from_name(&id) else {
            problems.push(problem(format!(
                "`{id}` is declared as an acquisition cost class and \
                 `ono_spatial_core::AcquisitionCost` has no such variant (v0.4.1 §34.2)"
            )));
            continue;
        };
        let weight = entry.get("weight").and_then(Yaml::as_u64);
        if weight != Some(class.weight()) {
            problems.push(problem(format!(
                "`{id}` has weight {weight:?} in the registry and {} in the implementation; \
                 v0.4.1 §34.1 makes the class an input to the estimate, so one number decides it",
                class.weight()
            )));
        }
    }
    for class in AcquisitionCost::ALL {
        if !declared.contains(class.as_str()) {
            problems.push(problem(format!(
                "`{}` is an acquisition cost class the implementation reports and the registry \
                 does not declare (v0.4.1 §34.2)",
                class.as_str()
            )));
        }
    }

    let mut mapped = BTreeSet::new();
    for entry in sequence(document, "planner_classes") {
        let (Some(id), Some(reports)) = (string_at(entry, "id"), string_at(entry, "reports"))
        else {
            problems.push(problem(
                "a planner class row names no `id` or no `reports`".to_owned(),
            ));
            continue;
        };
        mapped.insert(id.clone());
        let Some(planner) = CostClass::from_name(&id) else {
            problems.push(problem(format!(
                "`{id}` is declared as a planner cost class and `ono_spatial_core::CostClass` has \
                 no such variant"
            )));
            continue;
        };
        if planner.acquisition().as_str() != reports {
            problems.push(problem(format!(
                "`{id}` is declared as reporting `{reports}` and the implementation reports \
                 `{}` (v0.4.1 §34.2)",
                planner.acquisition().as_str()
            )));
        }
    }
    for planner in CostClass::ALL {
        if !mapped.contains(planner.as_str()) {
            problems.push(problem(format!(
                "`{}` is a planner cost class the registry does not map onto one of v0.4.1 \
                 §34.2's four",
                planner.as_str()
            )));
        }
    }

    let budget = document
        .get("interactive_budget")
        .and_then(|row| row.get("units"))
        .and_then(Yaml::as_u64);
    if budget != Some(ono_spatial_query::INTERACTIVE_BUDGET) {
        problems.push(problem(format!(
            "the interactive budget is {budget:?} in the registry and {} in the implementation; \
             v0.4.1 §33.3's refusal is measured against one number",
            ono_spatial_query::INTERACTIVE_BUDGET
        )));
    }
    problems
}

/// v0.4.1 Appendix E's matrix against the command registry and `ono_command::ExecutionClass`.
///
/// Appendix E closes with the sentence this check exists to enforce: *"If a command cannot be
/// placed in this matrix, its execution semantics are underspecified and MUST be resolved before
/// release."* So a stream-consuming command that names no class is a problem, a class the
/// implementation does not know is a problem, and a class whose two properties disagree between
/// the registry and the implementation is a problem.
fn check_streaming_classification(root: &Path, location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_command::ExecutionClass;

    let mut problems = Vec::new();
    let problem = |detail: String| Problem {
        location: location.to_owned(),
        detail,
    };

    let mut declared = BTreeSet::new();
    for entry in sequence(document, "classes") {
        let Some(id) = string_at(entry, "id") else {
            continue;
        };
        declared.insert(id.clone());
        let Some(class) = ExecutionClass::from_id(&id) else {
            problems.push(problem(format!(
                "`{id}` is declared as an execution class and `ono_command::ExecutionClass` has \
                 no such variant, so no command can be placed in it (v0.4.1 Appendix E, §52.3)"
            )));
            continue;
        };
        for (field, implemented) in [
            ("requires_finite_input", class.requires_finite_input()),
            ("may_materialize", class.may_materialize()),
        ] {
            let registered = entry.get(field).and_then(Yaml::as_bool);
            if registered != Some(implemented) {
                problems.push(problem(format!(
                    "`{id}` has {field} {registered:?} in the registry and {implemented} in the \
                     implementation; Appendix E fixes one answer per class"
                )));
            }
        }
    }
    for class in ExecutionClass::ALL {
        if !declared.contains(class.id()) {
            problems.push(problem(format!(
                "`{}` is an execution class the implementation knows and the registry does not \
                 declare (v0.4.1 Appendix E)",
                class.id()
            )));
        }
    }

    let mut placed: BTreeMap<String, String> = BTreeMap::new();
    for entry in sequence(document, "operations") {
        let (Some(command), Some(class)) = (string_at(entry, "command"), string_at(entry, "class"))
        else {
            problems.push(problem(
                "an operation row names no command or no class".to_owned(),
            ));
            continue;
        };
        if !declared.contains(&class) {
            problems.push(problem(format!(
                "`{command}` is placed in `{class}`, which is not one of the eight classes of \
                 v0.4.1 Appendix E"
            )));
        }
        placed.insert(command, class);
    }

    // Every command that consumes a stream is a pipeline operation, and Appendix E requires every
    // one of them to be placeable. The contracts are the list, so the list cannot go stale.
    let commands = root.join("docs").join("contracts").join("commands");
    let Ok(entries) = std::fs::read_dir(&commands) else {
        return problems;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yaml")
        })
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for command in sequence(&document, "commands") {
            let Some(id) = string_at(command, "id") else {
                continue;
            };
            let consumes_stream = string_at(command, "input")
                .is_some_and(|input| input.starts_with("stream<") || input.starts_with("stream "));
            let stated = string_at(command, "execution");
            match (consumes_stream, placed.get(&id), stated.as_ref()) {
                (true, None, _) => problems.push(problem(format!(
                    "`{id}` consumes a stream and this matrix does not place it; v0.4.1 \
                     Appendix E: \"If a command cannot be placed in this matrix, its execution \
                     semantics are underspecified and MUST be resolved before release\""
                ))),
                (_, Some(class), Some(contract)) if class != contract => {
                    problems.push(problem(format!(
                        "`{id}` is `{class}` in this matrix and `{contract}` in its contract"
                    )));
                }
                (_, Some(class), None) => problems.push(problem(format!(
                    "`{id}` is placed in `{class}` here and its contract declares no \
                     `execution:`, so nothing the shell runs reads the classification"
                ))),
                _ => {}
            }
        }
    }
    problems
}

/// v0.4.1 §55.1 and Appendix A's limits against the shell's own settings catalogue.
///
/// §52.2: *"A number such as `max_connections = 32` MUST not be independently typed into five
/// files if one contract can generate the others."* The bidirectional comparison against
/// `ono_cli::settings::CATALOGUE` is a test rather than a gate check, because `xtask` does not
/// depend on `ono-cli`; what the gate checks here is that the registry is internally coherent, so
/// the test has something well-formed to compare against.
fn check_limits_registry(location: &str, document: &Yaml) -> Vec<Problem> {
    let mut problems = Vec::new();
    let problem = |detail: String| Problem {
        location: location.to_owned(),
        detail,
    };
    let mut seen = BTreeSet::new();
    for entry in sequence(document, "limits") {
        let Some(key) = string_at(entry, "key") else {
            problems.push(problem("a limit row names no key".to_owned()));
            continue;
        };
        if !key.starts_with("limits.") {
            problems.push(problem(format!(
                "`{key}` is declared as a runtime limit and v0.4.1 §55.1 spells every one of them \
                 `limits.<name>`"
            )));
        }
        if !seen.insert(key.clone()) {
            problems.push(problem(format!("`{key}` is declared twice")));
        }
        let number = |field: &str| entry.get(field).and_then(Yaml::as_u64);
        let (Some(default), Some(min), Some(max)) =
            (number("default"), number("min"), number("max"))
        else {
            problems.push(problem(format!(
                "`{key}` does not carry a default, a minimum and a maximum as whole numbers; \
                 v0.4.1 §55.2 range-checks every limit and Appendix A expresses each in integer \
                 base units"
            )));
            continue;
        };
        if min > max {
            problems.push(problem(format!("`{key}` has a minimum above its maximum")));
        }
        if default < min || default > max {
            problems.push(problem(format!(
                "`{key}` defaults to {default}, outside its own permitted range {min}..={max}; a \
                 default a user cannot restore is not a default"
            )));
        }
        if string_at(entry, "enforced_by").is_none() {
            problems.push(problem(format!(
                "`{key}` does not say what enforces it. `pending` is an answer; silence lets a \
                 reader infer an effect the key does not have (v0.4.1 §52.3)"
            )));
        }
    }
    problems
}

/// v0.4.1 §16.4's central table against `ono_kuang_protocol::confinement`.
fn check_confinement_controls(location: &str, document: &Yaml) -> Vec<Problem> {
    use ono_kuang_protocol::{Control, ExecutionTier, Requirement};

    let mut problems = Vec::new();
    let problem = |detail: String| Problem {
        location: location.to_owned(),
        detail,
    };

    let mut declared = BTreeSet::new();
    for entry in sequence(document, "controls") {
        let Some(id) = string_at(entry, "id") else {
            continue;
        };
        declared.insert(id.clone());
        if Control::from_id(&id).is_none() {
            problems.push(problem(format!(
                "`{id}` is declared as a confinement control and \
                 `ono_kuang_protocol::Control` has no such variant, so nothing installs it and \
                 nothing can report on it (v0.4.1 §16.4, §52.3)"
            )));
        }
    }
    for control in Control::ALL {
        if !declared.contains(control.id()) {
            problems.push(problem(format!(
                "the supervisor knows the control `{}` and this table declares it nowhere, so its \
                 requirement is a constant in the code rather than a row an operator can read \
                 (v0.4.1 §16.4, §52.2)",
                control.id()
            )));
        }
    }

    let mut tiers_declared = BTreeSet::new();
    for tier_entry in sequence(document, "tiers") {
        let Some(id) = string_at(tier_entry, "id") else {
            continue;
        };
        tiers_declared.insert(id.clone());
        let Some(tier) = ExecutionTier::from_id(&id) else {
            problems.push(problem(format!(
                "`{id}` is declared as an execution tier and `ono_kuang_protocol::ExecutionTier` \
                 has no such variant (v0.4.1 §17.2)"
            )));
            continue;
        };
        if let Some(available) = tier_entry.get("available").and_then(Yaml::as_bool)
            && available != tier.is_available()
        {
            problems.push(problem(format!(
                "the tier `{id}` is declared `available: {available}` and the runtime reports \
                 `{}`. §17.3 forbids offering a tier whose isolation the implementation does not \
                 install",
                tier.is_available()
            )));
        }
        let mut rows = BTreeSet::new();
        for row in sequence(tier_entry, "controls") {
            let Some(control_id) = string_at(row, "control") else {
                continue;
            };
            let Some(control) = Control::from_id(&control_id) else {
                problems.push(problem(format!(
                    "the tier `{id}` names the control `{control_id}`, which is not a control \
                     this build can install. v0.4.1 §52.3: an unknown control id in a KUANG tier \
                     definition fails the gate"
                )));
                continue;
            };
            rows.insert(control_id.clone());
            if let Some(requirement) = string_at(row, "requirement") {
                let served = tier.requirement(control);
                if requirement != served.as_str() {
                    problems.push(problem(format!(
                        "the tier `{id}` declares `{control_id}` as `{requirement}` and the \
                         supervisor treats it as `{served}`. A control the table calls mandatory \
                         is one v0.4.1 §2.3 says the spawn must not survive"
                    )));
                }
                if Requirement::Mandatory.as_str() != requirement
                    && Requirement::BestEffort.as_str() != requirement
                    && Requirement::NotProvided.as_str() != requirement
                {
                    problems.push(problem(format!(
                        "the tier `{id}` declares `{control_id}` as `{requirement}`, which is not \
                         one of v0.4.1 §16.4's words"
                    )));
                }
            }
            if let Some(failure) = string_at(row, "failure") {
                let served = tier.failure(control);
                if failure != served.as_str() {
                    problems.push(problem(format!(
                        "Appendix D's Failure column for `{control_id}` in `{id}` reads \
                         `{failure}` and the supervisor would do `{served}` instead"
                    )));
                }
            }
        }
        // A tier that declares any control declares all of them: a control omitted from a tier
        // that has a table is a requirement nobody wrote down, which is what §16.4 forbids.
        if !rows.is_empty() {
            for control in Control::ALL {
                if !rows.contains(control.id()) {
                    problems.push(problem(format!(
                        "the tier `{id}` says nothing about the control `{}`, so its requirement \
                         in that tier is unwritten (v0.4.1 §16.4)",
                        control.id()
                    )));
                }
            }
        }
    }
    for tier in ExecutionTier::ALL {
        if !tiers_declared.contains(tier.id()) {
            problems.push(problem(format!(
                "the runtime names the execution tier `{}` and this table declares it nowhere \
                 (v0.4.1 §17.2)",
                tier.id()
            )));
        }
    }
    problems
}

// --- v0.4.1 §54.1: a refusal says which boundary decided ----------------------------------------

/// Holds `docs/contracts/hardening/refusals.yaml` against the errors registries and the crates.
///
/// §54.1 asks that "a refusal should tell the user which boundary made the decision", and §54.2
/// says where: *"Important refusal explanations MUST appear in normal structured errors. Users
/// must not need `RUST_LOG=debug` to understand why a security policy denied them."*
///
/// Four phases each delivered one family of these refusals and each proved its own. The property
/// that spans them is a census, and this is the check that the census is complete and true:
///
/// - every error inside the blocks `covers` declares has a row, so the census cannot be narrowed
///   by deleting one;
/// - every row names an error the registries declare, or is a notice rather than an error;
/// - `decided_by` names a crate that exists, which is §6.2's owning module;
/// - every key in `explains` is attached somewhere in that crate's own sources, so a row cannot
///   claim a field nobody sets — §53.2 forbids string matching for policy, which only works if
///   the field is really there.
///
/// The rendered `says` fragment is asserted where the refusal is constructed rather than here: a
/// gate cannot read a `format!` and know what it produces, and the tests §4.8.12 names run the
/// shell and read the sentence.
#[must_use]
pub fn check_refusals(root: &Path) -> Vec<Problem> {
    let path = root
        .join("docs")
        .join("contracts")
        .join("hardening")
        .join("refusals.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        // A missing registry is not an error before the phase that writes it (AGENTS.md §14).
        return Vec::new();
    };
    let location = relative(root, &path);
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        // The generic sweep already reports a file that is not valid YAML, with the parse error.
        return Vec::new();
    };
    let problem = |detail: String| Problem {
        location: location.clone(),
        detail,
    };

    let declared = declared_error_names(root);
    let boundaries = declared_boundaries(root);
    let mut covered: BTreeSet<String> = BTreeSet::new();
    let mut problems = Vec::new();

    for row in sequence(&document, "refusals") {
        // `error: null` is how a row says it describes a notice rather than an error, so the
        // absent value and the explicit null have to read the same.
        let error = row.get("error").and_then(Yaml::as_str).map(str::to_owned);
        let subject = error
            .clone()
            .or_else(|| string_at(row, "notice").map(|notice| format!("the `{notice}` notice")))
            .unwrap_or_else(|| "a row with neither `error` nor `notice`".to_owned());

        if let Some(name) = &error {
            covered.insert(name.clone());
            if !declared.contains_key(name) {
                problems.push(problem(format!(
                    "names `{name}`, which neither `docs/contracts/errors.yaml` nor \
                     `docs/contracts/kuang/errors.v1.yaml` declares"
                )));
            }
        }

        let Some(boundary) = string_at(row, "boundary") else {
            problems.push(problem(format!(
                "{subject} names no `boundary`, so it does not say which boundary decided \
                 (v0.4.1 §54.1)"
            )));
            continue;
        };
        if !boundaries.is_empty() && !boundaries.contains(&boundary) {
            problems.push(problem(format!(
                "{subject} names the boundary `{boundary}`, which \
                 `docs/contracts/hardening/security_boundaries.yaml` does not declare (v0.4.1 §6.1)"
            )));
        }

        let Some(owner) = string_at(row, "decided_by") else {
            problems.push(problem(format!(
                "{subject} names no `decided_by`; v0.4.1 §6.2 gives every boundary one owning \
                 crate responsible for enforcing it"
            )));
            continue;
        };
        let sources = root.join("crates").join(&owner).join("src");
        if !sources.is_dir() {
            problems.push(problem(format!(
                "{subject} is decided by `{owner}`, and `crates/{owner}/src` does not exist"
            )));
            continue;
        }
        let explains = string_sequence(row, "explains");
        for key in string_sequence(row, "over_the_wire") {
            if !explains.contains(&key) {
                problems.push(problem(format!(
                    "{subject} sends `{key}` to the refused peer (`over_the_wire`) and does not \
                     list it in `explains`; a key crosses the wire only after it is declared as \
                     explaining the refusal (ADR-1056)"
                )));
            }
        }
        let attached = attached_metadata_keys(&sources);
        for key in explains {
            if !attached.contains(&key) {
                problems.push(problem(format!(
                    "{subject} claims to carry `{key}`, and nothing in `crates/{owner}/src` \
                     attaches it. v0.4.1 §53.2 forbids matching on the message text, so a field a \
                     script is told to read has to exist"
                )));
            }
        }
    }

    for (name, code) in &declared {
        if covered.contains(name) || !is_covered(&document, code) {
            continue;
        }
        problems.push(problem(format!(
            "`{name}` ({code}) is a hardening refusal this registry covers and says nothing \
             about, so nothing states which boundary decided it (v0.4.1 §54.1)"
        )));
    }
    problems
}

/// Whether `code` falls inside the scope `covers` declares.
fn is_covered(document: &Yaml, code: &str) -> bool {
    let Some(covers) = document.get("covers") else {
        return false;
    };
    string_sequence(covers, "prefixes")
        .iter()
        .any(|prefix| code.starts_with(prefix))
        || string_sequence(covers, "codes")
            .iter()
            .any(|named| named == code)
}

/// Every error the two registries declare, as `name -> code`.
fn declared_error_names(root: &Path) -> BTreeMap<String, String> {
    let spec = root.join("docs").join("contracts");
    let mut declared = BTreeMap::new();
    for path in [
        spec.join("errors.yaml"),
        spec.join("kuang").join("errors.v1.yaml"),
    ] {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for entry in sequence(&document, "errors") {
            if let (Some(name), Some(code)) = (string_at(entry, "name"), string_at(entry, "code")) {
                declared.insert(name, code);
            }
        }
    }
    declared
}

/// The metadata keys attached anywhere under `sources`.
///
/// A textual reading of `with_metadata("key", …)`, which is what both error types spell it as.
/// Crude on purpose: the question is whether a claimed field exists at all, and a row naming a
/// key no crate ever sets is the failure worth catching.
fn attached_metadata_keys(sources: &Path) -> BTreeSet<String> {
    let mut text = String::new();
    collect_rust_sources(sources, &mut text);
    let mut keys = BTreeSet::new();
    for (index, _) in text.match_indices("with_metadata(") {
        let trimmed = text[index + "with_metadata(".len()..].trim_start();
        let Some(quoted) = trimmed.strip_prefix('"') else {
            continue;
        };
        if let Some(end) = quoted.find('"') {
            keys.insert(quoted[..end].to_owned());
        }
    }
    keys
}

// --- v0.4.1 §6: the security boundary map (issue #118, ADR-0546) --------------------------------

/// §6.1's table, as this repository holds it: id, input trust, required enforcement.
///
/// Typed from the specification rather than read from the registry, for the same reason the
/// registry exists at all: an inventory nothing independent knows the shape of records what
/// somebody remembered. §6.1 says *"at minimum"*, so a thirteenth boundary is welcome and a
/// missing one of these twelve is a gate failure.
const REQUIRED_BOUNDARIES: [(&str, &str, &str); 12] = [
    (
        "remote.tcp.transport",
        "network",
        "TLS 1.3 + mutual peer proof",
    ),
    (
        "remote.tcp.authorization",
        "authenticated peer",
        "explicit server policy",
    ),
    (
        "remote.ssh.transport",
        "ssh channel",
        "external SSH authentication",
    ),
    ("protocol.frame", "peer bytes", "size/depth/version limits"),
    (
        "provider.query",
        "authorized request",
        "provider capability contract",
    ),
    (
        "provider.act",
        "authorized request",
        "capability + risk/elevation checks",
    ),
    (
        "kuang.native.spawn",
        "package process",
        "manifest + fail-closed confinement",
    ),
    (
        "kuang.protocol",
        "plugin bytes",
        "frame/credit/schema limits",
    ),
    (
        "external.adapter",
        "process output",
        "adapter decoder and schema validation",
    ),
    (
        "pipeline.materialization",
        "value stream",
        "count + byte budget",
    ),
    (
        "release.build",
        "CI inputs",
        "immutable refs + locked dependencies",
    ),
    (
        "release.publish",
        "artifacts",
        "checksum + signature + provenance",
    ),
];

/// Reads `docs/contracts/hardening/security_boundaries.yaml`, or `None` before it exists.
fn boundary_inventory(root: &Path) -> Option<(String, Yaml)> {
    let path = root
        .join("docs")
        .join("contracts")
        .join("hardening")
        .join("security_boundaries.yaml");
    let text = std::fs::read_to_string(&path).ok()?;
    // The generic sweep already reports a file that is not valid YAML, with the parse error.
    let document = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
    Some((relative(root, &path), document))
}

/// Every boundary id the inventory declares.
#[must_use]
pub fn declared_boundaries(root: &Path) -> BTreeSet<String> {
    boundary_inventory(root).map_or_else(BTreeSet::new, |(_, document)| {
        sequence(&document, "boundaries")
            .into_iter()
            .filter_map(|row| string_at(row, "id"))
            .collect()
    })
}

/// Holds v0.4.1 §6.1's boundary inventory against the tree that implements it.
///
/// §6.1 requires the inventory to exist, to name twelve boundaries at minimum with their input
/// trust and required enforcement, to be derivable into documentation, and to be *"referenced by
/// security tests"*. §6.2 requires one owning crate per boundary. §20 says what referencing a
/// security test has to mean: *"A security control is accepted only when there is an automated
/// negative test proving the forbidden behavior is refused."*
///
/// So the check is four questions per row, and the fourth is the one that makes the file
/// evidence rather than a table: does the named test exist, and does it run? A boundary whose
/// proof is `#[ignore]`d has no proof (§65.10).
#[must_use]
pub fn check_security_boundaries(root: &Path) -> Vec<Problem> {
    let Some((location, document)) = boundary_inventory(root) else {
        // A missing registry is not an error before the phase that writes it (AGENTS.md §14).
        return Vec::new();
    };
    let problem = |detail: String| Problem {
        location: location.clone(),
        detail,
    };
    let mut problems = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for row in sequence(&document, "boundaries") {
        let Some(id) = string_at(row, "id") else {
            problems.push(problem("a boundary row declares no `id`".to_owned()));
            continue;
        };
        seen.insert(id.clone());

        if let Some((_, trust, enforcement)) = REQUIRED_BOUNDARIES
            .iter()
            .find(|(required, _, _)| *required == id)
        {
            for (field, required) in [
                ("input_trust", *trust),
                ("required_enforcement", *enforcement),
            ] {
                let stated = string_at(row, field).unwrap_or_default();
                if stated != required {
                    problems.push(problem(format!(
                        "`{id}` states `{field}: {stated}`, and v0.4.1 §6.1 says `{required}`. \
                         The inventory is the machine-readable form of that table, so it carries \
                         the specification's words and says its own in `doc`"
                    )));
                }
            }
        }

        for field in ["input_trust", "required_enforcement", "doc", "spec"] {
            if string_at(row, field).unwrap_or_default().trim().is_empty() {
                problems.push(problem(format!("`{id}` states no `{field}`")));
            }
        }
        // SECURITY.md's table is generated from these words (issue #170, ADR-0932), so a boundary
        // without them would be a blank row on the page a reporter reads first (v0.4.1 §51.4).
        let front_door = row.get("front_door").unwrap_or(&Yaml::Null);
        for field in ["title", "crosses", "enforced"] {
            if string_at(front_door, field)
                .unwrap_or_default()
                .trim()
                .is_empty()
            {
                problems.push(problem(format!(
                    "`{id}` states no `front_door.{field}`, which SECURITY.md's boundary table \
                     is generated from"
                )));
            }
        }

        let Some(owner) = string_at(row, "owner") else {
            problems.push(problem(format!(
                "`{id}` names no `owner`; v0.4.1 §6.2 gives every boundary one owning crate \
                 responsible for enforcing the primary guarantee"
            )));
            continue;
        };
        let owner_root = if owner == "xtask" {
            root.join("xtask")
        } else {
            root.join("crates").join(&owner)
        };
        if owner_root.join("src").is_dir() {
            match string_at(row, "module") {
                None => problems.push(problem(format!(
                    "`{id}` names no `module`, so §6.2's owning module is a crate name and not a \
                     place"
                ))),
                Some(module) => {
                    if !root.join(&module).exists() {
                        problems.push(problem(format!(
                            "`{id}` is enforced in `{module}`, which does not exist"
                        )));
                    } else if !root.join(&module).starts_with(&owner_root) {
                        problems.push(problem(format!(
                            "`{id}` is owned by `{owner}` and enforced in `{module}`, which is \
                             outside it. v0.4.1 §6.2 gives the guarantee one home"
                        )));
                    }
                }
            }
        } else {
            problems.push(problem(format!(
                "`{id}` is owned by `{owner}`, and there is no such crate"
            )));
        }

        let tests = string_sequence(row, "negative_tests");
        if tests.is_empty() {
            problems.push(problem(format!(
                "`{id}` names no negative test. v0.4.1 §20: a security control is accepted only \
                 when there is an automated negative test proving the forbidden behavior is \
                 refused"
            )));
        }
        for test in tests {
            problems.extend(check_named_test(root, &location, &id, &test));
        }
    }

    for (id, _, _) in REQUIRED_BOUNDARIES {
        if !seen.contains(id) {
            problems.push(problem(format!(
                "declares no `{id}`, which v0.4.1 §6.1 requires the inventory to name"
            )));
        }
    }
    problems
}

/// One `path::name` a boundary offers as its proof, resolved against the tree.
fn check_named_test(root: &Path, location: &str, id: &str, test: &str) -> Vec<Problem> {
    let problem = |detail: String| {
        vec![Problem {
            location: location.to_owned(),
            detail,
        }]
    };
    let Some((file, name)) = test.split_once("::") else {
        return problem(format!(
            "`{id}` names the proof `{test}`, which is not a `path::name`"
        ));
    };
    let Ok(source) = std::fs::read_to_string(root.join(file)) else {
        return problem(format!(
            "`{id}` names the proof `{test}`, and `{file}` does not exist"
        ));
    };
    let Some(at) = source.find(&format!("fn {name}(")) else {
        return problem(format!(
            "`{id}` names the proof `{test}`, and `{file}` declares no such test"
        ));
    };
    let ignored = source[..at]
        .lines()
        .rev()
        .take_while(|line| {
            let line = line.trim_start();
            line.starts_with('#') || line.starts_with("//") || line.is_empty()
        })
        .any(|line| line.trim_start().starts_with("#[ignore"));
    if ignored {
        return problem(format!(
            "`{id}` names the proof `{test}`, which is `#[ignore]`d and so proves nothing \
             (v0.4.1 §20, §65.10)"
        ));
    }
    Vec::new()
}

/// The authorization guard on every dispatch path v0.4.1 §10.2 governs.
///
/// §10.2: *"Every provider/adapter/action dispatch path MUST also validate that the operation is
/// permitted by the established peer authorization context."* H2 proved the four paths that
/// existed by driving them (ADR-0472) and could not prove the *set*, because the boundary
/// inventory did not exist to enumerate it. This is that check, and it runs both ways:
///
/// - every dispatch path the inventory declares really calls its guard, inside the handler
///   rather than somewhere else in the file;
/// - every method the served `RemoteService` trait exposes is declared as a dispatch path, at
///   every file the inventory names as a dispatch site.
///
/// The second direction is the one a future author meets: a new method on the trait is a new
/// dispatch path the moment it compiles, and this makes the gate say so.
#[must_use]
pub fn check_dispatch_paths(root: &Path) -> Vec<Problem> {
    let Some((location, document)) = boundary_inventory(root) else {
        return Vec::new();
    };
    let problem = |detail: String| Problem {
        location: location.clone(),
        detail,
    };
    let mut problems = Vec::new();
    let mut declared: BTreeSet<(String, String)> = BTreeSet::new();
    let mut sites: BTreeSet<String> = BTreeSet::new();

    for boundary in sequence(&document, "boundaries") {
        let id = string_at(boundary, "id").unwrap_or_else(|| "a boundary".to_owned());
        for row in sequence(boundary, "dispatch_paths") {
            let (Some(method), Some(path), Some(entry), Some(guard)) = (
                string_at(row, "method"),
                string_at(row, "path"),
                string_at(row, "entry"),
                string_at(row, "guard"),
            ) else {
                problems.push(problem(format!(
                    "`{id}` declares a dispatch path without all of `method`, `path`, `entry` \
                     and `guard`"
                )));
                continue;
            };
            declared.insert((path.clone(), method.clone()));
            sites.insert(path.clone());

            let Ok(source) = std::fs::read_to_string(root.join(&path)) else {
                problems.push(problem(format!(
                    "`{id}` dispatches `{method}` in `{path}`, which does not exist"
                )));
                continue;
            };
            let Some(body) = handler_body(&source, &entry) else {
                problems.push(problem(format!(
                    "`{id}` dispatches `{method}` at `{entry}` in `{path}`, and nothing there \
                     opens with that"
                )));
                continue;
            };
            if !body.contains(&format!("{guard}(")) {
                problems.push(problem(format!(
                    "`{id}` dispatches `{method}` at `{entry}` in `{path}` without calling \
                     `{guard}`. v0.4.1 §10.2: every dispatch path validates the operation \
                     against the established peer authorization context, and §65.3 names \
                     negotiation-only authorization as a failure mode"
                )));
            }
        }
    }

    let service = root
        .join("crates")
        .join("ono-protocol")
        .join("src")
        .join("service.rs");
    let Ok(source) = std::fs::read_to_string(&service) else {
        return problems;
    };
    for method in served_methods(&source) {
        for site in &sites {
            if !declared.contains(&(site.clone(), method.clone())) {
                problems.push(problem(format!(
                    "`RemoteService::{method}` is a dispatch path the server exposes, and no \
                     boundary declares it in `{site}`. v0.4.1 §10.2 governs it the moment it \
                     exists, so the inventory names it or the gate is red"
                )));
            }
        }
    }
    problems
}

/// The text of the block `entry` opens, from its first `{` to the brace that closes it.
fn handler_body<'a>(source: &'a str, entry: &str) -> Option<&'a str> {
    let at = source.find(entry)?;
    let open = at + source[at..].find('{')?;
    let mut depth = 0usize;
    for (offset, character) in source[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&source[open..=open + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Every method declared on the `RemoteService` trait.
///
/// A textual reading, which is what the rest of this module does and is enough for the question
/// asked: the trait is one block in one file, and a method added to it is a name that appears
/// where these are read from.
fn served_methods(source: &str) -> Vec<String> {
    let Some(body) = handler_body(source, "pub trait RemoteService") else {
        return Vec::new();
    };
    let mut methods = Vec::new();
    for (index, _) in body.match_indices("async fn ") {
        let rest = &body[index + "async fn ".len()..];
        if let Some(end) = rest.find(['(', '<', ' ']) {
            methods.push(rest[..end].to_owned());
        }
    }
    methods
}

// --- v0.4.1 §52: the machine-readable hardening contracts (issue #117, ADR-0547) ----------------

/// The seven contract domains of v0.4.1 §52.1, typed from the specification.
const REQUIRED_DOMAINS: [&str; 7] = [
    "security_boundaries",
    "remote_limits",
    "materialization_limits",
    "kuang_confinement_controls",
    "performance_profiles",
    "expected_test_skips",
    "release_inputs",
];

/// Holds `docs/contracts/hardening/registries.yaml` against the directory it indexes.
///
/// §52.3: *"`scripts/gate.sh` MUST validate every machine-readable contract for schema
/// correctness and cross-reference integrity."* The word doing the work is **every**. §52.1 named
/// seven domains; fifteen registries arrived as the phases needed them, and each was validated by
/// whichever crate happened to consume it — so a registry nothing consumes was validated by
/// nothing, which is the state `remote_limits.yaml` was in.
///
/// The index is what makes *every* checkable: a file in the directory with no row is a contract
/// nobody claimed, and a row whose `validated_by` names no function is a claim nobody honoured.
#[must_use]
pub fn check_registry_inventory(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("hardening");
    if !directory.is_dir() {
        return Vec::new();
    }
    let location = "docs/contracts/hardening/registries.yaml".to_owned();
    let problem = |detail: String| Problem {
        location: location.clone(),
        detail,
    };
    let Ok(text) = std::fs::read_to_string(directory.join("registries.yaml")) else {
        return vec![problem(
            "does not exist; v0.4.1 §52.3 asks the gate to validate every machine-readable \
             contract, and the index is what says which they are"
                .to_owned(),
        )];
    };
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        // The generic sweep already reports a file that is not valid YAML, with the parse error.
        return Vec::new();
    };

    let mut problems = Vec::new();
    let mut indexed: BTreeSet<String> = BTreeSet::new();

    for row in sequence(&document, "registries") {
        let Some(file) = string_at(row, "file") else {
            problems.push(problem("a registry row names no `file`".to_owned()));
            continue;
        };
        indexed.insert(file.clone());
        if !directory.join(&file).is_file() {
            problems.push(problem(format!(
                "names `{file}`, and `docs/contracts/hardening/{file}` does not exist"
            )));
        }
        for field in ["doc", "spec"] {
            if string_at(row, field).unwrap_or_default().trim().is_empty() {
                problems.push(problem(format!("`{file}` states no `{field}`")));
            }
        }
        let validators = string_sequence(row, "validated_by");
        if validators.is_empty() {
            problems.push(problem(format!(
                "`{file}` names no `validated_by`, so nothing in the gate holds it (v0.4.1 §52.3)"
            )));
        }
        for validator in validators {
            let Some((path, function)) = validator.split_once("::") else {
                problems.push(problem(format!(
                    "`{file}` is validated by `{validator}`, which is not a `path::function`"
                )));
                continue;
            };
            if !path.starts_with("xtask/") {
                problems.push(problem(format!(
                    "`{file}` is validated by `{validator}`, which is outside `xtask/`. v0.4.1 \
                     §52.3 puts the validation in the gate; a crate that happens to consume the \
                     registry belongs in `consumed_by`"
                )));
                continue;
            }
            match std::fs::read_to_string(root.join(path)) {
                Err(_) => problems.push(problem(format!(
                    "`{file}` is validated by `{validator}`, and `{path}` does not exist"
                ))),
                Ok(source) => {
                    if !source.contains(&format!("fn {function}(")) {
                        problems.push(problem(format!(
                            "`{file}` is validated by `{validator}`, and `{path}` declares no \
                             `{function}`"
                        )));
                    }
                }
            }
        }
    }

    let mut declared_domains: BTreeSet<String> = BTreeSet::new();
    for row in sequence(&document, "domains") {
        let Some(domain) = string_at(row, "domain") else {
            problems.push(problem("a domain row names no `domain`".to_owned()));
            continue;
        };
        declared_domains.insert(domain.clone());
        match string_at(row, "file").filter(|file| file != "null") {
            Some(file) => {
                if !indexed.contains(&file) {
                    problems.push(problem(format!(
                        "§52.1's domain `{domain}` lives in `{file}`, which no registry row names"
                    )));
                }
            }
            None => {
                if string_at(row, "generated")
                    .unwrap_or_default()
                    .trim()
                    .is_empty()
                {
                    problems.push(problem(format!(
                        "§52.1's domain `{domain}` names neither a `file` in this directory nor \
                         a `generated` artifact, so nothing says where it lives"
                    )));
                }
            }
        }
    }
    for domain in REQUIRED_DOMAINS {
        if !declared_domains.contains(domain) {
            problems.push(problem(format!(
                "says nothing about §52.1's contract domain `{domain}`"
            )));
        }
    }

    // Every directory the index answers for: its own, every directory a row reaches by relative
    // path (ADR-0625), and `docs/baselines/`, where the gate validates the frozen snapshots and the
    // binary-size record although they are records rather than registries (issue #171, ADR-0931).
    // A machine-readable file in any of them without a row fails here.
    let indexed: BTreeSet<PathBuf> = indexed
        .iter()
        .map(|file| lexically_normal(&directory.join(file)))
        .collect();
    let mut swept: BTreeSet<PathBuf> = BTreeSet::from([
        lexically_normal(&directory),
        lexically_normal(&root.join(crate::baseline::DIRECTORY)),
    ]);
    swept.extend(
        indexed
            .iter()
            .filter_map(|path| path.parent().map(Path::to_path_buf)),
    );
    for swept_directory in &swept {
        for entry in std::fs::read_dir(swept_directory)
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !(name.ends_with(".yaml") || name.ends_with(".json"))
                || indexed.contains(&lexically_normal(&path))
            {
                continue;
            }
            problems.push(problem(format!(
                "says nothing about `{}`, which is a machine-readable contract in a directory this \
                 index answers for. v0.4.1 §52.3 asks the gate to validate every one of them, so a \
                 registry arrives with its validator or it does not arrive",
                relative(root, &path)
            )));
        }
    }
    problems
}

/// `a/b/../c` as `a/c`, without touching the file system, so a row's relative path and a
/// directory listing compare as one path.
fn lexically_normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// Resolves `docs/contracts/hardening/remote_limits.yaml` against everything it points at.
///
/// The registry holds no numbers deliberately — §52.2's *"a number such as `max_connections = 32`
/// MUST not be independently typed into five files"* — so each row is a set of pointers: at the
/// `limits.yaml` key that holds the figure, at the accessor the runtime answers with, at the
/// stable error a refused peer receives and at the audit class the decision is recorded under.
/// A pointer nothing follows is worse than a copy, because it reads as a cross-reference.
#[must_use]
pub fn check_remote_limits(root: &Path) -> Vec<Problem> {
    let directory = root.join("docs").join("contracts").join("hardening");
    let Ok(text) = std::fs::read_to_string(directory.join("remote_limits.yaml")) else {
        // A missing registry is not an error before the phase that writes it (AGENTS.md §14).
        return Vec::new();
    };
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        return Vec::new();
    };
    let location = "docs/contracts/hardening/remote_limits.yaml".to_owned();
    let problem = |detail: String| Problem {
        location: location.clone(),
        detail,
    };

    let keys: BTreeSet<String> = std::fs::read_to_string(directory.join("limits.yaml"))
        .ok()
        .and_then(|text| serde_yaml_ng::from_str::<Yaml>(&text).ok())
        .map(|catalogue| {
            sequence(&catalogue, "limits")
                .into_iter()
                .filter_map(|row| string_at(row, "key"))
                .collect()
        })
        .unwrap_or_default();
    let errors = declared_error_names(root);
    let protocol = {
        let mut text = String::new();
        collect_rust_sources(
            &root.join("crates").join("ono-protocol").join("src"),
            &mut text,
        );
        text
    };

    let mut problems = Vec::new();
    for row in sequence(&document, "ceilings") {
        let id = string_at(row, "id").unwrap_or_else(|| "a ceiling".to_owned());

        // §52.2 in one assertion: this file points, it does not state.
        if let Some(mapping) = row.as_mapping() {
            for (key, value) in mapping {
                if value.is_number() {
                    let field = key.as_str().unwrap_or("a field");
                    problems.push(problem(format!(
                        "`{id}` states `{field}` as a number. This registry holds no figures: \
                         v0.4.1 §52.2 puts every one of them in \
                         `docs/contracts/hardening/limits.yaml`, once, and this file points at the key"
                    )));
                }
            }
        }

        match string_at(row, "limit_key") {
            None => problems.push(problem(format!(
                "`{id}` names no `limit_key`, so nothing says which figure it bounds"
            ))),
            Some(key) => {
                if !keys.is_empty() && !keys.contains(&key) {
                    problems.push(problem(format!(
                        "`{id}` points at `{key}`, which \
                         `docs/contracts/hardening/limits.yaml` does not declare (v0.4.1 §52.2, §52.3)"
                    )));
                }
            }
        }

        match string_at(row, "field") {
            None => problems.push(problem(format!(
                "`{id}` names no `field`, so nothing says what answers its effective value"
            ))),
            Some(field) => {
                if !protocol.is_empty() && !protocol.contains(&format!("fn {field}(")) {
                    problems.push(problem(format!(
                        "`{id}` is answered by `Limits::{field}`, and `crates/ono-protocol/src` \
                         has no such accessor"
                    )));
                }
            }
        }

        // `refusal: null` is how a row says the peer is dropped before a frame can carry one.
        if let Some(refusal) = string_at(row, "refusal").filter(|value| value != "null")
            && !errors.contains_key(&refusal)
        {
            problems.push(problem(format!(
                "`{id}` refuses with `{refusal}`, which `docs/contracts/errors.yaml` does not \
                 declare (v0.4.1 §53.1)"
            )));
        }

        match string_at(row, "audit") {
            None => problems.push(problem(format!(
                "`{id}` names no `audit` class, and v0.4.1 §14.1 records every connection decision"
            ))),
            Some(audit) => {
                if !protocol.is_empty() && !protocol.contains(&format!("\"{audit}\"")) {
                    problems.push(problem(format!(
                        "`{id}` is recorded as `{audit}`, and no audit class in \
                         `crates/ono-protocol/src` is spelled that way"
                    )));
                }
            }
        }

        if let Some(owner) = string_at(row, "enforced_by")
            && !root.join("crates").join(&owner).join("src").is_dir()
        {
            problems.push(problem(format!(
                "`{id}` is enforced by `{owner}`, and there is no such crate"
            )));
        }
    }
    problems
}

/// v0.4.1 §52.3's first named failure: an unknown capability id in an authorization fixture.
///
/// §52.3: *"Unknown capability IDs in an authorization fixture or unknown control IDs in a KUANG
/// tier definition MUST fail the gate."* The second half has been checked since H4. The first had
/// no checker, and the reason it was easy to leave is that it looks covered: `ActionGrant` refuses
/// a malformed id at construction, so `*` and `process.` cannot be stored, and an id naming
/// nothing is denied at dispatch. Both are runtime behaviour. A fixture that grants
/// `process.invented` is a *test* asserting against a capability the product does not have, and
/// the day the id was a typo for a real one nobody would be told.
///
/// The fixture format is §9.3's store line, so the scan is for `actions=` — the way an
/// authorization fixture is written, in a test, in a doc comment and in an acceptance case alike.
#[must_use]
pub fn check_authorization_fixtures(root: &Path) -> Vec<Problem> {
    let capabilities: BTreeSet<String> = std::fs::read_to_string(
        root.join("docs")
            .join("contracts")
            .join("capabilities.yaml"),
    )
    .ok()
    .and_then(|text| serde_yaml_ng::from_str::<Yaml>(&text).ok())
    .map(|document| {
        sequence(&document, "provider_capabilities")
            .into_iter()
            .filter_map(|row| string_at(row, "id"))
            .collect()
    })
    .unwrap_or_default();
    if capabilities.is_empty() {
        return Vec::new();
    }

    let mut problems = Vec::new();
    let exempt = deliberately_invalid_ids(root, &capabilities, &mut problems);

    let mut sources: Vec<(String, String)> = Vec::new();
    for directory in [root.join("crates"), root.join("docker").join("acceptance")] {
        collect_fixture_sources(root, &directory, &mut sources);
    }
    for (location, text) in sources {
        for grant in text.match_indices("actions=") {
            let rest = &text[grant.0 + "actions=".len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || ".,_-*".contains(c)))
                .unwrap_or(rest.len());
            for id in rest[..end].split(',').filter(|id| !id.is_empty()) {
                if capabilities.contains(id) || exempt.contains(id) {
                    continue;
                }
                problems.push(Problem {
                    location: location.clone(),
                    detail: format!(
                        "an authorization fixture grants `{id}`, which \
                         `docs/contracts/capabilities.yaml` does not declare. v0.4.1 §52.3: an unknown \
                         capability id in an authorization fixture fails the gate. If the \
                         fixture's subject *is* the refusal, say so in \
                         `docs/contracts/hardening/registries.yaml`"
                    ),
                });
            }
        }
    }
    problems
}

/// The ids a fixture may name although nothing declares them, and the reason each is allowed.
///
/// The exemption cannot become a hiding place, so an entry must really be undeclared: adding a
/// typo for a real capability to the list would otherwise wave the typo through.
fn deliberately_invalid_ids(
    root: &Path,
    capabilities: &BTreeSet<String>,
    problems: &mut Vec<Problem>,
) -> BTreeSet<String> {
    let location = "docs/contracts/hardening/registries.yaml";
    let Ok(text) = std::fs::read_to_string(
        root.join("docs")
            .join("contracts")
            .join("hardening")
            .join("registries.yaml"),
    ) else {
        return BTreeSet::new();
    };
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        return BTreeSet::new();
    };
    let Some(fixtures) = document.get("authorization_fixtures") else {
        return BTreeSet::new();
    };

    let mut exempt = BTreeSet::new();
    for row in sequence(fixtures, "deliberately_invalid") {
        let Some(id) = string_at(row, "id") else {
            problems.push(Problem {
                location: location.to_owned(),
                detail: "a `deliberately_invalid` row names no `id`".to_owned(),
            });
            continue;
        };
        if capabilities.contains(&id) {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!(
                    "exempts `{id}` from the authorization fixture check, and \
                     `docs/contracts/capabilities.yaml` declares it. An exemption is for an id the \
                     product does not have; one that resolves would let a typo through"
                ),
            });
            continue;
        }
        if string_at(row, "reason")
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            problems.push(Problem {
                location: location.to_owned(),
                detail: format!("exempts `{id}` and gives no `reason`"),
            });
        }
        exempt.insert(id);
    }
    exempt
}

/// Every file an authorization fixture can be written in, with its repository-relative path.
fn collect_fixture_sources(root: &Path, directory: &Path, into: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fixture_sources(root, &path, into);
            continue;
        }
        let extension = path.extension().and_then(|value| value.to_str());
        if !matches!(extension, Some("rs" | "case")) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            into.push((relative(root, &path), text));
        }
    }
}

/// Checks the v0.5 §21.1 temporal capability matrix every provider declares.
///
/// The matrix says what a source can honestly answer about time, and the rules that bind it are
/// rules about what a document may say, so this is where they bite:
///
/// - every provider declares all seven capabilities and a `coverage:` word, because a missing key
///   is a claim nobody made and a claim nobody made must be visible as `false` rather than as an
///   omission a reader fills in (§21.1);
/// - `exhaustive_events` needs `live_events`: sequence continuity is a property of a stream, and
///   §21.5 forbids the claim outright for a source that is merely polled reliably;
/// - `coverage:` and the capabilities agree — `historical_query` as a word requires the capability
///   and the capability requires the word, and `event_stream` requires `live_events`. The word is
///   what a person reads and the booleans are what the shell reasons over; they must be one claim;
/// - `retained_history` belongs to a source that keeps history. A retention on a source that
///   answers nothing about the past states a bound on nothing (§21.4).
#[must_use]
pub fn check_provider_temporal_claims(root: &Path) -> Vec<Problem> {
    /// The word list of ADR-0711, closed.
    const COVERAGE: [&str; 4] = ["snapshot", "event_stream", "historical_query", "none"];
    /// The seven capabilities of §21.1, in the order the specification lists them.
    const CAPABILITIES: [&str; 6] = [
        "current_snapshot",
        "live_events",
        "historical_query",
        "exhaustive_events",
        "causal_tokens",
        "checkpointable",
    ];

    let providers = root.join("docs").join("contracts").join("providers");
    if !providers.is_dir() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for path in yaml_files(&providers) {
        let location = relative(root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for provider in sequence(&document, "providers") {
            let id = string_at(provider, "id").unwrap_or_default();
            let Some(claims) = provider.get("temporal") else {
                problems.push(Problem::new(
                    location.clone(),
                    format!(
                        "`{id}` declares no `temporal:` block. v0.5 §21.1 makes temporal \
                         capabilities inspectable, and a source that says nothing is one nothing \
                         can reason about"
                    ),
                ));
                continue;
            };
            let mut declared = BTreeMap::new();
            for key in CAPABILITIES {
                match claims.get(key).and_then(Yaml::as_bool) {
                    Some(value) => {
                        declared.insert(key, value);
                    }
                    None => problems.push(Problem::new(
                        location.clone(),
                        format!(
                            "`{id}` declares no `{key}` among its §21.1 temporal capabilities; \
                             an omitted claim must be written `false` rather than left out"
                        ),
                    )),
                }
            }
            let claimed = |key: &str| declared.get(key).copied().unwrap_or(false);

            match string_at(claims, "coverage") {
                None => problems.push(Problem::new(
                    location.clone(),
                    format!("`{id}` declares no `coverage:` word for what its source is"),
                )),
                Some(word) if !COVERAGE.contains(&word.as_str()) => {
                    problems.push(Problem::new(
                        location.clone(),
                        format!(
                            "`{id}` declares `coverage: {word}`, which is not one of {}",
                            COVERAGE.join(", ")
                        ),
                    ));
                }
                Some(word) => {
                    if (word == "historical_query") != claimed("historical_query") {
                        problems.push(Problem::new(
                            location.clone(),
                            format!(
                                "`{id}` declares `coverage: {word}` and \
                                 `historical_query: {}`. The word and the capability are one \
                                 claim about the same source (§21.4)",
                                claimed("historical_query")
                            ),
                        ));
                    }
                    if word == "event_stream" && !claimed("live_events") {
                        problems.push(Problem::new(
                            location.clone(),
                            format!(
                                "`{id}` calls its source an `event_stream` and claims no \
                                 `live_events`; a stream nobody subscribes to is a snapshot"
                            ),
                        ));
                    }
                    if word == "none" && CAPABILITIES.iter().any(|key| claimed(key)) {
                        problems.push(Problem::new(
                            location.clone(),
                            format!(
                                "`{id}` declares `coverage: none` and claims a capability; a \
                                 source that cannot be asked about time claims nothing"
                            ),
                        ));
                    }
                }
            }

            if claimed("exhaustive_events") && !claimed("live_events") {
                problems.push(Problem::new(
                    location.clone(),
                    format!(
                        "`{id}` claims `exhaustive_events` without `live_events`. §21.5: \
                         sequence continuity is a property of a stream, and a polled source has \
                         none however reliably it is polled"
                    ),
                ));
            }
            let retained = claims.get("retained_history");
            if retained.is_none() {
                problems.push(Problem::new(
                    location.clone(),
                    format!(
                        "`{id}` declares no `retained_history`; a source that does not state how \
                         far back it goes says `null`, which is not the same as forever"
                    ),
                ));
            } else if retained.is_some_and(|value| !value.is_null()) && !claimed("historical_query")
            {
                problems.push(Problem::new(
                    location.clone(),
                    format!(
                        "`{id}` states a `retained_history` and claims no `historical_query`; a \
                         retention bounds history a source can be asked for, and this one cannot \
                         be asked for any"
                    ),
                ));
            }
        }
    }
    problems
}

/// Checks the `pushdown:` block a provider may declare (ADR-0980).
///
/// A provider that declares one promises that its source decides a comparison on a field exactly
/// as a `where` would, so the pipeline may hand the comparison over and let the source return
/// less. The promise is about meaning, and the part of it a document can break is checked here:
///
/// - the block is optional. A provider that says nothing is handed nothing;
/// - every entry names a `target` the provider answers, a `field` of that target's schema, the
///   `type` of literal it is compared with and the `operators` the source evaluates;
/// - the field is `required` and not `nullable`. A comparison with an unknown value is neither
///   true nor false, and the `where` counts the record it could not decide (ADR-0014); a source
///   that filters has no third answer, so the record would disappear uncounted;
/// - the `type` is the field's own and one of `int`, `string`, `bool` — the literals the v1
///   predicate subset can carry. An enum's order, a unit's scale and a timestamp's zone are each
///   a meaning a source may not share (ADR-0222 for `level`);
/// - the operators come from the closed vocabulary of comparisons, each at most once, and a
///   field of a target is declared once.
///
/// Whether the code declares what the document does is the conformance suite's question
/// (`xtask conformance`); whether the source really evaluates it that way is the provider's own
/// equivalence test.
#[must_use]
pub fn check_provider_pushdown_claims(root: &Path) -> Vec<Problem> {
    /// The comparison operators of the language, as a declaration spells them.
    const OPERATORS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];
    /// The literal types the predicate subset of ADR-0980 carries.
    const LITERALS: [&str; 3] = ["int", "string", "bool"];

    let contracts = root.join("docs").join("contracts");
    let providers = contracts.join("providers");
    if !providers.is_dir() {
        return Vec::new();
    }
    let schema_of_target = target_schemas(&contracts);
    let mut problems = Vec::new();
    for path in yaml_files(&providers) {
        let location = relative(root, &path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        for provider in sequence(&document, "providers") {
            let id = string_at(provider, "id").unwrap_or_default();
            let Some(block) = provider.get("pushdown") else {
                continue;
            };
            let Some(entries) = block.as_sequence() else {
                problems.push(Problem::new(
                    location.clone(),
                    format!(
                        "`{id}` declares a `pushdown:` that is not a list of entries, each with \
                         `target`, `field`, `type` and `operators` (ADR-0980)"
                    ),
                ));
                continue;
            };
            let targets = string_sequence(provider, "targets");
            let mut seen = BTreeSet::new();
            for entry in entries {
                let mut complete = true;
                for key in ["target", "field", "type", "operators"] {
                    if entry.get(key).is_none() {
                        complete = false;
                        problems.push(Problem::new(
                            location.clone(),
                            format!(
                                "a `pushdown:` entry of `{id}` has no `{key}`; an entry states \
                                 `target`, `field`, `type` and `operators` (ADR-0980)"
                            ),
                        ));
                    }
                }
                if !complete {
                    continue;
                }
                let target = string_at(entry, "target").unwrap_or_default();
                let field = string_at(entry, "field").unwrap_or_default();
                let ty = string_at(entry, "type").unwrap_or_default();
                let about = format!("`{id}` declares a pushdown on `{field}` of `{target}`");

                if !seen.insert((target.clone(), field.clone())) {
                    problems.push(Problem::new(
                        location.clone(),
                        format!("{about} more than once; one entry carries all of its operators"),
                    ));
                }
                if !targets.contains(&target) {
                    problems.push(Problem::new(
                        location.clone(),
                        format!(
                            "{about}, and `{id}` does not answer `{target}`: its targets are {}",
                            targets.join(", ")
                        ),
                    ));
                    continue;
                }
                problems.extend(
                    pushdown_field_problems(
                        &contracts,
                        schema_of_target.get(&target),
                        &field,
                        &ty,
                        &LITERALS,
                    )
                    .into_iter()
                    .map(|detail| Problem::new(location.clone(), format!("{about}, {detail}"))),
                );

                let operators = string_sequence(entry, "operators");
                if operators.is_empty() {
                    problems.push(Problem::new(
                        location.clone(),
                        format!(
                            "{about} and names no operator; a declaration without one hands \
                             nothing over and should be left out"
                        ),
                    ));
                }
                let mut named = BTreeSet::new();
                for operator in &operators {
                    if !OPERATORS.contains(&operator.as_str()) {
                        problems.push(Problem::new(
                            location.clone(),
                            format!(
                                "{about} with the operator `{operator}`, which is not one of {}",
                                OPERATORS.join(", ")
                            ),
                        ));
                    }
                    if !named.insert(operator) {
                        problems.push(Problem::new(
                            location.clone(),
                            format!("{about} and names the operator `{operator}` twice"),
                        ));
                    }
                }
            }
        }
    }
    problems
}

/// The schema id each target of `docs/contracts/targets.yaml` is described by.
fn target_schemas(contracts: &Path) -> BTreeMap<String, String> {
    let Ok(text) = std::fs::read_to_string(contracts.join("targets.yaml")) else {
        return BTreeMap::new();
    };
    let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
        return BTreeMap::new();
    };
    sequence(&document, "targets")
        .into_iter()
        .filter_map(|target| {
            let schema = target.get("schema").and_then(Yaml::as_str)?;
            Some((string_at(target, "name")?, schema.to_owned()))
        })
        .collect()
}

/// What is wrong with comparing `field` of the schema `schema` against a literal of type `ty` in
/// the source, each phrased to follow "declares a pushdown on … of …, ".
fn pushdown_field_problems(
    contracts: &Path,
    schema: Option<&String>,
    field: &str,
    ty: &str,
    literals: &[&str],
) -> Vec<String> {
    let Some(schema) = schema else {
        return vec![
            "and docs/contracts/targets.yaml gives that target no schema to find the field in"
                .to_owned(),
        ];
    };
    let declared = schema_file_name(schema)
        .and_then(|name| std::fs::read_to_string(contracts.join("schemas").join(name)).ok())
        .and_then(|text| serde_yaml_ng::from_str::<Yaml>(&text).ok());
    let Some(definition) = declared
        .as_ref()
        .and_then(|document| document.get("fields"))
        .and_then(|fields| fields.get(field))
    else {
        return vec![format!("and `{schema}` has no such field")];
    };

    let mut problems = Vec::new();
    let required = definition.get("required").and_then(Yaml::as_bool) == Some(true);
    let nullable = definition.get("nullable").and_then(Yaml::as_bool) == Some(true);
    if !required || nullable {
        problems.push(format!(
            "which `{schema}` does not make `required` and non-nullable. A value that may be \
             unknown is compared by the pipeline alone: `where` counts the record it could not \
             decide, and a source that filters would drop it uncounted (ADR-0014)"
        ));
    }
    let actual = string_at(definition, "type").unwrap_or_default();
    if !literals.contains(&ty) {
        problems.push(format!(
            "compared with a `{ty}`; the literals a predicate hands over are {}",
            literals.join(", ")
        ));
    } else if actual != ty {
        problems.push(format!(
            "compared with a `{ty}`, and the field is `{actual}` in `{schema}`"
        ));
    }
    problems
}

/// The commands of the spatial tier whose implementation observes the whole space — every target
/// behind every exit — before it answers: `look` and `near` through `view::observe_space`, `map`
/// through the same horizon, `find place` through a whole-target query per planned target, and
/// `enter`/`jump` through a sweep on an index miss (`crates/ono-cli/src/spatial/`). v0.4.1 §34.4
/// makes each of those builds visible in `explain`, so each must declare it.
const SPATIAL_SWEEPS: &[&str] = &[
    "ono.place.look",
    "ono.place.near",
    "ono.place.map",
    "ono.place.find",
    "ono.place.enter",
    "ono.place.jump",
];

/// v0.4.1 §34.4: "Any unavoidable global build MUST be visible in `explain`" (issue #177).
///
/// A command contract declares `acquisition: {scope, cost}` where the command builds more than one
/// query's worth before it answers, and `explain` reads it. This holds the declaration to the
/// code three ways (ADR-0947):
///
/// - the words are the vocabulary: `global` or `local`, and one of §34.2's four classes as
///   `ono_spatial_core::AcquisitionCost` names them;
/// - every `trace` command, which answers from whole-target snapshots
///   (`crates/ono-command/src/impls/trace.rs`, `ono_graph`'s `SharedSnapshots::one`), and every
///   spatial sweep of `SPATIAL_SWEEPS` declares a `global` acquisition;
/// - no declared cost is cheaper than what `ono_spatial_query::acquisition_of_target` says
///   enumerating the command's target costs.
pub fn check_acquisitions(root: &Path) -> Vec<Problem> {
    use ono_spatial_core::AcquisitionCost;

    let mut problems = Vec::new();
    let commands = root.join("docs").join("contracts").join("commands");
    let Ok(entries) = std::fs::read_dir(&commands) else {
        return problems;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yaml")
        })
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(document) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        let location = relative(root, &path);
        let mut problem = |detail: String| {
            problems.push(Problem {
                location: location.clone(),
                detail,
            });
        };
        for command in sequence(&document, "commands") {
            let Some(id) = string_at(command, "id") else {
                continue;
            };
            let must_be_global = string_at(command, "verb").as_deref() == Some("trace")
                || SPATIAL_SWEEPS.contains(&id.as_str());
            let Some(acquisition) = command.get("acquisition") else {
                if must_be_global {
                    problem(format!(
                        "`{id}` builds a whole target or the whole space before it answers and \
                         declares no `acquisition:`; v0.4.1 §34.4: \"Any unavoidable global build \
                         MUST be visible in `explain`\" (ADR-0947)"
                    ));
                }
                continue;
            };
            let scope = string_at(acquisition, "scope").unwrap_or_default();
            if !matches!(scope.as_str(), "global" | "local") {
                problem(format!(
                    "`{id}` declares the acquisition scope `{scope}`; it is `global` or `local`"
                ));
            } else if must_be_global && scope != "global" {
                problem(format!(
                    "`{id}` declares a `local` acquisition and its implementation acquires \
                     globally (ADR-0947)"
                ));
            }
            let cost = string_at(acquisition, "cost").unwrap_or_default();
            let Some(declared) = AcquisitionCost::from_name(&cost) else {
                problem(format!(
                    "`{id}` declares the acquisition cost `{cost}`, which is not one of v0.4.1 \
                     §34.2's classes"
                ));
                continue;
            };
            if let Some(target) = string_at(command, "target")
                && let Some(floor) = ono_spatial_query::acquisition_of_target(&target)
                && declared.weight() < floor.weight()
            {
                problem(format!(
                    "`{id}` declares `{cost}`, and enumerating `{target}` is `{}` in \
                     `ono_spatial_query::acquisition_of_target`; a contract may not claim a build \
                     cheaper than the code's own class (v0.4.1 §34.2)",
                    floor.as_str()
                ));
            }
        }
    }
    problems
}
