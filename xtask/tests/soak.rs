//! v0.9 §29.6's hours-long session test and §37.3's soak, run short: the harness drives the built
//! `ono deck` at a pseudo-terminal, keeps a live view mounted while it browses, replaces and
//! reopens, hands the terminal to a child and resizes, samples the process throughout, and finds
//! no unbounded growth.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use xtask::soak::{CSV_HEADER, Scenario, SoakOutcome, SoakPlan, run_soak};

/// How long each scenario's interactions go on: long enough for warm-up, a baseline and a
/// second half, short enough that both scenarios, run side by side, stay well under 90 seconds.
const SECONDS: u64 = 30;

fn soak(scenario: Scenario) -> SoakOutcome {
    let mut plan = SoakPlan::new(scenario, Duration::from_secs(SECONDS));
    plan.cycle = Duration::from_secs(2);
    plan.sample_every = Duration::from_secs(1);
    run_soak(&ono_testkit::ono_binary(), &plan, &mut |_| {})
        .unwrap_or_else(|problem| panic!("the {scenario:?} soak could not start: {problem}"))
}

#[test]
fn should_measure_a_live_soak_and_find_no_growth() {
    // Both scenarios at once, each its own Deck in its own scratch home.
    let (state, append) = std::thread::scope(|scope| {
        let state = scope.spawn(|| soak(Scenario::State));
        let append = scope.spawn(|| soak(Scenario::Append));
        (state.join().unwrap(), append.join().unwrap())
    });

    for outcome in [&state, &append] {
        let summary = outcome.summary();
        println!("{summary}");
        assert!(
            outcome.verdict.passed(),
            "the soak finds no unbounded growth, and every interaction completed:\n{summary}"
        );
        assert!(
            outcome.samples.len() >= 8,
            "the process was sampled throughout the run:\n{summary}"
        );
        let after = outcome
            .post_cancel
            .as_ref()
            .expect("a sample was taken after the cancel");
        assert_eq!(
            after.job_threads,
            Some(0),
            "the cancel left no job thread:\n{summary}"
        );
        assert!(
            outcome
                .samples
                .iter()
                .filter(|sample| sample.updates.is_some())
                .count()
                >= 2,
            "the provenance view's counts were read off the screen:\n{summary}"
        );
        let done = &outcome.interactions;
        assert!(
            done.cycles >= 1 && done.browse >= 1 && done.follow >= 1 && done.resize >= 1,
            "every cycle's browsing, return to the latest and resize happened:\n{summary}"
        );
    }

    let done = &state.interactions;
    assert!(
        done.replace_reopen >= 1 && done.handoff >= 1,
        "the state view was replaced and reopened, and a child had the terminal:\n{}",
        state.summary()
    );
    assert!(
        state.samples.iter().any(|sample| sample.rows.is_some()),
        "the state view's rows were read:\n{}",
        state.summary()
    );
    assert!(
        append
            .samples
            .iter()
            .any(|sample| sample.records.is_some_and(|kept| kept > 0)
                && sample.records_limit.is_some()),
        "the append view's display history and its limit were read:\n{}",
        append.summary()
    );

    // The record of a run: one CSV row per sample and a summary with the verdict.
    let out = ono_testkit::scratch();
    let (csv, summary) = append.write(out.path()).unwrap();
    let csv = std::fs::read_to_string(csv).unwrap();
    assert_eq!(csv.lines().next(), Some(CSV_HEADER));
    assert_eq!(csv.lines().count(), 1 + append.samples.len() + 1);
    assert!(csv.lines().last().unwrap().contains(",post-cancel,"));
    let summary = std::fs::read_to_string(summary).unwrap();
    assert!(summary.contains("PASS fds:"), "{summary}");
    assert!(summary.ends_with("verdict: PASS — no unbounded growth found\n"));
}
