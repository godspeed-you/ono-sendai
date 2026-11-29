//! The command conformance harness refuses drift (issue #149, ADR-0935).
//!
//! `command_conformance.rs` is generated, and a generated suite whose harness accepted anything
//! would be green forever. These cases seed the drift the issue describes — a command whose values
//! are not the schema it declares, or not as many as it declares — against a real command and
//! require the harness to fail; the last one requires it to pass the honest declaration. An
//! example that produces nothing checked nothing, and fails unless the register says why it may
//! (ADR-0941).

#![cfg(feature = "full")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md §16)"
)]

mod conformance_harness;

use conformance_harness::{ExampleCase, Fixture, assert_example_conforms};

/// Whether the harness fails `case`.
fn refuses(case: ExampleCase) -> bool {
    std::panic::catch_unwind(|| assert_example_conforms(&case)).is_err()
}

#[test]
fn should_fail_an_example_whose_records_are_of_another_schema_than_declared() {
    // `timeline` answered with an `ono.temporal-timeline/1` record while it declared
    // `stream<ono.temporal-event/1>`: the drift this suite exists for.
    assert!(refuses(ExampleCase {
        command: "ono.user.get",
        example: "get user",
        output: "stream<ono.group/1>",
        may_be_empty: None,
        fixture: None,
    }));
}

#[test]
fn should_fail_an_example_that_produces_a_stream_where_one_value_is_declared() {
    assert!(refuses(ExampleCase {
        command: "ono.user.get",
        example: "get user",
        output: "ono.user/1",
        may_be_empty: None,
        fixture: None,
    }));
}

#[test]
fn should_fail_an_example_whose_scalar_is_not_the_declared_type() {
    assert!(refuses(ExampleCase {
        command: "ono.data.count",
        example: "get user | count",
        output: "string",
        may_be_empty: None,
        fixture: None,
    }));
}

#[test]
fn should_pass_an_example_that_produces_what_it_declares() {
    assert!(!refuses(ExampleCase {
        command: "ono.user.get",
        example: "get user",
        output: "stream<ono.user/1>",
        may_be_empty: None,
        fixture: None,
    }));
}

#[test]
fn should_fail_an_example_that_produces_nothing_where_a_stream_is_declared() {
    // A stream of nothing conforms to every declaration, so it checked nothing (review C8).
    assert!(refuses(ExampleCase {
        command: "ono.data.where",
        example: "get user | where name == \"no-such-user-for-this-test\"",
        output: "stream<ono.user/1>",
        may_be_empty: None,
        fixture: None,
    }));
}

#[test]
fn should_pass_an_example_that_produces_nothing_when_the_register_says_it_may() {
    assert!(!refuses(ExampleCase {
        command: "ono.data.where",
        example: "get user | where name == \"no-such-user-for-this-test\"",
        output: "stream<ono.user/1>",
        may_be_empty: Some("names a user no test host has."),
        fixture: None,
    }));
}

#[test]
fn should_still_hold_a_value_to_the_declaration_when_the_example_may_be_empty() {
    assert!(refuses(ExampleCase {
        command: "ono.user.get",
        example: "get user",
        output: "stream<ono.group/1>",
        may_be_empty: Some("allowed to be empty, never allowed to be wrong."),
        fixture: None,
    }));
}

// --- #291: an example given a fixture meets the fixture, not the host (ADR-1126) -------------

#[test]
fn should_hold_an_example_to_the_packages_its_fixture_has_installed() {
    // The fixture's PATH is the whole PATH, so this answers the same on a host without dpkg.
    assert!(!refuses(ExampleCase {
        command: "ono.package.get",
        example: "get package openssl",
        output: "stream<ono.package/1>",
        may_be_empty: None,
        fixture: Some(Fixture::PackageDatabase),
    }));
}

#[test]
fn should_fail_an_example_that_produces_nothing_for_a_package_its_fixture_does_not_hold() {
    assert!(refuses(ExampleCase {
        command: "ono.package.get",
        example: "get package no-such-package-in-the-fixture",
        output: "stream<ono.package/1>",
        may_be_empty: None,
        fixture: Some(Fixture::PackageDatabase),
    }));
}

#[test]
fn should_fail_an_example_that_asks_its_fixture_to_change_a_package() {
    // The fake refuses loudly and writes what it was asked; the harness names the log, so a
    // mutation is caught as a mutation and not only as a failed exit status.
    let panic = std::panic::catch_unwind(|| {
        assert_example_conforms(&ExampleCase {
            command: "ono.package.get",
            example: "apt-get install -y openssl",
            output: "null",
            may_be_empty: None,
            fixture: Some(Fixture::PackageDatabase),
        });
    })
    .expect_err("an example that asked the package manager to change something must fail");
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(
        message.contains("mutation log") && message.contains("apt-get install -y openssl"),
        "the failure names the mutation the fixture was asked for: {message}"
    );
}
