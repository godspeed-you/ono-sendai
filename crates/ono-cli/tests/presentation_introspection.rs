//! Presentation introspection and presentation tracing (v0.7 §5.8, §34, §39.2, §43.1; ADR-1266,
//! ADR-1267, ADR-1268).
//!
//! Every proof runs the shell from outside: the record `inspect presentation` answers, the bytes a
//! redirected run writes, the lines a trace file receives (AGENTS.md §11).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;

use ono_testkit::{Scratch, scratch};
use serde_yaml_ng::Value;

use support::isolated;

/// The process-environment variable that names the trace file (ADR-1268).
const TRACE: &str = "ONO_PRESENTATION_TRACE";

/// The events a trace file received, one JSON object per line.
fn events(dir: &Scratch, name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    text.lines()
        .map(|line| {
            serde_yaml_ng::from_str(line).unwrap_or_else(|error| {
                panic!("a trace line is one JSON object: {line:?} ({error})")
            })
        })
        .collect()
}

/// The names of `events`, in order.
fn names(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|event| event["event"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn should_trace_no_result_payload_by_default() {
    // §34.1: presentation decisions are inspectable without a debugger; §34.2 names the events;
    // §34.3: "Tracing MUST NOT record full sensitive command results by default." The results
    // here carry a payload and a key no trace may contain; the history keeps sixteen results, so
    // the seventeenth after the first evicts it; the styled rendering fails on purpose
    // (ADR-1173), so the fallback is traced too. The hook is read by a run that reads no
    // configuration (ADR-1332), whose history keeps Appendix A's sixteen results.
    let home = scratch();
    let trace = home.path().join("trace.jsonl");
    let script = format!(
        "let a = [{{zqpayloadkey: \"zq-secret-payload-1\"}}]; $a; \
         let b = [{{zqother: \"zq-secret-payload-2\"}}]{}",
        "; $b".repeat(17)
    );
    let run = isolated(&home)
        .env(TRACE, trace.display().to_string())
        .env("ONO_TEST_RENDER_FAILURE", "styled")
        .env_remove("NO_COLOR")
        .args(["--no-config", "--color=always", "-c", &script])
        .run();
    run.assert_success();
    assert!(
        run.stdout().contains("zq-secret-payload-2"),
        "the results were drawn: {}",
        run.output()
    );

    let text = std::fs::read_to_string(&trace).expect("the trace file was written");
    assert!(
        !text.contains("zq"),
        "no value and no key of a result reaches the trace:\n{text}"
    );
    let events = events(&home, "trace.jsonl");
    let names = names(&events);
    for expected in [
        "presentation.capabilities_detected",
        "presentation.profile_selected",
        "presentation.descriptor_resolved",
        "presentation.view_selected",
        "presentation.render_fallback",
        "history.result_ref_evicted",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "the trace records `{expected}`; it holds {names:?}"
        );
    }
    let resolved = events
        .iter()
        .find(|event| event["event"] == "presentation.descriptor_resolved")
        .unwrap();
    assert_eq!(
        resolved["view_source"], "fallback",
        "the descriptor event says which source won: {resolved:?}"
    );
    let evicted = events
        .iter()
        .find(|event| event["event"] == "history.result_ref_evicted")
        .unwrap();
    assert_eq!(
        evicted["result"], 1,
        "the first result was evicted: {evicted:?}"
    );
    assert_eq!(evicted["expiry"], "count", "{evicted:?}");
    let fallback = events
        .iter()
        .find(|event| event["event"] == "presentation.render_fallback")
        .unwrap();
    assert_eq!(fallback["to"], "plain", "{fallback:?}");
}

#[test]
fn should_trace_nothing_and_write_no_file_unless_asked() {
    // §5.8: diagnostics never become required runtime state — without the switch there is no
    // file, and the output is the same bytes.
    let home = scratch();
    let traced = isolated(&home)
        .env(TRACE, home.path().join("on.jsonl").display().to_string())
        .args(["-c", "let n = [1, 2, 3]; $n"])
        .run();
    let untraced = isolated(&home)
        .env_remove(TRACE)
        .args(["-c", "let n = [1, 2, 3]; $n"])
        .run();
    traced.assert_success();
    untraced.assert_success();
    assert_eq!(
        traced.stdout(),
        untraced.stdout(),
        "tracing changes no byte of the output"
    );
    assert!(
        home.path().join("on.jsonl").exists(),
        "the switch writes its file"
    );
    let empty = isolated(&home)
        .env(TRACE, "")
        .args(["-c", "let n = [1, 2, 3]; $n"])
        .run();
    empty.assert_success();
    assert_eq!(
        empty.stderr(),
        "",
        "an empty switch is off and says nothing"
    );
}

/// The one `ono.presentation/1` record a `to json` stage printed.
fn presentation(run: &ono_testkit::Run) -> Value {
    let rows = support::rows(run);
    assert_eq!(rows.len(), 1, "one record: {rows:?}");
    rows.into_iter().next().unwrap()
}

/// `script` run in a shell isolated from this machine's configuration, at no terminal.
fn introspect(home: &Scratch, script: &str) -> ono_testkit::Run {
    isolated(home)
        .env("TERM", "xterm-256color")
        .env("COLUMNS", "100")
        .env_remove("NO_COLOR")
        .env_remove(TRACE)
        .args(["-c", script])
        .run()
}

#[test]
fn should_follow_no_symlink_and_keep_the_trace_file_private() {
    // FINAL-SEC N1: the trace file was opened following symlinks, and an existing file kept its
    // mode — with the variable naming a symlink to a 0644 file, the trace went into the target,
    // which stayed readable by everyone (ADR-1268 says "opened … with mode 0600").
    use std::os::unix::fs::PermissionsExt;
    let home = scratch();
    let target = home.path().join("elsewhere.txt");
    std::fs::write(&target, "untouched\n").expect("a file to point at");
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).expect("0644");
    let link = home.path().join("trace-link.jsonl");
    std::os::unix::fs::symlink(&target, &link).expect("a symlink");
    isolated(&home)
        .env(TRACE, link.display().to_string())
        .args(["-c", "echo traced"])
        .run()
        .assert_success();
    assert_eq!(
        std::fs::read_to_string(&target).expect("the target"),
        "untouched\n",
        "nothing was traced through the symlink"
    );

    let existing = home.path().join("existing.jsonl");
    std::fs::write(&existing, "").expect("an existing trace file");
    std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o644)).expect("0644");
    isolated(&home)
        .env(TRACE, existing.display().to_string())
        .args(["-c", "echo traced"])
        .run()
        .assert_success();
    let mode = std::fs::metadata(&existing)
        .expect("the trace file")
        .permissions()
        .mode();
    assert_eq!(
        mode & 0o777,
        0o600,
        "an existing trace file is made private"
    );
    assert!(
        !events(&home, "existing.jsonl").is_empty(),
        "and it is traced into"
    );

    let fifo = home.path().join("trace.fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "a FIFO to point at");
    let started = std::time::Instant::now();
    isolated(&home)
        .env(TRACE, fifo.display().to_string())
        .args(["-c", "echo traced"])
        .run()
        .assert_success();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "a FIFO nobody reads is not waited on"
    );
}

#[test]
fn should_answer_help_and_completion_from_the_registry() {
    // §39.2: "through the existing command vocabulary"; AGENTS.md §7: help and completion come
    // from the registry, and no `console` namespace exists.
    let home = scratch();
    let help = introspect(&home, "help inspect presentation");
    help.assert_success();
    assert!(
        help.stdout().contains("inspect presentation")
            && help.stdout().contains("ono.presentation/1"),
        "help is generated from the contract: {}",
        help.stdout()
    );
    let completed = isolated(&home).args(["--complete", "inspect pres"]).run();
    completed.assert_success();
    assert!(
        completed.stdout().contains("\"presentation\""),
        "completion offers the target: {}",
        completed.stdout()
    );
    let console = isolated(&home).args(["--complete", "inspect "]).run();
    assert!(
        !console.stdout().contains("console"),
        "no `console` target exists: {}",
        console.stdout()
    );
}

#[test]
fn should_show_the_profile_and_its_policies() {
    // §39.2: the selected profile, terminal size and capabilities, colour and Unicode policy,
    // guidance policy.
    let home = scratch();
    let record = presentation(&introspect(&home, "inspect presentation | to json"));
    assert_eq!(record["styling"], "plain", "a pipe is plain: {record:?}");
    assert_eq!(record["stdout"], "pipe", "{record:?}");
    assert_eq!(record["stdout_terminal"], false, "{record:?}");
    assert_eq!(
        record["width"], 100,
        "a stated COLUMNS is the width: {record:?}"
    );
    assert_eq!(record["width_tier"], "full", "{record:?}");
    assert_eq!(record["color_setting"], "auto", "{record:?}");
    assert_eq!(record["guidance_setting"], true, "{record:?}");
    assert_eq!(record["hyperlinks"], false, "{record:?}");
    assert!(
        record["values"].is_null() && record["view_source"].is_null(),
        "no value was given, so the value half is null: {record:?}"
    );

    let narrow = presentation(
        &isolated(&home)
            .env("COLUMNS", "58")
            .env("NO_COLOR", "1")
            .env_remove(TRACE)
            .args(["--plain", "-c", "inspect presentation | to json"])
            .run(),
    );
    assert_eq!(narrow["width"], 58, "{narrow:?}");
    assert_eq!(narrow["width_tier"], "narrow", "{narrow:?}");
    assert_eq!(
        narrow["color_setting"], "never",
        "NO_COLOR is the colour policy: {narrow:?}"
    );
    assert_eq!(narrow["color"], "none", "{narrow:?}");
    assert_eq!(
        narrow["tty_setting"], "plain",
        "--plain is the TTY policy: {narrow:?}"
    );
}

#[test]
fn should_name_the_precedence_source_that_won() {
    // §5.5, §5.8: for a given value, the descriptor inputs and the source that won.
    let home = scratch();
    // The values' shape decides: the generic fallback.
    let scalars = presentation(&introspect(
        &home,
        "let n = [1, 2, 3]; $n | inspect presentation | to json",
    ));
    assert_eq!(scalars["values"], 3, "{scalars:?}");
    assert_eq!(scalars["shape"], "scalars", "{scalars:?}");
    assert_eq!(scalars["view"], "table", "{scalars:?}");
    assert_eq!(scalars["view_source"], "fallback", "{scalars:?}");
    assert_eq!(scalars["fields_source"], "fallback", "{scalars:?}");
    assert!(scalars["requested_view"].is_null() && scalars["hint"].is_null());

    // A `select` is the user's projection of the fields; the schema still answers the view.
    let selected = presentation(&introspect(
        &home,
        "get process | take 2 | select pid name | inspect presentation | to json",
    ));
    assert_eq!(selected["fields_source"], "user_projection", "{selected:?}");
    assert_eq!(
        selected["fields"],
        serde_yaml_ng::from_str::<Value>("[pid, name]").unwrap()
    );

    // The schema contract's own view: `ono.presentation/1` names `record`.
    let schema = presentation(&introspect(
        &home,
        "inspect presentation | inspect presentation | to json",
    ));
    assert_eq!(schema["schema"], "ono.presentation/1", "{schema:?}");
    assert_eq!(schema["schema_view"], "record", "{schema:?}");
    assert_eq!(schema["view"], "record", "{schema:?}");
    assert_eq!(schema["view_source"], "schema", "{schema:?}");

    // The user's request outranks the schema.
    let asked = presentation(&introspect(
        &home,
        "inspect presentation | inspect presentation --view table | to json",
    ));
    assert_eq!(asked["requested_view"], "table", "{asked:?}");
    assert_eq!(asked["view_source"], "user_projection", "{asked:?}");

    // The width budget at standard output: a pipe is drawn plain, every column kept.
    let budget = presentation(&introspect(
        &home,
        "get process | take 3 | inspect presentation | to json",
    ));
    assert_eq!(budget["drawn_as"], "table", "{budget:?}");
    assert_eq!(budget["layout"], "table", "{budget:?}");
    assert_eq!(
        budget["kept"], budget["fields"],
        "plain keeps every field: {budget:?}"
    );
    assert_eq!(budget["fallback"], "none", "{budget:?}");
    assert!(
        budget["identity_fields"]
            .as_sequence()
            .is_some_and(|fields| !fields.is_empty()),
        "{budget:?}"
    );
}

#[test]
fn should_report_the_view_that_was_asked_for_by_its_own_name() {
    // FINAL-ARC N2: `--view record` reported `requested_view: list`, because the built-in view
    // it is drawn with is the list form, and the answer was read back from that. The question
    // the field answers is what the person asked for.
    let home = scratch();
    for asked in ["table", "list", "record", "tree", "raw", "hex"] {
        let answer = presentation(&introspect(
            &home,
            &format!("inspect presentation | inspect presentation --view {asked} | to json"),
        ));
        assert_eq!(answer["requested_view"], asked, "{answer:?}");
    }
}

#[test]
fn should_refuse_a_view_nobody_can_ask_for() {
    let home = scratch();
    let run = introspect(&home, "inspect presentation --view hologram");
    assert!(!run.status().is_success(), "{}", run.output());
    assert!(
        run.stderr().contains("hologram") && run.stderr().contains("table, list"),
        "the refusal names the views: {}",
        run.stderr()
    );
}

#[test]
fn should_report_the_fallback_a_failing_renderer_took() {
    // §5.6, §5.8: the fallback decision is observed — the values are drawn once, for nobody —
    // and the probe itself writes no presentation notice (ADR-1267, ADR-1173).
    let home = scratch();
    for (failure, expected) in [("styled", "plain"), ("always", "unrendered")] {
        let run = isolated(&home)
            .env("ONO_TEST_RENDER_FAILURE", failure)
            .env_remove("NO_COLOR")
            .env_remove(TRACE)
            .args([
                "--no-config",
                "--color=always",
                "-c",
                "let n = [1, 2]; $n | inspect presentation | to json",
            ])
            .run();
        let record = presentation(&run);
        assert_eq!(record["fallback"], expected, "{failure}: {record:?}");
        assert!(
            !run.stderr().contains("presentation:"),
            "{failure}: the probe reports nothing of its own: {}",
            run.stderr()
        );
    }
}

#[test]
fn should_write_no_escape_bytes_when_redirected() {
    // §5.8, §27.3: introspection never corrupts machine output — into a pipe and into a file,
    // at a capable TERM, its bytes carry no escape; and it changes nothing that runs after it.
    let home = scratch();
    let piped = introspect(&home, "get process | take 2 | inspect presentation");
    piped.assert_success();
    assert!(
        !piped.stdout().contains('\u{1b}') && piped.stdout().contains("view_source"),
        "a pipe gets the record, plain: {:?}",
        piped.stdout()
    );
    let file = home.path().join("presentation.txt");
    let redirected = isolated(&home)
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .env_remove(TRACE)
        .args([
            "--color=always",
            "-c",
            &format!("inspect presentation > {}", file.display()),
        ])
        .run();
    redirected.assert_success();
    let written = std::fs::read_to_string(&file).expect("the redirect wrote the file");
    assert!(
        !written.contains('\u{1b}') && written.contains("styling"),
        "a file gets the record without an escape byte, even with colour forced: {written:?}"
    );

    // Metadata only (§43.1): what runs after it is drawn exactly as it is without it.
    let without = introspect(&home, "let n = [1, 2, 3]; $n");
    let with = introspect(
        &home,
        "let n = [1, 2, 3]; $n | inspect presentation | to json > /dev/null; $n",
    );
    assert_eq!(
        with.stdout(),
        without.stdout(),
        "nothing depends on having asked"
    );
}

#[test]
fn should_draw_only_the_profile_when_no_values_were_given() {
    // Dogfood DF-16 (v0.7 §44.1): `inspect presentation` with nothing piped drew its eighteen
    // value-only fields — `values`, `schema`, `shape`, … `fallback` — as `null` rows. The command
    // hints the fields it answered (the descriptor's command-hint tier, ADR-1156); the value still
    // carries every field, null where nothing was given.
    let home = scratch();
    let drawn = introspect(&home, "inspect presentation");
    drawn.assert_success();
    let text = drawn.stdout();
    assert!(
        text.to_lowercase().contains("width"),
        "the profile is drawn: {text}"
    );
    for value_only in [
        "dropped_for_tier",
        "fields_source",
        "schema_view",
        "fallback",
    ] {
        assert!(
            !text.to_lowercase().contains(value_only),
            "`{value_only}` is not drawn when no values were given: {text}"
        );
    }
    let record = presentation(&introspect(&home, "inspect presentation | to json"));
    assert!(
        record["fallback"].is_null() && record["values"].is_null(),
        "the value keeps the field, null: {record:?}"
    );
    let described = presentation(&introspect(
        &home,
        "get process | take 1 | inspect presentation | to json",
    ));
    assert!(!described["values"].is_null(), "{described:?}");
}
