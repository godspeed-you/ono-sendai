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
fn should_fail_an_item_of_an_expired_current_result_as_expired() {
    // v0.7 §17.3, §45.7: `@N` reads item N of the current result (ADR-1192 decision 6). When that
    // result was retained and has aged out, the item is not "not found" — the result it belonged to
    // is gone, and the answer is the reference's own expiry error, with nothing run again.
    let directory = scratch();
    let script = format!(
        "set config limits.history_result_age_ms = 0; {}; @1 | to json",
        producing(1)
    );
    let run = run_in(&directory, &script);
    assert!(
        !run.status().is_success(),
        "an item of an expired result fails: stdout {:?}",
        run.stdout()
    );
    assert!(
        run.stderr().contains("result.expired"),
        "§45.7: the failure is the expiry error, not a lookup miss: {:?}",
        run.stderr()
    );
    assert!(
        !run.stderr().contains("target_not_found"),
        "an expired result is not an absent item: {:?}",
        run.stderr()
    );
    assert_eq!(runs(&directory), 1, "§17.3: nothing ran a second time");
}

#[test]
fn should_still_fail_an_item_past_the_end_of_a_live_result_as_not_found() {
    // ADR-1192 decision 6: `@N` past the end of a result that is still retained keeps
    // `resolve.target_not_found` — the result answers, and it has no such item.
    let directory = scratch();
    let script = format!("{}; @5 | to json", producing(1));
    let run = run_in(&directory, &script);
    assert!(
        run.stderr().contains("target_not_found"),
        "an item a live result does not have is not found: {:?}",
        run.stderr()
    );
}

#[test]
fn should_read_item_n_of_the_current_result_inside_a_stage_expression() {
    // `language.yaml`'s `@N`: "Item N of the current result" — in a stage's predicate as at the
    // head of a pipeline (ADR-1199, ADR-1208). It used to read `null` there, whatever the result held.
    let directory = scratch();
    let script = format!(
        "let s = [1, 7, 3]; {}; $s | where @ == @1 | to json",
        producing(7)
    );
    let run = run_in(&directory, &script);
    assert!(
        run.status().is_success(),
        "the stage ran: {:?}",
        run.stderr()
    );
    assert_eq!(
        run.stdout().lines().last(),
        Some("[7]"),
        "`@1` in the predicate is item 1 of the current result: {:?} {:?}",
        run.stdout(),
        run.stderr()
    );
    assert_eq!(runs(&directory), 1, "§17.3: nothing ran a second time");
}

#[test]
fn should_fail_an_item_of_an_expired_current_result_inside_a_stage_as_expired() {
    // v0.7 §17.3: "Expired references MUST fail explicitly" — and an item of an expired result
    // inside a predicate is not a `null` that `== null` happily matches (ADR-1208).
    let directory = scratch();
    let script = format!(
        "set config limits.history_result_age_ms = 0; let s = [1, null]; {}; \
         $s | where @1 == null | to json",
        producing(7)
    );
    let run = run_in(&directory, &script);
    assert!(
        !run.status().is_success(),
        "an item of an expired result fails the stage: stdout {:?}",
        run.stdout()
    );
    assert!(
        run.stderr().contains("result.expired"),
        "§45.7: the failure is the expiry error: {:?}",
        run.stderr()
    );
    assert!(
        !run.stdout().contains("[1,null]") && !run.stdout().contains("[null]"),
        "the predicate never read `null` for the gone item: {:?}",
        run.stdout()
    );
}

#[test]
fn should_fail_an_item_past_the_end_inside_a_stage_as_not_found() {
    // ADR-1192 decision 6 inside a stage: an item a live result does not have is not found.
    let directory = scratch();
    let script = format!(
        "let s = [1, null]; {}; $s | where @5 == null | to json",
        producing(7)
    );
    let run = run_in(&directory, &script);
    assert!(
        run.stderr().contains("target_not_found"),
        "an item a live result does not have is not found, not `null`: {:?} {:?}",
        run.stdout(),
        run.stderr()
    );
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

/// An interactive `ono` on a pseudo-terminal whose state lives in `directory`.
fn interactive_in(directory: &Scratch) -> ono_testkit::Guarded<ono_process::PtySession> {
    let mut executor = ono_process::Executor::detached();
    let home = directory.path().display().to_string();
    let command = ono_process::Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", home.clone())
        .env("XDG_STATE_HOME", format!("{home}/state"))
        .env("XDG_CONFIG_HOME", format!("{home}/xdg"))
        .env("ONO_CONFIG_DIR", format!("{home}/ono"))
        .current_dir(directory.path());
    executor
        .run_pty(&command, ono_process::WindowSize::new(24, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available")
}

const PROMPT: &str = "local://";

#[test]
fn should_persist_no_result_payload_by_default() {
    // v0.7 §16.5, §42.2, §46.5 (ADR-1194): the history entry records the result's reference and
    // summary — type and count — and nothing the result held.
    let directory = scratch();
    std::fs::write(
        directory.path().join("data.json"),
        r#"[{"marker":"PAYLOAD-7f3a"},{"marker":"PAYLOAD-7f3b"}]"#,
    )
    .expect("a fixture");
    let budget = std::time::Duration::from_secs(15);
    let mut shell = interactive_in(&directory);
    let _ = support::read_until(&mut shell, PROMPT, budget);
    shell
        .write_all(b"exec:cat data.json | from json\n")
        .expect("input");
    let shown = support::read_until(&mut shell, "PAYLOAD-7f3b", budget);
    assert!(
        shown.contains("PAYLOAD-7f3b"),
        "the result was shown: {shown:?}"
    );
    let _ = support::read_until(&mut shell, PROMPT, budget);
    // An adapted program's output (T-REV S16): `ls` lists a file whose name is the marker.
    std::fs::write(directory.path().join("ADAPTED-9c1e.txt"), "x").expect("a fixture");
    shell.write_all(b"ls\n").expect("input");
    let listed = support::read_until(&mut shell, "ADAPTED-9c1e", budget);
    assert!(listed.contains("ADAPTED-9c1e"), "ls listed it: {listed:?}");
    let _ = support::read_until(&mut shell, PROMPT, budget);
    // A candidate list, drawn by two Tabs and then abandoned with Ctrl-U.
    std::fs::write(directory.path().join("zq-cand-alpha.txt"), "x").expect("a fixture");
    std::fs::write(directory.path().join("zq-cand-beta.txt"), "x").expect("a fixture");
    shell.write_all(b"echo zq-cand-\t\t").expect("input");
    let offered = support::read_until(&mut shell, "zq-cand-beta", budget);
    assert!(
        offered.contains("zq-cand-alpha"),
        "the candidates were drawn: {offered:?}"
    );
    shell.write_all(b"\x15exit\n").expect("input");
    let _ = shell.wait();

    let file = std::fs::read_to_string(directory.path().join("state/ono/history.jsonl"))
        .expect("the history file was written");
    assert!(
        !file.contains("ADAPTED-9c1e"),
        "§16.5: no adapted output reached the history file: {file}"
    );
    assert!(
        !file.contains("zq-cand-"),
        "no candidate list reached it: {file}"
    );
    assert!(
        !file.contains('\u{1b}') && !file.contains("\\u001b"),
        "no escape sequence reached it, raw or escaped: {file}"
    );
    assert!(
        !file.contains("local://"),
        "no prompt frame reached it: {file}"
    );
    let entry: serde_json::Value = serde_json::from_str(
        file.lines()
            .find(|line| line.contains("from json"))
            .expect("the command was recorded"),
    )
    .expect("a JSON line");
    assert_eq!(entry["format"], 2);
    assert!(
        entry["result_ref"]
            .as_u64()
            .is_some_and(|number| number >= 1),
        "the entry names the result it left: {entry}"
    );
    assert_eq!(
        entry["result_summary"]["count"], 2,
        "and summarises it: {entry}"
    );
    assert!(
        !file.contains("PAYLOAD-7f3"),
        "§16.5: no value of the result reached the history file: {file}"
    );
}
#[test]
fn should_show_the_retained_result_footer_only_at_an_interactive_terminal() {
    // v0.7 §38.1, §6.6, §44.2 (ADR-1196): a retained result of records ends with one line naming
    // its reference at an interactive terminal, apart from the columns; a list of plain values
    // stays quiet; a pipe and `-c` never get it.
    let directory = scratch();
    let budget = std::time::Duration::from_secs(15);
    let mut shell = interactive_in(&directory);
    let _ = support::read_until(&mut shell, PROMPT, budget);
    shell.write_all(b"get user 0\n").expect("input");
    let seen = support::read_until(&mut shell, "(@-1)", budget);
    let footer = seen
        .lines()
        .find(|line| line.contains("(@-1)"))
        .unwrap_or_default();
    assert!(
        footer.starts_with("1 User value  result ") && footer.trim_end().ends_with(" (@-1)"),
        "the footer names the count, the type and the reference: {seen:?}"
    );
    assert!(
        !footer.contains("root"),
        "§6.6: the footer is its own line, not a column of the rows: {footer:?}"
    );
    let _ = support::read_until(&mut shell, PROMPT, budget);
    shell.write_all(b"let n = [4, 5]; $n\n").expect("input");
    let quiet = support::read_until(&mut shell, PROMPT, budget);
    assert!(
        !quiet.contains("(@-1)"),
        "§44.2: plain values stay without a footer: {quiet:?}"
    );
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();

    let piped = run_in(&directory, "get user 0");
    assert!(
        !piped.stdout().contains("(@-1)"),
        "a pipe and `-c` never get the footer (ADR-1159): {:?}",
        piped.stdout()
    );
}

#[test]
fn should_withhold_a_secret_held_under_a_secret_named_field() {
    // ADR-1235 (T-REV S13): the reviewer's reproduction. `$env | select AWS_SECRET_ACCESS_KEY`
    // holds the key under its name, and its text matches no pattern; under
    // `history.exclude_sensitive_results` it is withheld, said so, and `@-1` does not reuse it.
    let directory = scratch();
    let run = support::isolated(&directory)
        .cwd(directory.path())
        .env("AWS_SECRET_ACCESS_KEY", "wJalrXUtnFEMI")
        .args([
            "-c",
            "set config history.exclude_sensitive_results = true; \
             $env | select AWS_SECRET_ACCESS_KEY; @-1 | to json",
        ])
        .run();
    assert!(
        run.stderr().contains("withheld this result"),
        "the shell says it withheld the result: {:?}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("result.not_retained"),
        "`@-1` fails rather than reusing the secret: {:?}",
        run.stderr()
    );
    assert!(
        !run.stdout().contains("[{\"AWS_SECRET_ACCESS_KEY\""),
        "nothing reused the secret: {:?}",
        run.stdout()
    );
}

#[test]
fn should_show_no_footer_on_an_answer_about_the_session() {
    // Dogfood DF-15 (v0.7 §44.2): `now`, `at -2m`, `look`, `explain …`, `get recorder` and
    // `inspect presentation` each ended with `1 … value  result N (@-1)`. The footer offers a value
    // to reuse; a record with no identity — a temporal context, a profile, a plan of execution —
    // or a view generated of a place is an answer about the session, and stays quiet. An object
    // still gets it (ADR-1196, ADR-1302).
    let directory = scratch();
    let budget = std::time::Duration::from_secs(15);
    let mut shell = interactive_in(&directory);
    let _ = support::read_until(&mut shell, PROMPT, budget);
    for line in ["now", "inspect presentation", "explain get process", "look"] {
        shell
            .write_all(format!("{line}\n").as_bytes())
            .expect("input");
        let seen = support::read_until(&mut shell, PROMPT, budget);
        assert!(
            !seen.contains("(@-1)"),
            "`{line}` is an answer about the session, with no footer: {seen:?}"
        );
    }
    shell.write_all(b"get user 0\n").expect("input");
    let seen = support::read_until(&mut shell, "(@-1)", budget);
    assert!(seen.contains("1 User value  result "), "{seen:?}");
    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}
