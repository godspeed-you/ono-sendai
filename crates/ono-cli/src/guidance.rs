//! What the registries say about the command being written, for the Guidance Surface (v0.7 §13).
//!
//! The facts are read from the same metadata `help`, completion and `explain` read — the command
//! registry, the verb registry and the adapter registry (§13.2) — and from nothing else: the
//! synopsis `help` prints, the input and output types the contract declares, the risk its provider
//! capability declares — whether it mutates — and what confirmation its policy requires (§23.2), and the route to `help`,
//! `explain` and `inspect` for depth (§13.5). A program nothing describes gets no argument schema
//! and no type (§13.4), and no fact is ever inferred from a verb's name (§13.3, §23.3).

use ono_editor::Fact;

/// The facts the guidance region shows above the candidates for the stage under `cursor`.
#[must_use]
///
/// `piped` is the schema the stages before this one yield, where the completer planned them: what
/// the stage actually reads, beside what its contract accepts (§13.1, §22.2).
pub fn facts(
    adapters: Option<&ono_adapter::Registry>,
    resolver: Option<&ono_command::Resolver>,
    line: &str,
    cursor: usize,
    piped: Option<&str>,
) -> Vec<Fact> {
    facts_resolving(&[], adapters, resolver, line, cursor, piped)
}

/// [`facts`], with the session's functions and aliases resolved first, in ADR-0011's order: a
/// function is the session's own and its facts are that it is one; an alias expands once and the
/// facts are those of what it expands to (ADR-1231). Nothing of a native command a definition
/// shadows is stated.
#[must_use]
pub fn facts_resolving(
    definitions: &[crate::session::DefinedName],
    adapters: Option<&ono_adapter::Registry>,
    resolver: Option<&ono_command::Resolver>,
    line: &str,
    cursor: usize,
    piped: Option<&str>,
) -> Vec<Fact> {
    let cursor = cursor.min(line.len());
    let context = ono_command::StageContext::from_line(line, cursor);
    // While the head itself is being typed there is no command yet to say anything about.
    let Some(head) = context.head() else {
        return Vec::new();
    };
    let typed = line.get(..cursor).unwrap_or(line);
    let stage_start = typed.rfind(['|', ';', '&']).map_or(0, |at| at + 1);
    let defined = |kind: ono_command::CandidateKind| {
        definitions
            .iter()
            .find(|definition| definition.name == head && definition.kind == kind)
    };
    if let Some(function) = defined(ono_command::CandidateKind::Function) {
        return vec![
            Fact::new(
                "function",
                format!("defined in this session: {}", function.doc),
            ),
            Fact::new("more", "explain <line>"),
        ];
    }
    if let Some(alias) = defined(ono_command::CandidateKind::Alias) {
        // Expanded once, then resolved again from the top — but never as an alias a second time,
        // which is how a cycle ends (ADR-0011).
        let head_at = typed[stage_start..]
            .find(head)
            .map_or(stage_start, |at| stage_start + at);
        let expansion = alias.doc.trim();
        let expanded = format!(
            "{}{}{}",
            &line[..head_at],
            expansion,
            &line[head_at + head.len()..]
        );
        let moved = cursor - head.len() + expansion.len();
        let rest: Vec<crate::session::DefinedName> = definitions
            .iter()
            .filter(|definition| definition.kind != ono_command::CandidateKind::Alias)
            .cloned()
            .collect();
        let mut facts = vec![Fact::new("alias", format!("{head} → {expansion}"))];
        facts.extend(facts_resolving(
            &rest, adapters, resolver, &expanded, moved, piped,
        ));
        return facts;
    }
    native_facts(adapters, resolver, line, cursor, piped)
}

/// The facts of a head that is no definition of the session's: a native command, a verb, a
/// builtin, or a program.
fn native_facts(
    adapters: Option<&ono_adapter::Registry>,
    resolver: Option<&ono_command::Resolver>,
    line: &str,
    cursor: usize,
    piped: Option<&str>,
) -> Vec<Fact> {
    let Ok(registry) = crate::eval::native::registry() else {
        return Vec::new();
    };
    let context = ono_command::StageContext::from_line(line, cursor);
    let Some(head) = context.head() else {
        return Vec::new();
    };
    let typed = line.get(..cursor).unwrap_or(line);
    let stage_start = typed.rfind(['|', ';', '&']).map_or(0, |at| at + 1);
    let in_pipe = typed[..stage_start].trim_end().ends_with('|');
    let words = context.words();

    let command = words
        .first()
        .and_then(|target| registry.find(head, Some(target)))
        .or_else(|| registry.find(head, None));
    if let Some(command) = command {
        return command_facts(registry, command, words, in_pipe, piped);
    }
    if let Some(verb) = registry.verb(head) {
        // The verb is written and its target is not yet: what the verb means, from `verbs.yaml`,
        // and the risks its commands declare — a verb's own flag says nothing about the command
        // it will become (`verbs.yaml`, §13.3, ADR-1209).
        let mut facts = vec![Fact::new("verb", verb.semantics())];
        let mut risks: Vec<ono_provider_api::Risk> = registry
            .by_verb(head)
            .into_iter()
            .filter_map(|command| risk_of(registry, command).map(|(risk, _)| risk))
            .collect();
        risks.sort();
        risks.dedup();
        match (risks.first(), risks.last()) {
            (Some(&low), Some(&high)) if low == high => {
                facts.push(mutation(high, String::new()));
            }
            (Some(low), Some(&high)) => {
                let text = format!("by target · risk {low} to {high}");
                facts.push(if high.changes_the_world() {
                    Fact::emphasised("mutation", text)
                } else {
                    Fact::new("mutation", text)
                });
            }
            _ => {}
        }
        facts.push(Fact::new("more", format!("help {head}")));
        return facts;
    }
    if crate::resolve::BUILTINS.contains(&head) {
        return vec![
            Fact::new("builtin", "a command of the shell itself"),
            Fact::new("more", format!("help {head}")),
        ];
    }
    let found = resolver.is_some_and(|resolve| resolve(head).is_some());
    if !found {
        return Vec::new();
    }
    let adapted = adapters.is_some_and(|adapters| !adapters.declared_flags(head).is_empty());
    if adapted {
        vec![
            Fact::new(
                "program",
                "external, adapted by a declared contract: its flags and records are the \
                 adapter's",
            ),
            Fact::new("more", format!("explain {head}")),
        ]
    } else {
        vec![Fact::new(
            "program",
            "external and opaque: no contract describes its arguments or its output",
        )]
    }
}

/// The facts of a command the registry declares.
fn command_facts(
    registry: &ono_command::CommandRegistry,
    command: &ono_command::CommandContract,
    words: &[String],
    in_pipe: bool,
    piped: Option<&str>,
) -> Vec<Fact> {
    let mut facts = vec![
        Fact::new("usage", ono_command::synopsis(command)),
        Fact::new(
            "types",
            format!("{} → {}", command.input().text(), command.output().text()),
        ),
    ];
    if let Some(schema) = piped.filter(|_| in_pipe) {
        facts.push(Fact::new(
            "piped",
            format!("stream<{schema}> from the stages before"),
        ));
    }
    // §13.1 "Which required argument or option is missing?" — only what the contract requires:
    // an input the command cannot run without, and a confirmation its policy asks for every run.
    let mut missing = Vec::new();
    if !in_pipe && !command.input().accepts_null() {
        missing.push(format!("input {} from a pipeline", command.input().text()));
    }
    let confirmed = words.iter().any(|word| word == "--confirm");
    if command.confirmation() == ono_command::Confirmation::Always && !confirmed {
        missing.push("--confirm, which this command requires on every run".to_owned());
    }
    // Whether it changes anything is its risk, read where `help` and `explain` read it: the
    // provider capability's, or the risk a contributing package declares (§23.1, ADR-1209).
    if let Some((risk, declared)) = risk_of(registry, command) {
        let mut detail = String::new();
        if declared {
            detail.push_str(", as its package declares");
        }
        // The bulk confirmation is a fact of a command that changes something and declares the
        // option that gives it; `bulk` is every command's default policy, and a read has no
        // `--confirm` to name (ADR-1293).
        if command.confirmation() == ono_command::Confirmation::Bulk
            && risk.changes_the_world()
            && command.option("confirm").is_some()
        {
            detail.push_str(" · --confirm above the bulk threshold");
        }
        facts.push(mutation(risk, detail));
    }
    if !missing.is_empty() {
        facts.push(Fact::emphasised("missing", missing.join("; ")));
    }
    facts.push(Fact::new(
        "more",
        format!(
            "help {}  ·  explain <line>  ·  inspect <value>",
            command.spelling()
        ),
    ));
    facts
}

/// The risk the command's metadata establishes, and whether its package declared it: its
/// provider capability's risk, as `help` and `explain` show it, or for a contribution with no
/// provider capability the risk it declares (ADR-0587). `None` when neither says.
fn risk_of(
    registry: &ono_command::CommandRegistry,
    command: &ono_command::CommandContract,
) -> Option<(ono_provider_api::Risk, bool)> {
    command
        .provider_capability()
        .and_then(|id| registry.capability(id))
        .map(|capability| (capability.risk(), false))
        .or_else(|| command.declared_risk().map(|risk| (risk, true)))
}

/// Whether the command changes state outside the shell, and its risk, as its metadata says
/// (§23.2, §23.3): a safety fact when it does.
fn mutation(risk: ono_provider_api::Risk, detail: String) -> Fact {
    if risk.changes_the_world() {
        Fact::emphasised("mutation", format!("yes · risk {risk}{detail}"))
    } else {
        Fact::new("mutation", format!("no · risk {risk}{detail}"))
    }
}
