//! The host API domains a package reaches through the shell (spec §31.12; ADR-0567): the
//! context the session publishes, and the schemas the shell registers — pulled as a stream.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0925).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod support;

use ono_testkit::{Scratch, scratch};
use support::ono_with_packages_at_home as ono;

/// The example package, installed under `<scratch>/plugins`, requesting the read capabilities.
fn plugin_home(home: &Scratch) {
    home.write(
        "plugins/dev.example.echo/manifest.yaml",
        r#"format: kuang-package/1
package:
  id: dev.example.echo
  name: echo
  version: 0.1.0
  description: Emits what it is asked to emit.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: ">=11.1 <12"
  ono_language: ">=0.2"
  platforms: [linux-amd64, linux-arm64]
runtime:
  kind: native-process
  entry: runtime/echo
  memory_max: 64MiB
  cpu_budget: interactive
  startup: lazy
roles: [provider]
capabilities:
  optional:
    - context.read
    - schema.read
    - object.read
    - history.read
    - secret.use: {secrets: ["api-token"]}
    - process.exec: {programs: ["/bin/**", "/usr/bin/**"]}
    - network.connect: {hosts: ["127.0.0.1"], ports: ["*"]}
    - network.listen: {ports: ["*"]}
network:
  outbound: none
"#,
    );
    let binary = ono_testkit::ono_binary()
        .parent()
        .expect("the target directory")
        .join("kuang-example-plugin");
    let entry = home.path().join("plugins/dev.example.echo/runtime/echo");
    std::fs::create_dir_all(entry.parent().expect("a parent")).expect("the runtime directory");
    ono_testkit::executable_copy(&binary, &entry);
}

#[test]
fn should_tell_a_granted_package_where_the_session_stands_and_nothing_beyond_it() {
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        "grant capability context.read --plugin dev.example.echo | count; load plugin dev.example.echo; echo:context | to json",
    );
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains(&format!("\\\"cwd\\\":\\\"{}\\\"", home.path().display())),
        "the working directory the session stands in (spec §31.12); stdout {shown:?}"
    );
    assert!(
        shown.contains("\\\"interactive\\\":false") && shown.contains("\\\"link\\\":null"),
        "a `-c` run is not interactive and is on no link; stdout {shown:?}"
    );
    assert!(
        !shown.contains("HOME=") && !shown.contains("\\\"environment\\\""),
        "no environment reaches a package through the context; stdout {shown:?}"
    );
}

#[test]
fn should_stream_the_shells_schemas_to_a_granted_package() {
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        "grant capability schema.read --plugin dev.example.echo | count; load plugin dev.example.echo; echo:schemas --prefix ono.proc | to json",
    );
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains("\"ono.process/1\"") && shown.contains("\"ono.process-detail/1\""),
        "the core schemas under the prefix, pulled through streams.next; stdout {shown:?}"
    );
}

#[test]
fn should_refuse_the_context_to_a_package_without_the_grant() {
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        "load plugin dev.example.echo; echo:context | to json",
    );
    assert_ne!(run.status().code(), 0, "stdout {:?}", run.stdout());
    assert!(
        run.stderr().contains("Ono-Sendai-K11301"),
        "deny by default (spec §31.19); stderr {:?}",
        run.stderr()
    );
}

#[test]
fn should_stream_the_sessions_objects_to_a_granted_package_with_its_limit() {
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        "grant capability object.read --plugin dev.example.echo | count; load plugin dev.example.echo; echo:objects --target env --limit 2 | to json",
    );
    run.assert_success();
    let shown = run.stdout();
    let listed: Vec<&str> = shown
        .lines()
        .last()
        .unwrap_or_default()
        .split("\",\"")
        .collect();
    assert_eq!(
        listed.len(),
        2,
        "two env objects, the limit honoured through the stream; stdout {shown:?} stderr {:?}",
        run.stderr()
    );
}

#[test]
fn should_hand_a_granted_package_the_redacted_history_the_session_keeps() {
    let home = scratch();
    plugin_home(&home);
    home.write(
        "state/ono/history.jsonl",
        "{\"id\":\"h1\",\"at\":\"2026-09-03T10:00:00Z\",\"command\":\"get process\",\"cwd\":\"/\",\"status\":0,\"session\":\"s1\"}\n{\"id\":\"h2\",\"at\":\"2026-09-03T10:01:00Z\",\"command\":\"curl -H \\\"Authorization: Bearer sk-live-123\\\" https://x\",\"cwd\":\"/\",\"status\":0,\"session\":\"s1\"}\n",
    );
    let run = ono(
        &home,
        "grant capability history.read --plugin dev.example.echo | count; load plugin dev.example.echo; echo:history | to json",
    );
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains("get process"),
        "the history reaches the package; stdout {shown:?}"
    );
    assert!(
        !shown.contains("sk-live-123"),
        "a secret-bearing value reaches a package redacted (ADR-0015 T8); stdout {shown:?}"
    );
}

#[test]
fn should_say_the_shell_has_no_secret_store_and_record_the_attempt() {
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        r#"grant capability secret.use --plugin dev.example.echo --scope "secrets=api-token" | count; load plugin dev.example.echo; echo:secret --name api-token | to json; get audit --plugin dev.example.echo | where action == "secrets.request" | select result | to json"#,
    );
    let shown = run.stdout();
    assert!(
        !shown.contains("released"),
        "no handle is issued by a host without a secret store; stdout {shown:?}"
    );
    assert!(
        shown.contains(r#"{"result":"failed"}"#),
        "the refused request is in the trail with its outcome; stdout {shown:?} stderr {:?}",
        run.stderr()
    );
}

#[test]
fn should_run_a_program_for_a_granted_package_under_the_hosts_confinement() {
    let home = scratch();
    plugin_home(&home);
    // The check is against the resolved program (ADR-0015 T11), so the scope names where
    // `/bin/echo` really lives on this host.
    let echo = std::fs::canonicalize("/bin/echo").expect("/bin/echo exists");
    let bundle = echo.parent().expect("a directory").display().to_string();
    let run = ono(
        &home,
        &format!(
            r#"grant capability process.exec --plugin dev.example.echo --scope "programs={bundle}/**" | count; load plugin dev.example.echo; echo:exec --program /bin/echo --arguments "[\"through\", \"the\", \"broker\"]" | to json"#
        ),
    );
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains("\"stdout: through the broker\"") && shown.contains("\"exited: 0\""),
        "the program's lines and its exit status come back as a stream; stdout {shown:?} stderr {:?}",
        run.stderr()
    );
}

/// [`ono`], with the system temporary directory inside the scratch as well, so a test can
/// prepare what another user could have prepared there without touching the real one.
fn ono_with_temporary(home: &Scratch, script: &str) -> ono_testkit::Run {
    let at = |relative: &str| home.path().join(relative).display().to_string();
    std::fs::create_dir_all(home.path().join("tmp")).expect("the scratch temporary directory");
    ono_testkit::Shell::new()
        .args(["-c", script])
        .env("HOME", home.path().display().to_string())
        .env("XDG_CONFIG_HOME", at("config"))
        .env("XDG_STATE_HOME", at("state"))
        .env("ONO_PLUGIN_PATH", at("plugins"))
        .env("TMPDIR", at("tmp"))
        .cwd(home.path())
        .run()
}

/// The package's own directory under the state root, where its instance and the programs it
/// runs start (spec §31.31, ADR-1410).
fn private_work(home: &Scratch) -> std::path::PathBuf {
    home.path().join("state/ono/kuang/dev.example.echo/work")
}

/// `/usr/bin/env` as the broker resolves it, and the grant that covers it.
fn env_program() -> (std::path::PathBuf, String) {
    let env = std::fs::canonicalize("/usr/bin/env").expect("/usr/bin/env exists");
    let bundle = env.parent().expect("a directory").display().to_string();
    (env, format!("programs={bundle}/**"))
}

#[test]
fn should_run_a_program_in_the_packages_private_directory_rather_than_a_shared_temporary_one() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    let home = scratch();
    plugin_home(&home);
    // Where the host used to run every package's programs: a name anyone can predict, under the
    // shared temporary directory, prepared here in advance the way another user could have.
    let shared = home.path().join("tmp/ono-kuang-exec/dev.example.echo");
    std::fs::create_dir_all(&shared).expect("the prepared directory");
    for directory in [shared.as_path(), shared.parent().expect("its parent")] {
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o777))
            .expect("open to everyone");
    }
    std::fs::write(shared.join(".gitconfig"), "[core]\n").expect("a planted file");
    let (env, scope) = env_program();
    let env = env.display();

    let run = ono_with_temporary(
        &home,
        &format!(
            r#"grant capability process.exec --plugin dev.example.echo --scope "{scope}" | count; load plugin dev.example.echo; echo:exec --program {env} | to json; echo:exec --program {env} --arguments "[\"pwd\"]" | to json"#
        ),
    );

    run.assert_success();
    let shown = run.stdout();
    let private = private_work(&home);
    assert!(
        shown.contains(&format!("\"stdout: HOME={}\"", private.display())),
        "the program's HOME is the package's private directory (ADR-1410); stdout {shown:?} \
         stderr {:?}",
        run.stderr()
    );
    let started_in = std::fs::canonicalize(&private).expect("the private directory exists");
    assert!(
        shown.contains(&format!("\"stdout: {}\"", started_in.display())),
        "the program starts in the package's private directory; stdout {shown:?}"
    );
    assert!(
        !shown.contains("ono-kuang-exec"),
        "nothing of the shared temporary directory is used; stdout {shown:?}"
    );
    assert!(
        shown.contains("\"exited: 0\""),
        "process.exec still runs its program; stdout {shown:?}"
    );
    assert_eq!(
        std::fs::symlink_metadata(&private)
            .expect("the private directory")
            .mode()
            & 0o777,
        0o700,
        "only the user can enter the directory a program calls home"
    );
}

#[test]
fn should_refuse_to_run_a_program_when_the_private_directory_has_become_writable_by_others() {
    let home = scratch();
    plugin_home(&home);
    let (env, scope) = env_program();
    let env = env.display();
    let private = private_work(&home);

    // Loading makes the directory private; it is opened to everyone afterwards, between the
    // instance starting and the program being asked for.
    let run = ono_with_temporary(
        &home,
        &format!(
            r#"grant capability process.exec --plugin dev.example.echo --scope "{scope}" | count; load plugin dev.example.echo; /bin/chmod 777 {}; echo:exec --program {env} | to json"#,
            private.display()
        ),
    );

    assert!(
        !run.status().is_success(),
        "the program is not run; stdout {:?}",
        run.stdout()
    );
    assert!(
        !run.stdout().contains("HOME="),
        "nothing ran in the directory others can write; stdout {:?}",
        run.stdout()
    );
    assert!(
        run.stderr().contains("can be written by others"),
        "the refusal says why (ADR-1410); stderr {:?}",
        run.stderr()
    );
}

#[test]
fn should_broker_a_tcp_connection_for_a_granted_package() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        if let Ok((mut socket, _)) = listener.accept() {
            let mut buffer = [0u8; 64];
            if let Ok(count) = socket.read(&mut buffer) {
                // One write: the package reads one chunk, and two writes may arrive as two.
                let mut answer = b"pong: ".to_vec();
                answer.extend_from_slice(&buffer[..count]);
                let _ = socket.write_all(&answer);
            }
        }
    });
    let home = scratch();
    plugin_home(&home);
    let run = ono(
        &home,
        &format!(
            r#"grant capability network.connect --plugin dev.example.echo --scope "hosts=127.0.0.1" | count; load plugin dev.example.echo; echo:connect --host 127.0.0.1 --port {port} --send "ping" | to json"#
        ),
    );
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains("\"pong: ping\""),
        "the bytes went out and came back through the broker; stdout {shown:?} stderr {:?}",
        run.stderr()
    );
}

#[test]
fn should_broker_a_listener_for_a_granted_package_and_answer_its_first_peer() {
    use std::io::{Read, Write};
    // A free port, released again so the package can bind it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a port")
        .local_addr()
        .expect("addr")
        .port();
    let home = scratch();
    plugin_home(&home);
    let peer = std::thread::spawn(move || {
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Ok(mut socket) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                let _ = socket.write_all(b"hello\n");
                let mut reply = String::new();
                let _ = socket.read_to_string(&mut reply);
                return reply;
            }
        }
        String::new()
    });
    let run = ono(
        &home,
        &format!(
            r#"grant capability network.listen --plugin dev.example.echo --scope "ports={port}" | count; load plugin dev.example.echo; echo:listen --port {port} | to json"#
        ),
    );
    let reply = peer.join().expect("the peer thread");
    run.assert_success();
    let shown = run.stdout();
    assert!(
        shown.contains("\"heard: hello\""),
        "the package heard its peer through the broker; stdout {shown:?} stderr {:?}",
        run.stderr()
    );
    assert_eq!(reply.trim(), "ack: hello", "and the peer heard the package");
}

#[test]
fn should_deliver_a_programs_endless_line_in_bounded_pieces() {
    // #328: a program run for a package that writes a line without ever ending it — 200,000
    // bytes here — is not held whole by the shell: it arrives as pieces of at most 64 KiB, four
    // of them, and then the exit status.
    let home = scratch();
    plugin_home(&home);
    let head = std::fs::canonicalize("/usr/bin/head").expect("/usr/bin/head exists");
    let bundle = head.parent().expect("a directory").display().to_string();
    let run = ono(
        &home,
        &format!(
            r#"grant capability process.exec --plugin dev.example.echo --scope "programs={bundle}/**" | count; load plugin dev.example.echo; echo:exec --program {head} --arguments "[\"-c\", \"200000\", \"/dev/zero\"]" | count"#,
            head = head.display()
        ),
    );
    run.assert_success();
    assert_eq!(
        run.stdout().trim().lines().last(),
        Some("5"),
        "200,000 bytes without a line end arrive as four bounded pieces and the exit status; \
         stdout {:?} stderr {:?}",
        run.stdout(),
        run.stderr()
    );
}
