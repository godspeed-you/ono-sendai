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
    // here carry a payload and a key no trace may contain; the history keeps one result, so the
    // second evicts the first; the styled rendering fails on purpose (ADR-1173), so the fallback
    // is traced too.
    let home = scratch();
    let trace = home.path().join("trace.jsonl");
    let run = isolated(&home)
        .env(TRACE, trace.display().to_string())
        .env("ONO_LIMITS_HISTORY_RESULTS", "1")
        .env("ONO_TEST_RENDER_FAILURE", "styled")
        .env_remove("NO_COLOR")
        .args([
            "--color=always",
            "-c",
            "let a = [{zqpayloadkey: \"zq-secret-payload-1\"}]; $a; \
             let b = [{zqother: \"zq-secret-payload-2\"}]; $b",
        ])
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
