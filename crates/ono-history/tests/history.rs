//! History records semantics, not only strings (spec §20.1), survives a restart (phase A11),
//! and never becomes the place a secret leaks from (spec §17.5, ADR-0015 T8).

#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "AGENTS.md §16: a helper shared by tests states its preconditions the same way a test does. clippy's allow-*-in-tests only covers `#[test]` functions."
)]

use std::path::Path;
use std::time::Duration;

use ono_core::ExitStatus;
use ono_history::{History, Outcome, Policy};
use ono_testkit::scratch;

fn history_at(path: &Path) -> History {
    History::open(path, Policy::default()).expect("a fresh history file must open")
}

fn record(history: &mut History, text: &str) {
    history.record(
        text,
        Path::new("/home/case"),
        Outcome::new(ExitStatus::SUCCESS, Duration::from_millis(3)),
    );
}

#[test]
fn should_recall_what_was_run_in_the_order_it_was_run_when_asked() {
    let dir = scratch();
    let mut history = history_at(&dir.path().join("history.jsonl"));
    for text in ["get process", "cd /etc", "ls -la"] {
        record(&mut history, text);
    }

    let texts: Vec<&str> = history.entries().iter().map(|e| e.command_text()).collect();
    assert_eq!(texts, vec!["get process", "cd /etc", "ls -la"]);
}

#[test]
fn should_still_know_what_was_run_after_the_shell_restarts() {
    // Phase A11's whole point. Exit test for acceptance case 026.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    {
        let mut history = history_at(&path);
        record(&mut history, "get process | where cpu > 20");
        history.flush().expect("history must be written");
    }
    let reopened = history_at(&path);
    assert_eq!(reopened.entries().len(), 1);
    assert_eq!(
        reopened.entries()[0].command_text(),
        "get process | where cpu > 20"
    );
}

#[test]
fn should_record_where_and_how_a_command_ran_rather_than_only_its_text() {
    // Spec §20.1: an entry carries cwd, exit status and duration, not just the string.
    let dir = scratch();
    let mut history = history_at(&dir.path().join("history.jsonl"));
    history.record(
        "false",
        Path::new("/tmp/work"),
        Outcome::new(ExitStatus::FAILURE, Duration::from_millis(120)),
    );

    let entry = &history.entries()[0];
    assert_eq!(entry.cwd(), Some(Path::new("/tmp/work")));
    assert_eq!(entry.exit_status(), Some(ExitStatus::FAILURE));
    assert_eq!(entry.duration(), Some(Duration::from_millis(120)));
    assert!(
        !entry.id().is_empty(),
        "an entry needs an identity to be referred to"
    );
}

#[test]
fn should_give_every_entry_a_distinct_identity_when_many_are_recorded() {
    let dir = scratch();
    let mut history = history_at(&dir.path().join("history.jsonl"));
    for index in 0..500 {
        record(&mut history, &format!("echo {index}"));
    }
    let mut ids: Vec<&str> = history.entries().iter().map(|e| e.id()).collect();
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "entry identities must be unique");
}

#[test]
fn should_survive_a_corrupted_line_without_losing_the_rest_of_the_file() {
    // One entry per line exists precisely so a torn write costs one entry, not the history.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    {
        let mut history = history_at(&path);
        record(&mut history, "first");
        record(&mut history, "second");
        history.flush().expect("write");
    }
    let mut text = std::fs::read_to_string(&path).expect("read");
    text.push_str("{\"this is not\": ");
    std::fs::write(&path, text).expect("write");

    let reopened = history_at(&path);
    let texts: Vec<&str> = reopened
        .entries()
        .iter()
        .map(|e| e.command_text())
        .collect();
    assert_eq!(texts, vec!["first", "second"]);
}

#[test]
fn should_not_record_a_command_the_user_hid_with_a_leading_space() {
    // The convention every shell user already knows, and the cheapest secret-aware policy there
    // is (spec §17.5, ADR-0015 T8).
    let dir = scratch();
    let mut history = history_at(&dir.path().join("history.jsonl"));
    record(&mut history, " export TOKEN=hunter2");
    record(&mut history, "get process");

    let texts: Vec<&str> = history.entries().iter().map(|e| e.command_text()).collect();
    assert_eq!(texts, vec!["get process"]);
}

#[test]
fn should_keep_a_hidden_command_out_of_the_file_and_not_merely_out_of_the_listing() {
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let mut history = history_at(&path);
    record(&mut history, " export TOKEN=hunter2");
    history.flush().expect("write");

    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        !written.contains("hunter2"),
        "a secret must never reach the file: {written:?}"
    );
}

#[test]
fn should_redact_a_value_matching_a_configured_secret_pattern_before_writing() {
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let policy = Policy::default().redacting(["(?i)(token|password|secret)=(\\S+)"]);
    let mut history = History::open(&path, policy).expect("open");
    history.record(
        "deploy --password=hunter2 --host prod",
        Path::new("/"),
        Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
    );
    history.flush().expect("write");

    let entry = &history.entries()[0];
    assert!(
        !entry.command_text().contains("hunter2"),
        "{}",
        entry.command_text()
    );
    assert!(
        entry.command_text().contains("prod"),
        "the rest must survive"
    );
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!written.contains("hunter2"), "{written:?}");
}

#[test]
fn should_collapse_a_command_repeated_immediately_when_the_policy_says_so() {
    let dir = scratch();
    let mut history = History::open(
        &dir.path().join("history.jsonl"),
        Policy::default().collapse_repeats(true),
    )
    .expect("open");
    for text in ["ls", "ls", "ls", "pwd", "ls"] {
        record(&mut history, text);
    }
    let texts: Vec<&str> = history.entries().iter().map(|e| e.command_text()).collect();
    assert_eq!(texts, vec!["ls", "pwd", "ls"]);
}

#[test]
fn should_keep_the_file_bounded_and_keep_the_newest_when_it_reaches_its_limit() {
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let mut history = History::open(&path, Policy::default().max_entries(10)).expect("open");
    for index in 0..100 {
        record(&mut history, &format!("echo {index}"));
    }
    history.flush().expect("write");

    let reopened = History::open(&path, Policy::default().max_entries(10)).expect("reopen");
    assert_eq!(reopened.entries().len(), 10);
    assert_eq!(reopened.entries()[9].command_text(), "echo 99");
    assert_eq!(reopened.entries()[0].command_text(), "echo 90");
}

#[test]
fn should_append_at_its_limit_and_compact_only_once_it_is_a_tenth_over() {
    // FINAL-PUX S2: once full, every command dropped one entry and rewrote and fsynced the whole
    // file — at 20,000 entries about a second before every prompt. The file now grows past the
    // limit by a tenth of it, each command appended, and is rewritten to the limit once that
    // margin is spent; a reader takes the newest `limit` entries either way (v0.2 §30.1).
    use std::os::unix::fs::MetadataExt;
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let policy = || Policy::default().max_entries(100);
    let mut history = History::open(&path, policy()).expect("open");
    for index in 0..100 {
        record(&mut history, &format!("echo {index}"));
    }
    history.flush().expect("write");
    let lines = |path: &Path| raw(path).lines().count();
    let inode = |path: &Path| std::fs::metadata(path).expect("the file").ino();
    let full = inode(&path);
    for index in 100..110 {
        record(&mut history, &format!("echo {index}"));
        history.flush().expect("write");
        assert_eq!(
            inode(&path),
            full,
            "a command at the limit appends, not rewrites"
        );
    }
    assert_eq!(lines(&path), 110, "the file holds the margin");
    let reopened = History::open(&path, policy()).expect("reopen");
    assert_eq!(reopened.entries().len(), 100, "a reader takes the limit");
    assert_eq!(reopened.entries()[0].command_text(), "echo 10");
    assert_eq!(reopened.entries()[99].command_text(), "echo 109");

    record(&mut history, "echo 110");
    history.flush().expect("write");
    assert_eq!(
        lines(&path),
        100,
        "once the margin is spent the file is compacted"
    );
    let compacted = History::open(&path, policy()).expect("reopen");
    assert_eq!(compacted.entries()[0].command_text(), "echo 11");
    assert_eq!(compacted.entries()[99].command_text(), "echo 110");
}

#[test]
fn should_open_a_history_whose_directory_does_not_exist_yet_when_the_shell_first_runs() {
    let dir = scratch();
    let path = dir.path().join("deep/state/ono/history.jsonl");
    let mut history = history_at(&path);
    record(&mut history, "get process");
    history.flush().expect("write");
    assert!(
        path.is_file(),
        "the shell must create its own state directory"
    );
}

#[test]
fn should_report_a_history_it_cannot_write_rather_than_losing_entries_silently() {
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::create_dir_all(&path).expect("a directory where the file should be");
    let opened = History::open(&path, Policy::default());
    assert!(opened.is_err(), "an unusable history path must be reported");
}

#[test]
fn should_redact_the_obvious_secrets_before_anyone_configures_it_to() {
    // Spec §17.5 requires that secrets not reach history. An empty default pattern list would
    // mean the mechanism worked and the product did not: nobody configures redaction before the
    // first time it would have mattered.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let mut history = history_at(&path);

    for command in [
        "deploy --password=hunter2 --host prod",
        "curl --token abc123xyz https://example",
        "AWS_SECRET_ACCESS_KEY=s3kr1t terraform apply",
        "run --api-key=deadbeef",
    ] {
        history.record(
            command,
            Path::new("/"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
    }
    history.flush().expect("write");

    let written = std::fs::read_to_string(&path).expect("read back");
    for secret in ["hunter2", "abc123xyz", "s3kr1t", "deadbeef"] {
        assert!(
            !written.contains(secret),
            "`{secret}` reached the history file:\n{written}"
        );
    }
    // The rest of each command survives, or the entry would be useless for recall.
    for kept in ["deploy", "prod", "curl", "terraform apply", "run"] {
        assert!(written.contains(kept), "`{kept}` was lost:\n{written}");
    }
}

#[test]
fn should_not_redact_ordinary_text_that_merely_mentions_a_secret() {
    // A pattern that fires on ordinary text teaches people to turn redaction off, which is worse
    // than not having it.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let mut history = history_at(&path);
    for command in [
        "grep password /etc/config",
        "cat secrets.md",
        "echo my token is safe",
    ] {
        history.record(
            command,
            Path::new("/"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
    }
    history.flush().expect("write");

    let texts: Vec<&str> = history.entries().iter().map(|e| e.command_text()).collect();
    assert_eq!(
        texts,
        vec![
            "grep password /etc/config",
            "cat secrets.md",
            "echo my token is safe"
        ]
    );
}

#[cfg(unix)]
#[test]
fn should_keep_the_history_readable_only_by_its_owner() {
    // A shell's history is a record of what someone did on the machine, and a person's habits are
    // often more revealing than any single command. At the usual umask it would land as 0644 —
    // readable by every account on a shared host.
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch();
    let path = dir.path().join("state/ono/history.jsonl");
    let mut history = history_at(&path);
    record(&mut history, "get process");
    history.flush().expect("write");

    let mode = std::fs::metadata(&path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "the history file is 0o{mode:o}, not 0o600");

    let directory = std::fs::metadata(path.parent().expect("a parent"))
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        directory, 0o700,
        "the state directory is 0o{directory:o}, not 0o700"
    );
}

#[test]
fn should_remember_that_a_command_was_adapted_and_explain_it() {
    // Spec v0.3 §1.58: an entry records the adapter and plan used, so the same line behaving
    // raw on another machine is explicable.
    let dir = ono_testkit::scratch();
    let mut history = history_at(&dir.path().join("history.jsonl"));
    let outcome = ono_history::Outcome::new(
        ono_core::ExitStatus::SUCCESS,
        std::time::Duration::from_millis(12),
    )
    .adapted_by(
        ["org.ono.compat.util-linux.lsblk".to_owned()],
        ["lsblk --json --list".to_owned()],
    );
    let id = history
        .record(
            "lsblk | where type == \"disk\"",
            std::path::Path::new("/"),
            outcome,
        )
        .expect("recorded");
    history.flush().expect("flushed");
    let reopened = history_at(&dir.path().join("history.jsonl"));
    let entry = reopened
        .entries()
        .iter()
        .find(|entry| entry.id() == id)
        .expect("persisted");
    assert_eq!(entry.adapters(), ["org.ono.compat.util-linux.lsblk"]);
    let explained = entry.explain();
    assert!(
        explained.contains("org.ono.compat.util-linux.lsblk")
            && explained.contains("lsblk --json --list"),
        "the explanation names the adapter and the plan, got {explained:?}"
    );
}

// --- entries a KUANG/11 package writes (spec §31.12 `history.append`, ADR-1015) ---------------

#[test]
fn should_attribute_an_entry_to_the_package_that_wrote_it_and_keep_it_across_a_restart() {
    // Spec §31.7's `history.write: {scope: plugin}` is attribution: every entry a package writes
    // carries its package id, and the host — not the package — puts it there.
    let dir = scratch();
    let path = dir.path().join("dev.example.echo.jsonl");
    {
        let mut history = history_at(&path);
        history.record_for(
            "dev.example.echo",
            "synced 3 objects",
            Some(ExitStatus::SUCCESS),
            None,
        );
        history.flush().expect("history must be written");
    }
    let reopened = history_at(&path);
    let entry = &reopened.entries()[0];
    assert_eq!(entry.command_text(), "synced 3 objects");
    assert_eq!(
        entry.package(),
        Some("dev.example.echo"),
        "the entry names the package that wrote it after a restart"
    );
    assert_eq!(
        entry.cwd(),
        None,
        "a package's entry ran in no directory of the session's, and says so rather than inventing one"
    );
}

#[test]
fn should_read_an_entry_written_before_attribution_existed_as_the_operators_own() {
    // The history file is extended compatibly: a line from an earlier build carries no `package`
    // and is the operator's own entry, exactly as it was when it was written.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(
        &path,
        "{\"id\":\"h1\",\"at\":\"2026-09-03T10:00:00Z\",\"command\":\"get process\",\"cwd\":\"/srv\",\"status\":0,\"session\":\"s1\"}\n",
    )
    .expect("an earlier build's line");
    let history = history_at(&path);
    let entry = &history.entries()[0];
    assert_eq!(entry.package(), None, "an earlier line is the operator's");
    assert_eq!(entry.cwd(), Some(Path::new("/srv")));
}

#[test]
fn should_redact_a_packages_entry_before_writing_it() {
    // Spec §17.5 holds for a package's entry as for the operator's: the secret never reaches the
    // file, whoever wrote the line.
    let dir = scratch();
    let path = dir.path().join("dev.example.echo.jsonl");
    let mut history = history_at(&path);
    history.record_for("dev.example.echo", "login --token=hunter2 prod", None, None);
    history.flush().expect("write");
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!written.contains("hunter2"), "{written:?}");
    assert!(written.contains("prod"), "the rest survives: {written:?}");
}

// --- format 2: the additive, versioned fields of v0.7 §16.2 and §42.3 (ADR-1194) --------------

/// Every shape a line has had since phase A, none of them carrying a format version.
const FORMAT_ONE: &str = concat!(
    "{\"id\":\"h1\",\"at\":\"2026-08-27T10:00:00Z\",\"command\":\"ls\",\"session\":\"s1\"}\n",
    "{\"id\":\"h2\",\"at\":\"2026-08-28T10:00:00Z\",\"command\":\"get process\",\"cwd\":\"/srv\",",
    "\"status\":0,\"duration_ms\":12,\"session\":\"s1\"}\n",
    "{\"id\":\"h3\",\"at\":\"2026-08-29T10:00:00Z\",\"command\":\"ip addr\",\"cwd\":\"/\",",
    "\"status\":0,\"duration_ms\":3,\"session\":\"s2\",\"adapters\":[\"ono.iproute2.addr\"],",
    "\"plans\":[\"ip -json addr\"]}\n",
    "{\"id\":\"h4\",\"at\":\"2026-09-03T10:00:00Z\",\"command\":\"note\",\"status\":0,",
    "\"session\":\"s3\",\"package\":\"dev.example.echo\"}\n",
);

#[test]
fn should_read_every_earlier_history_line_into_a_history_entry() {
    // v0.7 §3.9, §16.1, §42.3: the record evolves; every line an earlier build wrote reads as a
    // `HistoryEntry` with what it said intact and the additive fields absent.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(&path, FORMAT_ONE).expect("an earlier build's file");
    let history = history_at(&path);
    let entries: Vec<&ono_history::HistoryEntry> = history.entries().iter().collect();
    assert_eq!(entries.len(), 4, "every earlier line is read");
    assert!(
        entries.iter().all(|entry| entry.format() == 1),
        "a line without a version is format 1"
    );
    assert_eq!(entries[1].cwd(), Some(Path::new("/srv")));
    assert_eq!(entries[1].exit_status(), Some(ExitStatus::SUCCESS));
    assert_eq!(entries[1].duration(), Some(Duration::from_millis(12)));
    assert_eq!(entries[2].adapters(), ["ono.iproute2.addr".to_owned()]);
    assert_eq!(entries[3].package(), Some("dev.example.echo"));
    for entry in entries {
        assert!(entry.context().is_none() && entry.result_number().is_none());
        assert!(entry.result_summary().is_none() && entry.mutations().is_empty());
    }
}

#[test]
fn should_migrate_an_unversioned_history_file() {
    // §42.3: forward-migratable. Reading is the migration; a rewrite writes every line in the
    // current format and loses nothing an earlier line said.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(&path, FORMAT_ONE).expect("an earlier build's file");
    let mut history = History::open(&path, Policy::default().max_entries(4)).expect("open");
    record(&mut history, "get service");
    history.flush().expect("a trimmed history is rewritten");

    let text = std::fs::read_to_string(&path).expect("read");
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is JSON"))
        .collect();
    assert_eq!(lines.len(), 4, "trimmed to the limit");
    assert!(
        lines.iter().all(|line| line["format"] == 2),
        "every rewritten line carries the current format: {text}"
    );
    assert_eq!(
        lines[0]["id"], "h2",
        "the oldest went, the rest kept their identity"
    );
    assert_eq!(lines[0]["duration_ms"], 12);
    assert_eq!(lines[1]["plans"][0], "ip -json addr");
    assert_eq!(lines[2]["package"], "dev.example.echo");
    assert_eq!(lines[3]["command"], "get service");
}

#[test]
fn should_keep_a_newer_format_s_keys_when_rewriting() {
    // A later build's line is read as far as this one understands it, and written back whole:
    // a downgrade never strips what a later build recorded (ADR-1194).
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(
        &path,
        "{\"id\":\"h0\",\"at\":\"2026-01-01T10:00:00Z\",\"command\":\"old\",\"session\":\"s0\"}\n\
         {\"format\":9,\"id\":\"h9\",\"at\":\"2027-01-01T10:00:00Z\",\"command\":\"ls\",\
         \"session\":\"s9\",\"diagnostics\":[{\"code\":\"x\"}]}\n",
    )
    .expect("an earlier line and a later build's line");
    let mut history = History::open(&path, Policy::default().max_entries(3)).expect("open");
    assert_eq!(history.entries()[1].command_text(), "ls");
    record(&mut history, "one");
    record(&mut history, "two");
    history.flush().expect("a trim rewrites the file");

    let text = std::fs::read_to_string(&path).expect("read");
    assert!(
        !text.contains("\"h0\""),
        "the oldest entry was trimmed: {text}"
    );
    let kept = text
        .lines()
        .find(|line| line.contains("\"h9\""))
        .expect("the later build's entry survives the rewrite");
    let kept: serde_json::Value = serde_json::from_str(kept).expect("JSON");
    assert_eq!(kept["format"], 9, "its format is not downgraded");
    assert_eq!(
        kept["diagnostics"][0]["code"], "x",
        "a key this build does not know is written back unchanged"
    );
}

#[test]
fn should_record_the_context_result_and_mutations_of_a_command() {
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let reference = ono_history::ResultRef::from_number(17).expect("a result number");
    let summary = {
        let mut results = ono_history::ResultHistory::new(ono_history::RetentionLimits::default());
        let retained = results.retain(&[ono_value::Value::Int(1), ono_value::Value::Int(2)]);
        results
            .inspect(retained.reference().expect("numbered"))
            .summary()
            .cloned()
            .expect("a summary")
    };
    {
        let mut history = history_at(&path);
        history.record(
            "get process | where cpu > 20",
            Path::new("/srv"),
            Outcome::new(ExitStatus::SUCCESS, Duration::from_millis(3))
                .with_context(
                    ono_history::ContextSnapshot::default()
                        .with_link("prod-eu-1")
                        .with_place("prod-eu-1/service/nginx"),
                )
                .with_result(reference, summary)
                .with_mutations(vec![ono_history::MutationSummary::new(
                    "ono.service.restart",
                    2,
                    1,
                    0,
                )]),
        );
        history.flush().expect("write");
    }
    let reopened = history_at(&path);
    let entry = &reopened.entries()[0];
    assert_eq!(
        entry.format(),
        2,
        "a new entry is written in the current format"
    );
    let context = entry.context().expect("the context projection");
    assert_eq!(context.link(), Some("prod-eu-1"));
    assert_eq!(context.place(), Some("prod-eu-1/service/nginx"));
    assert_eq!(context.at(), None, "the present has no historical marker");
    assert_eq!(entry.result_number(), Some(reference.number()));
    let summary = entry.result_summary().expect("the result summary");
    assert_eq!((summary.type_name(), summary.count()), ("int", Some(2)));
    assert_eq!(entry.mutations()[0].operation(), "ono.service.restart");
    assert_eq!(entry.mutations()[0].changed(), 1);
}

#[test]
fn should_keep_an_entry_whose_optional_field_is_corrupt() {
    // §42.3: a corrupt optional field costs the field, not the command.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(
        &path,
        "{\"format\":2,\"id\":\"h1\",\"at\":\"2026-11-30T10:00:00Z\",\"command\":\"ls\",\
         \"session\":\"s1\",\"result_summary\":5,\"context\":[1],\"result_ref\":\"x\",\
         \"mutations\":{}}\n",
    )
    .expect("a line with corrupt optional fields");
    let history = history_at(&path);
    assert_eq!(history.unreadable(), 0, "the line was read");
    let entry = &history.entries()[0];
    assert_eq!(entry.command_text(), "ls");
    assert!(entry.result_summary().is_none() && entry.context().is_none());
    assert!(entry.result_number().is_none() && entry.mutations().is_empty());
}

#[test]
fn should_count_the_lines_it_could_not_read() {
    // v0.7 §42.3 and §45.6: the shell warns about what it skipped, so it has to know.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    std::fs::write(
        &path,
        "{\"id\":\"h1\",\"at\":\"2026-11-30T10:00:00Z\",\"command\":\"ls\",\"session\":\"s\"}\n\
         {\"this is not\": \n\
         not json at all\n",
    )
    .expect("a torn file");
    let history = history_at(&path);
    assert_eq!(history.entries().len(), 1);
    assert_eq!(history.unreadable(), 2);
}

/// Every line the file holds, as written — what anyone who can read the file can read.
fn raw(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the history file was written")
}

#[test]
fn should_redact_every_structured_field_with_the_policy_the_command_text_gets() {
    // v0.7 §32.5: "Structured history MUST apply the same or stronger secret-handling rules as
    // legacy command history." The command text was always redacted; the format 2 fields and the
    // adapter plans beside it must not be the way round that (ADR-1207).
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let summary: ono_history::ResultSummary =
        serde_json::from_str(r#"{"type":"API_KEY=hunter9","schema":"x --secret=hunter10"}"#)
            .expect("a summary as a later build might write it");
    {
        let mut history = history_at(&path);
        history.record(
            "ps -C --token=hunter5",
            Path::new("/srv"),
            Outcome::new(ExitStatus::SUCCESS, Duration::from_millis(3))
                .adapted_by(
                    ["ono.procps.ps".to_owned()],
                    ["ps -o pid,comm -C --token=hunter5".to_owned()],
                )
                .with_context(
                    ono_history::ContextSnapshot::default()
                        .with_link("db PASSWORD=hunter6")
                        .with_place("vault/--password=hunter7"),
                )
                .with_result(
                    ono_history::ResultRef::from_number(1).expect("a result number"),
                    summary,
                )
                .with_mutations(vec![ono_history::MutationSummary::new(
                    "rotate --api-key=hunter8",
                    1,
                    1,
                    0,
                )]),
        );
        history.flush().expect("write");
    }
    let written = raw(&path);
    for secret in [
        "hunter5", "hunter6", "hunter7", "hunter8", "hunter9", "hunter10",
    ] {
        assert!(
            !written.contains(secret),
            "§32.5: no field of the entry keeps {secret}: {written}"
        );
    }
    assert!(
        written.contains("--token=<redacted>"),
        "the plan keeps its shape and loses only the value: {written}"
    );
}

#[test]
fn should_redact_the_working_directory_with_the_policy_the_command_text_gets() {
    // FINAL-SEC S3: ADR-1207 says every field of an entry passes the policy, but the working
    // directory was stored as it stood — `cd api_token=SEKRIT1` kept the token in `cwd`, in that
    // entry and in every later one made there.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let secret_directory = Path::new("/work/api_token=SEKRIT1");
    {
        let mut history = history_at(&path);
        history.record(
            "cd api_token=SEKRIT1",
            secret_directory,
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
        history.record(
            "ls",
            secret_directory,
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
        history.record(
            "deploy --token hunter12",
            Path::new("/srv/hunter12"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
        history.record(
            "ls",
            Path::new("/srv/plain"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO),
        );
        history.flush().expect("write");
    }
    let written = raw(&path);
    for secret in ["SEKRIT1", "hunter12"] {
        assert!(
            !written.contains(secret),
            "§32.5: no entry's working directory keeps {secret}: {written}"
        );
    }
    assert!(
        written.contains("/srv/plain"),
        "a directory that names no secret is kept as it is: {written}"
    );
    assert!(
        written.contains("/work/api_token=<redacted>"),
        "the directory keeps its shape and loses only the value: {written}"
    );
}

#[test]
fn should_not_keep_a_value_the_command_redaction_removed_in_a_reshaped_plan() {
    // An adapter may reshape the argv (`--token hunter5` becomes `-t hunter5`): the value the
    // command text lost must not survive in the plan under a spelling no pattern names.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    {
        let mut history = history_at(&path);
        history.record(
            "deploy --token hunter5",
            Path::new("/srv"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO).adapted_by(
                ["ono.example.deploy".to_owned()],
                ["deploy-tool -t hunter5 --quiet".to_owned()],
            ),
        );
        history.flush().expect("write");
    }
    let written = raw(&path);
    assert!(
        !written.contains("hunter5"),
        "§32.5: the redacted value is in no field: {written}"
    );
    assert!(
        written.contains("deploy-tool -t <redacted> --quiet"),
        "the rest of the plan is kept: {written}"
    );
}

#[test]
fn should_not_keep_the_value_of_a_secret_named_variable_that_expansion_put_in_a_plan() {
    // `ps -C $env.API_TOKEN` never spells the token in the command text, so legacy history never
    // held it; the plan holds the argv after expansion, so it must not either (ADR-1207).
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    {
        let mut history = history_at(&path);
        history.record(
            "ps -C $env.API_TOKEN",
            Path::new("/srv"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO)
                .adapted_by(
                    ["ono.procps.ps".to_owned()],
                    ["ps -o pid,comm -C hunter11".to_owned()],
                )
                .with_variables([
                    ("API_TOKEN".to_owned(), "hunter11".to_owned()),
                    ("PATH".to_owned(), "comm".to_owned()),
                ]),
        );
        history.flush().expect("write");
    }
    let written = raw(&path);
    assert!(
        !written.contains("hunter11"),
        "§32.5: a secret-named variable's value is in no field: {written}"
    );
    assert!(
        written.contains("ps -o pid,comm -C <redacted>"),
        "a variable whose name names no secret is not treated as one: {written}"
    );
}

#[test]
fn should_skip_a_line_that_is_not_utf8_and_keep_every_line_after_it() {
    // v0.7 §42.3, §45.6 (T-REV S12): a line of bytes that are not text costs that line. Reading
    // stopped at it, so every later entry was invisible — and a trim would then have rewritten the
    // file without them.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let mut bytes = b"{\"id\":\"h1\",\"at\":\"2026-11-30T10:00:00Z\",\"command\":\"echo h1\",\"session\":\"s\"}\n".to_vec();
    bytes.extend_from_slice(b"\xff\xfe not text\n");
    bytes.extend_from_slice(
        b"{\"id\":\"h3\",\"at\":\"2026-11-30T10:00:02Z\",\"command\":\"echo h3\",\"session\":\"s\"}\n",
    );
    std::fs::write(&path, bytes).expect("a history file with a line that is not UTF-8");
    let history = history_at(&path);
    let commands: Vec<&str> = history
        .entries()
        .iter()
        .map(ono_history::HistoryEntry::command_text)
        .collect();
    assert_eq!(
        commands,
        ["echo h1", "echo h3"],
        "the entry after the bad line is read"
    );
    assert_eq!(
        history.unreadable(),
        1,
        "the bad line is counted, so the shell can say so"
    );
}

#[test]
fn should_not_resolve_a_persisted_result_reference_in_a_later_session() {
    // T-REV S14, `ono.history-entry/1`'s `result_ref`: a reference number restarts at 1 in every
    // session, so "result 3" of yesterday is not this session's result 3. A persisted reference
    // resolves only for the session that numbered it.
    let dir = scratch();
    let path = dir.path().join("history.jsonl");
    let reference = ono_history::ResultRef::from_number(3).expect("a result number");
    let summary = {
        let mut results = ono_history::ResultHistory::new(ono_history::RetentionLimits::default());
        let retained = results.retain(&[ono_value::Value::Int(1)]);
        results
            .inspect(retained.reference().expect("numbered"))
            .summary()
            .cloned()
            .expect("a summary")
    };
    let earlier = {
        let mut history = history_at(&path);
        history.record(
            "get process",
            Path::new("/srv"),
            Outcome::new(ExitStatus::SUCCESS, Duration::ZERO).with_result(reference, summary),
        );
        history.flush().expect("write");
        let entry = &history.entries()[0];
        assert_eq!(
            entry.result_ref_in(history.session()),
            Some(reference),
            "the session that numbered it resolves it"
        );
        history.session().to_owned()
    };
    let later = history_at(&path);
    let entry = &later.entries()[0];
    assert_ne!(later.session(), earlier, "a new session");
    assert_eq!(
        entry.result_ref_in(later.session()),
        None,
        "a later session cannot take yesterday's result 3 for its own"
    );
    assert_eq!(
        entry.result_number(),
        Some(3),
        "the number is still recorded"
    );
}
