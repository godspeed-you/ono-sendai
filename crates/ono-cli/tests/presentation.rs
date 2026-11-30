//! Ordinary output through the descriptor and the host view tree, at the real binary (v0.7 §5–§8,
//! §15.5–§15.6, §27, §43.2; ADR-1156 … ADR-1160).
//!
//! What a person reads is decided by one resolution — the user's projection, then the command's
//! hint, then the schema contract, then the values' shape — and drawn as plain text that carries
//! no terminal control, cannot be mistaken for a pipeline operation, and never changes what the
//! command did.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::Shell;

/// `script` run by `ono -c`, its standard output a pipe, with no colour asked for.
fn run(script: &str) -> ono_testkit::Run {
    Shell::new()
        .env("NO_COLOR", "1")
        .env_remove("COLUMNS")
        .args(["-c", script])
        .run()
}

#[test]
fn should_draw_the_view_family_the_user_asked_for_over_the_one_the_contract_names() {
    // `ono.execution-plan/1` names the `execution-plan` family (ADR-1157): left alone it draws as
    // spec §42.1's PIPELINE layout. `view tree` is the user's own request, which outranks the
    // contract (v0.7 §5.5, ADR-1156).
    let plain = run("let p = (explain get process); $p");
    plain.assert_success();
    assert!(
        plain.stdout().starts_with("PIPELINE"),
        "the contract's family draws a plan: {}",
        plain.stdout()
    );

    let asked = run("let p = (explain get process); $p | view tree");
    asked.assert_success();
    assert!(
        asked.stdout().starts_with("ono.execution-plan/1"),
        "the user's `view tree` draws the plan record as a tree: {}",
        asked.stdout()
    );
    assert!(!asked.stdout().contains("PIPELINE"), "{}", asked.stdout());
}
