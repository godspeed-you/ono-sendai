//! The command conformance suite of issue #149: every documented example a command's contracts
//! let run hermetically, run through the real `ono` in a scratch environment, with every value it
//! produces held to the command's declared `output` (ADR-0935). Generated from
//! `docs/contracts/commands/*.yaml`, `verbs.yaml`, `capabilities.yaml`, `schemas/deferred.yaml`
//! and `conformance/command_examples.yaml` by `cargo xtask conformance`.
//!
//! Do not edit by hand: your changes will be overwritten and the gate will fail. An example that
//! cannot run here is either skipped by its contracts or exempted in
//! `docs/contracts/conformance/command_examples.yaml`, with the reason.
//!
//! 138 examples run; 244 are not run, each for the reason listed at the end of this file.
//! 50 of the examples that run may produce no value in a fresh environment, each with the reason it carries; every other one must produce at least one.
//! 5 of the examples that run meet a fixture the harness provides instead of the host's own system, each with the reason it carries.
//!
//! Commands no example of which runs (144):
//!
//! - `ono.change-plan.inspect` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
//! - `ono.change-plan.rebase` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
//! - `ono.change-plan.resume` — runs `ono.change-plan.resume`, whose verb `resume` changes the system (verbs.yaml)
//! - `ono.change.impact` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
//! - `ono.change.protect` — runs `ono.change.protect`, whose verb `protect` changes the system (verbs.yaml)
//! - `ono.change.apply` — runs `ono.change.apply`, whose verb `apply` changes the system (verbs.yaml)
//! - `ono.change.verify` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
//! - `ono.change.recover` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
//! - `ono.recovery.inspect` — exempt: names the recovery asset `r-a82f`, and a fresh state directory holds none.
//! - `ono.recovery.remove` — runs `ono.recovery.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.container.get` — runs `ono.container.get`, which declares privilege `conditional`
//! - `ono.container.start` — runs `ono.container.start`, whose verb `start` changes the system (verbs.yaml)
//! - `ono.container.stop` — runs `ono.container.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.container.restart` — runs `ono.container.restart`, whose verb `restart` changes the system (verbs.yaml)
//! - `ono.container.enter` — runs `ono.container.enter`, which declares privilege `conditional`
//! - `ono.container.trace` — runs `ono.container.trace`, which declares privilege `conditional`
//! - `ono.image.get` — exempt: needs a container engine, and a fresh environment runs none.
//! - `ono.container.watch` — runs `ono.container.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.container.remove` — runs `ono.container.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.container.set` — runs `ono.container.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.data.each` — runs `ono.service.restart`, whose verb `restart` changes the system (verbs.yaml)
//! - `ono.data.from` — runs `curl`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
//! - `ono.data.tail` — runs `ono.log.get`, which declares privilege `conditional`
//! - `ono.data.diff` — refers to an earlier result, which the scratch shell does not have
//! - `ono.file.find` — runs `ono.file.find`, which declares privilege `conditional`
//! - `ono.file.write` — runs `ono.file.write`, whose verb `write` changes the system (verbs.yaml)
//! - `ono.file.copy` — runs `ono.file.copy`, whose verb `copy` changes the system (verbs.yaml)
//! - `ono.file.move` — runs `ono.file.move`, whose verb `move` changes the system (verbs.yaml)
//! - `ono.file.remove` — runs `ono.file.find`, which declares privilege `conditional`
//! - `ono.file.set` — runs `ono.file.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.file.tail` — runs `ono.file.tail`, which declares privilege `conditional`
//! - `ono.file.open` — runs `ono.file.open`, whose verb `open` changes the system (verbs.yaml)
//! - `ono.file.watch` — runs `ono.file.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.dir.remove` — runs `ono.dir.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.dir.set` — runs `ono.dir.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.env.set` — runs `ono.env.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.user.add` — runs `ono.user.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.user.remove` — runs `ono.user.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.user.set` — runs `ono.user.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.group.add` — runs `ono.group.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.group.remove` — runs `ono.group.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.group.set` — runs `ono.group.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.user.watch` — runs `ono.user.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.group.watch` — runs `ono.group.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.plugin.inspect` — exempt: names the package `dev.example.packet-eye`, and a fresh plugin path has none installed.
//! - `ono.plugin.install` — runs `ono.plugin.install`, whose verb `install` changes the system (verbs.yaml)
//! - `ono.plugin.remove` — runs `ono.plugin.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.plugin.load` — runs `ono.plugin.load`, whose verb `load` changes the system (verbs.yaml)
//! - `ono.plugin.unload` — runs `ono.plugin.unload`, whose verb `unload` changes the system (verbs.yaml)
//! - `ono.plugin.set` — runs `ono.plugin.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.plugin.verify` — exempt: names the package `dev.example.packet-eye`, and a fresh plugin path has none installed.
//! - `ono.permission.set` — runs `ono.permission.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.capability.grant` — runs `ono.capability.grant`, whose verb `grant` changes the system (verbs.yaml)
//! - `ono.capability.revoke` — runs `ono.capability.revoke`, whose verb `revoke` changes the system (verbs.yaml)
//! - `ono.assistant.ask` — runs `ono.assistant.ask`, whose capability `assistant.ask` is `mutate` rather than `read`
//! - `ono.meta.help` — runs `ono.meta.help`, which declares `ono.help-page/1` — a schema schemas/deferred.yaml says a later phase writes
//! - `ono.config.set` — runs `ono.config.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.terminal.set` — runs `ono.terminal.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.context.leave` — runs `leave`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
//! - `ono.dns.resolve` — runs `ono.dns.resolve`, whose capability `dns.resolve` reaches the network
//! - `ono.port.test` — runs `ono.port.test`, whose capability `port.probe` is `observe` rather than `read`
//! - `ono.connection.trace` — runs `ono.connection.trace`, which declares privilege `conditional`
//! - `ono.socket.trace` — runs `ono.socket.trace`, which declares privilege `conditional`
//! - `ono.socket.watch` — runs `ono.socket.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.interface.watch` — runs `ono.interface.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.route.watch` — runs `ono.route.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.route.add` — runs `ono.route.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.route.remove` — runs `ono.route.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.route.set` — runs `ono.route.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.interface.set` — runs `ono.interface.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.interface.start` — runs `ono.interface.start`, whose verb `start` changes the system (verbs.yaml)
//! - `ono.interface.stop` — runs `ono.interface.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.interface.add` — runs `ono.interface.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.interface.remove` — runs `ono.interface.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.socket.stop` — runs `ono.socket.get`, which declares privilege `conditional`
//! - `ono.socket.enter` — runs `ono.socket.enter`, which declares privilege `conditional`
//! - `ono.package.add` — runs `ono.package.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.package.remove` — runs `ono.package.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.package.set` — runs `ono.package.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.package-source.refresh` — runs `ono.package-source.refresh`, whose verb `refresh` changes the system (verbs.yaml)
//! - `ono.process.inspect` — runs `ono.process.inspect`, which declares privilege `conditional`
//! - `ono.process.watch` — runs `ono.process.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.process.stop` — runs `ono.process.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.process.kill` — runs `ono.process.kill`, whose verb `kill` changes the system (verbs.yaml)
//! - `ono.process.trace` — runs `trace`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
//! - `ono.process.set` — runs `ono.process.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.signal.send` — runs `ono.signal.send`, whose verb `send` changes the system (verbs.yaml)
//! - `ono.host.link` — runs `ono.host.link`, whose verb `link` changes the system (verbs.yaml)
//! - `ono.link.detach` — runs `ono.link.detach`, whose capability `link.manage` is `mutate` rather than `read`
//! - `ono.link.enter` — exempt: names the link `prod-db`, and a fresh state directory holds no link.
//! - `ono.host.test` — runs `ono.host.test`, whose capability `host.probe` is `observe` rather than `read`
//! - `ono.host.connect` — runs `ono.host.connect`, whose verb `connect` changes the system (verbs.yaml)
//! - `ono.host.trace` — exempt: names the host `prod-db`, which a fresh configuration does not know.
//! - `ono.link.watch` — runs `ono.link.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.link.add` — runs `ono.link.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.link.remove` — runs `ono.link.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.link.set` — runs `ono.link.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.link.rename` — runs `ono.link.rename`, whose verb `rename` changes the system (verbs.yaml)
//! - `ono.host.watch` — runs `ono.host.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.host.add` — runs `ono.host.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.host.remove` — runs `ono.host.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.host.set` — runs `ono.host.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.link.trace` — exempt: names the link `prod-db`, which a fresh configuration does not hold.
//! - `ono.host-key.add` — runs `ono.host-key.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.host-key.set` — runs `ono.host-key.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.host-key.remove` — runs `ono.host-key.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.client-key.add` — runs `ono.client-key.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.client-key.set` — runs `ono.client-key.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.client-key.remove` — runs `ono.client-key.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.service.start` — runs `ono.service.start`, whose verb `start` changes the system (verbs.yaml)
//! - `ono.service.stop` — runs `ono.service.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.service.restart` — runs `ono.service.restart`, whose verb `restart` changes the system (verbs.yaml)
//! - `ono.service.watch` — runs `ono.service.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.service.trace` — runs `ono.service.trace`, which declares privilege `conditional`
//! - `ono.service.enter` — exempt: names the unit `nginx`, which the host running the suite need not have.
//! - `ono.service.set` — runs `ono.service.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.log.get` — runs `ono.log.get`, which declares privilege `conditional`
//! - `ono.journal.get` — runs `ono.journal.get`, which declares privilege `conditional`
//! - `ono.journal.tail` — runs `ono.journal.tail`, which declares privilege `conditional`
//! - `ono.place.find` — runs `ono.place.find`, which declares privilege `conditional`
//! - `ono.place.near` — runs `ono.place.near`, which declares privilege `conditional`
//! - `ono.place.enter` — runs `ono.place.enter`, which declares privilege `conditional`
//! - `ono.place.follow` — runs `ono.place.follow`, which declares privilege `conditional`
//! - `ono.place.map` — runs `ono.place.map`, which declares privilege `conditional`
//! - `ono.place.back` — runs `ono.place.follow`, which declares privilege `conditional`
//! - `ono.place.up` — runs `ono.place.enter`, which declares privilege `conditional`
//! - `ono.place.jump` — runs `ono.place.jump`, which declares privilege `conditional`
//! - `ono.place.unpin` — exempt: removes the pin `edge-proxy`, and a fresh session has pinned nothing.
//! - `ono.filesystem.get` — runs `ono.filesystem.get`, which declares privilege `conditional`
//! - `ono.filesystem.mount` — runs `ono.filesystem.mount`, whose verb `mount` changes the system (verbs.yaml)
//! - `ono.filesystem.unmount` — runs `ono.filesystem.unmount`, whose verb `unmount` changes the system (verbs.yaml)
//! - `ono.mount.set` — runs `ono.mount.set`, whose verb `set` changes the system (verbs.yaml)
//! - `ono.mount.add` — runs `ono.mount.add`, whose verb `add` changes the system (verbs.yaml)
//! - `ono.mount.remove` — runs `ono.mount.remove`, whose verb `remove` changes the system (verbs.yaml)
//! - `ono.mount.start` — runs `ono.mount.start`, whose verb `start` changes the system (verbs.yaml)
//! - `ono.mount.stop` — runs `ono.mount.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.mount.watch` — runs `ono.mount.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
//! - `ono.mount.trace` — runs `ono.mount.trace`, which declares privilege `conditional`
//! - `ono.temporal.at` — refers to `@e42`, a result or event of a session the scratch shell does not have
//! - `ono.temporal.present` — exempt: runs `printf`, an external program that writes to the terminal before the action result, so its output is not one inspectable document.
//! - `ono.event.inspect` — refers to `@e42`, a result or event of a session the scratch shell does not have
//! - `ono.recorder.start` — runs `ono.recorder.start`, whose verb `start` changes the system (verbs.yaml)
//! - `ono.recorder.stop` — runs `ono.recorder.stop`, whose verb `stop` changes the system (verbs.yaml)
//! - `ono.temporal-history.remove` — runs `ono.temporal-history.remove`, whose verb `remove` changes the system (verbs.yaml)

// The examples are the full product's. The core build of #127 answers the rest as unavailable,
// so this suite is the full build's (ADR-0910, ADR-0925).
#![cfg(feature = "full")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md §16)"
)]

mod conformance_harness;

use conformance_harness as harness;

/// `plan set package openssl --latest`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_change_plan_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.change.plan",
        example: "plan set package openssl --latest",
        output: "ono.change-plan/1",
        may_be_empty: None,
        fixture: Some(harness::Fixture::PackageDatabase),
    });
}

/// `get plan`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_change_plan_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.change-plan.get",
        example: "get plan",
        output: "stream<ono.change-plan/1>",
        may_be_empty: Some("a fresh state directory holds no plan."),
        fixture: None,
    });
}

/// `get plan --state failed`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_change_plan_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.change-plan.get",
        example: "get plan --state failed",
        output: "stream<ono.change-plan/1>",
        may_be_empty: Some("a fresh state directory holds no plan, failed or otherwise."),
        fixture: None,
    });
}

/// `get recovery`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_recovery_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.recovery.get",
        example: "get recovery",
        output: "stream<ono.recovery-asset/1>",
        may_be_empty: Some("a fresh state directory holds no recovery asset."),
        fixture: None,
    });
}

/// `get process | where cpu > 20`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_where_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.where",
        example: "get process | where cpu > 20",
        output: "stream<any>",
        may_be_empty: Some("selects processes above a CPU threshold, and how many there are is the test host's load at that instant."),
        fixture: None,
    });
}

/// `get process | where cpu > 20 and user.name != "root"`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_where_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.where",
        example: "get process | where cpu > 20 and user.name != \"root\"",
        output: "stream<any>",
        may_be_empty: Some("selects processes above a CPU threshold, and how many there are is the test host's load at that instant."),
        fixture: None,
    });
}

/// `get process | select pid name memory`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_select_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.select",
        example: "get process | select pid name memory",
        output: "stream<record>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | select pid name {mem_mb: memory / 1MiB}`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_select_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.select",
        example: "get process | select pid name {mem_mb: memory / 1MiB}",
        output: "stream<record>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | sort memory desc`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_sort_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.sort",
        example: "get process | sort memory desc",
        output: "stream<any>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | sort cpu desc | take 10`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_sort_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.sort",
        example: "get process | sort cpu desc | take 10",
        output: "stream<any>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | group user.name`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_group_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.group",
        example: "get process | group user.name",
        output: "stream<record>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | sort cpu desc | take 10`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_take_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.take",
        example: "get process | sort cpu desc | take 10",
        output: "stream<any>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | sort cpu desc | skip 1 | take 5`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_skip_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.skip",
        example: "get process | sort cpu desc | skip 1 | take 5",
        output: "stream<any>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | select memory | reduce $acc + @ --initial 0`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_reduce_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.reduce",
        example: "get process | select memory | reduce $acc + @ --initial 0",
        output: "value",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | count`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_count_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.count",
        example: "get process | count",
        output: "int",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | measure memory`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_measure_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.measure",
        example: "get process | measure memory",
        output: "ono.measure/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | measure memory --median --percentiles [90, 99]`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_measure_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.measure",
        example: "get process | measure memory --median --percentiles [90, 99]",
        output: "ono.measure/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | to json`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_to_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.to",
        example: "get process | to json",
        output: "string | bytes | stream<string>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | to json --pretty`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_to_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.to",
        example: "get process | to json --pretty",
        output: "string | bytes | stream<string>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get mount | select target | to text`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_to_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.to",
        example: "get mount | select target | to text",
        output: "string | bytes | stream<string>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | take 3 | to jsonl`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_to_declares_when_example_5_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.to",
        example: "get process | take 3 | to jsonl",
        output: "string | bytes | stream<string>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | format table`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_format_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.format",
        example: "get process | format table",
        output: "string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | format table --columns ["pid", "name", "memory"]`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_format_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.format",
        example: "get process | format table --columns [\"pid\", \"name\", \"memory\"]",
        output: "string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | view table`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_view_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.view",
        example: "get process | view table",
        output: "null",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | join (get process | where cpu > 1) --on pid`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_data_join_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.data.join",
        example: "get process | join (get process | where cpu > 1) --on pid",
        output: "stream<record>",
        may_be_empty: Some("selects processes above a CPU threshold, and how many there are is the test host's load at that instant."),
        fixture: None,
    });
}

/// `get file /etc/hostname`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_file_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.file.get",
        example: "get file /etc/hostname",
        output: "stream<ono.file/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `read file /etc/hostname --encoding utf-8`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_file_read_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.file.read",
        example: "read file /etc/hostname --encoding utf-8",
        output: "bytes | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `trace file /etc/hostname`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_file_trace_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.file.trace",
        example: "trace file /etc/hostname",
        output: "ono.graph/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter file /etc/hostname`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_file_enter_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.file.enter",
        example: "enter file /etc/hostname",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get dir /etc`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_dir_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.dir.get",
        example: "get dir /etc",
        output: "stream<ono.file/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter dir /etc`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_dir_enter_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.dir.enter",
        example: "enter dir /etc",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get user`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_user_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.user.get",
        example: "get user",
        output: "stream<ono.user/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get user postgres`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_user_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.user.get",
        example: "get user postgres",
        output: "stream<ono.user/1>",
        may_be_empty: Some("names the user `postgres`, which a test host need not have."),
        fixture: None,
    });
}

/// `get group`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_group_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.group.get",
        example: "get group",
        output: "stream<ono.group/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get group | where "postgres" in members`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_group_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.group.get",
        example: "get group | where \"postgres\" in members",
        output: "stream<ono.group/1>",
        may_be_empty: Some("names the user `postgres`, which a test host need not have."),
        fixture: None,
    });
}

/// `get session`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_session_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.session.get",
        example: "get session",
        output: "stream<ono.session/1>",
        may_be_empty: Some("lists login sessions, and a build host or container need not have one."),
        fixture: None,
    });
}

/// `get env`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_env_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.env.get",
        example: "get env",
        output: "stream<ono.env-var/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get env PATH`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_env_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.env.get",
        example: "get env PATH",
        output: "stream<ono.env-var/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `trace user root`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_user_trace_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.user.trace",
        example: "trace user root",
        output: "ono.graph/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter user root`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_user_enter_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.user.enter",
        example: "enter user root",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter group root`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_group_enter_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.group.enter",
        example: "enter group root",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get plugin`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_plugin_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.plugin.get",
        example: "get plugin",
        output: "stream<ono.plugin/2>",
        may_be_empty: Some("a fresh environment has no plugin installed (`ONO_PLUGIN_PATH` is an empty scratch directory)."),
        fixture: None,
    });
}

/// `get plugin | where state == loaded`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_plugin_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.plugin.get",
        example: "get plugin | where state == loaded",
        output: "stream<ono.plugin/2>",
        may_be_empty: Some("a fresh environment has no plugin installed (`ONO_PLUGIN_PATH` is an empty scratch directory)."),
        fixture: None,
    });
}

/// `find plugin postgres`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_plugin_find_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.plugin.find",
        example: "find plugin postgres",
        output: "stream<ono.plugin-package/1>",
        may_be_empty: Some("a fresh environment has no plugin installed (`ONO_PLUGIN_PATH` is an empty scratch directory)."),
        fixture: None,
    });
}

/// `get permission`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_permission_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.permission.get",
        example: "get permission",
        output: "stream<ono.permission/1>",
        may_be_empty: Some("lists what installed packages may do, and a fresh environment has none installed."),
        fixture: None,
    });
}

/// `get capability`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_capability_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.capability.get",
        example: "get capability",
        output: "stream<ono.capability-grant/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get capability --plugin dev.example.packet-eye`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_capability_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.capability.get",
        example: "get capability --plugin dev.example.packet-eye",
        output: "stream<ono.capability-grant/1>",
        may_be_empty: Some("names the plugin `dev.example.packet-eye`, and a fresh environment has none installed."),
        fixture: None,
    });
}

/// `get assistant`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_assistant_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.assistant.get",
        example: "get assistant",
        output: "stream<ono.assistant/1>",
        may_be_empty: Some("lists loaded assistant extensions, and a fresh environment loads none."),
        fixture: None,
    });
}

/// `get model`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_model_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.model.get",
        example: "get model",
        output: "stream<ono.model-provider/1>",
        may_be_empty: Some("a fresh configuration declares no model provider."),
        fixture: None,
    });
}

/// `get finding | where severity >= medium`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_finding_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.finding.get",
        example: "get finding | where severity >= medium",
        output: "stream<ono.finding/1>",
        may_be_empty: Some("findings are emitted by analyses and assistants, and a fresh environment has run none."),
        fixture: None,
    });
}

/// `get audit --plugin dev.example.packet-eye`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_audit_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.audit.get",
        example: "get audit --plugin dev.example.packet-eye",
        output: "stream<ono.plugin-audit-event/1>",
        may_be_empty: Some("names the plugin `dev.example.packet-eye`, and a fresh environment has none installed, so no action of it is audited."),
        fixture: None,
    });
}

/// `get process | type`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_meta_type_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.meta.type",
        example: "get process | type",
        output: "ono.type-info/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `type get socket`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_meta_type_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.meta.type",
        example: "type get socket",
        output: "ono.type-info/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get service | where state == failed | take 1 | inspect`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_meta_inspect_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.meta.inspect",
        example: "get service | where state == failed | take 1 | inspect",
        output: "stream<ono.inspection/1>",
        may_be_empty: Some("needs a failed service, and a healthy test host has none."),
        fixture: None,
    });
}

/// `explain "get process | where cpu > 20"`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_meta_explain_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.meta.explain",
        example: "explain \"get process | where cpu > 20\"",
        output: "ono.execution-plan/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `explain { get process | sort pid }`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_meta_explain_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.meta.explain",
        example: "explain { get process | sort pid }",
        output: "ono.execution-plan/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get command`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_command_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.command.get",
        example: "get command",
        output: "stream<ono.command/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get command --verb trace`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_command_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.command.get",
        example: "get command --verb trace",
        output: "stream<ono.command/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `find command "listening ports"`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_command_find_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.command.find",
        example: "find command \"listening ports\"",
        output: "stream<ono.command/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `resolve command ls`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_command_resolve_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.command.resolve",
        example: "resolve command ls",
        output: "ono.command/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get config`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_config_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.config.get",
        example: "get config",
        output: "stream<ono.config-setting/1> | stream<ono.error/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get config render.`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_config_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.config.get",
        example: "get config render.",
        output: "stream<ono.config-setting/1> | stream<ono.error/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get config --problems`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_config_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.config.get",
        example: "get config --problems",
        output: "stream<ono.config-setting/1> | stream<ono.error/1>",
        may_be_empty: Some("a fresh configuration has no problem to report; the empty answer is the healthy one."),
        fixture: None,
    });
}

/// `inspect limits`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_limits_inspect_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.limits.inspect",
        example: "inspect limits",
        output: "stream<ono.limit/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `inspect limits limits.materialize_bytes`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_limits_inspect_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.limits.inspect",
        example: "inspect limits limits.materialize_bytes",
        output: "stream<ono.limit/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `inspect presentation`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_presentation_inspect_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.presentation.inspect",
        example: "inspect presentation",
        output: "ono.presentation/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | take 3 | inspect presentation`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_presentation_inspect_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.presentation.inspect",
        example: "get process | take 3 | inspect presentation",
        output: "ono.presentation/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | select pid name | inspect presentation --view list`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_presentation_inspect_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.presentation.inspect",
        example: "get process | select pid name | inspect presentation --view list",
        output: "ono.presentation/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get context`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_context_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.context.get",
        example: "get context",
        output: "stream<ono.context/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get socket`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_socket_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.socket.get",
        example: "get socket",
        output: "stream<ono.socket/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get connection`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_connection_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.connection.get",
        example: "get connection",
        output: "stream<ono.socket/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get interface`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_interface_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.interface.get",
        example: "get interface",
        output: "stream<ono.interface/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get interface | where state == up`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_interface_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.interface.get",
        example: "get interface | where state == up",
        output: "stream<ono.interface/1>",
        may_be_empty: Some("a host without networking (a sandbox, `--network none`) has no interface that is up."),
        fixture: None,
    });
}

/// `get route`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_route_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.route.get",
        example: "get route",
        output: "stream<ono.route/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get route | where destination == null`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_route_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.route.get",
        example: "get route | where destination == null",
        output: "stream<ono.route/1>",
        may_be_empty: Some("a host without networking has no default route."),
        fixture: None,
    });
}

/// `get neighbor`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_neighbor_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.neighbor.get",
        example: "get neighbor",
        output: "stream<ono.neighbor/1>",
        may_be_empty: Some("the neighbor table of a host that has talked to nobody yet is empty."),
        fixture: None,
    });
}

/// `get neighbor | where state == reachable`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_neighbor_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.neighbor.get",
        example: "get neighbor | where state == reachable",
        output: "stream<ono.neighbor/1>",
        may_be_empty: Some("the neighbor table of a host that has talked to nobody yet is empty."),
        fixture: None,
    });
}

/// `get address`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_address_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.address.get",
        example: "get address",
        output: "stream<ono.interface-address/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get address | where family == "inet6"`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_address_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.address.get",
        example: "get address | where family == \"inet6\"",
        output: "stream<ono.interface-address/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `trace route 0.0.0.0/0`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_route_trace_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.route.trace",
        example: "trace route 0.0.0.0/0",
        output: "ono.graph/1",
        may_be_empty: Some("a host without networking has no default route to trace."),
        fixture: None,
    });
}

/// `trace interface lo`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_interface_trace_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.interface.trace",
        example: "trace interface lo",
        output: "ono.graph/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter interface lo`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_interface_enter_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.interface.enter",
        example: "enter interface lo",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get package`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_package_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.package.get",
        example: "get package",
        output: "stream<ono.package/1>",
        may_be_empty: None,
        fixture: Some(harness::Fixture::PackageDatabase),
    });
}

/// `get package nginx`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_package_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.package.get",
        example: "get package nginx",
        output: "stream<ono.package/1>",
        may_be_empty: None,
        fixture: Some(harness::Fixture::PackageDatabase),
    });
}

/// `find package postgres`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_package_find_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.package.find",
        example: "find package postgres",
        output: "stream<ono.package/1>",
        may_be_empty: None,
        fixture: Some(harness::Fixture::PackageDatabase),
    });
}

/// `get package-source`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_package_source_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.package-source.get",
        example: "get package-source",
        output: "stream<ono.package-source/1>",
        may_be_empty: None,
        fixture: Some(harness::Fixture::PackageDatabase),
    });
}

/// `get process`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_process_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.process.get",
        example: "get process",
        output: "stream<ono.process/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get process | where cpu > 20`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_process_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.process.get",
        example: "get process | where cpu > 20",
        output: "stream<ono.process/1>",
        may_be_empty: Some("selects processes above a CPU threshold, and how many there are is the test host's load at that instant."),
        fixture: None,
    });
}

/// `get process --sample 500ms | where cpu > 20`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_process_get_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.process.get",
        example: "get process --sample 500ms | where cpu > 20",
        output: "stream<ono.process/1>",
        may_be_empty: Some("selects processes above a CPU threshold, and how many there are is the test host's load at that instant."),
        fixture: None,
    });
}

/// `get job`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_job_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.job.get",
        example: "get job",
        output: "stream<ono.job/1>",
        may_be_empty: Some("a fresh session has started no job."),
        fixture: None,
    });
}

/// `get job | where state == running`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_job_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.job.get",
        example: "get job | where state == running",
        output: "stream<ono.job/1>",
        may_be_empty: Some("a fresh session has started no job."),
        fixture: None,
    });
}

/// `enter process 1`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_process_enter_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.process.enter",
        example: "enter process 1",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get host`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_host_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.host.get",
        example: "get host",
        output: "stream<ono.host/1>",
        may_be_empty: Some("a fresh configuration names no host source."),
        fixture: None,
    });
}

/// `get link`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_link_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.link.get",
        example: "get link",
        output: "stream<ono.link/1>",
        may_be_empty: Some("a fresh session has opened no link."),
        fixture: None,
    });
}

/// `get host-key`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_host_key_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.host-key.get",
        example: "get host-key",
        output: "stream<ono.host-key/1>",
        may_be_empty: Some("a fresh configuration has pinned no host key."),
        fixture: None,
    });
}

/// `get client-key`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_client_key_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.client-key.get",
        example: "get client-key",
        output: "stream<ono.client-key/1>",
        may_be_empty: Some("a fresh configuration authorizes no client key."),
        fixture: None,
    });
}

/// `get peer-key`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_peer_key_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.peer-key.get",
        example: "get peer-key",
        output: "stream<ono.peer-key/1>",
        may_be_empty: Some("a fresh configuration directory holds no identity until the first direct link or `--print-peer-key` makes one, and `get` never makes one (ADR-1045)."),
        fixture: None,
    });
}

/// `get service`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_service_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.service.get",
        example: "get service",
        output: "stream<ono.service/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get service nginx`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_service_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.service.get",
        example: "get service nginx",
        output: "stream<ono.service/1>",
        may_be_empty: Some("names the service `nginx`, which a test host need not run."),
        fixture: None,
    });
}

/// `get service | where state == failed`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_service_get_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.service.get",
        example: "get service | where state == failed",
        output: "stream<ono.service/1>",
        may_be_empty: Some("a healthy test host has no failed service."),
        fixture: None,
    });
}

/// `look`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_look_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.look",
        example: "look",
        output: "ono.place-view/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `look --json`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_look_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.look",
        example: "look --json",
        output: "ono.place-view/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `look --all`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_look_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.look",
        example: "look --all",
        output: "ono.place-view/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `map links`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_map_links_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.map-links",
        example: "map links",
        output: "ono.spatial-map/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `map links --json`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_map_links_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.map-links",
        example: "map links --json",
        output: "ono.spatial-map/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `map links --depth 2`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_map_links_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.map-links",
        example: "map links --depth 2",
        output: "ono.spatial-map/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `map links --connections`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_map_links_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.map-links",
        example: "map links --connections",
        output: "ono.spatial-map/1 | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `home`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_home_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.home",
        example: "home",
        output: "null",
        may_be_empty: None,
        fixture: None,
    });
}

/// `home; look`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_home_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.home",
        example: "home; look",
        output: "null",
        may_be_empty: None,
        fixture: None,
    });
}

/// `trail`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_trail_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.trail",
        example: "trail",
        output: "stream<ono.navigation-step/1> | string",
        may_be_empty: Some("a fresh session has navigated nowhere, so its trail is empty."),
        fixture: None,
    });
}

/// `trail --json`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_trail_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.trail",
        example: "trail --json",
        output: "stream<ono.navigation-step/1> | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `trail --compact`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_trail_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.trail",
        example: "trail --compact",
        output: "stream<ono.navigation-step/1> | string",
        may_be_empty: None,
        fixture: None,
    });
}

/// `pin`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_pin_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.pin",
        example: "pin",
        output: "ono.spatial-place/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `pin --name edge-proxy`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_place_pin_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.place.pin",
        example: "pin --name edge-proxy",
        output: "ono.spatial-place/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get mount`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_mount_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.mount.get",
        example: "get mount",
        output: "stream<ono.mount/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get mount | where read_only`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_mount_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.mount.get",
        example: "get mount | where read_only",
        output: "stream<ono.mount/1>",
        may_be_empty: Some("a test host need not have a read-only mount."),
        fixture: None,
    });
}

/// `get device`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_device_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.device.get",
        example: "get device",
        output: "stream<ono.device/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `enter mount /`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_mount_enter_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.mount.enter",
        example: "enter mount /",
        output: "ono.context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get kernel`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_kernel_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.kernel.get",
        example: "get kernel",
        output: "stream<ono.kernel/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get cgroup`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_cgroup_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.cgroup.get",
        example: "get cgroup",
        output: "stream<ono.cgroup/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get cgroup | where parent == null`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_cgroup_get_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.cgroup.get",
        example: "get cgroup | where parent == null",
        output: "stream<ono.cgroup/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `get namespace`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_namespace_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.namespace.get",
        example: "get namespace",
        output: "stream<ono.namespace/1>",
        may_be_empty: None,
        fixture: None,
    });
}

/// `now`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_now_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.now",
        example: "now",
        output: "ono.temporal-context/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `timeline`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `timeline --since 30m`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline --since 30m",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `timeline service nginx`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline service nginx",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history, and a test host need not run `nginx`."),
        fixture: None,
    });
}

/// `timeline --kind object.changed`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline --kind object.changed",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `timeline --view`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_5_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline --view",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `timeline --since 1h | where kind == "object.changed"`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_timeline_declares_when_example_6_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.timeline",
        example: "timeline --since 1h | where kind == \"object.changed\"",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `changes --since 10m`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_changes_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.changes",
        example: "changes --since 10m",
        output: "stream<ono.temporal-change/1>",
        may_be_empty: Some("a fresh state directory has recorded no history to compare."),
        fixture: None,
    });
}

/// `changes service nginx --since 1h`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_changes_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.changes",
        example: "changes service nginx --since 1h",
        output: "stream<ono.temporal-change/1>",
        may_be_empty: Some("a fresh state directory has recorded no history, and a test host need not run `nginx`."),
        fixture: None,
    });
}

/// `changes --since 30m | group subject.object_type`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_changes_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.changes",
        example: "changes --since 30m | group subject.object_type",
        output: "stream<ono.temporal-change/1>",
        may_be_empty: Some("a fresh state directory has recorded no history to compare."),
        fixture: None,
    });
}

/// `why process 1`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_why_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.why",
        example: "why process 1",
        output: "ono.causal-explanation/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `why field state`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_temporal_why_declares_when_example_4_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.temporal.why",
        example: "why field state",
        output: "ono.causal-explanation/1",
        may_be_empty: None,
        fixture: None,
    });
}

/// `find event 'kind == "action.failed"'`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_event_find_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.event.find",
        example: "find event 'kind == \"action.failed\"'",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `find event --since 1h`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_event_find_declares_when_example_2_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.event.find",
        example: "find event --since 1h",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `find event 'kind == "object.appeared"' | take 20`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_event_find_declares_when_example_3_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.event.find",
        example: "find event 'kind == \"object.appeared\"' | take 20",
        output: "stream<ono.temporal-event/1>",
        may_be_empty: Some("a fresh state directory has recorded no event history."),
        fixture: None,
    });
}

/// `get recorder`
#[rustfmt::skip]
#[test]
fn should_produce_what_ono_recorder_get_declares_when_example_1_runs() {
    harness::assert_example_conforms(&harness::ExampleCase {
        command: "ono.recorder.get",
        example: "get recorder",
        output: "ono.recorder-status/1",
        may_be_empty: None,
        fixture: None,
    });
}

// Not run, with the reason the contracts or docs/contracts/conformance/command_examples.yaml give:
//
// - `ono.change.plan` `plan restart service nginx` — exempt: plans against the unit `nginx`, which a test host need not have.
// - `ono.change.plan` `get service | where state == failed | plan restart service` — exempt: plans against the failed units of the host; a healthy test host has none, and a plan over nothing is refused rather than empty.
// - `ono.change.plan` `plan copy file ./nginx.conf /etc/nginx/nginx.conf` — exempt: plans to replace `/etc/nginx/nginx.conf` from `./nginx.conf`; a scratch directory has neither file.
// - `ono.change-plan.get` `get plan a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.get` `get plan a82f --revision 1` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.inspect` `inspect plan a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.inspect` `inspect plan a82f --resolution` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.inspect` `inspect plan a82f --protection` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.rebase` `rebase plan a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change-plan.resume` `resume plan a82f --confirm` — runs `ono.change-plan.resume`, whose verb `resume` changes the system (verbs.yaml)
// - `ono.change.impact` `impact a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change.impact` `impact a82f --depth 3` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change.protect` `protect a82f --confirm` — runs `ono.change.protect`, whose verb `protect` changes the system (verbs.yaml)
// - `ono.change.apply` `apply a82f` — runs `ono.change.apply`, whose verb `apply` changes the system (verbs.yaml)
// - `ono.change.apply` `apply a82f --accept-risk --confirm` — runs `ono.change.apply`, whose verb `apply` changes the system (verbs.yaml)
// - `ono.change.verify` `verify a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change.recover` `recover a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.change.recover` `recover a82f --goal restore-changed-objects` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.recovery.get` `get recovery --plan a82f` — exempt: names the plan `a82f`, and a fresh state directory holds no plan.
// - `ono.recovery.inspect` `inspect recovery r-a82f` — exempt: names the recovery asset `r-a82f`, and a fresh state directory holds none.
// - `ono.recovery.remove` `remove recovery r-a82f --dry-run` — runs `ono.recovery.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.recovery.remove` `remove recovery r-a82f --confirm` — runs `ono.recovery.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.container.get` `get container` — exempt: needs a container engine, and a fresh environment runs none.
// - `ono.container.get` `get container | where state == running` — runs `ono.container.get`, which declares privilege `conditional`
// - `ono.container.start` `start container web-1` — runs `ono.container.start`, whose verb `start` changes the system (verbs.yaml)
// - `ono.container.stop` `stop container web-1` — runs `ono.container.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.container.restart` `restart container web-1` — runs `ono.container.restart`, whose verb `restart` changes the system (verbs.yaml)
// - `ono.container.enter` `enter container web-1` — runs `ono.container.enter`, which declares privilege `conditional`
// - `ono.container.trace` `trace container web-1` — runs `ono.container.trace`, which declares privilege `conditional`
// - `ono.image.get` `get image` — exempt: needs a container engine, and a fresh environment runs none.
// - `ono.container.watch` `watch container` — runs `ono.container.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.container.remove` `remove container web-1` — runs `ono.container.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.container.set` `set container web-1 --memory 2GiB` — runs `ono.container.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.data.where` `get socket | where state == established` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.data.group` `get socket | where state == established | group process.name` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.data.each` `get service | where state == failed | each { restart service @ }` — runs `ono.service.restart`, whose verb `restart` changes the system (verbs.yaml)
// - `ono.data.count` `echo (get process | count)` — runs `echo`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
// - `ono.data.to` `get process | to json > out.json` — writes through a redirection
// - `ono.data.from` `curl -s https://example/api | from json | where status == "open"` — runs `curl`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
// - `ono.data.view` `trace process 1 | view tree` — runs `ono.process.trace`, which declares privilege `conditional`
// - `ono.data.tail` `get log --service nginx | tail 30` — runs `ono.log.get`, which declares privilege `conditional`
// - `ono.data.diff` `get service | diff @-1` — refers to an earlier result, which the scratch shell does not have
// - `ono.file.get` `get file ./src` — runs `ono.file.get`, which declares privilege `conditional`
// - `ono.file.get` `get file /tmp --recursive | where modified < now()-30d` — runs `ono.file.get`, which declares privilege `conditional`
// - `ono.file.find` `find file /var/log` — runs `ono.file.find`, which declares privilege `conditional`
// - `ono.file.find` `find file /var/log | where size > 100MiB and modified < now()-30d` — runs `ono.file.find`, which declares privilege `conditional`
// - `ono.file.read` `read file ./data.bin | to json` — runs `ono.file.read`, which declares privilege `conditional`
// - `ono.file.write` `get process | to json | write file ./processes.json --overwrite` — runs `ono.file.write`, whose verb `write` changes the system (verbs.yaml)
// - `ono.file.copy` `copy file ./a.txt ./b.txt` — runs `ono.file.copy`, whose verb `copy` changes the system (verbs.yaml)
// - `ono.file.move` `move file ./a.txt ./archive/a.txt` — runs `ono.file.move`, whose verb `move` changes the system (verbs.yaml)
// - `ono.file.remove` `remove file ./build.tmp` — runs `ono.file.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.file.remove` `find file /tmp | where modified < now()-30d | remove file` — runs `ono.file.find`, which declares privilege `conditional`
// - `ono.file.set` `set file ./script.sh --mode 0755` — runs `ono.file.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.file.trace` `trace file /var/lib/postgresql/data --users` — runs `ono.file.trace`, which declares privilege `conditional`
// - `ono.file.tail` `tail file /var/log/syslog --lines 50` — runs `ono.file.tail`, which declares privilege `conditional`
// - `ono.file.open` `open file ./report.pdf` — runs `ono.file.open`, whose verb `open` changes the system (verbs.yaml)
// - `ono.file.watch` `watch file ./src --recursive` — runs `ono.file.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.file.enter` `enter file ./Cargo.toml` — runs `ono.file.enter`, which declares privilege `conditional`
// - `ono.dir.get` `get dir` — runs `ono.dir.get`, which declares privilege `conditional`
// - `ono.dir.get` `get dir ./src --recursive | where size > 1MiB` — runs `ono.dir.get`, which declares privilege `conditional`
// - `ono.dir.enter` `enter dir ./src` — runs `ono.dir.enter`, which declares privilege `conditional`
// - `ono.dir.remove` `remove dir ./build --recursive` — runs `ono.dir.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.dir.set` `set dir ./secrets --mode 0700` — runs `ono.dir.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.env.set` `set env RUST_LOG debug` — runs `ono.env.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.user.add` `add user deploy --shell /usr/bin/ono` — runs `ono.user.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.user.remove` `remove user deploy` — runs `ono.user.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.user.set` `set user deploy --shell /usr/bin/ono` — runs `ono.user.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.group.add` `add group docker --member deploy` — runs `ono.group.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.group.remove` `remove group docker --member deploy` — runs `ono.group.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.group.set` `set group docker --gid 999` — runs `ono.group.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.user.watch` `watch user` — runs `ono.user.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.user.trace` `trace user postgres` — runs `ono.user.trace`, which declares privilege `conditional`
// - `ono.group.watch` `watch group` — runs `ono.group.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.plugin.inspect` `inspect plugin kubernetes` — exempt: names the package `kubernetes`, and a fresh plugin path has none installed.
// - `ono.plugin.inspect` `inspect plugin dev.example.packet-eye` — exempt: names the package `dev.example.packet-eye`, and a fresh plugin path has none installed.
// - `ono.plugin.install` `install plugin kubernetes` — runs `ono.plugin.install`, whose verb `install` changes the system (verbs.yaml)
// - `ono.plugin.install` `install plugin kubernetes --access recommended --confirm` — runs `ono.plugin.install`, whose verb `install` changes the system (verbs.yaml)
// - `ono.plugin.install` `install plugin kubernetes --source system --confirm` — runs `ono.plugin.install`, whose verb `install` changes the system (verbs.yaml)
// - `ono.plugin.install` `install plugin path:/srv/packages/dev.example.packet-eye --confirm` — runs `ono.plugin.install`, whose verb `install` changes the system (verbs.yaml)
// - `ono.plugin.remove` `remove plugin kubernetes` — runs `ono.plugin.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.plugin.remove` `remove plugin dev.example.packet-eye` — runs `ono.plugin.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.plugin.load` `load plugin dev.example.packet-eye` — runs `ono.plugin.load`, whose verb `load` changes the system (verbs.yaml)
// - `ono.plugin.unload` `unload plugin dev.example.packet-eye` — runs `ono.plugin.unload`, whose verb `unload` changes the system (verbs.yaml)
// - `ono.plugin.set` `set plugin dev.example.packet-eye --enabled false` — runs `ono.plugin.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.plugin.set` `set plugin dev.example.packet-eye --background true` — runs `ono.plugin.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.plugin.verify` `verify plugin dev.example.packet-eye` — exempt: names the package `dev.example.packet-eye`, and a fresh plugin path has none installed.
// - `ono.permission.get` `get permission kubernetes` — exempt: names the package `kubernetes`, and a fresh plugin path has none installed.
// - `ono.permission.get` `get permission kubernetes --all` — exempt: names the package `kubernetes`, and a fresh plugin path has none installed.
// - `ono.permission.set` `set permission kubernetes --profile operate` — runs `ono.permission.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.permission.set` `set permission kubernetes cluster-mutation --decision allow` — runs `ono.permission.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.permission.set` `set permission kubernetes credential-helper --decision allow --scope programs=/usr/bin/aws` — runs `ono.permission.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.capability.grant` `grant capability filesystem.read --plugin dev.example.packet-eye --duration 1h` — runs `ono.capability.grant`, whose verb `grant` changes the system (verbs.yaml)
// - `ono.capability.revoke` `revoke capability filesystem.read --plugin dev.example.packet-eye` — runs `ono.capability.revoke`, whose verb `revoke` changes the system (verbs.yaml)
// - `ono.assistant.ask` `ask assistant ops-assist "why did image-worker fail?"` — runs `ono.assistant.ask`, whose capability `assistant.ask` is `mutate` rather than `read`
// - `ono.meta.help` `help` — runs `ono.meta.help`, which declares `ono.help-page/1` — a schema schemas/deferred.yaml says a later phase writes
// - `ono.meta.help` `help get process` — runs `ono.meta.help`, which declares `ono.help-page/1` — a schema schemas/deferred.yaml says a later phase writes
// - `ono.meta.inspect` `inspect @1` — refers to an earlier result, which the scratch shell does not have
// - `ono.meta.explain` `explain get process` — exempt: the unquoted form plans everything after `explain`, so the suite's `| inspect | to json` would become stages of the subject; the delimited examples of the same command run.
// - `ono.meta.explain` `explain get file /tmp --recursive | remove file` — runs `ono.file.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.config.set` `set config prompt.path = "smart"` — runs `ono.config.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.config.set` `set config render.table.max_rows = 200` — runs `ono.config.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.config.set` `set config limits.history_bytes_total = 64MiB` — runs `ono.config.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.config.set` `set config safety.confirm.bulk_threshold = 100` — runs `ono.config.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.terminal.set` `set terminal sane` — runs `ono.terminal.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.context.leave` `leave` — runs `leave`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
// - `ono.context.leave` `leave --all` — runs `leave`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
// - `ono.socket.get` `get socket | where state == established | group process.name` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.socket.get` `get socket | where state == listen | where local.address not in [127.0.0.1, ::1]` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.connection.get` `get connection --remote 10.4.2.11` — runs `ono.connection.get`, which declares privilege `conditional`
// - `ono.dns.resolve` `resolve dns example.com` — runs `ono.dns.resolve`, whose capability `dns.resolve` reaches the network
// - `ono.dns.resolve` `resolve dns 10.4.2.11` — runs `ono.dns.resolve`, whose capability `dns.resolve` reaches the network
// - `ono.dns.resolve` `resolve dns example.com --server 9.9.9.9` — runs `ono.dns.resolve`, whose capability `dns.resolve` reaches the network
// - `ono.port.test` `test port example.com 443` — runs `ono.port.test`, whose capability `port.probe` is `observe` rather than `read`
// - `ono.port.test` `test port 10.4.2.11 5432 --timeout 2s` — runs `ono.port.test`, whose capability `port.probe` is `observe` rather than `read`
// - `ono.connection.trace` `trace connection --remote 10.4.2.11` — runs `ono.connection.trace`, which declares privilege `conditional`
// - `ono.socket.trace` `trace socket --port 443` — runs `ono.socket.trace`, which declares privilege `conditional`
// - `ono.socket.watch` `watch socket 443` — runs `ono.socket.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.interface.watch` `watch interface` — runs `ono.interface.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.route.watch` `watch route` — runs `ono.route.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.route.add` `add route 10.0.0.0/8 --gateway 192.168.1.1` — runs `ono.route.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.route.remove` `remove route 10.0.0.0/8` — runs `ono.route.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.route.set` `set route 10.0.0.0/8 --metric 200` — runs `ono.route.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.interface.set` `set interface eth0 --mtu 9000` — runs `ono.interface.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.interface.start` `start interface eth0` — runs `ono.interface.start`, whose verb `start` changes the system (verbs.yaml)
// - `ono.interface.stop` `stop interface eth0` — runs `ono.interface.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.interface.add` `add interface eth0 --address 192.168.1.5/24` — runs `ono.interface.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.interface.remove` `remove interface eth0 --address 192.168.1.5/24` — runs `ono.interface.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.interface.trace` `trace interface eth0` — runs `ono.interface.trace`, which declares privilege `conditional`
// - `ono.socket.stop` `get socket | where remote.address == 10.4.2.11 | stop socket` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.socket.enter` `get socket | take 1 | enter socket` — runs `ono.socket.get`, which declares privilege `conditional`
// - `ono.socket.enter` `enter socket 443` — runs `ono.socket.enter`, which declares privilege `conditional`
// - `ono.package.add` `add package nginx` — runs `ono.package.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.package.remove` `remove package nginx` — runs `ono.package.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.package.set` `set package nginx --version 1.24.0` — runs `ono.package.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.package.set` `set package openssl --latest` — runs `ono.package.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.package-source.refresh` `refresh package-source updates` — runs `ono.package-source.refresh`, whose verb `refresh` changes the system (verbs.yaml)
// - `ono.process.get` `get process 4419` — exempt: names the process 4419, which a test host need not be running.
// - `ono.process.inspect` `inspect process 4419` — runs `ono.process.inspect`, which declares privilege `conditional`
// - `ono.process.inspect` `get process | where memory > 1GiB | take 1 | inspect process` — runs `ono.process.inspect`, which declares privilege `conditional`
// - `ono.process.watch` `watch process --every 1s | where cpu > 20` — runs `ono.process.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.process.watch` `watch process --service nginx &` — runs `ono.process.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.process.stop` `stop process 4419` — runs `ono.process.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.process.stop` `get process | where name == "foo" | stop process | where status == failed` — runs `ono.process.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.process.kill` `kill process 4419` — runs `ono.process.kill`, whose verb `kill` changes the system (verbs.yaml)
// - `ono.process.kill` `kill process 4419 --signal SIGHUP` — runs `ono.process.kill`, whose verb `kill` changes the system (verbs.yaml)
// - `ono.process.trace` `trace process 812` — runs `ono.process.trace`, which declares privilege `conditional`
// - `ono.process.trace` `trace @1` — runs `trace`, which no command contract declares — an external program or a shell keyword, whose effects nothing states
// - `ono.process.set` `set process 4419 --priority 10` — runs `ono.process.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.signal.send` `get process 4419 | send signal SIGHUP` — runs `ono.signal.send`, whose verb `send` changes the system (verbs.yaml)
// - `ono.host.link` `link host prod-db` — runs `ono.host.link`, whose verb `link` changes the system (verbs.yaml)
// - `ono.host.link` `link host prod-web-3` — runs `ono.host.link`, whose verb `link` changes the system (verbs.yaml)
// - `ono.link.detach` `detach link prod-db` — runs `ono.link.detach`, whose capability `link.manage` is `mutate` rather than `read`
// - `ono.link.enter` `enter link prod-db` — exempt: names the link `prod-db`, and a fresh state directory holds no link.
// - `ono.host.test` `test host prod-db` — runs `ono.host.test`, whose capability `host.probe` is `observe` rather than `read`
// - `ono.host.connect` `connect host prod-db` — runs `ono.host.connect`, whose verb `connect` changes the system (verbs.yaml)
// - `ono.host.trace` `trace host prod-db` — exempt: names the host `prod-db`, which a fresh configuration does not know.
// - `ono.link.watch` `watch link prod-db` — runs `ono.link.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.link.add` `add link prod-db --host 10.4.2.11` — runs `ono.link.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.link.remove` `remove link prod-db` — runs `ono.link.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.link.set` `set link prod-db --transport ssh` — runs `ono.link.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.link.rename` `rename link prod-db prod-db-primary` — runs `ono.link.rename`, whose verb `rename` changes the system (verbs.yaml)
// - `ono.host.watch` `watch host prod-db --every 30s` — runs `ono.host.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.host.add` `add host prod-db --address 10.4.2.11` — runs `ono.host.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.host.remove` `remove host prod-db` — runs `ono.host.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.host.set` `set host prod-db --address 10.4.2.12` — runs `ono.host.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.link.trace` `trace link prod-db` — exempt: names the link `prod-db`, which a fresh configuration does not hold.
// - `ono.host-key.add` `add host-key prod-db --fingerprint sha256:1f0c` — runs `ono.host-key.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.host-key.set` `set host-key prod-db --fingerprint sha256:9ab4` — runs `ono.host-key.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.host-key.remove` `remove host-key prod-db` — runs `ono.host-key.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.client-key.add` `add client-key sha256:1f0c --label deploy` — runs `ono.client-key.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.client-key.set` `set client-key sha256:1f0c --allow service.manage` — runs `ono.client-key.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.client-key.set` `set client-key sha256:1f0c --allow process.signal --allow service.manage` — runs `ono.client-key.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.client-key.set` `set client-key sha256:1f0c --observe false` — runs `ono.client-key.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.client-key.remove` `remove client-key sha256:1f0c` — runs `ono.client-key.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.service.start` `start service nginx` — runs `ono.service.start`, whose verb `start` changes the system (verbs.yaml)
// - `ono.service.stop` `stop service nginx` — runs `ono.service.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.service.restart` `restart service nginx` — runs `ono.service.restart`, whose verb `restart` changes the system (verbs.yaml)
// - `ono.service.restart` `get service | where state == failed | restart service` — runs `ono.service.restart`, whose verb `restart` changes the system (verbs.yaml)
// - `ono.service.watch` `watch service nginx` — runs `ono.service.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.service.watch` `watch service nginx &` — runs `ono.service.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.service.trace` `trace service nginx` — runs `ono.service.trace`, which declares privilege `conditional`
// - `ono.service.enter` `enter service nginx` — exempt: names the unit `nginx`, which the host running the suite need not have.
// - `ono.service.set` `set service nginx --enabled true` — runs `ono.service.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.log.get` `get log --service nginx | tail 30` — runs `ono.log.get`, which declares privilege `conditional`
// - `ono.log.get` `get log --service @1 | where level >= error | take 20` — runs `ono.log.get`, which declares privilege `conditional`
// - `ono.log.get` `get log --level error | take 20` — runs `ono.log.get`, which declares privilege `conditional`
// - `ono.journal.get` `get journal --since (now() - 1h)` — runs `ono.journal.get`, which declares privilege `conditional`
// - `ono.journal.get` `get journal --boot 0 | where priority <= 3` — runs `ono.journal.get`, which declares privilege `conditional`
// - `ono.journal.tail` `tail journal --lines 50` — runs `ono.journal.tail`, which declares privilege `conditional`
// - `ono.journal.tail` `tail journal | where priority <= 3 | take 1` — runs `ono.journal.tail`, which declares privilege `conditional`
// - `ono.place.find` `find place nginx` — runs `ono.place.find`, which declares privilege `conditional`
// - `ono.place.find` `find place --type service --where state == "active"` — runs `ono.place.find`, which declares privilege `conditional`
// - `ono.place.find` `find place --where local.port == 8080 | take 1` — runs `ono.place.find`, which declares privilege `conditional`
// - `ono.place.find` `find place --role workload` — runs `ono.place.find`, which declares privilege `conditional`
// - `ono.place.near` `near` — runs `ono.place.near`, which declares privilege `conditional`
// - `ono.place.near` `near --limit 5` — runs `ono.place.near`, which declares privilege `conditional`
// - `ono.place.near` `near --type process | take 3` — runs `ono.place.near`, which declares privilege `conditional`
// - `ono.place.enter` `enter compute` — runs `ono.place.enter`, which declares privilege `conditional`
// - `ono.place.enter` `enter processes` — runs `ono.place.enter`, which declares privilege `conditional`
// - `ono.place.enter` `enter network` — runs `ono.place.enter`, which declares privilege `conditional`
// - `ono.place.follow` `follow parent` — runs `ono.place.follow`, which declares privilege `conditional`
// - `ono.place.follow` `follow socket :443` — runs `ono.place.follow`, which declares privilege `conditional`
// - `ono.place.follow` `follow service` — runs `ono.place.follow`, which declares privilege `conditional`
// - `ono.place.map` `map` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.map` `map --json` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.map` `map --zoom 1` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.map` `map --all --type process` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.map` `map --cluster user` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.map` `map --live --json` — runs `ono.place.map`, which declares privilege `conditional`
// - `ono.place.back` `back` — exempt: returns to the previous place, and a fresh session has not moved (spatial.history_empty).
// - `ono.place.back` `follow socket :443; back` — runs `ono.place.follow`, which declares privilege `conditional`
// - `ono.place.up` `up` — exempt: moves to the parent place, and a fresh one-shot session starts at the top of the host's canonical hierarchy (spatial.no_parent).
// - `ono.place.up` `home; enter compute; enter processes; up` — runs `ono.place.enter`, which declares privilege `conditional`
// - `ono.place.jump` `jump storage:/data` — runs `ono.place.jump`, which declares privilege `conditional`
// - `ono.place.jump` `jump process/1842` — runs `ono.place.jump`, which declares privilege `conditional`
// - `ono.place.jump` `jump @edge-proxy` — runs `ono.place.jump`, which declares privilege `conditional`
// - `ono.place.unpin` `unpin` — exempt: removes the pin of the current place, and a fresh session has pinned nothing.
// - `ono.place.unpin` `unpin edge-proxy` — exempt: removes the pin `edge-proxy`, and a fresh session has pinned nothing.
// - `ono.filesystem.get` `get filesystem` — runs `ono.filesystem.get`, which declares privilege `conditional`
// - `ono.filesystem.get` `get filesystem | where available < 1GiB` — runs `ono.filesystem.get`, which declares privilege `conditional`
// - `ono.filesystem.mount` `mount filesystem /dev/sdb1 /mnt/data --read-only` — runs `ono.filesystem.mount`, whose verb `mount` changes the system (verbs.yaml)
// - `ono.filesystem.unmount` `unmount filesystem /mnt/data` — runs `ono.filesystem.unmount`, whose verb `unmount` changes the system (verbs.yaml)
// - `ono.mount.set` `set mount /mnt/data --read-only false` — runs `ono.mount.set`, whose verb `set` changes the system (verbs.yaml)
// - `ono.mount.add` `add mount /dev/sdb1 /mnt/data --type ext4` — runs `ono.mount.add`, whose verb `add` changes the system (verbs.yaml)
// - `ono.mount.remove` `remove mount /mnt/data` — runs `ono.mount.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.mount.start` `start mount /mnt/data` — runs `ono.mount.start`, whose verb `start` changes the system (verbs.yaml)
// - `ono.mount.stop` `stop mount /mnt/data` — runs `ono.mount.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.mount.watch` `watch mount` — runs `ono.mount.watch`, whose verb `watch` follows a live source that does not end (verbs.yaml)
// - `ono.mount.trace` `trace mount /mnt/data` — runs `ono.mount.trace`, which declares privilege `conditional`
// - `ono.namespace.get` `get namespace | where type == "net"` — runs `ono.namespace.get`, which declares privilege `conditional`
// - `ono.temporal.at` `at -10m` — exempt: asks for recorded history, and a fresh shell has recorded nothing: recording is off until `start recorder` (v0.5 §10.2), which mutates.
// - `ono.temporal.at` `at 12:17` — exempt: asks for recorded history, and a fresh shell has recorded nothing: recording is off until `start recorder` (v0.5 §10.2), which mutates.
// - `ono.temporal.at` `at 2026-08-31T12:17:00+02:00` — exempt: asks for recorded history, and a fresh shell has recorded nothing: recording is off until `start recorder` (v0.5 §10.2), which mutates.
// - `ono.temporal.at` `at event @e42` — refers to `@e42`, a result or event of a session the scratch shell does not have
// - `ono.temporal.present` `present git status` — exempt: runs `git status`, an external program whose effects and output no contract states, in a scratch directory that is not a repository.
// - `ono.temporal.present` `present printf ok` — exempt: runs `printf`, an external program that writes to the terminal before the action result, so its output is not one inspectable document.
// - `ono.temporal.changes` `changes --since 12:00 --until 12:30` — exempt: names a time of day, so whether it can run depends on the wall clock: before 12:30 local time the interval lies in the future and is refused as `temporal.invalid_time` (E1301), after it the interval is in the past. A test whose verdict depends on when it runs is not one (AGENTS.md §11).
// - `ono.temporal.why` `why service nginx` — exempt: names the service `nginx`, and a fresh environment runs none; `why` resolves its target and refuses one that does not exist (ADR-1066). `why process 1` is the example that runs.
// - `ono.temporal.why` `why event @e42` — refers to `@e42`, a result or event of a session the scratch shell does not have
// - `ono.event.inspect` `inspect event @e42` — refers to `@e42`, a result or event of a session the scratch shell does not have
// - `ono.recorder.start` `start recorder` — runs `ono.recorder.start`, whose verb `start` changes the system (verbs.yaml)
// - `ono.recorder.stop` `stop recorder` — runs `ono.recorder.stop`, whose verb `stop` changes the system (verbs.yaml)
// - `ono.temporal-history.remove` `remove temporal-history --confirm` — runs `ono.temporal-history.remove`, whose verb `remove` changes the system (verbs.yaml)
// - `ono.temporal-history.remove` `remove temporal-history --dry-run` — runs `ono.temporal-history.remove`, whose verb `remove` changes the system (verbs.yaml)
