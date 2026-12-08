//! A permission whose scope is `runtime-derived` (K11P §19.3) is decided for the exact value at
//! its use and never stands as a grant for the whole family (ADR-1483): an install decides nothing
//! wider, a decision ahead of use must name the value, the broker holds every grant such a
//! permission minted to the values it names, and a store an earlier release wrote is brought to
//! that rule when it is read (ADR-1486).
//!
//! Everything runs the real binary against a scratch root, offline and unprivileged; the
//! destinations are loopback listeners the test owns, and each one counts the connections it
//! accepts, so "refused" means nothing arrived.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0913).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use serde_yaml_ng::Value;

mod support;
use support::{
    Destination, assert_refused_with, catalog, declared_manifest, items, kuang_shell as ono,
    last_json_document, lay_out,
};

const ECHO: &str = "dev.example.echo";

/// The `connect` command of the example runtime, declared so a `kuang-package/2` package may
/// spell it (the shared fixture's command list leaves it out).
const CONNECT: &str = "  - id: dev.example.echo.command.connect
    verb: get
    target: echo-connect
    summary: Open a brokered connection, send a line, and report what came back.
    output: stream<string>
    argument_mode: expression
    capabilities: [network.connect]
    risk: mutate
    examples:
      - get echo-connect --host 127.0.0.1 --port 1
";

/// A scratch root with the reference-shaped package in the local source and a catalog naming
/// it: `cluster-access` is `network.connect` scoped `runtime-derived`, install phase,
/// recommended; `login-helper` is `process.exec` scoped `runtime-derived`, just in time.
fn root() -> ono_testkit::Scratch {
    let scratch = ono_testkit::scratch();
    std::fs::create_dir_all(scratch.path().join("plugins")).expect("the plugin home");
    std::fs::create_dir_all(scratch.path().join("home")).expect("the home directory");
    let kubeconfig = format!("{}/.kube/config", scratch.path().join("home").display());
    let package = lay_out(
        &scratch.path().join("sources"),
        ECHO,
        &declared_manifest(ECHO, "echo", "0.1.0", &kubeconfig),
    );
    let commands = package.join("contributions/commands.yaml");
    let mut text = std::fs::read_to_string(&commands).expect("the commands");
    text.push_str(CONNECT);
    std::fs::write(&commands, text).expect("the commands");
    catalog(
        &scratch,
        "test",
        "test",
        &[(
            ECHO,
            "echo",
            "0.1.0",
            "git:https://example.invalid/echo#v0.1.0",
        )],
    );
    scratch
}

fn connect(home: &ono_testkit::Scratch, host: &str, port: u16) -> ono_testkit::Run {
    ono(
        home,
        &format!("echo:connect --host {host} --port {port} --send ping | to json"),
    )
}

/// The `network.connect` (or other) grants that stand for the package, as `get capability`
/// shows them.
fn standing(home: &ono_testkit::Scratch, capability: &str) -> Vec<Value> {
    let run = ono(
        home,
        &format!(
            "get capability --plugin {ECHO} | where capability == \"{capability}\" | where decision == \"allow\" | select scope permission | to json"
        ),
    );
    run.assert_success();
    items(&last_json_document(&run)).to_vec()
}

fn permission(home: &ono_testkit::Scratch, id: &str) -> Value {
    let run = ono(home, "get permission echo | to json");
    run.assert_success();
    items(&last_json_document(&run))
        .iter()
        .find(|row| row.get("id").and_then(Value::as_str) == Some(id))
        .cloned()
        .unwrap_or_else(|| panic!("a permission `{id}`, got {:?}", run.output()))
}

fn text<'a>(record: &'a Value, field: &str) -> &'a str {
    record
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("`{field}` is a string in {record:?}"))
}

// ---------------------------------------------------------------------------------------------
// Install: nothing wider than the value in use
// ---------------------------------------------------------------------------------------------

#[test]
fn should_install_ready_without_a_network_grant_when_the_permission_derives_its_scope_at_use() {
    let home = root();
    ono(&home, "install plugin echo --confirm").assert_success();
    assert_eq!(
        standing(&home, "network.connect"),
        Vec::<Value>::new(),
        "ADR-1483: an install decides no value, so it mints no network grant at all"
    );
    let ready = ono(&home, "get plugin echo | select readiness | to json");
    ready.assert_success();
    assert!(
        ready.stdout().contains("\"ready\""),
        "a permission decided at use does not hold the package back (ADR-0602 §2): {:?}",
        ready.output()
    );
}

#[test]
fn should_refuse_an_undecided_destination_with_the_exact_remedy_when_nobody_can_be_asked() {
    let home = root();
    let destination = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();
    let run = connect(&home, "127.0.0.1", destination.port);
    assert_refused_with(
        &run,
        "Ono-Sendai-K11304",
        "K11P §20.3: a script never assumes consent for a value nobody decided",
    );
    assert!(
        run.stderr().contains("--scope hosts=127.0.0.1")
            && run
                .stderr()
                .contains(&format!("--scope ports={}", destination.port)),
        "the remedy names the exact destination: {:?}",
        run.stderr()
    );
    assert_eq!(destination.reached(), 0, "nothing was connected");
}

#[test]
fn should_connect_to_exactly_the_destination_a_decision_names() {
    let home = root();
    let decided = Destination::open();
    let other = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();
    ono(
        &home,
        &format!(
            "set permission echo cluster-access --decision allow --scope hosts=127.0.0.1 --scope ports={}",
            decided.port
        ),
    )
    .assert_success();
    let run = connect(&home, "127.0.0.1", decided.port);
    run.assert_success();
    assert!(run.stdout().contains("pong"), "{:?}", run.output());
    let refused = connect(&home, "127.0.0.1", other.port);
    assert_refused_with(
        &refused,
        "Ono-Sendai-K11304",
        "another port is another question about a runtime-derived permission (ADR-1483 §3)",
    );
    assert_eq!(other.reached(), 0, "the undecided port was never reached");
}

// ---------------------------------------------------------------------------------------------
// Deciding ahead of use: a value, or nothing
// ---------------------------------------------------------------------------------------------

#[test]
fn should_refuse_to_decide_a_runtime_derived_permission_ahead_without_a_concrete_scope() {
    let home = root();
    let destination = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();

    let unscoped = ono(
        &home,
        "set permission echo cluster-access --decision allow --confirm",
    );
    assert_refused_with(
        &unscoped,
        "Ono-Sendai-K11308",
        "a confirmation is not a scope (ADR-1483 §4)",
    );
    assert!(
        unscoped.stderr().contains("hosts") && unscoped.stderr().contains("ports"),
        "the refusal names the keys to give: {:?}",
        unscoped.stderr()
    );

    let half = ono(
        &home,
        "set permission echo cluster-access --decision allow --scope hosts=127.0.0.1 --confirm",
    );
    assert_refused_with(
        &half,
        "Ono-Sendai-K11308",
        "a host without a port is not a destination",
    );
    assert!(half.stderr().contains("ports"), "{:?}", half.stderr());

    let run = connect(&home, "127.0.0.1", destination.port);
    assert_refused_with(
        &run,
        "Ono-Sendai-K11304",
        "nothing was decided by either attempt",
    );
    assert_eq!(destination.reached(), 0);
}

#[test]
fn should_refuse_to_decide_a_helper_ahead_without_naming_the_program() {
    let home = root();
    ono(&home, "install plugin echo --confirm").assert_success();
    let refused = ono(
        &home,
        "set permission echo login-helper --decision allow --confirm",
    );
    assert_refused_with(
        &refused,
        "Ono-Sendai-K11308",
        "never unrestricted process execution on a confirmation (ADR-1483 §4)",
    );
    let marker = home.path().join("home/ran");
    ono_testkit::executable_script(
        &home.path().join("home"),
        "anything",
        &format!("#!/bin/sh\ntouch {}\n", marker.display()),
    );
    let run = ono(
        &home,
        &format!(
            "echo:exec --program {} | to json",
            home.path().join("home/anything").display()
        ),
    );
    assert_refused_with(&run, "Ono-Sendai-K11304", "the program was never decided");
    assert!(!marker.exists(), "the program never ran");
}

// ---------------------------------------------------------------------------------------------
// What `get permission` says
// ---------------------------------------------------------------------------------------------

#[test]
fn should_show_a_runtime_derived_permission_as_asked_at_first_use_until_a_value_is_decided() {
    let home = root();
    ono(&home, "install plugin echo --confirm").assert_success();
    let shown = permission(&home, "cluster-access");
    assert_eq!(text(&shown, "state"), "ask", "{shown:?}");
    assert_eq!(text(&shown, "when"), "when-needed", "{shown:?}");
    assert!(
        text(&shown, "scope").contains("first use"),
        "the scope says when the value is decided: {shown:?}"
    );

    ono(
        &home,
        "set permission echo cluster-access --decision allow --scope hosts=127.0.0.1 --scope ports=8443",
    )
    .assert_success();
    let shown = permission(&home, "cluster-access");
    assert_eq!(text(&shown, "state"), "allowed", "{shown:?}");
    assert!(
        text(&shown, "scope").contains("127.0.0.1") && text(&shown, "scope").contains("8443"),
        "once decided, the scope shown is the one the broker enforces: {shown:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// A store an earlier release wrote (ADR-1486)
// ---------------------------------------------------------------------------------------------

fn policy_store(home: &ono_testkit::Scratch) -> std::path::PathBuf {
    home.path().join("config/ono/kuang/policy.yaml")
}

/// Rewrites the store the way 0.9.0 left it after `install plugin echo --confirm` and
/// `set permission echo login-helper --decision allow --confirm`: both runtime-derived grants
/// with no scope, beside the legitimate ones the same install made.
fn as_an_earlier_release_left_it(home: &ono_testkit::Scratch) {
    let path = policy_store(home);
    let mut store: Value =
        serde_yaml_ng::from_str(&std::fs::read_to_string(&path).expect("the store")).expect("yaml");
    let plugin = store
        .get_mut("plugins")
        .and_then(|plugins| plugins.get_mut(ECHO))
        .and_then(Value::as_mapping_mut)
        .expect("the package's grants");
    plugin.insert(
        Value::from("network.connect"),
        serde_yaml_ng::from_str(
            "{decision: allow, permission: cluster-access, profile: recommended}",
        )
        .expect("yaml"),
    );
    plugin.insert(
        Value::from("process.exec"),
        serde_yaml_ng::from_str("{decision: allow, permission: login-helper}").expect("yaml"),
    );
    std::fs::write(&path, serde_yaml_ng::to_string(&store).expect("yaml")).expect("the store");
}

fn entry(home: &ono_testkit::Scratch, capability: &str) -> Option<Value> {
    let store: Value =
        serde_yaml_ng::from_str(&std::fs::read_to_string(policy_store(home)).expect("the store"))
            .expect("yaml");
    store
        .get("plugins")
        .and_then(|plugins| plugins.get(ECHO))
        .and_then(|plugin| plugin.get(capability))
        .cloned()
}

#[test]
fn should_retire_the_unscoped_runtime_derived_grants_an_earlier_release_stored() {
    let home = root();
    let destination = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();
    as_an_earlier_release_left_it(&home);
    let kept_read = entry(&home, "filesystem.read").expect("a concrete grant to keep");
    let kept_secret = entry(&home, "secret.use").expect("an intentionally unscoped grant to keep");

    let run = connect(&home, "127.0.0.1", destination.port);
    assert_refused_with(
        &run,
        "Ono-Sendai-K11304",
        "a stored grant for no value is no grant (ADR-1483 §5, ADR-1486)",
    );
    assert_eq!(destination.reached(), 0);
    let marker = home.path().join("home/ran");
    ono_testkit::executable_script(
        &home.path().join("home"),
        "anything",
        &format!("#!/bin/sh\ntouch {}\n", marker.display()),
    );
    let exec = ono(
        &home,
        &format!(
            "echo:exec --program {} | to json",
            home.path().join("home/anything").display()
        ),
    );
    assert_refused_with(&exec, "Ono-Sendai-K11304", "nor for programs");
    assert!(!marker.exists());

    assert_eq!(
        entry(&home, "network.connect"),
        None,
        "retired from the store"
    );
    assert_eq!(entry(&home, "process.exec"), None, "retired from the store");
    assert_eq!(
        entry(&home, "filesystem.read"),
        Some(kept_read),
        "a concrete grant survives unchanged"
    );
    assert_eq!(
        entry(&home, "secret.use"),
        Some(kept_secret),
        "an unscoped grant of a template that asks unscoped is a decision, and survives"
    );
    let audit = ono(
        &home,
        &format!("get audit --plugin {ECHO} | where action == \"capability.revoke\" | to json"),
    );
    audit.assert_success();
    assert!(
        audit
            .stdout()
            .contains("migration:runtime-derived-unresolved"),
        "the retirement is in the trail: {:?}",
        audit.output()
    );
    let before = std::fs::read_to_string(policy_store(&home)).expect("the store");
    ono(&home, "get permission echo | count").assert_success();
    assert_eq!(
        std::fs::read_to_string(policy_store(&home)).expect("the store"),
        before,
        "a second read finds nothing to retire"
    );
}

#[test]
fn should_keep_a_concrete_runtime_derived_grant_an_earlier_release_stored() {
    let home = root();
    let destination = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();
    let path = policy_store(&home);
    let mut store: Value =
        serde_yaml_ng::from_str(&std::fs::read_to_string(&path).expect("the store")).expect("yaml");
    store
        .get_mut("plugins")
        .and_then(|plugins| plugins.get_mut(ECHO))
        .and_then(Value::as_mapping_mut)
        .expect("the package's grants")
        .insert(
            Value::from("network.connect"),
            serde_yaml_ng::from_str(&format!(
                "{{decision: allow, permission: cluster-access, scope: {{hosts: [127.0.0.1], ports: ['{}']}}}}",
                destination.port
            ))
            .expect("yaml"),
        );
    std::fs::write(&path, serde_yaml_ng::to_string(&store).expect("yaml")).expect("the store");
    let run = connect(&home, "127.0.0.1", destination.port);
    run.assert_success();
    assert!(run.stdout().contains("pong"), "{:?}", run.output());
    assert!(entry(&home, "network.connect").is_some(), "kept");
}

// ---------------------------------------------------------------------------------------------
// The component tier: the broker is the package's only way out
// ---------------------------------------------------------------------------------------------

#[test]
fn should_hold_a_component_package_to_the_destination_decided_at_use() {
    let component = match support::component_fixture() {
        Ok(path) => path,
        Err(why) => {
            ono_testkit::skipped(ono_testkit::SkipReason::ExternalToolUnavailable, &why);
            return;
        }
    };
    let home = root();
    let decided = Destination::open();
    let other = Destination::open();
    // Placed by hand rather than installed: the component tier, the same permissions.
    let source = home.path().join("sources").join(ECHO);
    let placed = home.path().join("plugins").join(ECHO);
    std::fs::create_dir_all(placed.join("runtime")).expect("the runtime directory");
    std::fs::create_dir_all(placed.join("contributions")).expect("the contributions");
    let manifest = std::fs::read_to_string(source.join("manifest.yaml"))
        .expect("the manifest")
        .replace("kind: native-process", "kind: wasm-component")
        .replace("entry: runtime/echo", "entry: runtime/echo.wasm");
    std::fs::write(placed.join("manifest.yaml"), manifest).expect("the manifest");
    std::fs::copy(
        source.join("contributions/commands.yaml"),
        placed.join("contributions/commands.yaml"),
    )
    .expect("the contributions");
    std::fs::copy(&component, placed.join("runtime/echo.wasm")).expect("the component");
    let compiled = std::process::Command::new(
        ono_testkit::ono_binary()
            .parent()
            .expect("the target directory")
            .join("kuang-compile"),
    )
    .arg(placed.join("runtime/echo.wasm"))
    .env("XDG_CACHE_HOME", home.path().join("cache"))
    .output()
    .expect("kuang-compile runs");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let run = connect(&home, "127.0.0.1", decided.port);
    assert_refused_with(
        &run,
        "Ono-Sendai-K11304",
        "undecided under the component tier too",
    );
    ono(
        &home,
        &format!(
            "set permission echo cluster-access --decision allow --scope hosts=127.0.0.1 --scope ports={}",
            decided.port
        ),
    )
    .assert_success();
    let run = connect(&home, "127.0.0.1", decided.port);
    run.assert_success();
    assert!(run.stdout().contains("pong"), "{:?}", run.output());
    let refused = connect(&home, "127.0.0.1", other.port);
    assert_refused_with(
        &refused,
        "Ono-Sendai-K11304",
        "another port, another question",
    );
    assert_eq!(other.reached(), 0);
    let tier = ono(&home, "get plugin echo | select execution_tier | to json");
    assert!(tier.stdout().contains("wasm"), "{:?}", tier.output());
}

// ---------------------------------------------------------------------------------------------
// Review fixes: an answer covers only what was asked (S-1); a stale permission is retired (S-5)
// ---------------------------------------------------------------------------------------------

#[test]
fn should_grant_an_answer_for_the_capability_asked_and_nothing_else_the_permission_maps() {
    // A just-in-time permission mapping two families that share a scope key (`paths`), both
    // runtime-derived: the answer about a read says nothing about watching (review S-1).
    let home = root();
    let source = home.path().join("sources").join(ECHO);
    let manifest = source.join("manifest.yaml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    let text = text
        .replacen(
            "    - process.exec\nnetwork:",
            "    - process.exec\n    - filesystem.watch\nnetwork:",
            1,
        )
        .replacen(
            "permissions: [cluster-access, kubeconfig-read, credential-use, spatial-relations]\n    operate",
            "permissions: [cluster-access, credential-use, spatial-relations]\n    operate",
            1,
        )
        .replacen(
            "        - capability: process.exec\n          scope: runtime-derived\n",
            "        - capability: filesystem.read\n          scope: runtime-derived\n        - capability: filesystem.watch\n          scope: runtime-derived\n",
            1,
        );
    assert!(
        text.contains("capability: filesystem.watch"),
        "the fixture changed as meant"
    );
    std::fs::write(&manifest, text).expect("the manifest");
    let commands = source.join("contributions/commands.yaml");
    let mut contributions = std::fs::read_to_string(&commands).expect("the commands");
    contributions.push_str(
        "  - id: dev.example.echo.command.read-file
    verb: get
    target: echo-file
    summary: Read a file through the host.
    output: stream<string>
    argument_mode: expression
    capabilities: [filesystem.read]
    examples:
      - get echo-file --path /etc/hostname
",
    );
    std::fs::write(&commands, contributions).expect("the commands");
    ono(&home, "install plugin echo --confirm").assert_success();
    let note = home.path().join("home/note.txt");
    std::fs::write(&note, "noted\n").expect("a file to read");

    let mut executor = ono_process::Executor::detached();
    let root = home.path();
    let command = ono_process::Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env(
            "ONO_PLUGIN_PATH",
            root.join("plugins").display().to_string(),
        )
        .env(
            "ONO_PLUGIN_SOURCES",
            root.join("sources").display().to_string(),
        )
        .env(
            "ONO_SYSTEM_CONFIG_DIR",
            root.join("system").display().to_string(),
        )
        .env("HOME", root.join("home").display().to_string())
        .env("XDG_STATE_HOME", root.join("state").display().to_string())
        .env("XDG_CONFIG_HOME", root.join("config").display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            root.join("config/ono").display().to_string(),
        )
        .current_dir(root.join("home"));
    let mut session = executor
        .run_pty(&command, ono_process::WindowSize::new(24, 160))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    support::read_until(&mut session, ">", std::time::Duration::from_secs(20));
    session
        .write_all(format!("echo:read-file --path {} | to json\n", note.display()).as_bytes())
        .expect("typed");
    let asked = support::read_until(
        &mut session,
        "Allow this?",
        std::time::Duration::from_secs(20),
    );
    assert!(
        asked.contains("note.txt"),
        "the exact path is shown: {asked:?}"
    );
    session.write_all(b"a\n").expect("answered");
    support::read_until(&mut session, "noted", std::time::Duration::from_secs(20));
    session.write_all(b"exit\n").expect("left");

    assert_eq!(
        standing(&home, "filesystem.watch"),
        Vec::<Value>::new(),
        "an answer about reading a file grants no watching of it"
    );
    assert_eq!(
        standing(&home, "filesystem.read").len(),
        1,
        "the read was granted"
    );
}

#[test]
fn should_retire_a_stored_unscoped_grant_whose_permission_the_package_no_longer_declares() {
    // Review S-5: a grant minted by a permission an earlier version declared cannot be
    // classified, and fails closed when it names no concrete value.
    let home = root();
    let destination = Destination::open();
    ono(&home, "install plugin echo --confirm").assert_success();
    let path = policy_store(&home);
    let mut store: Value =
        serde_yaml_ng::from_str(&std::fs::read_to_string(&path).expect("the store")).expect("yaml");
    store
        .get_mut("plugins")
        .and_then(|plugins| plugins.get_mut(ECHO))
        .and_then(Value::as_mapping_mut)
        .expect("the package's grants")
        .insert(
            Value::from("network.connect"),
            serde_yaml_ng::from_str("{decision: allow, permission: cluster-access-v0}")
                .expect("yaml"),
        );
    std::fs::write(&path, serde_yaml_ng::to_string(&store).expect("yaml")).expect("the store");
    let run = connect(&home, "127.0.0.1", destination.port);
    assert_refused_with(
        &run,
        "Ono-Sendai-K11304",
        "a stale grant for no value is retired",
    );
    assert_eq!(destination.reached(), 0);
    assert_eq!(entry(&home, "network.connect"), None);
}

// ---------------------------------------------------------------------------------------------
// Architecture review: the install dialogue, readiness and refusals say what is decided
// ---------------------------------------------------------------------------------------------

/// Rewrites the source manifest of `home` through `edit`.
fn edit_manifest(home: &ono_testkit::Scratch, edit: impl FnOnce(String) -> String) {
    let manifest = home.path().join("sources").join(ECHO).join("manifest.yaml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    let edited = edit(text.clone());
    assert_ne!(edited, text, "the fixture changed as meant");
    std::fs::write(&manifest, edited).expect("the manifest");
}

#[test]
fn should_list_a_runtime_derived_permission_as_asked_when_needed_in_the_install_dialogue() {
    // A-2: the install grants nothing for it, so the dialogue must not say it does.
    let home = root();
    let mut executor = ono_process::Executor::detached();
    let root = home.path();
    let command = ono_process::Command::new(ono_testkit::ono_binary())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env(
            "ONO_PLUGIN_PATH",
            root.join("plugins").display().to_string(),
        )
        .env(
            "ONO_PLUGIN_SOURCES",
            root.join("sources").display().to_string(),
        )
        .env(
            "ONO_SYSTEM_CONFIG_DIR",
            root.join("system").display().to_string(),
        )
        .env("HOME", root.join("home").display().to_string())
        .env("XDG_STATE_HOME", root.join("state").display().to_string())
        .env("XDG_CONFIG_HOME", root.join("config").display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            root.join("config/ono").display().to_string(),
        )
        .current_dir(root.join("home"));
    let mut session = executor
        .run_pty(&command, ono_process::WindowSize::new(40, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    support::read_until(&mut session, ">", std::time::Duration::from_secs(20));
    session.write_all(b"install plugin echo\n").expect("typed");
    let shown = support::read_until(
        &mut session,
        "access? [Y/n/details]",
        std::time::Duration::from_secs(20),
    );
    session.write_all(b"n\n").expect("answered");
    session.write_all(b"exit\n").expect("left");
    let granted = shown
        .split("Recommended access:")
        .nth(1)
        .and_then(|rest| rest.split("Asked only when needed:").next())
        .unwrap_or_default();
    let asked = shown
        .split("Asked only when needed:")
        .nth(1)
        .and_then(|rest| rest.split("Not granted:").next())
        .unwrap_or_default();
    assert!(
        !granted.contains("Connect to clusters"),
        "the install grants no destination, so it is not listed as granted: {shown:?}"
    );
    assert!(
        asked.contains("Connect to clusters"),
        "it is asked at first use: {shown:?}"
    );
}

#[test]
fn should_be_ready_when_an_install_permission_mixes_a_runtime_derived_and_a_concrete_grant() {
    let home = root();
    edit_manifest(&home, |text| {
        text.replacen(
            "        - capability: network.connect\n          scope: runtime-derived\n",
            "        - capability: network.connect\n          scope: runtime-derived\n        - capability: secret.use\n",
            1,
        )
    });
    ono(&home, "install plugin echo --confirm").assert_success();
    let ready = ono(&home, "get plugin echo | select readiness | to json");
    ready.assert_success();
    assert!(
        ready.stdout().contains("\"ready\""),
        "the concrete part is granted and the runtime-derived part waits for its use: {:?}",
        ready.output()
    );
    assert_eq!(standing(&home, "network.connect"), Vec::<Value>::new());
}

/// The fixture with an explicit permission over a family the broker cannot enforce a scope for.
fn with_explicit_runtime_derived(home: &ono_testkit::Scratch) {
    edit_manifest(home, |text| {
        text.replacen(
            "    - process.exec\nnetwork:",
            "    - process.exec\n    - provider.mutate\nnetwork:",
            1,
        )
        .replacen(
            "  requests:\n",
            "  requests:\n    - id: provider-change\n      kind: external-change\n      title: Change provider resources\n      phase: explicit\n      recommended: false\n      grants:\n        - capability: provider.mutate\n          scope: runtime-derived\n",
            1,
        )
    });
}

#[test]
fn should_not_call_an_explicit_runtime_derived_permission_asked_at_first_use() {
    let home = root();
    with_explicit_runtime_derived(&home);
    ono(&home, "install plugin echo --confirm").assert_success();
    let shown = permission(&home, "provider-change");
    assert_eq!(text(&shown, "state"), "denied", "{shown:?}");
    assert!(
        !text(&shown, "scope").contains("first use"),
        "an explicit permission is never asked at its use: {shown:?}"
    );
}

#[test]
fn should_say_a_runtime_derived_permission_the_broker_cannot_enforce_cannot_be_decided() {
    let home = root();
    with_explicit_runtime_derived(&home);
    ono(&home, "install plugin echo --confirm").assert_success();
    let refused = ono(
        &home,
        "set permission echo provider-change --decision allow --scope instances=kubernetes:prod --confirm",
    );
    assert_refused_with(
        &refused,
        "Ono-Sendai-K11308",
        "no scope of this family is a boundary",
    );
    assert!(
        !refused.stderr().contains("--scope instances=<value>"),
        "the remedy does not send the operator round the same refusal: {:?}",
        refused.stderr()
    );
    assert!(
        refused.stderr().contains("cannot enforce"),
        "it says why: {:?}",
        refused.stderr()
    );
}
