//! Currentness, continuity and gaps of live views (v0.9 §4.10, §9, §14, §15, §20, §36.7, §36.15,
//! §44.4, §44.5; ADR-1476).
//!
//! What a live view may claim depends on facts the execution has: how it ended, whether the link
//! it ran over stayed up, whether the source reported a coverage gap. These tests take the facts
//! from real executions — a watch over a link to a local agent whose agent is then killed, a
//! stream that ends, a canonical v0.5 gap record — and check that nothing shown outruns them.
#![cfg(all(feature = "deck", feature = "remote"))]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;

use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The processes whose parent is `parent` and whose command line names `--agent`.
fn agents_of(parent: u32) -> Vec<i32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().filter_map(Result::ok) {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        let parent_of = stat
            .rsplit(')')
            .next()
            .and_then(|rest| rest.split_whitespace().nth(1))
            .and_then(|field| field.parse::<u32>().ok());
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if parent_of == Some(parent) && String::from_utf8_lossy(&command).contains("--agent") {
            found.push(pid);
        }
    }
    found
}

#[test]
fn should_end_a_remote_watch_with_a_failure_when_its_link_is_lost() {
    // §14.9, §20.2, §44.4, §42.16: a watch over a link whose agent dies did not end — its source
    // became unreachable, and what happened after is unknown. The execution says so as a failure;
    // it never ends as if the source had finished.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut command = ono_testkit::ono_command();
    for (name, value) in support::scratch_homes(&home) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut shell = command
        .args([
            "-c",
            &format!(
                "link host testbox --transport local; enter link testbox; watch file {} | to jsonl",
                watched.display()
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = shell.id();
    let mut lines = BufReader::new(shell.stdout.take().unwrap()).lines();
    // The link announces itself first; the watch's snapshot follows.
    let snapshot = lines
        .by_ref()
        .map_while(Result::ok)
        .find(|line| line.contains("snapshot"));
    assert!(snapshot.is_some(), "the watch delivers its snapshot");

    let deadline = Instant::now() + Duration::from_secs(20);
    let agents = loop {
        let found = agents_of(pid);
        if !found.is_empty() || Instant::now() > deadline {
            break found;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(!agents.is_empty(), "the link runs a local agent");
    for agent in agents {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(agent),
            nix::sys::signal::Signal::SIGKILL,
        );
    }

    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = shell.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the watch ends once its link is gone"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    shell
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(
        !status.success(),
        "a watch whose link was lost does not end as a success; stderr: {stderr}"
    );
    assert!(
        stderr.contains("link"),
        "the failure names the link that was lost: {stderr}"
    );
}
