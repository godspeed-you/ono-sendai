//! The shell's own top-level diagnostics name what they were given — an argument, a path — and
//! that text passes the one sanitisation boundary like any value (v0.7 §32.1: "No path from a
//! value to the terminal bypasses the boundary, including error messages and diagnostics";
//! audit render-path.md S12; ADR-1150).

#![allow(
    clippy::expect_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::Shell;

fn inert(stderr: &str) {
    assert!(
        !stderr.chars().any(|c| c.is_control() && c != '\n'),
        "a control character reached the terminal: {stderr:?}"
    );
    assert!(stderr.contains("\\u{1b}"), "and stayed visible: {stderr:?}");
}

#[test]
fn should_name_a_hostile_unrecognised_argument_inert() {
    let run = Shell::new().args(["--x\u{1b}]0;pwned\u{7}\u{1b}[2J"]).run();
    assert_eq!(run.status().code(), 2);
    inert(run.stderr());
}

#[cfg(feature = "remote")]
#[test]
fn should_name_a_hostile_identity_path_inert_when_it_cannot_be_used() {
    let dir = ono_testkit::scratch();
    let file = dir.write("not-a-directory", "");
    let run = Shell::new()
        .env(
            "ONO_CONFIG_DIR",
            format!("{}/d\u{1b}]0;pwned\u{7}", file.display()),
        )
        .args(["--print-peer-key"])
        .run();
    assert_ne!(run.status().code(), 0, "{}", run.stderr());
    inert(run.stderr());
}
