//! `scripts/perf-gate.sh` and the reference it measures against: v0.7's performance gate compares
//! this tree with the *previous* release (ADR-1386), so a reference that is the candidate itself —
//! the tag of a tagged HEAD, an inherited `ONO_PERF_REFERENCE` naming this build, a cached binary
//! of another version — is a comparison of nothing and must be refused, never held (RE-REV S2,
//! ADR-1392).
//!
//! The script runs in a scratch repository with stand-ins for `cargo` and the built binaries, the
//! way `packaging.rs` drives `release-check.sh`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use xtask::perf::relative;

mod support;

/// `git <arguments>` in `repository`, which must succeed; its standard output.
fn git(repository: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(repository)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git must be runnable in the gate");
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Commits everything in `repository` and, given one, tags the commit.
fn commit(repository: &Path, message: &str, tag: Option<&str>) {
    git(repository, &["add", "--all"]);
    git(
        repository,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            message,
        ],
    );
    if let Some(tag) = tag {
        git(repository, &["tag", tag]);
    }
}

/// An executable `path` holding `body` under a shell line.
fn executable(path: &Path, body: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("its directory");
    std::fs::write(path, format!("#!/usr/bin/env bash\n{body}")).expect("the stand-in is written");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("the stand-in is executable");
    path.to_path_buf()
}

/// A stand-in `ono` that reports `version`.
fn ono_saying(path: &Path, version: &str) -> PathBuf {
    executable(path, &format!("echo 'ono {version}'\n"))
}

/// A repository holding `scripts/perf-gate.sh`, a release `v1.0.0` and, on top of it, `v1.1.0`
/// at HEAD — the tree as it is when `release-check.sh` runs again after the tag.
///
/// Each commit's `VERSION` file is the version its build reports. The stand-in `cargo` writes
/// down every call, in the directory it was made in, to `$STUB_LOG`; a build of `ono-cli` alone
/// leaves a `target/release/ono` reporting the tree's `VERSION`, and a build that names `xtask`
/// leaves a `target/release/xtask` that writes down how it was run.
fn fixture() -> ono_testkit::Scratch {
    let scratch = ono_testkit::scratch();
    let root = scratch.path();
    std::fs::create_dir_all(root.join("scripts")).expect("a scripts directory");
    std::fs::copy(
        support::repo().join("scripts/perf-gate.sh"),
        root.join("scripts/perf-gate.sh"),
    )
    .expect("the performance gate is copied");
    executable(
        &root.join("bin/cargo"),
        r#"echo "$PWD: cargo $*" >> "$STUB_LOG"
if [[ " $* " == *" --offline "* && -n "${STUB_NO_CACHE:-}" && "$PWD" == */perf-reference/* ]]; then
  echo "error: no matching package named \`serde\` found (you are using offline mode)" >&2
  exit 101
fi
case " $* " in
  *" build "*)
    mkdir -p target/release
    printf '#!/bin/sh\necho "ono %s"\n' "$(cat VERSION)" > target/release/ono
    chmod +x target/release/ono
    if [[ " $* " == *" --package xtask "* ]]; then
      printf '#!/bin/sh\necho "xtask $*" >> "%s"\n' "$STUB_LOG" > target/release/xtask
      chmod +x target/release/xtask
    fi ;;
esac
exit 0
"#,
    );
    scratch.write(".gitignore", "target/\nbin/\n*.log\n");
    git(root, &["init", "--quiet"]);
    scratch.write("VERSION", "1.0.0");
    commit(root, "the previous release", Some("v1.0.0"));
    scratch.write("VERSION", "1.1.0");
    commit(root, "this release", Some("v1.1.0"));
    scratch
}

/// Runs the fixture's `scripts/perf-gate.sh` with `environment`: whether it succeeded, what it
/// printed, and what the stand-ins wrote down.
fn run_gate(fixture: &Path, environment: &[(&str, &str)]) -> (bool, String, String) {
    let log = fixture.join("stub.log");
    let _ = std::fs::remove_file(&log);
    let mut command = Command::new("bash");
    command
        .arg(fixture.join("scripts/perf-gate.sh"))
        .current_dir(fixture)
        .env(
            "PATH",
            format!(
                "{}:{}",
                fixture.join("bin").display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("STUB_LOG", &log)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("ONO_PERF_REFERENCE")
        .env_remove("STUB_NO_CACHE");
    for (name, value) in environment {
        command.env(name, value);
    }
    let output = command.output().expect("bash must be runnable in the gate");
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    (output.status.success(), text, calls)
}

#[test]
fn should_measure_a_tagged_head_against_the_release_before_it() {
    // RE-REV S2: `git describe` on a tagged HEAD names HEAD's own tag, so running the release
    // check again after tagging compared this tree with itself, and every row held.
    let fixture = fixture();
    let (succeeded, output, calls) = run_gate(fixture.path(), &[]);
    assert!(succeeded, "the gate runs: {output}\n{calls}");
    assert!(
        calls.contains("perf-reference/v1.0.0/target/release/ono") && !calls.contains("v1.1.0"),
        "the reference is the release before HEAD's own tag: {output}\n{calls}"
    );
}

#[test]
fn should_build_a_cached_reference_again_when_it_reports_another_version() {
    // RE-REV N3/S2: a cached `target/perf-reference/<tag>/…/ono` was reused because it was
    // executable, whatever it was — a build of another tree left there is not the release.
    let fixture = fixture();
    let cached = ono_saying(
        &fixture
            .path()
            .join("target/perf-reference/v1.0.0/target/release/ono"),
        "1.1.0",
    );
    let (succeeded, output, calls) = run_gate(fixture.path(), &[]);
    assert!(succeeded, "the gate runs: {output}\n{calls}");
    assert!(
        calls
            .lines()
            .any(|call| call.contains("perf-reference/v1.0.0: cargo build")),
        "a cached reference of another version is built again: {output}\n{calls}"
    );
    let version = Command::new(&cached).arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        "ono 1.0.0",
        "the reference measured is the tag's: {output}"
    );
}

#[test]
fn should_refuse_a_reference_that_is_the_candidate() {
    // RE-REV S2: an inherited `ONO_PERF_REFERENCE` naming this build compared it with itself.
    // The harness refuses a reference whose bytes, version or commit are the candidate's.
    let scratch = ono_testkit::scratch();
    let root = scratch.path();
    git(root, &["init", "--quiet"]);
    commit(root, "the previous release", Some("v1.0.0"));
    let released = git(root, &["rev-parse", "HEAD"]);
    commit(root, "this tree", None);
    let head = git(root, &["rev-parse", "HEAD"]);

    let candidate = ono_saying(&root.join("candidate/ono"), "1.1.0");
    let previous = ono_saying(&root.join("previous/ono"), "1.0.0");
    assert_eq!(
        relative::reference_refusal(&previous, &candidate, &head, root),
        None,
        "the previous release, at its own commit, is a reference"
    );

    let copy = root.join("copy/ono");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(&candidate, &copy).unwrap();
    let same_version = executable(&root.join("rebuilt/ono"), "# rebuilt\necho 'ono 1.1.0'\n");
    let untagged = ono_saying(&root.join("untagged/ono"), "0.9.0");
    for (reference, head, why) in [
        (&copy, head.as_str(), "the candidate's own bytes"),
        (&same_version, head.as_str(), "the candidate's own version"),
        (&previous, released.as_str(), "the commit under test"),
        (&untagged, head.as_str(), "a version no release tag names"),
    ] {
        let refusal = relative::reference_refusal(reference, &candidate, head, root);
        assert!(refusal.is_some(), "a reference that is {why} was accepted");
    }
}

#[test]
fn should_build_offline_and_name_the_fetch_when_the_previous_release_is_not_cached() {
    // RE-REV N3: the previous release was built with `--locked` but not `--offline`, so a release
    // check whose cargo cache lacked one of its crates fetched it silently. Every build of the
    // gate is offline; a reference whose dependencies are not cached fails, naming the explicit
    // fetch that would cache them.
    let fixture = fixture();
    let (succeeded, output, calls) = run_gate(fixture.path(), &[]);
    assert!(succeeded, "the gate runs: {output}\n{calls}");
    let cargo: Vec<&str> = calls
        .lines()
        .filter(|call| call.contains(": cargo "))
        .collect();
    assert!(
        cargo
            .iter()
            .any(|call| call.contains("perf-reference/v1.0.0: cargo build")),
        "the previous release is built: {calls}"
    );
    assert!(
        cargo.iter().all(|call| call.contains("--offline")),
        "no cargo call of the gate may reach the network: {calls}"
    );

    std::fs::remove_dir_all(fixture.path().join("target/perf-reference"))
        .expect("the cached reference is removed");
    let (succeeded, output, calls) = run_gate(fixture.path(), &[("STUB_NO_CACHE", "1")]);
    assert!(
        !succeeded,
        "a reference whose dependencies are not cached fails the gate: {output}\n{calls}"
    );
    assert!(
        output.contains("not in the local cargo cache") && output.contains("cargo fetch --locked"),
        "the failure says why, and names the explicit fetch: {output}"
    );
    assert!(
        !calls.contains("xtask perf"),
        "nothing is measured without the reference: {calls}"
    );
}
