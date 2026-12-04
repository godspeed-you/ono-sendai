//! What `get file` and `get dir` answer, and that a walk cannot be steered out of its tree
//! (spec §23.4, §28.2, ADR-0015 T14).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "helpers shared between the cases below sit outside a `#[test]` function, where a \
              failed precondition should still abort loudly"
)]

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{FakeAccounts, drain, find, records};
use ono_provider_api::{Provider, Query, Selector};
use ono_provider_linux::FileProvider;
use ono_value::{ByteSize, FieldAccess, Value};

fn provider() -> FileProvider {
    FileProvider::new().with_accounts(Arc::new(
        FakeAccounts::new()
            .with_user(current_uid(), current_gid(), "ada")
            .with_group(current_gid(), "users", &[]),
    ))
}

fn current_uid() -> u32 {
    fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(0)
}

fn current_gid() -> u32 {
    fs::metadata("/proc/self")
        .map(|meta| meta.gid())
        .unwrap_or(0)
}

fn path_selector(path: &Path) -> Selector {
    Selector::field("path", Value::Path(Arc::from(path)))
}

fn file_query(path: &Path) -> Query {
    Query::target("file").with(path_selector(path))
}

fn dir_query(path: &Path) -> Query {
    Query::target("dir").with(path_selector(path))
}

#[tokio::test]
async fn should_report_every_declared_field_of_a_regular_file() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let path = scratch.path().join("report.txt");
    fs::write(&path, "twelve bytes").expect("the file");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("the mode");

    let collected = drain(provider().snapshot(&file_query(&path)).expect("a snapshot")).await;
    let records = records(&collected);
    let file = records.first().expect("one entry was asked for");

    assert_eq!(
        file.get("path"),
        Some(&Value::Path(Arc::from(path.clone())))
    );
    assert_eq!(file.get("name"), Some(&Value::string("report.txt")));
    assert_eq!(file.get("kind"), Some(&Value::string("file")));
    assert_eq!(
        file.get("size"),
        Some(&Value::ByteSize(ByteSize::from_bytes(12)))
    );
    assert_eq!(
        file.get("mode"),
        Some(&Value::string("0640")),
        "the mode is four octal digits, which is what a user can compare against"
    );
    assert!(
        matches!(file.get("modified"), Some(Value::Timestamp(_))),
        "a file the test just wrote has a modification time"
    );
    assert!(matches!(file.get("accessed"), Some(Value::Timestamp(_))));
    assert_eq!(
        file.access("created"),
        FieldAccess::Unknown,
        "birth time is out of reach of the openat-relative walk, and unknown is null"
    );
    assert!(matches!(file.get("inode"), Some(Value::Int(inode)) if *inode > 0));
    assert!(
        matches!(file.get("device"), Some(Value::String(device)) if device.contains(':')),
        "the device is half the identity, so it is reported even for a filesystem with no block \
         device behind it"
    );
    assert_eq!(
        file.access("target"),
        FieldAccess::Unknown,
        "only a symlink has a target"
    );

    let owner = file
        .get("owner")
        .and_then(|value| value.as_record().ok())
        .expect("the owner is a user reference");
    assert_eq!(
        owner.get("uid"),
        Some(&Value::Int(i128::from(current_uid())))
    );
    assert_eq!(owner.get("name"), Some(&Value::string("ada")));

    let source = file.provenance().source().expect("a source");
    assert!(source.contains("report.txt"), "provenance names the path");
    assert_eq!(file.provenance().provider(), "linux.fs");
}

#[tokio::test]
async fn should_report_a_symlink_as_a_link_with_its_target_rather_than_following_it() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let target = scratch.path().join("real.txt");
    fs::write(&target, "content").expect("the file");
    let link = scratch.path().join("link.txt");
    symlink(&target, &link).expect("the symlink");

    let collected = drain(provider().snapshot(&file_query(&link)).expect("a snapshot")).await;
    let record = &records(&collected)[0];

    assert_eq!(record.get("kind"), Some(&Value::string("symlink")));
    assert_eq!(
        record.get("target"),
        Some(&Value::Path(Arc::from(target.clone()))),
        "the link and what it points at are two different things and both are reported"
    );
}

#[tokio::test]
async fn should_describe_the_target_when_asked_to_follow_symlinks() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let target = scratch.path().join("real.txt");
    fs::write(&target, "content").expect("the file");
    let link = scratch.path().join("link.txt");
    symlink(&target, &link).expect("the symlink");

    let query = file_query(&link).option("follow-symlinks", Value::Bool(true));
    let collected = drain(provider().snapshot(&query).expect("a snapshot")).await;
    let record = &records(&collected)[0];

    assert_eq!(record.get("kind"), Some(&Value::string("file")));
    assert_eq!(
        record.get("size"),
        Some(&Value::ByteSize(ByteSize::from_bytes(7)))
    );
}

#[tokio::test]
async fn should_report_a_socket_and_a_directory_by_their_own_kinds() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    fs::create_dir(scratch.path().join("nested")).expect("the directory");
    let socket = scratch.path().join("s.sock");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).expect("the socket");
    let fifo = scratch.path().join("pipe");
    nix::unistd::mkfifo(
        &fifo,
        nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
    )
    .expect("the fifo");

    let collected = drain(
        provider()
            .snapshot(&dir_query(scratch.path()))
            .expect("a snapshot"),
    )
    .await;
    let records = records(&collected);

    assert_eq!(
        find(&records, "name", "nested").and_then(|record| record.get("kind")),
        Some(&Value::string("dir"))
    );
    assert_eq!(
        find(&records, "name", "s.sock").and_then(|record| record.get("kind")),
        Some(&Value::string("socket"))
    );
    assert_eq!(
        find(&records, "name", "pipe").and_then(|record| record.get("kind")),
        Some(&Value::string("fifo"))
    );
    assert_eq!(
        find(&records, "name", "pipe").map(|record| record.access("size")),
        Some(FieldAccess::Unknown),
        "a fifo's st_size describes nothing a user would call a size"
    );
}

#[tokio::test]
async fn should_hide_dot_entries_from_a_directory_listing_unless_all_was_asked_for() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    fs::write(scratch.path().join("visible"), "").expect("a file");
    fs::write(scratch.path().join(".hidden"), "").expect("a dot file");

    let plain = drain(
        provider()
            .snapshot(&dir_query(scratch.path()))
            .expect("a snapshot"),
    )
    .await;
    assert!(find(&records(&plain), "name", ".hidden").is_none());
    assert!(find(&records(&plain), "name", "visible").is_some());

    let all = drain(
        provider()
            .snapshot(&dir_query(scratch.path()).option("all", Value::Bool(true)))
            .expect("a snapshot"),
    )
    .await;
    assert!(find(&records(&all), "name", ".hidden").is_some());
}

#[tokio::test]
async fn should_descend_only_as_far_as_the_depth_allows() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    fs::create_dir_all(scratch.path().join("a/b/c")).expect("the tree");
    fs::write(scratch.path().join("a/b/c/deep.txt"), "").expect("the deep file");

    let shallow = drain(
        provider()
            .snapshot(
                &dir_query(scratch.path())
                    .option("recursive", Value::Bool(true))
                    .option("depth", Value::Int(1)),
            )
            .expect("a snapshot"),
    )
    .await;
    assert!(find(&records(&shallow), "name", "deep.txt").is_none());

    let deep = drain(
        provider()
            .snapshot(&dir_query(scratch.path()).option("recursive", Value::Bool(true)))
            .expect("a snapshot"),
    )
    .await;
    assert!(find(&records(&deep), "name", "deep.txt").is_some());
}

#[tokio::test]
async fn should_not_descend_into_a_symlinked_directory_while_walking() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let inside = scratch.path().join("inside");
    let outside = scratch.path().join("outside");
    fs::create_dir_all(&inside).expect("the tree");
    fs::create_dir_all(&outside).expect("the tree");
    fs::write(outside.join("secret.txt"), "").expect("the secret");
    symlink(&outside, inside.join("escape")).expect("the escape hatch");

    let collected = drain(
        provider()
            .snapshot(&dir_query(&inside).option("recursive", Value::Bool(true)))
            .expect("a snapshot"),
    )
    .await;
    let records = records(&collected);

    assert_eq!(
        find(&records, "name", "escape").and_then(|record| record.get("kind")),
        Some(&Value::string("symlink")),
        "the link is reported as what it is"
    );
    assert!(
        find(&records, "name", "secret.txt").is_none(),
        "a walk descends with O_NOFOLLOW, so a symlink cannot carry it out of the tree"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn should_stay_inside_the_tree_when_a_directory_is_swapped_for_a_symlink_mid_walk() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let root = scratch.path().join("root");
    let outside = scratch.path().join("outside");
    fs::create_dir_all(&outside).expect("the outside tree");
    fs::write(outside.join("secret.txt"), "stolen").expect("the secret");

    // Enough entries that the walk is still running when the swap lands. The assertion below
    // holds under every interleaving, so the test is deterministic whatever the timing does:
    // the walk descends through descriptors it already holds and never re-resolves a path.
    fs::create_dir_all(&root).expect("the tree");
    for index in 0..400 {
        let branch = root.join(format!("branch-{index:03}"));
        fs::create_dir_all(&branch).expect("a branch");
        fs::write(branch.join("leaf.txt"), "").expect("a leaf");
    }
    let victim = root.join("zz-victim");
    fs::create_dir_all(&victim).expect("the victim");
    fs::write(victim.join("inside.txt"), "").expect("a file inside the victim");

    let stream = provider()
        .snapshot(&dir_query(&root).option("recursive", Value::Bool(true)))
        .expect("a snapshot");

    let swapper = tokio::spawn({
        let victim = victim.clone();
        let outside = outside.clone();
        async move {
            tokio::time::sleep(Duration::from_micros(200)).await;
            let _ = fs::remove_dir_all(&victim);
            let _ = symlink(&outside, &victim);
        }
    });

    let collected = drain(stream).await;
    swapper.await.expect("the swap task finished");

    for record in records(&collected) {
        let path = record
            .get("path")
            .and_then(|value| value.as_path().ok())
            .map(Path::to_path_buf)
            .expect("every record carries the path it was reached by");
        assert!(
            path.starts_with(&root),
            "the walk reported {} which is outside the tree it was given",
            path.display()
        );
        assert_ne!(
            record.get("name"),
            Some(&Value::string("secret.txt")),
            "the swapped symlink redirected the walk out of its tree"
        );
    }
}

#[tokio::test]
async fn should_report_an_unreadable_directory_without_ending_the_walk() {
    if fs::metadata("/proc/self").is_ok_and(|meta| meta.uid() == 0) {
        // Mode bits do not restrain root, so this fixture would assert nothing.
        return;
    }
    let scratch = tempfile::tempdir().expect("a temporary directory");
    fs::write(scratch.path().join("readable.txt"), "").expect("a file");
    let closed = scratch.path().join("closed");
    fs::create_dir(&closed).expect("the directory");
    fs::write(closed.join("unreachable.txt"), "").expect("a file inside");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).expect("the mode");

    let collected = drain(
        provider()
            .snapshot(&dir_query(scratch.path()).option("recursive", Value::Bool(true)))
            .expect("a snapshot"),
    )
    .await;

    assert!(
        find(&records(&collected), "name", "readable.txt").is_some(),
        "one closed directory must not cost the entries that could be read (spec §16.5)"
    );
    assert!(
        collected
            .errors()
            .iter()
            .any(|error| error.code() == ono_core::ErrorCode::IoPermissionDenied),
        "the closed directory is reported on the error channel rather than silently skipped"
    );

    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).expect("restore the mode");
}

#[tokio::test]
async fn should_yield_the_first_entry_of_a_large_tree_within_the_latency_budget() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    for index in 0..3000 {
        fs::write(scratch.path().join(format!("entry-{index:04}")), "").expect("an entry");
    }

    let mut stream = provider()
        .snapshot(&dir_query(scratch.path()).option("recursive", Value::Bool(true)))
        .expect("a snapshot");
    let first = tokio::time::timeout(Duration::from_millis(50), stream.recv())
        .await
        .expect("spec §34 budgets the first row of a listing well under 50 ms");
    assert!(first.is_some(), "a large tree still produces a first row");
}

#[tokio::test]
async fn should_stop_walking_when_the_consumer_asks_for_only_the_first_entries() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    for index in 0..500 {
        fs::write(scratch.path().join(format!("entry-{index:03}")), "").expect("an entry");
    }

    let collected = drain(
        provider()
            .snapshot(
                &dir_query(scratch.path())
                    .option("recursive", Value::Bool(true))
                    .limit(3),
            )
            .expect("a snapshot"),
    )
    .await;
    assert_eq!(records(&collected).len(), 3);
}

#[tokio::test]
async fn should_report_a_path_that_does_not_exist_as_a_failure_rather_than_as_an_empty_result() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let missing = scratch.path().join("nowhere");

    let collected = drain(
        provider()
            .snapshot(&file_query(&missing))
            .expect("a stream"),
    )
    .await;
    assert!(records(&collected).is_empty());
    assert_eq!(
        collected.errors().first().map(ono_value::ErrorValue::code),
        Some(ono_core::ErrorCode::IoNotFound),
        "nothing there and could not look are different answers"
    );
}

#[tokio::test]
async fn should_identify_a_file_by_its_device_and_inode() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let path = scratch.path().join("one.txt");
    fs::write(&path, "x").expect("the file");
    let link = scratch.path().join("hard.txt");
    fs::hard_link(&path, &link).expect("the hard link");

    let first = drain(provider().snapshot(&file_query(&path)).expect("a snapshot")).await;
    let second = drain(provider().snapshot(&file_query(&link)).expect("a snapshot")).await;

    let left = ono_provider_api::ObjectId::of(&records(&first)[0]).expect("an identity");
    let right = ono_provider_api::ObjectId::of(&records(&second)[0]).expect("an identity");
    assert_eq!(
        left, right,
        "two hard links are two paths to one object, which is why path is not the identity"
    );
    assert_ne!(
        records(&first)[0].get("path"),
        records(&second)[0].get("path"),
        "the path each was reached by is still reported"
    );
}

#[tokio::test]
async fn should_resolve_a_path_to_one_object_reference() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let path = scratch.path().join("resolve.txt");
    fs::write(&path, "x").expect("the file");

    let found = provider()
        .resolve(&path_selector(&path))
        .await
        .expect("the path resolves");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].label(),
        path.to_string_lossy(),
        "spec §22.4 draws a file as its path, and one label rule serves every reader (ADR-0226)"
    );
}

#[test]
fn should_claim_the_file_and_dir_targets_with_the_registry_capability_ids() {
    let provider = FileProvider::new();
    assert_eq!(provider.targets(), ["file", "dir"]);
    let ids: Vec<String> = provider
        .capabilities()
        .iter()
        .map(|capability| capability.id().to_owned())
        .collect();
    assert!(ids.contains(&"file.list".to_owned()));
    assert!(ids.contains(&"dir.list".to_owned()));
    assert!(ids.contains(&"file.find".to_owned()));
}

#[tokio::test]
async fn should_walk_the_whole_tree_when_the_query_names_a_search_root() {
    // `find file /var/log` binds its path to the selector named `root`, and find *is* the walk
    // (docs/contracts/commands/file.yaml: "Discover files by walking a root"). Only `get file` — the
    // `path` selector — means the one entry.
    let scratch = tempfile::tempdir().expect("a temporary directory");
    fs::create_dir_all(scratch.path().join("a/b")).expect("the nested directories");
    fs::write(scratch.path().join("a/b/deep.txt"), "x").expect("the deep file");
    fs::write(scratch.path().join("top.txt"), "y").expect("the top file");

    let query = Query::target("file").with(Selector::field(
        "root",
        Value::Path(Arc::from(scratch.path())),
    ));
    let collected = drain(provider().snapshot(&query).expect("a snapshot")).await;

    let names: Vec<String> = records(&collected)
        .iter()
        .filter_map(|record| record.get("name")?.as_str().ok().map(str::to_owned))
        .collect();
    assert!(
        names.iter().any(|name| name == "deep.txt"),
        "the walk descends without a --recursive nobody can spell, got {names:?}"
    );
    assert!(
        names.iter().any(|name| name == "top.txt"),
        "the walk reports every level, got {names:?}"
    );
}

fn read_query(path: &Path) -> Query {
    Query::target("file")
        .with(path_selector(path))
        .for_verb("read")
}

#[tokio::test]
async fn should_refuse_to_read_a_device_or_a_file_larger_than_one_value_may_hold() {
    // #322: `read file` turns a whole file into one value, so it reads at most the byte budget one
    // global operation may hold (v0.4.1 §22.2), and refuses a device, whose content has no end.
    // `/dev/null` first: without the bound the old read of it succeeds and the test stops there,
    // before it reaches `/dev/zero`, which an unbounded read would fill memory from.
    for device in ["/dev/null", "/dev/zero"] {
        let collected = drain(
            provider()
                .snapshot(&read_query(Path::new(device)))
                .expect("a read stream"),
        )
        .await;
        assert!(
            collected.values().is_empty(),
            "{device}: nothing is read from a device"
        );
        assert_eq!(
            collected
                .errors()
                .iter()
                .map(|error| error.code())
                .collect::<Vec<_>>(),
            [ono_core::ErrorCode::ProviderUnsupported],
            "{device}: refused with a structured error"
        );
    }

    let scratch = tempfile::tempdir().expect("a scratch directory");
    // Sparse: past the bound without writing a byte of it.
    let large = scratch.path().join("large.bin");
    fs::File::create(&large)
        .and_then(|file| file.set_len(ono_value::MATERIALIZE_MAX_BYTES + 1))
        .expect("a sparse file one byte past the bound");
    let collected = drain(provider().snapshot(&read_query(&large)).expect("a stream")).await;
    assert!(
        collected.values().is_empty(),
        "nothing of a file past the bound is held"
    );
    assert_eq!(
        collected
            .errors()
            .iter()
            .map(|error| error.code())
            .collect::<Vec<_>>(),
        [ono_core::ErrorCode::ResourceByteLimit],
        "a file past the bound is refused as a byte limit"
    );

    // A file within the bound reads as it always did, and so does a FIFO a writer fills: a
    // script that waits on one is reading a file, not a device.
    let small = scratch.path().join("small.txt");
    fs::write(&small, b"hello\n").expect("a small file");
    let collected = drain(provider().snapshot(&read_query(&small)).expect("a stream")).await;
    assert_eq!(
        collected.values(),
        [Value::Bytes(b"hello\n".to_vec().into())]
    );

    let fifo = scratch.path().join("gate");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).expect("a FIFO");
    let writer = {
        let fifo = fifo.clone();
        std::thread::spawn(move || fs::write(fifo, b"go\n").expect("the writer fills the FIFO"))
    };
    let collected = drain(provider().snapshot(&read_query(&fifo)).expect("a stream")).await;
    writer.join().expect("the writer finished");
    assert_eq!(collected.values(), [Value::Bytes(b"go\n".to_vec().into())]);
}

/// The next value of a live stream, or a panic naming what was being waited for.
async fn next_value(stream: &mut ono_pipeline::ValueStream, waiting_for: &str) -> Value {
    match tokio::time::timeout(Duration::from_secs(10), stream.recv()).await {
        Ok(Some(ono_pipeline::StreamEvent::Value(value))) => value,
        Ok(Some(ono_pipeline::StreamEvent::Failure(error))) => {
            panic!("the tail failed while waiting for {waiting_for}: {error:?}")
        }
        Ok(None) => panic!("the tail ended while waiting for {waiting_for}"),
        Err(_) => panic!("nothing arrived within ten seconds while waiting for {waiting_for}"),
    }
}

/// The text of a tailed line, which is a string, or bytes when it is not UTF-8.
fn line_text(value: &Value) -> String {
    match value {
        Value::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        other => other
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|_| panic!("a tailed line is text, got {other:?}")),
    }
}

#[tokio::test]
async fn should_hold_at_most_a_bounded_part_of_a_line_and_deliver_a_flood_of_lines_in_order() {
    // #329: a follower holds an unterminated line only up to a bound, delivering what it holds
    // past it as a line of its own, and a burst of short lines is delivered whole and in order.
    const BOUND: usize = 1 << 20;
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let log = scratch.path().join("app.log");
    fs::write(&log, vec![b'a'; 3 * BOUND]).expect("a log ending in a long unterminated line");

    let query = Query::target("file")
        .with(path_selector(&log))
        .for_verb("tail")
        .option("lines", Value::Int(1));
    let mut stream = provider().snapshot(&query).expect("a tail stream");

    // The line has no end yet, and is three bounds long: it arrives as bounded parts. Waiting for
    // the first also means the tail has read the file as it was before anything is appended.
    let mut held = 0;
    while held < 3 * BOUND {
        let part = line_text(&next_value(&mut stream, "the parts of the long line").await);
        assert!(
            part.len() <= BOUND,
            "a part of {} bytes was held, past the bound",
            part.len()
        );
        assert!(
            part.bytes().all(|byte| byte == b'a'),
            "a part of the long line"
        );
        held += part.len();
    }
    assert_eq!(held, 3 * BOUND, "every byte of the long line was delivered");

    let mut appended = String::from("b\n");
    for index in 0..20_000 {
        appended.push_str(&format!("line-{index}\n"));
    }
    appended.push_str("end\n");
    {
        use std::io::Write as _;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .expect("the log opens for appending");
        file.write_all(appended.as_bytes())
            .expect("the burst is appended");
    }

    assert_eq!(
        line_text(&next_value(&mut stream, "the end of the long line").await),
        "b",
        "the long line's end arrives as the line after its last bounded part"
    );
    for index in 0..20_000 {
        assert_eq!(
            line_text(&next_value(&mut stream, "the burst").await),
            format!("line-{index}"),
            "the burst arrives whole and in order"
        );
    }
    assert_eq!(
        line_text(&next_value(&mut stream, "the last line").await),
        "end"
    );
}

fn tail_query(path: &Path) -> Query {
    Query::target("file")
        .with(path_selector(path))
        .for_verb("tail")
        .option("lines", Value::Int(1))
        .option("follow", Value::Bool(false))
}

#[tokio::test]
async fn should_refuse_to_tail_a_device_or_a_socket() {
    // #329 (Phase B review): `tail file` refuses what `read file` refuses, before opening it — a
    // device has no end to read back from, and opening some of them acts.
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let socket = scratch.path().join("socket");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).expect("a socket");
    for path in [Path::new("/dev/null"), Path::new("/dev/zero"), &socket] {
        let collected = drain(
            provider()
                .snapshot(&tail_query(path))
                .expect("a tail stream"),
        )
        .await;
        assert!(
            collected.values().is_empty(),
            "{}: nothing is tailed from it",
            path.display()
        );
        assert_eq!(
            collected
                .errors()
                .iter()
                .map(|error| error.code())
                .collect::<Vec<_>>(),
            [ono_core::ErrorCode::ProviderUnsupported],
            "{}: refused with a structured error",
            path.display()
        );
    }
}

#[tokio::test]
async fn should_keep_the_runtime_running_while_a_local_tail_waits_for_a_fifo_writer() {
    // #329 (Phase B review): a local `tail file` of a FIFO waits for its writer, as a script
    // expects, but it waits off the runtime. This test runs on a single-threaded runtime: a wait
    // on the runtime's own thread would stop the test itself, which the watchdog thread notices
    // before it lets the writer in.
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let fifo = scratch.path().join("gate");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).expect("a FIFO");
    let stalled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (progress, made) = std::sync::mpsc::channel::<()>();
    let writer = {
        let fifo = fifo.clone();
        let stalled = Arc::clone(&stalled);
        std::thread::spawn(move || {
            if made.recv_timeout(Duration::from_secs(10)).is_err() {
                stalled.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            fs::write(fifo, b"through-the-fifo\n").expect("the writer fills the FIFO");
        })
    };

    let stream = provider()
        .snapshot(&tail_query(&fifo))
        .expect("a tail stream");
    // The tail's task gets its turn here, and opens the FIFO.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = progress.send(());
    let collected = drain(stream).await;
    writer.join().expect("the writer finished");

    assert!(
        !stalled.load(std::sync::atomic::Ordering::SeqCst),
        "the runtime kept running while the tail waited for the FIFO's writer"
    );
    assert_eq!(
        collected.values(),
        [Value::string("through-the-fifo")],
        "the tail delivers what the writer wrote"
    );
}
