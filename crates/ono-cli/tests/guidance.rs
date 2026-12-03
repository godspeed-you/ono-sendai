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
        get.lines()
            .any(|row| row.starts_with("mutation") && row.contains("no")),
        "`get` is not: {get}"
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
