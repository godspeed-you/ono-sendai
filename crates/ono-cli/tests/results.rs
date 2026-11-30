//! Retained results and their references, from the outside (v0.7 §16, §17, §31, §42, §45.7).
//!
//! v0.7 §17.3: "Expired references MUST fail explicitly. They MUST NOT silently rerun the producing
//! command." §45.7: "Return an explicit existing/result-ref-specific expiry error; expiration MUST
//! NOT trigger implicit re-execution." ADR-1132 decision 4 makes that a fix in both places a
//! reference is read: as a pipeline's source and inside a stage. Every producing command here
//! appends a line to a log when it runs, so a re-run is a second line a user could count.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::{Scratch, scratch};

mod support;

/// A pipeline that produces `[value]` and records, in `runs.log`, that it ran.
fn producing(value: u32) -> String {
    format!("exec:sh -c 'echo ran >> runs.log; echo [{value}]' | from json")
}

fn run_in(directory: &Scratch, script: &str) -> ono_testkit::Run {
    support::isolated(directory)
        .cwd(directory.path())
        .args(["-c", script])
        .run()
}

fn runs(directory: &Scratch) -> usize {
    std::fs::read_to_string(directory.path().join("runs.log"))
        .unwrap_or_default()
        .lines()
        .count()
}

#[test]
fn should_fail_an_expired_reference_without_running_anything() {
    // The first result is evicted by the second (one result is retained), and the file its
    // provider read is gone: a re-run would answer `io.not_found`, a provider call would fail, and
    // either would leave a trace. The answer is the reference's own error.
    let directory = scratch();
    std::fs::write(directory.path().join("probe"), "x").expect("a probe file");
    let script = format!(
        "set config limits.history_results = 1; get file probe | select name; exec:rm probe; {}; \
         @-2 | to json",
        producing(2)
    );
    let run = run_in(&directory, &script);

    assert!(
        !run.status().is_success(),
        "an expired reference fails: stdout {:?}",
        run.stdout()
    );
    assert!(
        run.stderr().contains("result.expired") || run.stderr().contains("Ono-Sendai-E2001"),
        "§45.7: the failure is the expiry error, not a lookup miss or a provider error: {:?}",
        run.stderr()
    );
    assert!(
        !run.stderr().contains("io.not_found") && !run.stderr().contains("Ono-Sendai-E0301"),
        "§17.3: nothing re-read the file the expired result came from: {:?}",
        run.stderr()
    );
    assert_eq!(runs(&directory), 1, "§17.3: nothing ran a second time");
}

#[test]
fn should_fail_an_expired_reference_inside_a_stage_instead_of_answering_null() {
    let directory = scratch();
    let script = format!(
        "set config limits.history_results = 1; {}; {}; let seven = [7]; $seven | where @-2 == null | to json",
        producing(1),
        producing(2)
    );
    let run = run_in(&directory, &script);
    assert!(
        !run.stdout().contains("[7]"),
        "ADR-1132: an expired reference is not `null` inside a stage: {:?}",
        run.stdout()
    );
    assert!(
        run.stderr().contains("result.expired") || run.stderr().contains("Ono-Sendai-E2001"),
        "the stage fails with the expiry error: {:?}",
        run.stderr()
    );
    assert_eq!(runs(&directory), 2, "§17.3: nothing ran a third time");
}

#[test]
fn should_fail_a_reference_no_result_answers_with_its_own_error() {
    let directory = scratch();
    for script in [
        "@-3 | to json",
        "let seven = [7]; $seven | where @-3 == null | to json",
    ] {
        let run = run_in(&directory, &format!("{}; {script}", producing(1)));
        assert!(
            !run.status().is_success() && !run.stdout().contains("[7]"),
            "`{script}`: a reference to a result never produced fails: {:?}",
            run.stdout()
        );
        assert!(
            run.stderr().contains("result.not_retained")
                || run.stderr().contains("Ono-Sendai-E2002"),
            "`{script}`: never-retained is its own answer, not `resolve.target_not_found`: {:?}",
            run.stderr()
        );
    }
}

#[test]
fn should_never_rerun_a_command_to_answer_a_reference() {
    // §16.6: reuse is reuse. A reference answers the retained values; reaching for the current
    // state is running the command again, which only the user does.
    let directory = scratch();
    let script = format!(
        "{}; @-1 | to json; @-1 | to json; let five = [5]; $five | where @-1 != null | to json",
        producing(4)
    );
    let run = run_in(&directory, &script);
    run.assert_success();
    assert_eq!(
        run.stdout().matches("[4]").count(),
        2,
        "both reuses answer the retained value: {:?}",
        run.stdout()
    );
    assert_eq!(
        runs(&directory),
        1,
        "§16.6: three reuses ran the producing command no further times"
    );
}

#[test]
fn should_expire_a_result_older_than_its_configured_age() {
    // v0.7 §31.1: retention considers age. Zero keeps nothing reusable, as every other zero
    // among the retention limits does (ADR-1191).
    let directory = scratch();
    let script = format!(
        "set config limits.history_result_age_ms = 0; {}; @-1 | to json",
        producing(1)
    );
    let run = run_in(&directory, &script);
    assert!(
        run.stderr().contains("result.expired") && run.stderr().contains("history_result_age_ms"),
        "a result past the age limit expired, and the error names the limit: {:?}",
        run.stderr()
    );
    assert_eq!(runs(&directory), 1, "§17.3: nothing ran a second time");
}

#[test]
fn should_keep_a_sensitive_value_out_of_retention() {
    // v0.7 §17.4 under the configured policy (ADR-1193): with
    // `history.exclude_sensitive_results` on, a result holding a secret the history policy names
    // is not retained, the shell says so, and `@-1` fails with the reason. By default it is kept
    // redacted (ADR-0262).
    let directory = scratch();
    std::fs::write(
        directory.path().join("secret.json"),
        r#"[{"cmd":"psql --password=hunter2"}]"#,
    )
    .expect("a fixture");
    let withheld = run_in(
        &directory,
        "set config history.exclude_sensitive_results = true; exec:cat secret.json | from json | \
         select cmd; @-1 | to json",
    );
    assert!(
        withheld.stderr().contains("withheld this result"),
        "the shell says it withheld the result: {:?}",
        withheld.stderr()
    );
    assert!(
        withheld.stderr().contains("result.not_retained") && withheld.stderr().contains("withheld"),
        "`@-1` fails with the reason, not with the secret: {:?}",
        withheld.stderr()
    );
    assert!(
        !withheld.stdout().lines().any(|line| line.starts_with('[')),
        "`@-1 | to json` printed nothing, the secret least of all: {:?}",
        withheld.stdout()
    );

    let redacted = run_in(
        &directory,
        "exec:cat secret.json | from json | select cmd | to json; exec:cat secret.json | from json; \
         @-1 | to json",
    );
    let last = redacted
        .stdout()
        .lines()
        .last()
        .unwrap_or_default()
        .to_owned();
    assert!(
        last.contains("<redacted>") && !last.contains("hunter2"),
        "by default the retained copy is redacted: {last:?}"
    );
}
