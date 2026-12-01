//! The prompt as the HUD of spec §4.2: what it says about where the next command will run.
//!
//! Every test here drives a real pseudo-terminal, because the prompt is only drawn at one — a
//! piped run prints none at all (spec §29.1) — and asserts on what appears on the screen, never
//! on how a segment is assembled (AGENTS.md §11).

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_testkit::scratch;

mod support;
use support::{interactive_shell_in, read_until};

/// Reads from the terminal until `needle` appears or `budget` runs out.
#[test]
fn should_name_the_branch_in_the_prompt_when_the_working_directory_is_a_checkout() {
    // Spec §4.2's optional `vcs` segment, `git:main`. The branch is read from the checkout's own
    // `HEAD`, so the fixture is a checkout as far as the prompt is concerned and no `git` binary
    // has to exist for the test to mean something.
    let directory = scratch();
    directory.write(".git/HEAD", "ref: refs/heads/topic-branch\n");

    let mut shell = interactive_shell_in(&directory);
    let seen = read_until(&mut shell, "git:", Duration::from_secs(10));
    assert!(
        seen.contains("git:topic-branch"),
        "spec §4.2: the prompt carries the source-control segment inside a checkout; saw:\n{seen}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_leave_the_branch_out_of_the_prompt_when_there_is_no_checkout() {
    // "Information that is not actionable SHOULD not be shown permanently" (spec §4.2): outside
    // a checkout there is no branch, and a segment saying so would be noise on every line.
    // `scratch()` lives in cargo's target directory inside this checkout, so the test owns a
    // directory outside every checkout instead.
    let directory = ono_testkit::scratch_outside_any_checkout();

    let mut shell = interactive_shell_in(&directory);
    let seen = read_until(&mut shell, "> ", Duration::from_secs(10))
        + &read_until(&mut shell, "\u{200b}", Duration::from_millis(300));
    assert!(
        !seen.contains("git:"),
        "a directory that belongs to no checkout has no source-control state to show; saw:\n{seen}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_name_the_entered_object_in_the_prompt_instead_of_the_directory() {
    // Spec §14.3: inside an object context the prompt names the object — `local://process/1` —
    // "because a frame that changes what commands act on must be impossible to miss" (ADR-0023).
    // Every case that read a prompt so far used `cd` or a link, so this was implemented and
    // asserted by nothing. PID 1 exists on every host, so the fixture is the machine itself.
    let directory = scratch();
    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));

    shell.write_all(b"enter process 1\n").expect("input");
    let seen = read_until(&mut shell, "process/1", Duration::from_secs(10));
    assert!(
        seen.contains("://process/1"),
        "spec §14.3: the prompt names the entered object as `<link>://<target>/<identity>`; \
         saw:\n{seen}"
    );

    shell.write_all(b"leave\n").expect("input");
    let after = read_until(&mut shell, "://~", Duration::from_secs(10));
    assert!(
        after.contains("://~"),
        "leaving the frame gives the working directory back to the prompt; saw:\n{after}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}

#[test]
fn should_keep_prompting_when_a_checkouts_files_cannot_be_read_without_blocking() {
    // The prompt reads `.git` and `HEAD` before every line (spec §4.2), and an untrusted tarball
    // decides what they are. A FIFO where `.git` should be blocked the read for ever — no prompt
    // came back and typed lines never ran — and a `HEAD` that is `/dev/zero` read without end
    // (T-REV S1, ADR-1226). Only a small regular file is read; anything else is no checkout.
    let directory = ono_testkit::scratch_outside_any_checkout();
    std::fs::create_dir_all(directory.path().join("fifo")).expect("a directory");
    nix::unistd::mkfifo(
        &directory.path().join("fifo/.git"),
        nix::sys::stat::Mode::from_bits_truncate(0o600),
    )
    .expect("a FIFO where `.git` should be");
    std::fs::create_dir_all(directory.path().join("zero/.git")).expect("a `.git` directory");
    std::os::unix::fs::symlink("/dev/zero", directory.path().join("zero/.git/HEAD"))
        .expect("a `HEAD` that never ends");

    let mut shell = interactive_shell_in(&directory);
    let _ = read_until(&mut shell, "> ", Duration::from_secs(10));
    shell
        .write_all(b"cd fifo; echo past-the-fifo\n")
        .expect("input");
    let fifo = read_until(&mut shell, "past-the-fifo\r\n", Duration::from_secs(10));
    let fifo = fifo + &read_until(&mut shell, "~/fifo > ", Duration::from_secs(5));
    assert!(
        fifo.contains("past-the-fifo\r\n") && fifo.contains("~/fifo > "),
        "a FIFO named `.git` does not stop the prompt from coming back; saw:\n{fifo}"
    );
    shell
        .write_all(b"cd ../zero; echo past-the-zero\n")
        .expect("input");
    let zero = read_until(&mut shell, "past-the-zero\r\n", Duration::from_secs(10));
    let zero = zero + &read_until(&mut shell, "~/zero > ", Duration::from_secs(5));
    assert!(
        zero.contains("past-the-zero\r\n") && zero.contains("~/zero > ") && !zero.contains("git:"),
        "a `HEAD` that is no regular file is read as no checkout, promptly; saw:\n{zero}"
    );

    shell.write_all(b"exit\n").expect("input");
    let _ = shell.wait();
}
