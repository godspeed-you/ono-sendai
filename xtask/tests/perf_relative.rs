//! v0.7's performance gate: the candidate against the previous release, measured interleaved on
//! one host and held to a stated tolerance (v0.7 §30.2, §30.5, §46.7; v0.4.1 §32.4; ADR-1386).
//!
//! The absolute baseline of `docs/contracts/hardening/performance_baseline.json` was measured on
//! an eight-core reference machine this run does not have, and the harness rightly refuses to
//! read a figure from another machine, or from a loaded one, as a verdict. What one host *can*
//! decide is whether v0.7 is slower than v0.6.6 on that host, if the two are sampled alternately
//! so that whatever else the host is doing falls on both. That is what these tests hold: a
//! comparison that fails when the candidate is pushed past the tolerance, a sampler that
//! interleaves real binaries, and the recorded v0.7 baseline itself.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use xtask::perf::relative::{
    self, HostEnvironment, KEYSTROKE_TOLERANCE, RelativeBaseline, RelativeTolerance, TOLERANCE,
};
use xtask::perf::{Baseline, Benchmark, Comparison, KeystrokeLatency, Measurement, Runner};

mod support;

/// One complete §32.3 record of `benchmark`, `first_ms` to its first value and `complete_ms` to
/// its completion, measured on `environment` by a release build.
fn record(benchmark: &str, environment: &str, first_ms: f64, complete_ms: f64) -> Measurement {
    let text = format!(
        r#"{{
          "version": 1,
          "environment": "{environment}",
          "measurements": [{{
            "benchmark": "{benchmark}",
            "profile": "S",
            "commit": "0000000000000000000000000000000000000000",
            "environment": "{environment}",
            "temperature": "cold",
            "iterations": 21,
            "build": "release",
            "time_to_first_ms": {first_ms},
            "time_to_complete_ms": {complete_ms},
            "p95_ms": {first_ms},
            "peak_rss_bytes": 16000000,
            "values": 1,
            "values_per_second": 100.0,
            "estimated_bytes": 6,
            "cancel_ms": null
          }}]
        }}"#
    );
    Baseline::parse(&text)
        .expect("the record parses")
        .measurements
        .remove(0)
}

#[test]
fn should_hold_a_candidate_inside_the_tolerance_and_fail_one_pushed_above_it() {
    // ADR-1386: a row regresses when the candidate's median exceeds the reference's by more
    // than the stated percentage plus the stated slack. The slack is what keeps a few hundred
    // microseconds of scheduler noise on a 6 ms start from reading as a 5 % regression; the
    // percentage is what makes a 400 ms enumeration's tolerance proportional.
    let reference = record("shell.cold_start", "host", 10.0, 12.0);
    let allowed = TOLERANCE.allowed(10.0);
    assert!(
        allowed > 10.0,
        "the tolerance allows something above the reference: {allowed}"
    );

    let within = record("shell.cold_start", "host", allowed - 0.01, 12.0);
    assert_eq!(
        relative::compare_pair(&reference, &within, TOLERANCE),
        Comparison::Held,
        "a candidate inside the tolerance holds"
    );

    // The same candidate with a delay injected past the tolerance — on the first value, and
    // separately on the completion — is a regression, and the regression names the metric.
    for (first, complete, metric) in [
        (allowed + 0.5, 12.0, "time_to_first_ms"),
        (10.0, TOLERANCE.allowed(12.0) + 0.5, "time_to_complete_ms"),
    ] {
        let slower = record("shell.cold_start", "host", first, complete);
        let verdict = relative::compare_pair(&reference, &slower, TOLERANCE);
        let Comparison::Regressed(regressions) = &verdict else {
            panic!("a candidate pushed above the tolerance must regress: {verdict:?}");
        };
        assert!(
            regressions
                .iter()
                .any(|regression| regression.metric == metric),
            "the regression names `{metric}`: {regressions:?}"
        );
    }

    // A figure from another host, or another build, is no verdict about this one.
    let elsewhere = record("shell.cold_start", "other-host", 10.0, 12.0);
    assert!(
        matches!(
            relative::compare_pair(&reference, &elsewhere, TOLERANCE),
            Comparison::ForeignEnvironment { .. }
        ),
        "the two sides of a relative row are measured on one host"
    );
}

#[test]
fn should_state_both_tolerances_as_a_percentage_with_a_slack() {
    // The tolerances are the ADR's, stated once in code and read by the recorded file.
    for tolerance in [TOLERANCE, KEYSTROKE_TOLERANCE] {
        let RelativeTolerance { percent, slack_ms } = tolerance;
        assert!(
            percent > 0.0 && percent <= 25.0 && slack_ms > 0.0 && slack_ms <= 5.0,
            "a tolerance a regression can still fail: {tolerance:?}"
        );
        assert!(
            (tolerance.allowed(100.0) - (100.0 * (1.0 + percent / 100.0) + slack_ms)).abs() < 1e-9,
            "allowed = reference × (1 + percent) + slack"
        );
    }
}

/// A copy of `ono` that waits `delay` seconds before it starts: the candidate with a delay
/// injected, as a regression would inject one.
fn delayed(scratch: &ono_testkit::Scratch, delay: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let path = scratch.path().join(format!("ono-delayed-{delay}"));
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nsleep {delay}\nexec '{}' \"$@\"\n",
            ono_testkit::ono_binary().display()
        ),
    )
    .expect("the wrapper is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the wrapper is executable");
    path
}

#[test]
fn should_report_a_candidate_slowed_by_an_injected_delay_as_a_regression_when_interleaved() {
    // The sampler, not only the arithmetic: two real binaries, sampled alternately, and a
    // candidate that starts 300 ms late reads as the regression it is. The same binary on both
    // sides holds — at a tolerance wide enough for a debug build on a loaded gate host, which is
    // the half of this test that proves nothing is invented; the injected delay is far outside it.
    let scratch = ono_testkit::scratch();
    let home = scratch.path().join("home");
    let runner = |binary: std::path::PathBuf| {
        Runner::new(binary, "host", "0".repeat(40))
            .iterations(3)
            .build("debug")
            .home(&home)
    };
    let reference = runner(ono_testkit::ono_binary());
    let candidate = runner(delayed(&scratch, "0.3"));

    let (before, after) = candidate.run_pair(&reference, &Benchmark::probe());
    assert_eq!(
        (before.iterations, after.iterations),
        (3, 3),
        "both sides ran every iteration"
    );
    let verdict = relative::compare_pair(&before, &after, TOLERANCE);
    assert!(
        matches!(verdict, Comparison::Regressed(_)),
        "a candidate 300 ms late was not reported as a regression: {verdict:?}"
    );

    let same = runner(ono_testkit::ono_binary());
    let (before, after) = same.run_pair(&reference, &Benchmark::probe());
    let generous = RelativeTolerance {
        percent: 100.0,
        slack_ms: 150.0,
    };
    assert_eq!(
        relative::compare_pair(&before, &after, generous),
        Comparison::Held,
        "the same binary on both sides holds"
    );
}

#[test]
fn should_measure_rich_start_echo_and_enter_at_a_terminal_for_both_binaries() {
    // §30.5's startup at a capable terminal — the capability record built from a real terminal
    // and the rich profile — and §30.2's keystroke as a person sees it: a key typed at a
    // pseudo-terminal until the line shows it, and Enter until the next prompt. Both binaries are
    // driven the same way, so the figures compare.
    let scratch = ono_testkit::scratch();
    let home = scratch.path().join("home");
    let runner = |binary: std::path::PathBuf| {
        Runner::new(binary, "host", "0".repeat(40))
            .iterations(2)
            .build("debug")
            .home(&home)
    };
    let reference = runner(ono_testkit::ono_binary());
    let candidate = runner(ono_testkit::ono_binary());

    let rows = candidate.run_terminal_pair(&reference);
    let ids: Vec<&str> = rows
        .iter()
        .map(|(_, after)| after.benchmark.as_str())
        .collect();
    for declared in relative::TERMINAL_BENCHMARKS {
        assert!(
            ids.contains(declared),
            "the terminal row `{declared}` was measured: {ids:?}"
        );
    }
    for (before, after) in &rows {
        for side in [before, after] {
            assert!(
                side.metric("time_to_first_ms").is_some_and(|ms| ms > 0.0) && side.values > 0.0,
                "`{}` measured something at a terminal: {side:?}",
                side.benchmark
            );
        }
    }
    let echo = rows
        .iter()
        .find(|(_, after)| after.benchmark == "editor.echo")
        .expect("the echo row");
    assert!(
        echo.1.values >= 10.0,
        "every typed key is an echo sample: {}",
        echo.1.values
    );
}

/// A keystroke measurement whose every sample is `ms`.
fn keystrokes(ms: f64) -> KeystrokeLatency {
    KeystrokeLatency {
        edits: vec![ms; 200],
        guidance: vec![ms * 4.0; 40],
        typed: Vec::new(),
        value_asks: 1,
    }
}

#[test]
fn should_hold_keystroke_figures_to_the_recorded_baseline_and_fail_an_injected_delay() {
    // §4.13.15: "a figure that regresses against the one recorded … fails". The keystroke rows
    // are measured in this process, so there is no v0.6.6 to sample beside them; they are held
    // to the figure recorded on the same host.
    let host = HostEnvironment::detect();
    let recorded = relative::keystroke_measurements(&keystrokes(0.05), &host, "0".repeat(40));
    let baseline = RelativeBaseline::of(host.clone(), recorded);

    let again = relative::keystroke_measurements(&keystrokes(0.05), &host, "0".repeat(40));
    for measured in &again {
        assert_eq!(
            baseline.compare_keystrokes(measured, &host),
            Comparison::Held,
            "the recorded figure itself holds: {}",
            measured.benchmark
        );
    }

    // Every keystroke made 3 ms slower — a delay a person at a terminal would feel in a burst.
    let slower = relative::keystroke_measurements(&keystrokes(3.05), &host, "0".repeat(40));
    for measured in &slower {
        assert!(
            matches!(
                baseline.compare_keystrokes(measured, &host),
                Comparison::Regressed(_)
            ),
            "`{}` 3 ms slower per key is a regression",
            measured.benchmark
        );
    }

    // On another machine the recorded figure says nothing.
    let mut other = host.clone();
    other.id = format!("{}-elsewhere", other.id);
    let elsewhere = relative::keystroke_measurements(&keystrokes(3.05), &other, "0".repeat(40));
    assert!(
        matches!(
            baseline.compare_keystrokes(&elsewhere[0], &other),
            Comparison::ForeignEnvironment { .. }
        ),
        "a keystroke figure from another host is not adjudicated against this one"
    );
}

#[test]
fn should_record_the_v07_baseline_against_v066_on_a_stated_host() {
    // §4.13.15 "The v0.7 baseline is recorded": the file exists, states the host it was
    // measured on in §37.2's terms, holds every declared row with at least §37.4's iterations,
    // names v0.6.6 as the reference of every row measured on both binaries — and every such row
    // holds under the tolerance. A v0.7 slower than v0.6.6 on this evidence fails here.
    let root = support::repo();
    let text = std::fs::read_to_string(root.join(relative::RELATIVE_BASELINE))
        .expect("the v0.7 relative baseline is recorded");
    let baseline = RelativeBaseline::parse(&text)
        .unwrap_or_else(|problems| panic!("the recorded relative baseline parses: {problems:#?}"));
    for field in [
        "cpu_model",
        "cpu_cores",
        "ram_bytes",
        "kernel",
        "distribution",
        "rust_toolchain",
        "release_build_flags",
    ] {
        assert!(
            baseline.environment.states(field),
            "the host is stated: `{field}` (v0.4.1 §37.2)"
        );
    }
    assert!(
        baseline.missing_rows().is_empty(),
        "every declared row is recorded: missing {:?}",
        baseline.missing_rows()
    );
    assert!(
        baseline.reference_version.contains("0.6.6"),
        "the reference is v0.6.6: {}",
        baseline.reference_version
    );
    for row in &baseline.rows {
        assert!(
            row.candidate.iterations >= 21,
            "`{}` ran {} iterations",
            row.candidate.benchmark,
            row.candidate.iterations
        );
        assert_eq!(row.candidate.build, "release", "a release figure");
    }
    let problems = relative::check(&root);
    assert!(
        problems.is_empty(),
        "the recorded relative baseline holds:\n{}",
        problems
            .iter()
            .map(|problem| format!("  {} — {}", problem.location, problem.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn should_report_a_recorded_candidate_that_regressed_against_its_reference() {
    // The check over the recorded file is shown to fail: the same file with one candidate's
    // median pushed above the tolerance is reported, by name.
    let root = support::repo();
    let text = std::fs::read_to_string(root.join(relative::RELATIVE_BASELINE))
        .expect("the v0.7 relative baseline is recorded");
    let mut document: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let row = document["rows"]
        .as_array_mut()
        .expect("rows")
        .iter_mut()
        .find(|row| row["candidate"]["benchmark"] == "shell.rich_start")
        .expect("the rich start row");
    let reference = row["reference"]["time_to_first_ms"]
        .as_f64()
        .expect("the reference's first value");
    row["candidate"]["time_to_first_ms"] = serde_json::json!(TOLERANCE.allowed(reference) + 1.0);

    let scratch = ono_testkit::scratch();
    scratch.write(
        relative::RELATIVE_BASELINE,
        serde_json::to_string_pretty(&document).expect("serialises"),
    );
    let problems = relative::check(scratch.path());
    assert!(
        problems
            .iter()
            .any(|problem| problem.detail.contains("shell.rich_start")
                && problem.detail.contains("time_to_first_ms")),
        "a recorded regression is reported: {problems:?}"
    );

    // And a row left out is reported as well.
    let mut document: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    document["rows"]
        .as_array_mut()
        .expect("rows")
        .retain(|row| row["candidate"]["benchmark"] != "editor.guidance_update");
    scratch.write(
        relative::RELATIVE_BASELINE,
        serde_json::to_string_pretty(&document).expect("serialises"),
    );
    assert!(
        relative::check(scratch.path())
            .iter()
            .any(|problem| problem.detail.contains("editor.guidance_update")),
        "a declared row the file leaves out is reported"
    );
}

#[test]
fn should_freeze_every_recorded_relative_row_in_the_v070_snapshot() {
    // §4.13.15: "the tranche's snapshot `docs/baselines/v0.7.0.json` freezes them". The snapshot
    // names every row the relative baseline records, and a snapshot that leaves one out is
    // reported, as one that leaves out a row of the absolute baseline is (ADR-0785).
    let root = support::repo();
    let read = support::read;
    let snapshot: serde_json::Value =
        serde_json::from_str(&read("docs/baselines/v0.7.0.json")).expect("the snapshot is JSON");
    assert_eq!(
        snapshot["tranche"], "v0.7.0",
        "the v0.7.0 tranche's snapshot"
    );
    let recorded = RelativeBaseline::parse(&read(relative::RELATIVE_BASELINE))
        .expect("the relative baseline parses");
    let named = snapshot["performance"]["relative"]["measurements"]
        .as_array()
        .expect("the snapshot names the relative rows");
    assert_eq!(
        named.len(),
        recorded.rows.len(),
        "every recorded relative row is named, and none is invented"
    );
    let problems = xtask::baseline::check(&root);
    assert!(problems.is_empty(), "the snapshots resolve: {problems:?}");

    let scratch = ono_testkit::scratch();
    for file in [
        "docs/contracts/hardening/performance_baseline.json",
        "docs/contracts/hardening/performance_environment.yaml",
        relative::RELATIVE_BASELINE,
    ] {
        scratch.write(file, read(file));
    }
    let mut cut = snapshot.clone();
    cut["performance"]["relative"]["measurements"]
        .as_array_mut()
        .expect("the measurements")
        .retain(|row| row["benchmark"] != "shell.rich_start");
    scratch.write(
        "docs/baselines/v0.7.0.json",
        serde_json::to_string_pretty(&cut).expect("serialises"),
    );
    let problems = xtask::baseline::check(scratch.path());
    assert!(
        problems
            .iter()
            .any(|problem| problem.detail.contains("shell.rich_start")
                && problem.detail.contains("says nothing about")),
        "a recorded relative row the snapshot leaves out is reported: {problems:?}"
    );
}

#[test]
fn should_not_read_a_candidate_that_answers_nothing_as_a_faster_one() {
    // A candidate that exits before it answers is quicker than any shell, and a relative gate
    // that compared its times would hold it. Fewer values than the reference — at a pipe or at a
    // terminal, where a session that never showed its prompt measured nothing — is no verdict.
    let scratch = ono_testkit::scratch();
    let home = scratch.path().join("home");
    let silent = scratch.path().join("ono-silent");
    std::fs::write(&silent, "#!/bin/sh\nexit 0\n").expect("the stand-in is written");
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o755))
            .expect("the stand-in is executable");
    }
    let runner = |binary: std::path::PathBuf| {
        Runner::new(binary, "host", "0".repeat(40))
            .iterations(2)
            .build("debug")
            .home(&home)
    };
    let reference = runner(ono_testkit::ono_binary());
    let candidate = runner(silent);

    let (before, after) = candidate.run_pair(&reference, &Benchmark::probe());
    let verdict = relative::compare_pair(&before, &after, TOLERANCE);
    assert!(
        !matches!(verdict, Comparison::Held | Comparison::Regressed(_)),
        "a candidate that printed nothing was adjudicated: {verdict:?}"
    );

    for (before, after) in candidate.run_terminal_pair(&reference) {
        let verdict = relative::compare_pair(&before, &after, TOLERANCE);
        assert!(
            !matches!(verdict, Comparison::Held | Comparison::Regressed(_)),
            "`{}`: a candidate that never answered at a terminal was adjudicated: {verdict:?}",
            after.benchmark
        );
    }
}

#[test]
fn should_not_adjudicate_a_row_the_reference_answered_nothing_to() {
    // RE-REV S2: a row where the reference answered nothing — no pseudo-terminal to start it at,
    // a script both binaries fail — compared two medians of nothing, and a candidate that also
    // answered nothing held. That is no verdict: the gate must fail loudly rather than pass.
    let scratch = ono_testkit::scratch();
    let home = scratch.path().join("home");
    let silent = scratch.path().join("ono-silent");
    std::fs::write(&silent, "#!/bin/sh\nexit 0\n").expect("the stand-in is written");
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o755))
            .expect("the stand-in is executable");
    }
    let runner = |binary: std::path::PathBuf| {
        Runner::new(binary, "host", "0".repeat(40))
            .iterations(2)
            .build("debug")
            .home(&home)
    };
    let reference = runner(silent.clone());
    let candidate = runner(silent);

    let (before, after) = candidate.run_pair(&reference, &Benchmark::probe());
    let verdict = relative::compare_pair(&before, &after, TOLERANCE);
    assert!(
        !matches!(verdict, Comparison::Held | Comparison::Regressed(_)),
        "a row neither binary answered was adjudicated: {verdict:?}"
    );
    for (before, after) in candidate.run_terminal_pair(&reference) {
        let verdict = relative::compare_pair(&before, &after, TOLERANCE);
        assert!(
            !matches!(verdict, Comparison::Held | Comparison::Regressed(_)),
            "`{}`: a terminal row neither binary answered was adjudicated: {verdict:?}",
            after.benchmark
        );
    }

    // The same from the records: a row of no values on either side is not a verdict ...
    let mut before = record("shell.cold_start", "host", 6.0, 6.0);
    let mut after = record("shell.cold_start", "host", 6.0, 6.0);
    before.values = 0.0;
    after.values = 0.0;
    let verdict = relative::compare_pair(&before, &after, TOLERANCE);
    assert!(
        !matches!(verdict, Comparison::Held | Comparison::Regressed(_)),
        "a binary row of no values on either side was adjudicated: {verdict:?}"
    );
    // ... except the row whose answer is nothing: a selector that misses prints no value.
    let mut before = record("spatial.selector_miss", "host", 300.0, 300.0);
    let mut after = record("spatial.selector_miss", "host", 300.0, 300.0);
    before.values = 0.0;
    after.values = 0.0;
    assert_eq!(
        relative::compare_pair(&before, &after, TOLERANCE),
        Comparison::Held,
        "a selector miss answers no value on either side, and is compared"
    );
}
