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

#[test]
fn should_offer_the_same_candidates_with_guidance_on_and_off() {
    // v0.7 §12.1, ADR-1137 decision 4: guidance changes how candidates are shown, never which or
    // in what order.
    let home = scratch();
    for line in [
        "get pro",
        "get process | where c",
        "get process | sort ",
        "stop ",
    ] {
        let on = complete(home.path(), line, &[("ONO_COMPLETION_GUIDANCE", "true")]);
        let off = complete(home.path(), line, &[("ONO_COMPLETION_GUIDANCE", "false")]);
        assert_eq!(on, off, "`{line}`: the same candidates, the same order");
        assert!(!candidates(&on).is_empty(), "`{line}` offers something");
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
