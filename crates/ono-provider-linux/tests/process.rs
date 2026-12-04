//! What `get process` and `kill process` answer (spec §23.1, §28.1, ADR-0015 T13).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "helpers shared between the cases below sit outside a `#[test]` function, where a \
              failed precondition should still abort loudly"
)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    FIXTURE_BOOT_ID, FIXTURE_UPTIME_SECONDS, FakeAccounts, ProcFixture, RecordingSignals,
    StatFields, TestClock, USER_HZ, drain, expected_start, find, is_root, records,
};
use ono_core::ErrorCode;
use ono_provider_api::{Action, ObjectId, Provider, Query, Selector};
use ono_provider_linux::{ProcessProvider, schemas};
use ono_spatial_core::{BootEvidence, BootIdentity, ProcessIdentity, SpatialId};
use ono_testkit::SkipReason;
use ono_value::{ByteSize, FieldAccess, Value};

fn accounts() -> Arc<FakeAccounts> {
    Arc::new(
        FakeAccounts::new()
            .with_user(1000, 100, "ada")
            .with_group(100, "users", &["ada"]),
    )
}

fn provider(fixture: &ProcFixture) -> ProcessProvider {
    ProcessProvider::rooted(fixture.root()).with_accounts(accounts())
}

#[tokio::test]
async fn should_report_every_declared_field_when_the_process_is_fully_readable() {
    let fixture = ProcFixture::new();
    fixture
        .process(4419)
        .stat(
            "nginx",
            StatFields {
                state: 'R',
                ppid: 812,
                utime: 30,
                stime: 12,
                threads: 4,
                starttime: 12_345 * USER_HZ,
                vsize: 1_048_576,
                rss_pages: 100,
            },
        )
        .status(1000, 100)
        .cmdline(&["/usr/sbin/nginx", "-g", "daemon off;"])
        .exe("/usr/sbin/nginx")
        .cwd("/var/www")
        .cgroup("0::/system.slice/nginx.service\n");

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("the fixture proc tree can be enumerated"),
    )
    .await;
    let records = records(&collected);
    let process = records.first().expect("the fixture holds one process");

    assert_eq!(process.get("pid"), Some(&Value::Int(4419)));
    assert_eq!(process.get("ppid"), Some(&Value::Int(812)));
    assert_eq!(process.get("name"), Some(&Value::string("nginx")));
    assert_eq!(
        process.get("command"),
        Some(&Value::list([
            Value::string("/usr/sbin/nginx"),
            Value::string("-g"),
            Value::string("daemon off;"),
        ]))
    );
    assert_eq!(
        process.get("executable"),
        Some(&Value::Path(Arc::from(std::path::Path::new(
            "/usr/sbin/nginx"
        ))))
    );
    assert_eq!(
        process.get("cwd"),
        Some(&Value::Path(Arc::from(std::path::Path::new("/var/www"))))
    );
    assert_eq!(process.get("state"), Some(&Value::string("running")));
    assert_eq!(process.get("threads"), Some(&Value::Int(4)));
    assert_eq!(
        process.get("virtual_mem"),
        Some(&Value::ByteSize(ByteSize::from_bytes(1_048_576)))
    );
    assert_eq!(
        process.get("service"),
        Some(&Value::string("nginx.service")),
        "the cgroup names the unit, so the process reports which service claims it"
    );
    assert_eq!(
        process.get("started"),
        Some(&Value::Timestamp(expected_start(12_345 * USER_HZ)))
    );
    assert!(
        matches!(process.get("memory"), Some(Value::ByteSize(size)) if size.bytes() > 0),
        "the resident set is the page count times the page size, not the page count"
    );
    let cpu = process
        .get("cpu")
        .and_then(|value| value.as_float().ok())
        .expect("the share of a CPU over the process's life");
    assert!(
        (cpu - 0.084).abs() < 1e-9,
        "one procfs read cannot answer a rate over the last interval, but it answers one over \
         the process's whole life: 42 ticks in the 500 seconds since it started, which is \
         0.084% of one CPU (ADR-0232). Got {cpu}"
    );
    assert_eq!(
        process.access("container"),
        FieldAccess::Unknown,
        "no container provider claims this process, and unknown is null rather than a guess"
    );

    let user = process
        .get("user")
        .and_then(|value| value.as_record().ok())
        .expect("the user reference is a record");
    assert_eq!(user.get("uid"), Some(&Value::Int(1000)));
    assert_eq!(user.get("name"), Some(&Value::string("ada")));
    let group = process
        .get("group")
        .and_then(|value| value.as_record().ok())
        .expect("the group reference is a record");
    assert_eq!(group.get("gid"), Some(&Value::Int(100)));
    assert_eq!(group.get("name"), Some(&Value::string("users")));

    let source = process
        .provenance()
        .source()
        .expect("every record says what it was read from");
    assert!(
        source.contains("/4419/stat") && source.contains("/4419/status"),
        "provenance names the exact files, not just `procfs`: {source}"
    );
    assert_eq!(process.provenance().provider(), "linux.procfs");
}

#[tokio::test]
async fn should_report_the_rate_since_the_previous_observation_once_there_is_one() {
    let fixture = ProcFixture::new();
    let clock = TestClock::new();
    let provider = ProcessProvider::rooted(fixture.root())
        .with_accounts(accounts())
        .with_clock(Arc::clone(&clock) as Arc<dyn ono_provider_linux::Clock>);

    fixture.process(7).stat(
        "busy",
        StatFields {
            utime: 0,
            stime: 0,
            ..StatFields::default()
        },
    );
    let first = drain(
        provider
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    assert_eq!(
        records(&first)[0].get("cpu"),
        Some(&Value::Float(0.0)),
        "the first observation has no earlier one to divide by, so it answers over the process's \
         lifetime instead — during which this process used no CPU at all (ADR-0232)"
    );

    // Half a second of wall clock, during which the process used a quarter of a second of CPU.
    clock.advance(Duration::from_millis(500));
    fixture.process(7).stat(
        "busy",
        StatFields {
            utime: 15,
            stime: 10,
            ..StatFields::default()
        },
    );
    let second = drain(
        provider
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    let cpu = records(&second)[0]
        .get("cpu")
        .and_then(|value| value.as_float().ok())
        .expect("the second observation is a rate");
    assert!(
        (cpu - 50.0).abs() < 1e-9,
        "25 ticks of 100 per second over half a second is half a CPU: got {cpu}"
    );
}

#[tokio::test]
async fn should_keep_the_identity_stable_across_two_observations() {
    let fixture = ProcFixture::new();
    fixture.process(99).stat("stable", StatFields::default());
    let provider = provider(&fixture);

    let first = drain(provider.snapshot(&Query::target("process")).expect("first")).await;
    let second = drain(
        provider
            .snapshot(&Query::target("process"))
            .expect("second"),
    )
    .await;

    let left = ObjectId::of(&records(&first)[0]).expect("a process has an identity");
    let right = ObjectId::of(&records(&second)[0]).expect("a process has an identity");
    assert_eq!(
        left, right,
        "the identity is (pid, started) and neither moved between the two reads"
    );
}

#[tokio::test]
async fn should_skip_a_process_that_exits_between_enumeration_and_detail_read() {
    let fixture = ProcFixture::new();
    fixture.process(11).stat("survivor", StatFields::default());
    // A directory with no `stat` is exactly what the kernel leaves behind for the instant
    // between a listing and a read of a process that has just exited.
    fixture.process(12);

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;

    assert_eq!(
        records(&collected).len(),
        1,
        "the process that vanished is skipped, not reported half-read"
    );
    assert_eq!(
        collected.errors(),
        &[],
        "a process that no longer exists is not part of the answer and is not a failure to \
         report; `get process` on a busy machine would otherwise be unusable for the noise \
         (ADR-0029). Got {:?}",
        collected.errors()
    );
}

#[tokio::test]
async fn should_report_a_named_process_that_does_not_exist_rather_than_answering_with_nothing() {
    let fixture = ProcFixture::new();
    fixture.process(11).stat("survivor", StatFields::default());

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process").with(Selector::field("pid", Value::Int(12))))
            .expect("a snapshot"),
    )
    .await;

    assert!(
        records(&collected).is_empty(),
        "there is no process 12 to report"
    );
    let failure = collected.errors().first().expect(
        "a process the user named by pid is a target, and a target that is not there is an \
         answer the user needs",
    );
    assert!(
        failure.message().contains("/12/stat"),
        "the failure names which process was asked for: {}",
        failure.message()
    );
    assert_eq!(failure.code(), ErrorCode::IoNotFound);
}

#[tokio::test]
async fn should_report_a_process_it_is_not_allowed_to_read_while_enumerating() {
    let fixture = ProcFixture::new();
    fixture.process(11).stat("survivor", StatFields::default());
    // A directory where `stat` belongs fails with EISDIR for every user, root included, so this
    // says the same thing whoever runs the suite. It is not the vanishing case: the process is
    // there and could not be read, which the user must be told about.
    fixture.process(12);
    std::fs::create_dir_all(fixture.proc().join("12/stat")).expect("the blocked stat");

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;

    assert_eq!(records(&collected).len(), 1, "the readable process arrives");
    let failure = collected
        .errors()
        .first()
        .expect("a process that exists and cannot be read is reported (spec §16.5)");
    assert!(
        failure.message().contains("/12/stat"),
        "the failure names the process: {}",
        failure.message()
    );
    assert_ne!(
        failure.code(),
        ErrorCode::IoNotFound,
        "the process is there; only reading it failed"
    );
}

#[tokio::test]
async fn should_report_an_unreadable_command_line_as_an_error_rather_than_as_null() {
    let fixture = ProcFixture::new();
    fixture.process(21).stat("hidden", StatFields::default());
    // A directory where a file belongs makes every reader fail with EISDIR, including root — so
    // the assertion means the same thing whoever runs the suite.
    std::fs::create_dir_all(fixture.proc().join("21/cmdline")).expect("the blocked cmdline");

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    let process = &records(&collected)[0];

    assert!(
        process.access("command").is_failed(),
        "a field this reader may not see is an error value, never null and never an empty list"
    );
    assert!(
        !process.access("command").is_unknown(),
        "an unreadable command line must stay distinguishable from an unknown one"
    );
}

#[tokio::test]
async fn should_report_permission_denied_in_the_field_when_a_file_is_closed_to_this_user() {
    // Running as root defeats the mode bits this fixture relies on, and a root CI run would
    // otherwise silently assert nothing.
    if is_root() {
        ono_testkit::skipped(
            SkipReason::MissingPrivilege,
            "running as root defeats the mode bits this fixture relies on",
        );
        return;
    }
    let fixture = ProcFixture::new();
    fixture
        .process(22)
        .stat("private", StatFields::default())
        .unreadable("cmdline");

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    let process = &records(&collected)[0];
    let FieldAccess::Failed(error) = process.access("command") else {
        panic!("a command line closed to this user is a failed access");
    };
    assert_eq!(error.code(), ErrorCode::IoPermissionDenied);
}

#[tokio::test]
async fn should_report_null_command_for_a_process_the_kernel_gives_no_argument_vector() {
    let fixture = ProcFixture::new();
    fixture
        .process(2)
        .stat("kthreadd", StatFields::default())
        .cmdline(&[]);

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    assert_eq!(
        records(&collected)[0].access("command"),
        FieldAccess::Unknown,
        "a kernel thread has no argument vector; that is an absence the kernel states"
    );
}

#[tokio::test]
async fn should_read_only_the_named_process_when_a_pid_selector_pins_the_query() {
    let fixture = ProcFixture::new();
    fixture.process(5).stat("five", StatFields::default());
    fixture.process(6).stat("six", StatFields::default());

    let query = Query::target("process").with(Selector::field("pid", Value::Int(6)));
    let collected = drain(provider(&fixture).snapshot(&query).expect("a snapshot")).await;
    let records = records(&collected);

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get("name"), Some(&Value::string("six")));
}

#[tokio::test]
async fn should_refuse_to_signal_when_the_start_time_changed() {
    let fixture = ProcFixture::new();
    let signals = RecordingSignals::new();
    let provider = ProcessProvider::rooted(fixture.root())
        .with_accounts(accounts())
        .with_signals(Arc::clone(&signals) as Arc<dyn ono_provider_linux::Signals>);

    fixture.process(4242).stat(
        "chosen",
        StatFields {
            starttime: 1_000 * USER_HZ,
            ..StatFields::default()
        },
    );
    let selected = ObjectId::new(
        schemas::process_id(),
        [
            Value::Int(4242),
            Value::Timestamp(expected_start(1_000 * USER_HZ)),
        ],
    );

    // The pid is recycled: same number, different process, different start time.
    fixture.process(4242).stat(
        "impostor",
        StatFields {
            starttime: 9_000 * USER_HZ,
            ..StatFields::default()
        },
    );

    let outcome = provider
        .act(&Action::new("process", "kill", selected))
        .await
        .expect("a refusal is an outcome, not a provider failure");

    assert!(!outcome.is_success());
    assert_eq!(
        outcome.error().map(ono_value::ErrorValue::code),
        Some(ErrorCode::IoNotFound)
    );
    assert!(
        signals.sent().is_empty(),
        "nothing may be signalled once the identity has moved"
    );
}

#[tokio::test]
async fn should_list_select_and_signal_a_process_whose_name_is_not_utf8() {
    // #330: any process may name itself with bytes that are not UTF-8, and the kernel writes the
    // name into `stat` and `status` as it is. The process is still listed, still selected by its
    // pid and still signalled once its identity — pid and start time, never the name — is
    // confirmed. The name is shown with the bytes it could not decode replaced.
    let fixture = ProcFixture::new();
    let signals = RecordingSignals::new();
    let provider = ProcessProvider::rooted(fixture.root())
        .with_accounts(accounts())
        .with_signals(Arc::clone(&signals) as Arc<dyn ono_provider_linux::Signals>);
    fixture
        .process(4343)
        .stat(
            "placeholder",
            StatFields {
                starttime: 1_000 * USER_HZ,
                ..StatFields::default()
            },
        )
        .status(1000, 100)
        .raw_name(b"\xffhidden\xfe");
    fixture
        .process(4344)
        .stat("neighbour", StatFields::default());

    let collected = drain(
        provider
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;
    let listed = records(&collected);
    let named = listed
        .iter()
        .find(|record| record.get("pid") == Some(&Value::Int(4343)))
        .unwrap_or_else(|| panic!("the process with a non-UTF-8 name is listed: {listed:?}"));
    assert_eq!(
        named.get("name"),
        Some(&Value::string("\u{fffd}hidden\u{fffd}")),
        "the name is shown with what could not be decoded replaced"
    );
    assert!(
        named
            .get("user")
            .is_some_and(|user| !matches!(user, Value::Error(_))),
        "the owner is still read from `status`: {:?}",
        named.get("user")
    );

    let selected = drain(
        provider
            .snapshot(&Query::target("process").with(Selector::field("pid", Value::Int(4343))))
            .expect("a snapshot"),
    )
    .await;
    assert_eq!(records(&selected).len(), 1, "selected by its pid");

    let identity = ObjectId::new(
        schemas::process_id(),
        [
            Value::Int(4343),
            Value::Timestamp(expected_start(1_000 * USER_HZ)),
        ],
    );
    let outcome = provider
        .act(&Action::new("process", "kill", identity))
        .await
        .expect("an outcome");
    assert!(
        outcome.is_success(),
        "the process is signalled: {outcome:?}"
    );
    assert_eq!(signals.sent(), [(4343, 9)]);
}

#[tokio::test]
async fn should_deliver_the_signal_when_the_identity_still_matches() {
    let fixture = ProcFixture::new();
    let signals = RecordingSignals::new();
    let provider = ProcessProvider::rooted(fixture.root())
        .with_accounts(accounts())
        .with_signals(Arc::clone(&signals) as Arc<dyn ono_provider_linux::Signals>);

    fixture.process(4242).stat(
        "chosen",
        StatFields {
            starttime: 1_000 * USER_HZ,
            ..StatFields::default()
        },
    );
    let selected = ObjectId::new(
        schemas::process_id(),
        [
            Value::Int(4242),
            Value::Timestamp(expected_start(1_000 * USER_HZ)),
        ],
    );

    let outcome = provider
        .act(&Action::new("process", "kill", selected.clone()))
        .await
        .expect("an outcome");
    assert!(outcome.is_success());
    assert!(outcome.changed());
    assert_eq!(
        signals.sent(),
        [(4242, 9)],
        "`kill` defaults to SIGKILL, which is what distinguishes it from `stop`"
    );

    let outcome = provider
        .act(&Action::new("process", "stop", selected.clone()))
        .await
        .expect("an outcome");
    assert!(outcome.is_success());
    assert_eq!(signals.sent()[1], (4242, 15), "`stop` asks with SIGTERM");

    let named = Action::new("process", "kill", selected).with("signal", Value::string("SIGHUP"));
    provider.act(&named).await.expect("an outcome");
    assert_eq!(signals.sent()[2], (4242, 1));
}

#[tokio::test]
async fn should_report_what_it_would_do_without_signalling_when_asked_for_a_dry_run() {
    let fixture = ProcFixture::new();
    let signals = RecordingSignals::new();
    let provider = ProcessProvider::rooted(fixture.root())
        .with_signals(Arc::clone(&signals) as Arc<dyn ono_provider_linux::Signals>);
    fixture.process(31).stat("target", StatFields::default());

    let selected = ObjectId::new(
        schemas::process_id(),
        [
            Value::Int(31),
            Value::Timestamp(expected_start(StatFields::default().starttime)),
        ],
    );
    let outcome = provider
        .act(&Action::new("process", "kill", selected).as_dry_run())
        .await
        .expect("an outcome");

    assert!(!outcome.changed());
    assert!(signals.sent().is_empty());
}

#[tokio::test]
async fn should_report_the_refusal_when_the_kernel_denies_the_signal() {
    let fixture = ProcFixture::new();
    let signals = RecordingSignals::refusing(ono_value::ErrorValue::new(
        ErrorCode::IoPermissionDenied,
        "not yours",
    ));
    let provider = ProcessProvider::rooted(fixture.root())
        .with_signals(Arc::clone(&signals) as Arc<dyn ono_provider_linux::Signals>);
    fixture
        .process(41)
        .stat("root-owned", StatFields::default());

    let selected = ObjectId::new(schemas::process_id(), [Value::Int(41), Value::Null]);
    let outcome = provider
        .act(&Action::new("process", "kill", selected))
        .await
        .expect("a refused signal is an outcome, not a provider failure");

    assert!(!outcome.is_success());
    assert_eq!(
        outcome.error().map(ono_value::ErrorValue::code),
        Some(ErrorCode::IoPermissionDenied)
    );
}

#[tokio::test]
async fn should_refuse_an_operation_it_does_not_implement() {
    let fixture = ProcFixture::new();
    let error = provider(&fixture)
        .act(&Action::new(
            "process",
            "renice",
            ObjectId::new(schemas::process_id(), [Value::Int(1), Value::Null]),
        ))
        .await
        .expect_err("an unimplemented operation is a provider error, not an outcome");
    assert_eq!(error.code(), ErrorCode::ProviderUnsupported);
}

#[tokio::test]
async fn should_report_the_provider_as_unavailable_when_there_is_no_proc_filesystem() {
    let empty = tempfile::tempdir().expect("a temporary directory");
    let provider = ProcessProvider::rooted(empty.path());
    assert!(!provider.availability().is_available());
    assert!(
        provider
            .availability()
            .reason()
            .is_some_and(|reason| reason.contains("proc")),
        "an unavailable provider says why, so it cannot be mistaken for an empty result"
    );
}

#[tokio::test]
async fn should_find_the_running_process_on_the_real_proc_filesystem() {
    let provider = ProcessProvider::new();
    let collected = drain(
        provider
            .snapshot(&Query::target("process"))
            .expect("this machine has a procfs"),
    )
    .await;
    let records = records(&collected);

    assert!(
        find(&records, "pid", "1").is_some(),
        "pid 1 exists on every running Linux system"
    );
    let me = find(&records, "pid", &std::process::id().to_string())
        .expect("the test process appears in its own process list");
    assert!(
        matches!(me.get("name"), Some(Value::String(name)) if !name.is_empty()),
        "a process always has a name"
    );
    assert!(
        matches!(me.access("executable"), FieldAccess::Known(Value::Path(_))),
        "a process can always read its own executable link"
    );
    assert!(
        me.get("started").is_some_and(|value| !value.is_null()),
        "the start time is half the identity and must be answerable for one's own process"
    );
}

#[tokio::test]
async fn should_report_the_files_it_read_in_every_record_from_the_real_proc_filesystem() {
    let collected = drain(
        ProcessProvider::new()
            .snapshot(&Query::target("process").limit(5))
            .expect("a snapshot"),
    )
    .await;
    for record in records(&collected) {
        let source = record
            .provenance()
            .source()
            .expect("provenance names a source");
        assert!(
            source.contains("/proc/"),
            "every record says which kernel files answered it: {source}"
        );
    }
}

#[test]
fn should_declare_the_capability_ids_the_registry_defines() {
    let ids: Vec<String> = ProcessProvider::new()
        .capabilities()
        .iter()
        .map(|capability| capability.id().to_owned())
        .collect();
    assert!(ids.contains(&"process.list".to_owned()));
    assert!(ids.contains(&"process.inspect".to_owned()));
    assert!(ids.contains(&"process.signal".to_owned()));
}

#[tokio::test]
async fn should_filter_by_any_field_the_schema_declares_rather_than_ignoring_the_selector() {
    // Spec §27.1: a provider pushes a selector down or filters by it — it never ignores one.
    // An ignored selector widens silently, which inside a context frame (spec §14.3) would mean
    // `get process` answering with the whole machine while the prompt says `service/nginx`.
    let fixture = ProcFixture::new();
    fixture
        .process(21)
        .stat("in-service", StatFields::default())
        .cgroup("0::/system.slice/nginx.service");
    fixture
        .process(22)
        .stat("outside", StatFields::default())
        .cgroup("0::/user.slice/user-1000.slice/session-2.scope");

    let query = Query::target("process").with(Selector::field(
        "service",
        Value::String("nginx.service".into()),
    ));
    let collected = drain(provider(&fixture).snapshot(&query).expect("a snapshot")).await;

    let names: Vec<String> = records(&collected)
        .iter()
        .map(|record| {
            record
                .get("name")
                .and_then(|value| value.as_str().ok())
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["in-service"],
        "only the process in the service answers; the other was filtered, not the selector \
         ignored"
    );
}

#[tokio::test]
async fn should_filter_by_the_service_option_rather_than_ignoring_it() {
    // ADR-0076 §4: an option a frame can spell must be honoured, because an option a provider
    // ignores is a frame that widens silently. `ono.process.watch` declares `--service`, so
    // inside `enter service nginx.service` a watch is narrowed by it.
    let fixture = ProcFixture::new();
    fixture
        .process(21)
        .stat("in-service", StatFields::default())
        .cgroup("0::/system.slice/nginx.service");
    fixture
        .process(22)
        .stat("outside", StatFields::default())
        .cgroup("0::/user.slice/user-1000.slice/session-2.scope");

    let query = Query::target("process").option("service", Value::string("nginx.service"));
    let collected = drain(provider(&fixture).snapshot(&query).expect("a snapshot")).await;

    let names: Vec<String> = records(&collected)
        .iter()
        .map(|record| {
            record
                .get("name")
                .and_then(|value| value.as_str().ok())
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["in-service"],
        "only the process the service claims answers; the option filtered, it was not ignored"
    );
}

#[tokio::test]
async fn should_match_no_process_whose_service_is_unknown_when_the_service_option_is_given() {
    // ADR-0014: unknown is not equal to anything. A process no unit claims is not "not in
    // nginx.service"; it is a process whose service could not be determined.
    let fixture = ProcFixture::new();
    fixture.process(23).stat("orphan", StatFields::default());

    let query = Query::target("process").option("service", Value::string("nginx.service"));
    let collected = drain(provider(&fixture).snapshot(&query).expect("a snapshot")).await;

    assert!(
        records(&collected).is_empty(),
        "a process with no service matches no service"
    );
}

#[tokio::test]
async fn should_report_the_pid_namespace_the_pid_was_read_in() {
    // v0.4 §10.2: a local process identity is boot identity, pid, start time *and* pid namespace
    // identity. Without the last one a container's pid 1 and the host's pid 1 are the same
    // four-part identity, and entering one would arrive at the other (ADR-0134).
    let fixture = ProcFixture::new();
    fixture
        .process(1)
        .stat("systemd", StatFields::default())
        .status(0, 0)
        .namespace("pid", 4_026_531_836);

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("the fixture proc tree can be enumerated"),
    )
    .await;
    let records = records(&collected);
    let process = records.first().expect("the fixture holds one process");

    assert_eq!(
        process.get("pid_namespace"),
        Some(&Value::Int(4_026_531_836)),
        "the namespace inode is what distinguishes two processes that share a pid number"
    );
    let source = process
        .provenance()
        .source()
        .expect("every record says what it was read from");
    assert!(
        source.contains("/1/ns/pid"),
        "provenance names the link the namespace was read from: {source}"
    );
}

#[tokio::test]
async fn should_report_a_null_pid_namespace_when_the_kernel_shows_no_namespace_link() {
    // §2.17 and spec §35.3: unknown is null, never the root namespace. Guessing `4026531836`
    // here would make every unreadable process look like a host process.
    let fixture = ProcFixture::new();
    fixture
        .process(4419)
        .stat("nginx", StatFields::default())
        .status(1000, 100);

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("the fixture proc tree can be enumerated"),
    )
    .await;
    let records = records(&collected);
    let process = records.first().expect("the fixture holds one process");

    assert_eq!(
        process.access("pid_namespace"),
        FieldAccess::Unknown,
        "a namespace nobody could read is unknown, not the root namespace"
    );
}

#[tokio::test]
async fn should_carry_the_pid_namespace_into_the_detail_record_as_well() {
    // The two records name one object (§42.1), so they must agree on every part of its
    // identity — otherwise `get process` and `inspect process` would be two different places.
    let fixture = ProcFixture::new();
    fixture
        .process(4419)
        .stat("nginx", StatFields::default())
        .status(1000, 100)
        .namespace("pid", 4_026_533_331);

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process").option("detail", Value::Bool(true)))
            .expect("the fixture proc tree can be enumerated"),
    )
    .await;
    let records = records(&collected);
    let detail = records.first().expect("the fixture holds one process");

    assert_eq!(detail.schema().id().to_string(), "ono.process-detail/1");
    assert_eq!(
        detail.get("pid_namespace"),
        Some(&Value::Int(4_026_533_331))
    );
}

// --- what `cpu` is measured over (ADR-0232) ---------------------------------------------------

/// The `cpu` and `cpu_window` of the one process a snapshot answered.
fn share(collected: &ono_pipeline::Collected) -> (f64, ono_value::Duration) {
    let record = records(collected)
        .first()
        .cloned()
        .expect("the fixture holds one process");
    let cpu = record
        .get("cpu")
        .and_then(|value| value.as_float().ok())
        .expect("the share of a CPU");
    let window = match record.get("cpu_window") {
        Some(Value::Duration(window)) => *window,
        other => panic!("`cpu_window` says what `cpu` was measured over, got {other:?}"),
    };
    (cpu, window)
}

#[tokio::test]
async fn should_report_the_share_over_the_process_lifetime_when_nothing_earlier_was_observed() {
    // A single procfs read cannot answer a rate over the last interval, but it can answer one:
    // the kernel states how much CPU the process has used and when it started, and the quotient
    // of the two is a share of one logical CPU over a window the record names. Silence would be
    // the wrong answer — spec §28.1's own example is `get process | where cpu > 20`, a question
    // one invocation must be able to ask.
    let fixture = ProcFixture::new();
    fixture.process(4419).stat(
        "nginx",
        StatFields {
            utime: 30,
            stime: 12,
            starttime: 12_345 * USER_HZ,
            ..StatFields::default()
        },
    );

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;

    let (cpu, window) = share(&collected);
    let lifetime = FIXTURE_UPTIME_SECONDS - 12_345;
    assert_eq!(
        window,
        ono_value::Duration::from_nanoseconds(i128::from(lifetime) * 1_000_000_000),
        "the window is the process's lifetime: uptime minus its start"
    );
    assert!(
        (cpu - 0.084).abs() < 1e-9,
        "42 ticks of 100 per second over {lifetime} seconds is 0.084% of one CPU: got {cpu}"
    );
}

#[tokio::test]
async fn should_measure_the_share_over_the_interval_the_caller_asked_to_sample() {
    // `--sample` buys the rate the lifetime average cannot give: what the process is doing now,
    // over a window the caller chose and paid for.
    let fixture = ProcFixture::new();
    fixture.process(7).stat(
        "busy",
        StatFields {
            utime: 30,
            stime: 12,
            starttime: 100 * USER_HZ,
            ..StatFields::default()
        },
    );

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process").option(
                "sample",
                Value::Duration(ono_value::Duration::from_nanoseconds(50_000_000)),
            ))
            .expect("a snapshot"),
    )
    .await;

    let (cpu, window) = share(&collected);
    assert!(
        window.as_seconds_f64() >= 0.05 && window.as_seconds_f64() < 5.0,
        "the window is the interval that was sampled, not the process's lifetime: got {window}"
    );
    assert!(
        (cpu - 0.0).abs() < 1e-9,
        "the fixture's counters did not move during the interval, so the share over it is zero \
         — not the 0.033% its lifetime average would have shown: got {cpu}"
    );
}

// --- boot identity (spec §10.2, v0.5 §5.2, §25.5) -------------------------------------------

/// The pid namespace a process fixture is read in. Constant here, so the only thing that changes
/// between the two identities below is the boot.
const FIXTURE_PID_NAMESPACE: Option<u64> = Some(4_026_531_836);

fn process_identity(provider: &ProcessProvider, host: &str, pid: i64, start: u64) -> SpatialId {
    let boot = BootIdentity::of(host, provider.boot_id(), provider.boot_time_seconds());
    ProcessIdentity::new(boot, pid, start, FIXTURE_PID_NAMESPACE).spatial_id()
}

#[tokio::test]
async fn should_read_the_kernels_boot_id_when_the_proc_tree_publishes_one() {
    // v0.5 §25.5: `boot_id` or equivalent MUST separate clock domains. The kernel publishes one
    // and, until now, nothing in the process provider read it.
    let fixture = ProcFixture::new();
    let provider = provider(&fixture);
    assert_eq!(provider.boot_id(), Some(FIXTURE_BOOT_ID));
}

#[tokio::test]
async fn should_fall_back_to_the_boot_second_visibly_when_no_boot_id_is_published() {
    // A container's `/proc` may not carry the file. Falling back is allowed; falling back
    // silently is not, so the identity says which fact it was built from (§2.17).
    let fixture = ProcFixture::without_boot_id();
    let provider = provider(&fixture);
    assert_eq!(provider.boot_id(), None);

    let boot = BootIdentity::of("testbox", provider.boot_id(), provider.boot_time_seconds());
    assert_eq!(boot.evidence(), BootEvidence::BootTime);
    assert!(
        boot.is_known(),
        "a boot second still says which boot this is"
    );
    assert!(
        boot.as_str().contains("btime:"),
        "the fallback must be visible in the identity itself, got `{boot}`"
    );
}

#[tokio::test]
async fn should_say_the_boot_is_unknown_when_neither_boot_fact_can_be_read() {
    let boot = BootIdentity::of("testbox", None, None);
    assert_eq!(boot.evidence(), BootEvidence::Unknown);
    assert!(!boot.is_known());
}

#[tokio::test]
async fn should_prefer_the_kernel_boot_id_over_the_boot_second_when_both_are_readable() {
    let fixture = ProcFixture::new();
    let provider = provider(&fixture);
    let boot = BootIdentity::of("testbox", provider.boot_id(), provider.boot_time_seconds());
    assert_eq!(boot.evidence(), BootEvidence::KernelBootId);
    assert_eq!(boot.as_str(), format!("testbox/{FIXTURE_BOOT_ID}"));
}

#[tokio::test]
async fn should_give_two_processes_with_one_pid_two_identities_across_a_reboot() {
    // v0.5 §5.2: "Historical references MUST NOT accidentally resolve a dead process to a later
    // process reusing the same PID." After a reboot the pid *and* the start time repeat, because
    // the start time is measured from the boot the process belongs to; only the boot tells them
    // apart.
    let before = ProcFixture::new();
    before
        .process(1842)
        .stat("nginx", StatFields::default())
        .status(1000, 100);
    let after = ProcFixture::booted_as(Some("9f3c7e10-0c4a-4d1e-9b77-2a5f6c8d0e11"));
    after
        .process(1842)
        .stat("nginx", StatFields::default())
        .status(1000, 100);

    let start = StatFields::default().starttime;
    let earlier = process_identity(&provider(&before), "testbox", 1842, start);
    let later = process_identity(&provider(&after), "testbox", 1842, start);

    assert_ne!(
        earlier, later,
        "the same pid on either side of a reboot is two processes, not one"
    );
}

#[tokio::test]
async fn should_give_one_process_one_identity_across_two_observations_of_one_boot() {
    let fixture = ProcFixture::new();
    fixture
        .process(1842)
        .stat("nginx", StatFields::default())
        .status(1000, 100);
    let start = StatFields::default().starttime;

    let first = process_identity(&provider(&fixture), "testbox", 1842, start);
    let second = process_identity(&provider(&fixture), "testbox", 1842, start);
    assert_eq!(
        first, second,
        "reading the same process twice must not make it two objects"
    );
}

#[tokio::test]
async fn should_carry_the_kernels_start_ticks_beside_the_instant() {
    // `started` is `btime` plus the tick count turned into seconds, and `btime` moves when the
    // wall clock is stepped. The tick count is the kernel's own start time and moves for nothing,
    // so the record carries it as well, and the spatial identity is keyed on it (ADR-0969, #152).
    let fixture = ProcFixture::new();
    fixture.process(4419).stat(
        "nginx",
        StatFields {
            starttime: 12_345 * USER_HZ,
            ..StatFields::default()
        },
    );

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("the fixture proc tree can be enumerated"),
    )
    .await;
    let records = records(&collected);
    let process = records.first().expect("the fixture holds one process");
    assert_eq!(
        process.get("start_ticks"),
        Some(&Value::Int(i128::from(12_345 * USER_HZ))),
        "field 22 of /proc/<pid>/stat, as the kernel wrote it"
    );
    assert_eq!(
        process
            .get("started")
            .and_then(|value| value.as_timestamp().ok())
            .map(|instant| instant.as_second()),
        Some(common::FIXTURE_BOOT_TIME + 12_345),
        "and the instant is still the same count read through btime"
    );
}

#[tokio::test]
async fn should_not_attribute_a_process_to_a_system_unit_or_a_container_a_delegated_cgroup_is_named_after()
 {
    // #334: below `user@1000.service` systemd lets the user create control groups of any name.
    // One named `sshd.service` is still the user's, and one named with sixty-four hex digits is
    // still no engine's: the process belongs to the unit the system manager delegated, and to no
    // container.
    let id = "4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c";
    let fixture = ProcFixture::new();
    fixture
        .process(51)
        .stat("posing-as-sshd", StatFields::default())
        .cgroup("0::/user.slice/user-1000.slice/user@1000.service/app.slice/sshd.service");
    fixture
        .process(52)
        .stat("posing-as-a-container", StatFields::default())
        .cgroup(&format!(
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/{id}"
        ));

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;

    let records = records(&collected);
    assert_eq!(records.len(), 2, "both fixture processes are listed");
    for record in records {
        let pid = record.get("pid").and_then(|value| value.as_int().ok());
        assert_eq!(
            record.get("service"),
            Some(&Value::String("user@1000.service".into())),
            "pid {pid:?}: the process is the user manager's, not a system unit's"
        );
        assert_eq!(
            record.get("container"),
            Some(&Value::Null),
            "pid {pid:?}: a delegated directory names no container"
        );
    }
}

#[tokio::test]
async fn should_name_the_container_a_process_runs_in_when_its_cgroup_carries_the_engines_id() {
    // An engine puts every process of a container in a control group named after the
    // container's full id — `docker-<id>.scope`, `libpod-<id>.scope`, `/docker/<id>`, a
    // `cri-containerd-<id>.scope` under kubepods. Sixty-four hex digits are the engine's id and
    // nothing else, so the process record states the container; a process in an ordinary slice
    // states none, and none is null (spec §35.3, ADR-0983).
    let id = "4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c";
    let fixture = ProcFixture::new();
    let layouts = [
        format!("0::/system.slice/docker-{id}.scope"),
        format!("0::/machine.slice/libpod-{id}.scope/container"),
        format!("0::/docker/{id}"),
        format!(
            "0::/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod1a2b.slice/cri-containerd-{id}.scope"
        ),
    ];
    for (offset, layout) in layouts.iter().enumerate() {
        fixture
            .process(31 + i64::try_from(offset).expect("a small fixture"))
            .stat("contained", StatFields::default())
            .cgroup(layout);
    }
    fixture
        .process(40)
        .stat("on-the-host", StatFields::default())
        .cgroup("0::/user.slice/user-1000.slice/session-2.scope");

    let collected = drain(
        provider(&fixture)
            .snapshot(&Query::target("process"))
            .expect("a snapshot"),
    )
    .await;

    for record in records(&collected) {
        let pid = record.get("pid").and_then(|value| value.as_int().ok());
        let container = record.get("container").cloned();
        if pid == Some(40) {
            assert_eq!(
                container,
                Some(Value::Null),
                "an ordinary slice is no container"
            );
        } else {
            assert_eq!(
                container,
                Some(Value::String(id.into())),
                "pid {pid:?}: the cgroup names the container"
            );
        }
    }
}

/// How many processes the very deep chain below holds, each the parent of the next.
const DEEP_CHAIN: i64 = 20_000;

#[tokio::test]
async fn should_answer_a_tree_that_can_be_serialised_and_dropped_when_a_chain_of_parents_is_very_deep()
 {
    // #337: a user can chain tens of thousands of processes, each the parent of the next, within
    // their process limit. `get process --tree` over such a table answers every process once, and
    // what it answers can be serialised and then released on a thread with an ordinary 2 MiB
    // stack — both walk the value once per level of nesting, so an answer that nested as deep as
    // the chain would abort the shell on a stack overflow (ADR-1429).
    let fixture = ProcFixture::new_in(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")));
    for pid in 1..=DEEP_CHAIN {
        fixture.process(pid).stat(
            "chained",
            StatFields {
                ppid: pid - 1,
                ..StatFields::default()
            },
        );
    }

    let stream = provider(&fixture)
        .snapshot(&Query::target("process").option("tree", Value::Bool(true)))
        .expect("the fixture proc tree can be enumerated");
    let collected = tokio::time::timeout(Duration::from_secs(120), stream.collect())
        .await
        .expect("the provider answered the deep chain within two minutes");
    let roots = collected.into_values();

    // Counted without recursion, so the count itself cannot overflow.
    let mut processes = 0_i64;
    let mut pending: Vec<&Value> = roots.iter().collect();
    while let Some(value) = pending.pop() {
        if let Value::Record(record) = value {
            processes += 1;
            if let Some(Value::List(children)) = record.get("children") {
                pending.extend(children.iter());
            }
        }
    }
    assert_eq!(
        processes, DEEP_CHAIN,
        "every process of the chain is in the tree once"
    );

    let serialised = std::thread::Builder::new()
        .name("deep-tree".to_owned())
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let serialised = roots.iter().map(ono_value::to_json).count();
            drop(roots);
            serialised
        })
        .expect("a thread for the serialisation")
        .join()
        .expect("serialising and dropping the tree finished");
    assert!(serialised >= 1, "the tree was serialised");
}
