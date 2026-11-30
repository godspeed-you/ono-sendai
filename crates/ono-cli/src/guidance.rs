//! What the registries say about the command being written, for the Guidance Surface (v0.7 §13).
//!
//! The facts are read from the same metadata `help`, completion and `explain` read — the command
//! registry, the verb registry and the adapter registry (§13.2) — and from nothing else: the
//! synopsis `help` prints, the input and output types the contract declares, whether the verb
//! mutates and what confirmation the command's policy requires (§23.2), and the route to `help`,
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
    let Ok(registry) = crate::eval::native::registry() else {
        return Vec::new();
    };
    let cursor = cursor.min(line.len());
    let context = ono_command::StageContext::from_line(line, cursor);
    // While the head itself is being typed there is no command yet to say anything about.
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
        // The verb is written and its target is not yet: what the verb means, and whether it
        // changes anything, from `verbs.yaml`.
        return vec![
            Fact::new("verb", verb.semantics()),
            mutation(verb.is_mutating(), String::new()),
            Fact::new("more", format!("help {head}")),
        ];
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
    if let Some(mutating) = registry
        .verb(command.verb())
        .map(ono_command::VerbSpec::is_mutating)
    {
        let mut detail = String::new();
        if command.confirmation() == ono_command::Confirmation::Bulk {
            detail.push_str(" · --confirm above the bulk threshold");
        }
        if let Some(risk) = command.declared_risk() {
            detail.push_str(&format!(" · risk {risk}, as its package declares"));
        }
        facts.push(mutation(mutating, detail));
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

/// Whether the verb changes state outside the shell, as `verbs.yaml` says (§23.2).
fn mutation(mutating: bool, detail: String) -> Fact {
    if mutating {
        Fact::emphasised("mutation", format!("yes{detail}"))
    } else {
        Fact::new("mutation", format!("no{detail}"))
    }
}
