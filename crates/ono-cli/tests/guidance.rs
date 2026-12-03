//! What guidance is built from, seen at its boundaries: the candidates `ono --complete` writes,
//! which are the candidates Tab offers (ADR-0945), and a mutating command run at a terminal with
//! guidance on (v0.7 §12, §13, §23.4; ADR-1137, ADR-1201, ADR-1202).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;

#[path = "support/terminal.rs"]
mod terminal;

use std::time::Duration;

use ono_testkit::scratch;
use serde_yaml_ng::Value;

/// `ono --complete <line>` in `home`, with `environment` added.
fn complete(home: &std::path::Path, line: &str, environment: &[(&str, &str)]) -> Value {
    let mut shell = support::isolated(&ono_testkit::scratch())
        .env("HOME", home.display().to_string())
        .cwd(home)
        .args(["--complete", line]);
    for (name, value) in environment {
        shell = shell.env(*name, *value);
    }
    let run = shell.run();
    assert!(run.status().is_success(), "{}", run.stderr());
    support::json(run.stdout())
}

fn candidates(document: &Value) -> Vec<Value> {
    support::items(&support::field(document, "candidates")).to_vec()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The labels of the facts the guidance region shows above its candidates.
const FACT_LABELS: &[&str] = &[
    "usage", "types", "piped", "mutation", "missing", "more", "verb", "builtin", "program",
];

/// The candidates the terminal shows below the line after typing `typed`, pressing Tab twice and
/// then typing `after`, with `completion.guidance` on or off — what a person sees, read off the
/// screen (ADR-1229).
fn candidates_shown(guidance: bool, typed: &str, after: &str) -> Vec<String> {
    let home = ono_testkit::scratch_outside_any_checkout();
    let setting = if guidance { "true" } else { "false" };
    let mut terminal = terminal::Terminal::start(
        home.path(),
        40,
        120,
        &[],
        &[("NO_COLOR", "1"), ("ONO_COMPLETION_GUIDANCE", setting)],
    );
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    terminal.settle(Duration::from_millis(300));
    for keys in [typed, "\t", "\t", after] {
        if !keys.is_empty() {
            terminal.send(keys);
            terminal.settle(Duration::from_millis(300));
        }
    }
    let screen = terminal.screen();
    let below = screen
        .lines()
        .get(screen.cursor_row() + 1..)
        .unwrap_or_default()
        .to_vec();
    terminal.leave();
    let mut shown = Vec::new();
    for row in below {
        let row = row.trim_start_matches("> ").trim();
        let first = row.split_whitespace().next().unwrap_or_default();
        // A page footer (`1-10 of 19`) and a partial set's `…` are not candidates; neither is a
        // fact above the candidates.
        let footer = first.starts_with(|c: char| c.is_ascii_digit()) && row.contains(" of ");
        if first.is_empty() || footer || first == "…" || FACT_LABELS.contains(&first) {
            continue;
        }
        // One candidate a row either way: its text first, then — with guidance — its kind and
        // type, or — without — its doc.
        shown.push(first.to_owned());
    }
    shown
}

#[test]
fn should_offer_the_same_candidates_with_guidance_on_and_off() {
    // v0.7 §12.1, ADR-1137 decision 4, ADR-1229: guidance changes how candidates are shown, never
    // which. Driven through the interactive path both ways — `ono --complete` never reads the
    // setting, so comparing it with itself could not fail. With guidance on, the region is also
    // reached by narrowing and by Backspace (ADR-1228); each must show what guidance off lists for
    // the same line.
    for (typed, after, line) in [
        ("get process | where c", "", "get process | where c"),
        ("get process | where c", "p", "get process | where cp"),
        ("get process | where co", "\u{7f}", "get process | where c"),
        ("get f", "", "get f"),
    ] {
        let on = candidates_shown(true, typed, after);
        let off = candidates_shown(false, line, "");
        assert!(!on.is_empty(), "`{typed}` then {after:?} shows candidates");
        assert_eq!(
            on, off,
            "`{typed}` then {after:?}: guidance shows what the listing shows for `{line}`, in the \
             same order"
        );
    }
}

#[test]
fn should_carry_the_types_the_registry_declares_to_each_candidate() {
    // v0.7 §12.3: the candidate carries its expected and result type where the registry knows
    // them, and the registry entry it came from — additively in `ono.completion/1`.
    let home = scratch();
    let targets = candidates(&complete(home.path(), "get pro", &[]));
    let process = targets
        .iter()
        .find(|candidate| text(candidate, "text").as_deref() == Some("process"))
        .expect("`process` is offered");
    assert_eq!(text(process, "kind").as_deref(), Some("target"));
    assert_eq!(
        text(process, "result_type").as_deref(),
        Some("stream<ono.process/1>")
    );
    assert_eq!(
        text(process, "source").as_deref(),
        Some("command:ono.process.get")
    );

    let fields = candidates(&complete(home.path(), "get process | where cp", &[]));
    let cpu = fields
        .iter()
        .find(|candidate| text(candidate, "text").as_deref() == Some("cpu"))
        .expect("`cpu` is offered");
    assert_eq!(text(cpu, "kind").as_deref(), Some("field"));
    assert!(
        text(cpu, "result_type").is_some_and(|ty| ty.starts_with("float")),
        "the field's declared type: {cpu:?}"
    );
}

#[test]
fn should_fabricate_nothing_for_an_opaque_command() {
    // v0.7 §13.4: "For external commands without a trusted adapter/metadata contract, guidance
    // MUST remain honest about the opaque boundary … MUST NOT fabricate argument schemas or result
    // types." A program no contract describes is offered by name and kind, and what may follow it
    // is a path — with no type and no registry source anywhere.
    let home = scratch();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin directory");
    support::executable(&bin.join("opaque-frobnicator"), "#!/bin/sh\nexit 0\n");
    home.write("some-file.txt", "x");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let environment = [("PATH", path.as_str())];

    let heads = candidates(&complete(home.path(), "opaque-frob", &environment));
    let program = heads
        .iter()
        .find(|candidate| text(candidate, "text").as_deref() == Some("opaque-frobnicator"))
        .expect("the program is offered by name");
    assert_eq!(text(program, "kind").as_deref(), Some("program"));
    for key in ["expected_type", "result_type", "source"] {
        assert_eq!(
            text(program, key),
            None,
            "an opaque program has no `{key}`: {program:?}"
        );
    }

    let arguments = candidates(&complete(
        home.path(),
        "opaque-frobnicator some",
        &environment,
    ));
    assert!(!arguments.is_empty(), "a path can follow an opaque program");
    for argument in &arguments {
        assert_eq!(
            text(argument, "kind").as_deref(),
            Some("path"),
            "{argument:?}"
        );
        for key in ["expected_type", "result_type", "source"] {
            assert_eq!(
                text(argument, key),
                None,
                "no `{key}` invented: {argument:?}"
            );
        }
    }
}

#[test]
fn should_say_an_opaque_command_is_opaque_in_the_guidance_region() {
    // §13.4 at the terminal: the region names the boundary instead of inventing a synopsis.
    let home = ono_testkit::scratch_outside_any_checkout();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin directory");
    support::executable(&bin.join("opaque-frobnicator"), "#!/bin/sh\nexit 0\n");
    home.write("some-file.txt", "x");
    home.write("some-other.txt", "x");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut terminal = terminal::Terminal::start(
        home.path(),
        30,
        100,
        &[],
        &[("NO_COLOR", "1"), ("PATH", path.as_str())],
    );
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    terminal.send("opaque-frobnicator some\t\t");
    terminal.settle(Duration::from_millis(400));
    let screen = terminal.screen().text();
    assert!(
        screen.contains("opaque: no contract describes its arguments or its output"),
        "the region names the opaque boundary: {screen}"
    );
    assert!(
        !screen.contains("usage") && !screen.contains("types") && !screen.contains("stream<"),
        "and invents no synopsis or type: {screen}"
    );
    terminal.leave();
}

#[test]
fn should_show_mutation_only_from_command_metadata() {
    // v0.7 §13.3, §23.2: "stop process … mutation: yes" — from `verbs.yaml`, and `get` is not
    // mutating, whatever its name suggests or does not.
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut terminal = terminal::Terminal::start(home.path(), 30, 120, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    terminal.send("stop process --\t\t");
    terminal.settle(Duration::from_millis(400));
    let stop = terminal.screen().text();
    assert!(
        stop.lines()
            .any(|row| row.starts_with("mutation") && row.contains("yes")),
        "`stop` is mutating, as its verb is declared: {stop}"
    );
    assert!(
        stop.lines()
            .any(|row| row.starts_with("more") && row.contains("help stop process")),
        "and the region routes to help: {stop}"
    );
    terminal.send("\u{15}get process --\t\t");
    terminal.settle(Duration::from_millis(400));
    let get = terminal.screen().text();
    assert!(
        get.lines().any(|row| {
            row.split_whitespace().collect::<Vec<_>>() == ["mutation", "no", "·", "risk", "read"]
        }),
        "`get` is not, at the risk `help get process` states — `no`, not a row that merely \
         contains the letters (FINAL-TST NOTE 17): {get}"
    );
    terminal.leave();
}

#[test]
fn should_add_no_confirmation_to_a_mutating_command() {
    // v0.7 §23.4: "The rich TTY presentation MUST NOT add generic dramatic confirmations to every
    // mutating command." With guidance on at a capable terminal, `stop process <pid>` is typed
    // and run with no question in between, exactly as without it.
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut child = support::SleepChild::spawn();
    let mut terminal = terminal::Terminal::start(
        home.path(),
        30,
        100,
        &[],
        &[("ONO_COMPLETION_GUIDANCE", "true")],
    );
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    let mark = terminal.mark();
    terminal.send(&format!("stop process {}\r", child.pid()));
    assert!(
        terminal.wait_for_prompt_after(mark, Duration::from_secs(20), |row| row.ends_with('>'))
    );
    assert!(
        child.signal_within(Duration::from_secs(10)).is_some(),
        "the process was stopped without anything asked"
    );
    let answer = terminal.since(mark).to_lowercase();
    assert!(
        !answer.contains("[y/n]")
            && !answer.contains("are you sure")
            && !answer.contains("confirm?"),
        "no confirmation was asked: {answer:?}"
    );
    terminal.leave();
}

/// The risk `explain` states for the first stage of `line` — the capability risk `help` shows too.
#[cfg(feature = "remote")]
fn explained_risk(line: &str) -> String {
    let run = support::isolated(&scratch())
        .args(["-c", &format!("explain {line}")])
        .run();
    run.stdout()
        .lines()
        .find_map(|row| row.trim().strip_prefix("risk"))
        .map(|risk| risk.trim().to_owned())
        .unwrap_or_else(|| panic!("`explain {line}` states a risk: {}", run.stdout()))
}

#[cfg(feature = "remote")]
#[test]
fn should_state_the_risk_explain_states_for_the_command_being_written() {
    // v0.7 §13.3, §23.1–§23.3 (ADR-1209): the mutation fact is the command's own metadata — its
    // provider capability's risk, as `help` and `explain` read it — never its verb's flag alone.
    // `enter container` and `detach link` mutate though their verbs are not declared mutating,
    // and `remove file` is destructive, which guidance must say.
    for line in [
        "enter container web",
        "detach link",
        "remove file /tmp/x",
        "stop process 1",
        "get process",
    ] {
        let risk = explained_risk(line);
        let facts = ono_cli::guidance::facts(None, None, line, line.len(), None);
        let mutation = facts
            .iter()
            .find(|fact| fact.label == "mutation")
            .unwrap_or_else(|| panic!("`{line}`: a mutation fact: {facts:?}"));
        let changes = matches!(risk.as_str(), "mutate" | "destructive");
        assert_eq!(
            mutation.text.starts_with("yes"),
            changes,
            "`{line}`: guidance and `explain` (risk {risk}) agree whether it changes anything: \
             {mutation:?}"
        );
        assert!(
            mutation.text.contains(&format!("risk {risk}")),
            "`{line}`: guidance states the risk `explain` states, {risk}: {mutation:?}"
        );
        assert_eq!(
            mutation.emphasis, changes,
            "`{line}`: only a fact that changes something is a safety fact: {mutation:?}"
        );
    }
}

#[test]
fn should_name_a_bulk_confirmation_only_where_the_command_declares_one() {
    // Dogfood DF-3 (v0.7 §13.3, §23.4): `get process ` + Tab Tab said `mutation  no · risk read ·
    // --confirm above the bulk threshold`; neither `get` command has a `--confirm` option. The
    // phrase is a fact only of a mutating command whose contract declares `confirm` (ADR-1293).
    let mutation = |line: &str| {
        ono_cli::guidance::facts(None, None, line, line.len(), None)
            .into_iter()
            .find(|fact| fact.label == "mutation")
            .unwrap_or_else(|| panic!("`{line}`: a mutation fact"))
            .text
    };
    for line in ["get process ", "get file ", "get service "] {
        let fact = mutation(line);
        assert!(
            !fact.contains("--confirm"),
            "`{line}` declares no `--confirm` and changes nothing: {fact:?}"
        );
    }
    for line in ["stop process 1", "remove file /tmp/x"] {
        let fact = mutation(line);
        assert!(
            fact.contains("--confirm above the bulk threshold"),
            "`{line}` declares `confirm` and mutates: {fact:?}"
        );
    }
}

// --- guidance states what the registries state (FINAL-TST NOTE 17) -------------------------------

/// What `help <command>` states about a command: its synopsis, its input and output types, its
/// risk and the options it declares — the registry, read the way a person reads it.
#[derive(Debug)]
struct Helped {
    synopsis: String,
    input: String,
    output: String,
    /// `None` where neither a provider capability nor a package declares one.
    risk: Option<String>,
    options: Vec<String>,
}

fn helped(command: &str) -> Helped {
    let run = support::isolated(&scratch())
        .args(["-c", &format!("help {command}")])
        .run();
    assert!(
        run.status().is_success(),
        "`help {command}`: {}",
        run.output()
    );
    let page = run.stdout();
    let mut section = "";
    let (mut synopsis, mut input, mut output, mut risk) = (None, None, None, None);
    let mut options = Vec::new();
    for line in page.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            section = line.trim();
            continue;
        }
        let row = line.trim();
        match section {
            "SYNOPSIS" if synopsis.is_none() && !row.is_empty() => synopsis = Some(row.to_owned()),
            "TYPES" => {
                if let Some(value) = row.strip_prefix("input") {
                    input = Some(value.trim().to_owned());
                } else if let Some(value) = row.strip_prefix("output") {
                    output = Some(value.trim().to_owned());
                }
            }
            "SAFETY" => {
                if let Some(value) = row.strip_prefix("risk") {
                    risk = Some(value.trim().to_owned());
                }
            }
            "OPTIONS" if row.starts_with("--") => {
                options.push(row.split_whitespace().next().unwrap_or_default().to_owned());
            }
            _ => {}
        }
    }
    let missing = |what: &str| panic!("`help {command}` states no {what}: {page}");
    Helped {
        synopsis: synopsis.unwrap_or_else(|| missing("synopsis")),
        input: input.unwrap_or_else(|| missing("input type")),
        output: output.unwrap_or_else(|| missing("output type")),
        risk,
        options,
    }
}

/// The guidance region after `definitions` are run and `typed` is followed by Tab twice, as the
/// rows below the line — read off a terminal wide enough that no row is cut.
fn region(definitions: &[&str], typed: &str) -> Vec<String> {
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut terminal = terminal::Terminal::start(home.path(), 40, 240, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(Duration::from_secs(20), |screen| {
        screen.cursor_line().ends_with('>')
    }));
    for definition in definitions {
        let mark = terminal.mark();
        terminal.send(&format!("{definition}\r"));
        assert!(
            terminal.wait_for_prompt_after(mark, Duration::from_secs(20), |row| row.ends_with('>'))
        );
        terminal.settle(Duration::from_millis(200));
    }
    for keys in [typed, "\t", "\t"] {
        terminal.send(keys);
        terminal.settle(Duration::from_millis(350));
    }
    let screen = terminal.screen();
    let rows = screen
        .lines()
        .get(screen.cursor_row() + 1..)
        .unwrap_or_default()
        .iter()
        .map(|row| row.trim_end().to_owned())
        .filter(|row| !row.is_empty())
        .collect();
    terminal.leave();
    rows
}

/// The facts of a region, by label, in the order shown.
fn facts_of(rows: &[String]) -> Vec<(String, String)> {
    rows.iter()
        .filter(|row| !row.starts_with(' '))
        .filter_map(|row| {
            let (label, text) = row.split_once(' ')?;
            FACT_LABELS
                .iter()
                .chain(&["alias", "function"])
                .any(|known| *known == label)
                .then(|| (label.to_owned(), text.trim().to_owned()))
        })
        .collect()
}

/// The facts the region must show for `command` written as `line`, from what `help` states —
/// and nothing else.
fn expected_facts(command: &str, line: &str, help: &Helped) -> Vec<(String, String)> {
    let changes = matches!(help.risk.as_deref(), Some("mutate" | "destructive"));
    let mut mutation = help
        .risk
        .as_ref()
        .map(|risk| format!("{} · risk {risk}", if changes { "yes" } else { "no" }));
    let mut missing = Vec::new();
    let in_pipe = line.contains('|');
    if !in_pipe && !help.input.split(" | ").any(|accepted| accepted == "null") {
        missing.push(format!("input {} from a pipeline", help.input));
    }
    let required = helped_confirmation_always(command);
    if required {
        missing.push("--confirm, which this command requires on every run".to_owned());
    } else if changes
        && help.options.iter().any(|option| option == "--confirm")
        && let Some(mutation) = &mut mutation
    {
        mutation.push_str(" · --confirm above the bulk threshold");
    }
    let mut facts = vec![
        ("usage".to_owned(), help.synopsis.clone()),
        (
            "types".to_owned(),
            format!("{} → {}", help.input, help.output),
        ),
    ];
    if let Some(mutation) = mutation {
        facts.push(("mutation".to_owned(), mutation));
    }
    if !missing.is_empty() {
        facts.push(("missing".to_owned(), missing.join("; ")));
    }
    facts.push((
        "more".to_owned(),
        format!("help {command}  ·  explain <line>  ·  inspect <value>"),
    ));
    facts
}

/// Whether `command`'s contract asks for `--confirm` on every run (`confirmation: always`), read
/// from the command contracts themselves.
fn helped_confirmation_always(command: &str) -> bool {
    let (verb, target) = command.split_once(' ').unwrap_or((command, ""));
    let contracts =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/contracts/commands");
    std::fs::read_dir(contracts)
        .expect("the command contracts")
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_yaml_ng::from_str::<Value>(&text).ok())
        .flat_map(|document| support::items(&support::field(&document, "commands")).to_vec())
        .any(|contract| {
            text(&contract, "verb").as_deref() == Some(verb)
                && text(&contract, "target").unwrap_or_default() == target
                && contract
                    .get("policy")
                    .and_then(|policy| policy.get("confirmation"))
                    .or_else(|| contract.get("confirmation"))
                    .and_then(Value::as_str)
                    == Some("always")
        })
}

#[test]
fn should_state_in_the_region_what_help_states_for_the_command_being_written() {
    // v0.7 §13.1–§13.3, §13.5, §23.2 (FINAL-TST NOTE 17): the facts above the candidates are the
    // registry's, read off the terminal — the synopsis, the input and output types, whether it
    // changes anything and at which risk, the required argument or confirmation that is missing —
    // each exactly as `help` states it for the same command, with the route to `help`, `explain`
    // and `inspect`, and no fact the registry does not hold. A read, a mutation, a destructive
    // command with a bulk confirmation, one that requires `--confirm` on every run, one that needs
    // its input from a pipeline, and the same one inside a pipeline.
    for (command, line) in [
        ("get process", "get process --"),
        ("stop process", "stop process --"),
        ("remove file", "remove file --"),
        ("stop socket", "stop socket --"),
        ("format", "format --"),
    ] {
        let help = helped(command);
        let shown = facts_of(&region(&[], line));
        assert_eq!(
            shown,
            expected_facts(command, line, &help),
            "`{line}`: the region states what `help {command}` states, and nothing else"
        );
    }
}

#[test]
fn should_state_the_registrys_facts_of_what_an_alias_resolves_to_and_none_for_a_function() {
    // ADR-1231 with NOTE 17: an alias is named and then the facts of what it expands to are
    // stated exactly as `help` states them for that command; a function is the session's own and
    // has no contract, so nothing but that and the route to `explain` is stated — no usage, no
    // type, no risk.
    let help = helped("stop process");
    let mut expected = vec![("alias".to_owned(), "get → stop".to_owned())];
    expected.extend(expected_facts("stop process", "stop process --", &help));
    assert_eq!(
        facts_of(&region(&["alias get = stop"], "get process --")),
        expected,
        "under `alias get = stop`, `get process` is `stop process` as `help` states it"
    );
    assert_eq!(
        facts_of(&region(&["fn stop() { echo shadowed }"], "stop process --")),
        [
            (
                "function".to_owned(),
                "defined in this session: fn stop()".to_owned()
            ),
            ("more".to_owned(), "explain <line>".to_owned()),
        ],
        "a function's facts are that it is one, and the route to `explain`"
    );
}

#[test]
fn should_show_the_type_the_registry_declares_beside_each_candidate_in_the_region() {
    // v0.7 §12.3 (FINAL-TST NOTE 17: the earlier proof read `ono --complete`, not the region): a
    // target is shown with its kind and the output type `help` states for it, and a field with its
    // kind and the type its schema contract declares — its unit, and `?` where it may be null.
    let rows = region(&[], "get p");
    // The targets of the tiers this build carries: a plan is the change tier's, a plugin
    // KUANG/11's.
    let targets = [
        Some("process"),
        cfg!(feature = "change").then_some("plan"),
        cfg!(feature = "kuang").then_some("plugin"),
    ];
    for target in targets.into_iter().flatten() {
        let help = helped(&format!("get {target}"));
        let row = rows
            .iter()
            .find(|row| row.split_whitespace().next() == Some(target))
            .unwrap_or_else(|| panic!("`{target}` is offered: {rows:#?}"));
        let columns: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(
            columns.get(1..3),
            Some(&["target", help.output.as_str()][..]),
            "`{target}` is shown with its kind and the type `help get {target}` states: {row}"
        );
    }
    let schema: Value = serde_yaml_ng::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs/contracts/schemas/process.v1.yaml"),
        )
        .expect("the process schema contract"),
    )
    .expect("YAML");
    let rows = region(&[], "get process | where c");
    for field in ["cpu", "cwd", "command"] {
        let declared = support::field(&schema, &format!("fields.{field}"));
        let mut expected = text(&declared, "type").expect("a declared type");
        if let Some(unit) = text(&declared, "unit") {
            expected = format!("{expected}<{unit}>");
        }
        if declared.get("nullable").and_then(Value::as_bool) == Some(true) {
            expected.push('?');
        }
        let row = rows
            .iter()
            .find(|row| row.split_whitespace().next() == Some(field))
            .unwrap_or_else(|| panic!("`{field}` is offered: {rows:#?}"));
        let columns: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(
            columns.get(1..3),
            Some(&["field", expected.as_str()][..]),
            "`{field}` is shown with its kind and the type `process.v1.yaml` declares: {row}"
        );
    }
}

/// The options the candidate rows of a region name, in the order shown.
fn option_rows(rows: &[String]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| row.trim_start_matches("> ").split_whitespace().next())
        .filter(|word| word.starts_with("--"))
        .map(str::to_owned)
        .collect()
}

#[test]
// The completer offers the options of the native command a definition shadows: under `alias
// get = stop`, `get process --` lists `get process`'s `--tree`, `--sample`, `--user` … beneath facts
// that say the line is `stop process`; under `fn stop()`, the native `--confirm` and `--timeout`.
// REASON: product defect, staged in docs/STATE.md (Deferred, ADR-1367) — the facts resolve the
// head in ADR-0011's order (ADR-1231), the option candidates do not. Un-ignore when they do.
#[ignore = "product defect: guidance's candidate rows describe the command a definition shadows"]
fn should_describe_under_an_alias_or_a_function_no_option_of_what_it_shadows() {
    // v0.7 §12.3, §13.1, ADR-1231: the region states the facts of what the head resolves to, and
    // the candidates beneath them — each with its type and doc — are options of that, never of
    // the native command the definition shadows ("they describe a command the line will not
    // run"). An alias of `stop` offers `stop process`'s options as `help stop process` lists them;
    // a function has no contract, so no option is described for it.
    let mut options = helped("stop process").options;
    options.sort();
    let aliased = region(&["alias get = stop"], "get process --");
    let mut offered = option_rows(&aliased);
    offered.sort();
    assert_eq!(
        offered, options,
        "under `alias get = stop` the options offered are `stop process`'s: {aliased:#?}"
    );
    let defined = region(&["fn stop() { echo shadowed }"], "stop process --");
    assert_eq!(
        option_rows(&defined),
        Vec::<String>::new(),
        "a function declares no option, and none of the native command it shadows is offered: \
         {defined:#?}"
    );
}
