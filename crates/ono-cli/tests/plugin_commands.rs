//! Outcome tests for the KUANG/11 command surface the contract declares: `ono.plugin/2`
//! records that compose (spec §31.8), `find`/`inspect`/`install`/`remove`/
//! `unload`/`set`/`verify plugin` (spec §31.8, §31.9, §31.36, §31.81, `lifecycle.v1.yaml`), the
//! capability commands (spec §31.16–§31.19), the audit trail (spec §31.37), hot reload
//! (spec §31.72), and the assistant, model, finding and audit streams (spec §31.41–§31.52) —
//! `docs/contracts/commands/kuang.yaml` throughout.
//!
//! Everything runs the real binary against a scratch plugin home holding the SDK's example
//! package `dev.example.echo` (the fixture of `plugins.rs`), offline and unprivileged. What
//! `plugins.rs` already proves — discovery in the table render, `load plugin`, contributed
//! commands, adapter packs — is not repeated here.

// The core build of #127 leaves this tier out (ADR-0910, ADR-0925).
#![cfg(feature = "kuang")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::path::Path;

use serde_yaml_ng::Value;

mod support;
use support::{items, json, last_json_document, ono_with_plugins};

const ECHO: &str = "dev.example.echo";

/// The example package's manifest, as `plugins.rs` writes it, with the identity and the host
/// API range parameterised so a second package and a tampered one can be laid out the same way.
fn manifest(id: &str, name: &str, version: &str, kuang_api: &str) -> String {
    format!(
        r#"
format: kuang-package/1
package:
  id: {id}
  name: {name}
  version: {version}
  description: Emits what it is asked to emit.
  publisher: dev.example
  license: MIT
compatibility:
  kuang_api: "{kuang_api}"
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
    - clock.read
network:
  outbound: none
"#
    )
}

/// Lays out one package directory — manifest plus the built example plugin binary — under
/// `root/<id>`, the installed layout of ADR-0051.
fn lay_out_package(root: &Path, id: &str, name: &str, version: &str, kuang_api: &str) {
    let package = root.join(id);
    std::fs::create_dir_all(package.join("runtime")).expect("the runtime directory");
    std::fs::write(
        package.join("manifest.yaml"),
        manifest(id, name, version, kuang_api),
    )
    .expect("the manifest");
    let binary = ono_testkit::ono_binary()
        .parent()
        .expect("the target directory")
        .join("kuang-example-plugin");
    ono_testkit::executable_copy(&binary, &package.join("runtime/echo"));
}

/// A scratch root: `plugins/` is the plugin home (`ONO_PLUGIN_PATH`) holding the example
/// package as installed; `state/`, `config/` and `home/` keep every persisted byte inside the
/// scratch so two runs sharing the root share exactly the state a user's machine would.
fn plugin_home() -> ono_testkit::Scratch {
    let scratch = ono_testkit::scratch();
    lay_out_package(
        &scratch.path().join("plugins"),
        ECHO,
        "echo",
        "0.1.0",
        ">=11.1 <12",
    );
    scratch
}

/// The last `to json` line on stdout verbatim — for exact comparisons such as `[0]` and `[]`.
fn last_line(run: &ono_testkit::Run) -> &str {
    run.stdout()
        .lines()
        .rfind(|line| line.starts_with('['))
        .unwrap_or_else(|| panic!("a `to json` document on stdout, got {:?}", run.output()))
}

/// A value rendered as text, for substring checks on nested structure.
fn text(value: &Value) -> String {
    serde_yaml_ng::to_string(value).expect("a value renders")
}

fn field<'a>(record: &'a Value, name: &str) -> &'a Value {
    record
        .get(name)
        .unwrap_or_else(|| panic!("the record declares a field `{name}`, got {record:?}"))
}

fn str_field<'a>(record: &'a Value, name: &str) -> &'a str {
    field(record, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` is a string, got {record:?}"))
}

/// The single record a one-value stream renders as.
fn only<'a>(run: &'a ono_testkit::Run, value: &'a Value) -> &'a Value {
    let records = items(value);
    assert_eq!(
        records.len(),
        1,
        "exactly one value was expected, got {:?}",
        run.output()
    );
    &records[0]
}

fn assert_refused_with(run: &ono_testkit::Run, code: &str, why: &str) {
    assert!(
        !run.status().is_success(),
        "{why}: the run must not succeed, got {:?}",
        run.output()
    );
    assert!(
        run.stderr().contains(code),
        "{why}: expected {code}, got {:?}",
        run.stderr()
    );
}

// ---------------------------------------------------------------------------------------------
// `get plugin` as records — spec §31.8, `ono.plugin/2`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_emit_plugin_records_when_get_plugin_is_piped() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get plugin | to json");
    run.assert_success();
    let value = last_json_document(&run);
    let record = only(&run, &value);
    assert_eq!(
        str_field(record, "id"),
        ECHO,
        "plugin.v2: `id` is the publisher-namespaced package id (spec §31.5)"
    );
    assert_eq!(
        str_field(record, "version"),
        "0.1.0",
        "plugin.v2: `version`"
    );
    assert_eq!(
        str_field(record, "publisher"),
        "dev.example",
        "plugin.v2: `publisher` is the namespace the id begins with"
    );
    assert_eq!(
        str_field(record, "state"),
        "installed",
        "spec §31.8: an untouched package is `installed`, nothing of it has run"
    );
    let trust = str_field(record, "trust");
    assert!(
        ["local", "unknown", "untrusted"].contains(&trust),
        "spec §31.36: an unsigned local package is visibly untrusted, got {trust}"
    );
    assert_eq!(
        str_field(record, "execution_tier"),
        "native-confined",
        "plugin.v2: `runtime.kind: native-process` runs in the native-confined tier, the one field \
         that names it (v0.4.1 §17.2, ADR-0996)"
    );
    assert_eq!(
        str_field(record, "kuang_api"),
        ">=11.1 <12",
        "plugin.v2: `kuang_api` is the range the manifest declares"
    );
    assert!(
        field(record, "enabled").as_bool().is_some(),
        "plugin.v2: `enabled` is a required bool, got {record:?}"
    );
    assert_eq!(
        field(record, "jobs").as_i64(),
        Some(0),
        "plugin.v2: `jobs` counts running jobs; an unloaded package has none"
    );
    let source = str_field(record, "source");
    assert!(
        source.contains(&home.path().join("plugins").display().to_string()),
        "plugin.v2: `source` names where the artifact came from (spec §31.9); a directory in the plugin home is a path source, got {source}"
    );
    assert!(
        field(record, "loaded_at").is_null(),
        "plugin.v2: `loaded_at` is null while the package has never been loaded"
    );
}

#[test]
fn should_count_loaded_packages_before_and_after_load() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "get plugin | where state == \"loaded\" | count | to json; load plugin {ECHO} --grant clock.read; get plugin | where state == \"loaded\" | count | to json"
        ),
    );
    run.assert_success();
    let counts: Vec<String> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        counts,
        vec!["[0]".to_owned(), "[1]".to_owned()],
        "spec §31.8: `get plugin | where state == loaded` composes (kuang.yaml example) and sees the session's runtime states, got {:?}",
        run.output()
    );
}

/// Lays out the example package declaring `filesystem.read` beside `clock.read`: a class-B
/// capability nothing grants by default, where `clock.read` is extension-local and included
/// without a question (K11P §7, ADR-0600 §2).
fn lay_out_package_reading(root: &Path, id: &str, paths: &str) {
    lay_out_package(root, id, "echo", "0.1.0", ">=11.1 <12");
    let manifest = manifest(id, "echo", "0.1.0", ">=11.1 <12").replace(
        "    - clock.read\n",
        &format!("    - clock.read\n    - filesystem.read: {{paths: [\"{paths}\"]}}\n"),
    );
    std::fs::write(root.join(id).join("manifest.yaml"), manifest).expect("the manifest");
}

#[test]
fn should_report_degraded_when_an_optional_capability_was_denied_at_load() {
    let home = ono_testkit::scratch();
    lay_out_package_reading(&home.path().join("plugins"), ECHO, "/tmp/**");
    let run = ono_with_plugins(
        &home,
        &format!("load plugin {ECHO}; get plugin {ECHO} | select state degraded_reason | to json"),
    );
    run.assert_success();
    let value = last_json_document(&run);
    let record = only(&run, &value);
    assert_eq!(
        str_field(record, "state"),
        "degraded",
        "spec §31.8, §31.17: a denied optional capability degrades, it does not fail"
    );
    let reason = str_field(record, "degraded_reason");
    assert!(
        reason.contains("filesystem.read"),
        "plugin.v2: `degraded_reason` names the unavailable capability, got {reason:?}"
    );
}

#[test]
fn should_resolve_one_package_by_its_id_selector() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, &format!("get plugin {ECHO} | to json"));
    run.assert_success();
    let value = last_json_document(&run);
    let record = only(&run, &value);
    assert_eq!(str_field(record, "id"), ECHO, "kuang.yaml selector `id`");

    let miss = ono_with_plugins(&home, "get plugin dev.example.nosuch | to json");
    assert!(
        !miss.stdout().contains(ECHO),
        "kuang.yaml: the `id` selector resolves one package, not the whole set, got {:?}",
        miss.output()
    );
}

// ---------------------------------------------------------------------------------------------
// `inspect plugin` — spec §31.33, `ono.plugin-inspection/1`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_show_manifest_contributions_and_capability_requests_when_inspected() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, &format!("inspect plugin {ECHO} | to json"));
    run.assert_success();
    let value = last_json_document(&run);
    let record = only(&run, &value);
    assert_eq!(
        str_field(record, "origin"),
        "plugin",
        "plugin-inspection.v1: a package under the plugin home has origin `plugin`"
    );
    let manifest = field(record, "manifest");
    assert!(
        manifest.get("package").is_some() || manifest.get("format").is_some(),
        "plugin-inspection.v1: `manifest` is the parsed manifest record (spec §31.33), got {manifest:?}"
    );
    let contributions = text(field(record, "contributions"));
    assert!(
        contributions.contains("emit") && contributions.contains("clock"),
        "spec §31.33: `inspect plugin` shows registered contributions — the echo commands, got {contributions}"
    );
    let requests = items(field(record, "capability_requests"));
    let clock = requests
        .iter()
        .find(|request| request.get("capability").and_then(Value::as_str) == Some("clock.read"))
        .unwrap_or_else(|| {
            panic!("spec §31.17: the manifest's optional `clock.read` is a capability request, got {requests:?}")
        });
    assert_eq!(
        clock.get("class").and_then(Value::as_str),
        Some("optional"),
        "spec §31.17: the request carries its class"
    );
    assert!(
        field(record, "runtime").is_null(),
        "plugin-inspection.v1: `runtime` is null while the package is not loaded"
    );
    assert!(
        field(record, "memory_current").is_null(),
        "plugin-inspection.v1: resource use of an unloaded package is null, never zero (spec §35.3)"
    );
    assert_eq!(
        field(record, "restart_count").as_i64(),
        Some(0),
        "plugin-inspection.v1: `restart_count`"
    );
    assert!(
        field(record, "last_error").is_null(),
        "plugin-inspection.v1: no error has been recorded"
    );
    let verification = field(record, "verification");
    assert_eq!(
        verification.get("manifest").and_then(Value::as_str),
        Some("valid"),
        "plugin-inspection.v1: `verification` embeds the verification result"
    );
}

// ---------------------------------------------------------------------------------------------
// `find plugin` — spec §31.9, `ono.plugin-package/1`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_find_an_installed_package_without_loading_it() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        "find plugin echo | to json; get plugin | where state == \"loaded\" | count | to json",
    );
    run.assert_success();
    let lines: Vec<&str> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "two `to json` documents, got {:?}",
        run.output()
    );
    let found = json(lines[0]);
    let package = only(&run, &found);
    assert_eq!(
        str_field(package, "id"),
        ECHO,
        "plugin-package.v1: the search hit is the package in the configured source"
    );
    assert_eq!(
        str_field(package, "version"),
        "0.1.0",
        "plugin-package.v1: `version`"
    );
    assert_eq!(
        field(package, "installed").as_bool(),
        Some(true),
        "plugin-package.v1: `installed` says whether this version is already on disk"
    );
    assert_eq!(
        str_field(package, "signature"),
        "absent",
        "lifecycle.v1 verification: an unsigned package says so everywhere it appears"
    );
    assert_eq!(
        lines[1], "[0]",
        "kuang.yaml: `find plugin` executes no package (spec §31.9)"
    );
}

#[test]
fn should_find_an_uninstalled_package_in_a_path_source() {
    let home = plugin_home();
    let elsewhere = ono_testkit::scratch();
    lay_out_package(
        elsewhere.path(),
        "dev.example.other",
        "other",
        "0.3.0",
        ">=11.1 <12",
    );
    let run = ono_with_plugins(
        &home,
        &format!(
            "find plugin other --source path:{} | to json",
            elsewhere.path().display()
        ),
    );
    run.assert_success();
    let value = last_json_document(&run);
    let package = only(&run, &value);
    assert_eq!(
        str_field(package, "id"),
        "dev.example.other",
        "spec §31.9: `path:` is a core source scheme (lifecycle.v1 sources)"
    );
    assert_eq!(
        field(package, "installed").as_bool(),
        Some(false),
        "plugin-package.v1: a package only in a source is not installed"
    );
    assert!(
        str_field(package, "source").starts_with("path:"),
        "plugin-package.v1: `source` is the resolved reference"
    );
}

// ---------------------------------------------------------------------------------------------
// `verify plugin` — spec §31.36, `ono.verification-result/1`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_report_an_unsigned_local_package_as_compatible_when_verified() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, &format!("verify plugin {ECHO} | to json"));
    run.assert_success();
    let value = last_json_document(&run);
    let result = only(&run, &value);
    assert_eq!(
        str_field(result, "package"),
        ECHO,
        "verification-result.v1: `package`"
    );
    assert_eq!(
        str_field(result, "manifest"),
        "valid",
        "spec §31.36: the manifest satisfies manifest.v1's rules"
    );
    assert_eq!(
        str_field(result, "compatibility"),
        "compatible",
        "spec §31.62: `>=11.1 <12` includes this host's API"
    );
    assert_eq!(
        str_field(result, "signature"),
        "absent",
        "lifecycle.v1 verification: absent is not a failure"
    );
    assert!(
        ["valid", "unknown"].contains(&str_field(result, "integrity")),
        "spec §31.36: integrity answers whether the bytes are the referenced ones; a local directory is valid or unknown, never invalid, got {result:?}"
    );
    assert_eq!(
        str_field(result, "runtime"),
        "trusted-native",
        "spec §31.36: the tier is reported, never judged"
    );
    assert_eq!(
        items(field(result, "blocking_failures")).len(),
        0,
        "verification-result.v1: nothing blocks a valid local package"
    );
}

#[test]
fn should_report_incompatibility_when_the_kuang_api_range_excludes_the_host() {
    let home = plugin_home();
    home.write(
        format!("plugins/{ECHO}/manifest.yaml"),
        manifest(ECHO, "echo", "0.1.0", ">=99"),
    );
    let run = ono_with_plugins(&home, &format!("verify plugin {ECHO} | to json"));
    assert!(
        !run.status().is_success(),
        "lifecycle.v1 verification: a blocking check that fails is a failed verification, got {:?}",
        run.output()
    );
    let value = last_json_document(&run);
    let result = only(&run, &value);
    assert_eq!(
        str_field(result, "compatibility"),
        "incompatible",
        "spec §31.7, §31.62: `kuang_api: >=99` excludes every host that exists"
    );
    let blocking = text(field(result, "blocking_failures"));
    assert!(
        blocking.contains("compatib"),
        "verification-result.v1: `blocking_failures` names the check, got {blocking}"
    );
}

#[test]
fn should_refuse_to_load_an_incompatible_package() {
    let home = plugin_home();
    home.write(
        format!("plugins/{ECHO}/manifest.yaml"),
        manifest(ECHO, "echo", "0.1.0", ">=99"),
    );
    let run = ono_with_plugins(&home, &format!("load plugin {ECHO}"));
    assert!(
        !run.status().is_success(),
        "lifecycle.v1: a blocking check prevents load, got {:?}",
        run.output()
    );
    assert!(
        run.stderr().contains("Ono-Sendai-K11002"),
        "spec §31.79: package.incompatible is rendered `Ono-Sendai-K11002` (ADR-0022), folded into the global error model (ADR-0040 §3) rather than carried inside a provider.unsupported message, got {:?}",
        run.stderr()
    );
}

// ---------------------------------------------------------------------------------------------
// the piped forms: `get plugin | verify plugin`, `get plugin | load plugin` (ADR-0118)
// ---------------------------------------------------------------------------------------------

#[test]
fn should_verify_the_piped_packages_when_verify_plugin_follows_get_plugin() {
    // kuang.yaml `verify plugin`: input `null | stream<ono.plugin/2>` — each piped record is
    // verified as `verify plugin <id>` would.
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get plugin | verify plugin | to json");
    run.assert_success();
    let value = last_json_document(&run);
    let result = only(&run, &value);
    assert_eq!(
        str_field(result, "package"),
        ECHO,
        "verification-result.v1: the piped package is the one verified, got {result:?}"
    );
    assert_eq!(
        str_field(result, "compatibility"),
        "compatible",
        "the piped form answers exactly as the head form does"
    );
}

#[test]
fn should_load_the_piped_packages_when_load_plugin_follows_get_plugin() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        "get plugin | load plugin --grant clock.read; get plugin | where state == \"loaded\" | count | to json",
    );
    run.assert_success();
    assert_eq!(
        last_line(&run),
        "[1]",
        "kuang.yaml `load plugin`: the piped package is loaded, got {:?}",
        run.output()
    );
}

#[test]
fn should_name_the_plugin_record_it_reads_when_something_else_is_piped_into_load_plugin() {
    // kuang.yaml `load plugin` reads `ono.plugin` records from its input. The refusal says which
    // record it reads; since ADR-0996 that record is `ono.plugin/2`, so a refusal naming
    // `ono.plugin/1` would name a schema nothing produces any more.
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get process | take 1 | load plugin");
    assert!(!run.status().is_success(), "{:?}", run.output());
    assert!(
        run.stderr().contains("acts on ono.plugin records")
            && !run.stderr().contains("ono.plugin/1"),
        "the refusal names the record without a version nothing produces, got {:?}",
        run.stderr()
    );
}

#[test]
fn should_refuse_to_ask_when_no_assistant_is_named_after_get_assistant() {
    // kuang.yaml `ask assistant`: input `null | any` — the pipe is context, the assistant is
    // still selected explicitly (spec §7.1). Nothing loaded answers, and that is E0102, not a
    // claim that the command is unimplemented.
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get assistant | ask assistant");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0102",
        "the piped form gives the head form's structured refusal",
    );
    assert!(
        !run.stderr().contains("E0101"),
        "a declared, implemented command never claims to be unimplemented, got {:?}",
        run.stderr()
    );
}

// ---------------------------------------------------------------------------------------------
// `install plugin` — spec §31.9, lifecycle.v1 `install`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_install_a_package_from_a_path_reference_when_confirmed() {
    let home = plugin_home();
    let elsewhere = ono_testkit::scratch();
    lay_out_package(
        elsewhere.path(),
        "dev.example.other",
        "other",
        "0.3.0",
        ">=11.1 <12",
    );
    let reference = format!(
        "path:{}",
        elsewhere.path().join("dev.example.other").display()
    );
    let run = ono_with_plugins(
        &home,
        &format!("install plugin {reference} --confirm | to json"),
    );
    run.assert_success();
    let value = last_json_document(&run);
    let result = only(&run, &value);
    assert_eq!(
        str_field(result, "status"),
        "success",
        "kuang.yaml: `install plugin` answers an ono.action-result/1"
    );
    assert_eq!(
        field(result, "changed").as_bool(),
        Some(true),
        "action-result: something was installed"
    );

    // A second session sees the package: installation placed it in the plugin home
    // (ADR-0051: installed is a directory layout), not in the first session's memory.
    let listed = ono_with_plugins(
        &home,
        "get plugin | where id == \"dev.example.other\" | select id version state | to json",
    );
    listed.assert_success();
    let value = last_json_document(&listed);
    let record = only(&listed, &value);
    assert_eq!(
        str_field(record, "version"),
        "0.3.0",
        "the installed version"
    );
    assert_eq!(
        str_field(record, "state"),
        "installed",
        "spec §31.8: install runs no package code and grants nothing"
    );
}

#[test]
fn should_refuse_to_install_without_confirmation_in_a_script() {
    let home = plugin_home();
    let elsewhere = ono_testkit::scratch();
    lay_out_package(
        elsewhere.path(),
        "dev.example.other",
        "other",
        "0.3.0",
        ">=11.1 <12",
    );
    let reference = format!(
        "path:{}",
        elsewhere.path().join("dev.example.other").display()
    );
    let run = ono_with_plugins(&home, &format!("install plugin {reference}"));
    assert_refused_with(
        &run,
        "Ono-Sendai-E0701",
        "spec §17.4, §31.9: a script never waits for the install plan's prompt; without `--confirm` the answer is safety.confirmation_required",
    );
    assert!(
        !home.exists("plugins/dev.example.other/manifest.yaml"),
        "lifecycle.v1 install: the plan comes before any mutation; nothing was written"
    );
}

#[test]
fn should_refuse_to_install_a_version_that_is_already_installed() {
    let home = plugin_home();
    let elsewhere = ono_testkit::scratch();
    lay_out_package(elsewhere.path(), ECHO, "echo", "0.1.0", ">=11.1 <12");
    let reference = format!("path:{}", elsewhere.path().join(ECHO).display());
    let before = home.read(format!("plugins/{ECHO}/manifest.yaml"));
    let run = ono_with_plugins(&home, &format!("install plugin {reference} --confirm"));
    assert_refused_with(
        &run,
        "Ono-Sendai-E0303",
        "plugin.v1 identity is [id, version]; installing the same version again would overwrite it — io.already_exists, not a silent replace",
    );
    assert_eq!(
        home.read(format!("plugins/{ECHO}/manifest.yaml")),
        before,
        "the installed artifact is untouched"
    );
}

// ---------------------------------------------------------------------------------------------
// `unload plugin` — lifecycle.v1 `unload`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_withdraw_contributions_when_a_package_is_unloaded() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; unload plugin {ECHO} | to json; get plugin | where state == \"loaded\" | count | to json; echo:emit --count 3 | to json"
        ),
    );
    let lines: Vec<&str> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert!(
        lines.len() >= 2,
        "the unload result and the count, got {:?}",
        run.output()
    );
    let unload = json(lines[0]);
    let result = only(&run, &unload);
    assert_eq!(
        str_field(result, "status"),
        "success",
        "kuang.yaml: `unload plugin` streams ono.action-result/1"
    );
    assert_eq!(
        lines[1], "[0]",
        "lifecycle.v1 unload: the package returns to `enabled`, no runtime instance remains"
    );
    assert!(
        !run.stdout().contains("[1,2,3]"),
        "lifecycle.v1 unload: contributions are withdrawn, the command no longer runs, got {:?}",
        run.stdout()
    );
    assert!(
        !run.status().is_success() && run.stderr().contains("Ono-Sendai-E"),
        "ADR-0051: an unloaded package's namespace is a structured refusal, got {:?}",
        run.output()
    );
}

// ---------------------------------------------------------------------------------------------
// `set plugin` — spec §31.3, lifecycle.v1 `enable`/`disable`, on-disk state (spec §31.31)
// ---------------------------------------------------------------------------------------------

#[test]
fn should_disable_a_package_and_refuse_to_load_it() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "set plugin {ECHO} --enabled false | to json; get plugin {ECHO} | select enabled | to json"
        ),
    );
    run.assert_success();
    let lines: Vec<&str> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "two `to json` documents, got {:?}",
        run.output()
    );
    let set = json(lines[0]);
    assert_eq!(
        str_field(only(&run, &set), "status"),
        "success",
        "kuang.yaml: `set plugin` streams ono.action-result/1"
    );
    let plugin = json(lines[1]);
    assert_eq!(
        field(only(&run, &plugin), "enabled").as_bool(),
        Some(false),
        "plugin.v2: `enabled` reflects the setting (spec §31.3)"
    );

    let load = ono_with_plugins(
        &home,
        &format!(
            "set plugin {ECHO} --enabled false; load plugin {ECHO}; get plugin | where state == \"loaded\" | count | to json"
        ),
    );
    assert!(
        load.stderr().contains("Ono-Sendai-"),
        "lifecycle.v1: `load` is a transition from `enabled`; a disabled package refuses with a structured error, got {:?}",
        load.output()
    );
    assert_eq!(
        last_line(&load),
        "[0]",
        "a disabled package did not load, got {:?}",
        load.output()
    );
}

#[test]
fn should_persist_enablement_across_sessions() {
    let home = plugin_home();
    ono_with_plugins(&home, &format!("set plugin {ECHO} --enabled false")).assert_success();
    let later = ono_with_plugins(
        &home,
        &format!("get plugin {ECHO} | select enabled | to json"),
    );
    later.assert_success();
    let value = last_json_document(&later);
    assert_eq!(
        field(only(&later, &value), "enabled").as_bool(),
        Some(false),
        "spec §31.31, §31.8: enablement is management state on disk, not a session's memory"
    );
}

// ---------------------------------------------------------------------------------------------
// `remove plugin` — spec §31.81, lifecycle.v1 `remove`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_remove_the_package_directory_when_removed() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, &format!("remove plugin {ECHO} | to json"));
    run.assert_success();
    let value = last_json_document(&run);
    let result = only(&run, &value);
    assert_eq!(
        str_field(result, "status"),
        "success",
        "kuang.yaml: `remove plugin` streams ono.action-result/1"
    );
    assert_eq!(
        field(result, "changed").as_bool(),
        Some(true),
        "something was removed"
    );
    assert!(
        !home.exists(format!("plugins/{ECHO}/manifest.yaml")),
        "lifecycle.v1 remove: package versions are removed from the plugin home"
    );
    let listed = ono_with_plugins(&home, "get plugin | count | to json");
    listed.assert_success();
    assert_eq!(
        last_line(&listed),
        "[0]",
        "spec §31.81: the package is absent afterwards, got {:?}",
        listed.output()
    );
}

#[test]
fn should_unload_a_loaded_package_before_removing_it() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; remove plugin {ECHO} | to json; echo:emit --count 3 | to json"
        ),
    );
    assert!(
        run.stdout().contains("\"status\":\"success\""),
        "lifecycle.v1 remove: a loaded instance is unloaded first and the removal succeeds, got {:?}",
        run.output()
    );
    assert!(
        !run.stdout().contains("[1,2,3]"),
        "a removed package contributes nothing, got {:?}",
        run.stdout()
    );
    assert!(
        !home.exists(format!("plugins/{ECHO}/manifest.yaml")),
        "the package directory is gone"
    );
}

/// A session script that grants `filesystem.read`, removes the package with `flags`, reinstalls
/// it from `spare` with its minimal access and asks the reinstalled package to read `file`. A
/// class-B capability, because `clock.read` is extension-local and included whichever way the
/// package arrives; and the minimal profile, because a reinstall with recommended access would
/// decide `filesystem.read` anew — a reinstall asks again, and `--confirm` answers (K11P §7.1,
/// §22.3, ADR-0602).
fn removal_keeping(spare: &Path, flags: &str, file: &Path) -> String {
    format!(
        "load plugin {ECHO} --grant filesystem.read; remove plugin {ECHO}{flags}; \
         install plugin path:{spare} --access minimal --confirm; load plugin {ECHO}; \
         echo:read-file --path {file} | to json",
        spare = spare.join(ECHO).display(),
        file = file.display()
    )
}

#[test]
fn should_revoke_the_grants_of_a_removed_package_unless_asked_to_keep_them() {
    // kuang.yaml declares `--keep-grants` on `remove plugin`: "Retain the capability grants made
    // to it." A grant is made to one package (spec §31.18), so removing the package ends the
    // permission it held unless the user says otherwise — and a package that comes back must not
    // silently inherit what an earlier installation was allowed to do (spec §31.81).
    let spare = ono_testkit::scratch();
    let file = spare.path().join("readable.txt");
    std::fs::write(&file, "readable\n").expect("the file");
    let scope = format!("{}/**", spare.path().display());
    lay_out_package_reading(spare.path(), ECHO, &scope);
    let home = ono_testkit::scratch();
    lay_out_package_reading(&home.path().join("plugins"), ECHO, &scope);

    let removed = ono_with_plugins(&home, &removal_keeping(spare.path(), "", &file));
    assert!(
        !removed.status().is_success()
            && (removed.stderr().contains("capability.denied")
                || removed.stderr().contains("K11301")),
        "spec §31.81: the package was removed, so the grant it held ended with it and the \
         reinstalled package is denied the file; got {:?}",
        removed.output()
    );

    let home = ono_testkit::scratch();
    lay_out_package_reading(&home.path().join("plugins"), ECHO, &scope);
    let kept = ono_with_plugins(
        &home,
        &removal_keeping(spare.path(), " --keep-grants", &file),
    );
    assert!(
        kept.status().is_success() && kept.stdout().contains("[9]"),
        "`--keep-grants` retains the grants made to the package, so the file's nine bytes still \
         answer after it is reinstalled; got {:?}",
        kept.output()
    );
}

// ---------------------------------------------------------------------------------------------
// Capabilities — spec §31.16–§31.19, `ono.capability-grant/1`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_list_capability_definitions() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get capability | to json");
    run.assert_success();
    let text = text(&last_json_document(&run));
    assert!(
        text.contains("clock.read") && text.contains("process.exec"),
        "kuang.yaml: `get capability` shows capability definitions (docs/contracts/capabilities.yaml → kuang_capabilities), got {text}"
    );
}

#[test]
fn should_show_a_grant_made_at_load_for_the_package() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO} --grant clock.read; get capability --plugin {ECHO} | where capability == \"clock.read\" | to json"
        ),
    );
    run.assert_success();
    let value = last_json_document(&run);
    let grant = only(&run, &value);
    assert_eq!(
        str_field(grant, "decision"),
        "allow",
        "capability-grant.v1: `--grant` on the command line is an allow decision (ADR-0065)"
    );
    assert_eq!(
        str_field(grant, "class"),
        "optional",
        "spec §31.17: the manifest declares clock.read optional"
    );
    assert!(
        text(field(grant, "plugin")).contains(ECHO),
        "capability-grant.v1: `plugin` references the package, got {grant:?}"
    );
    assert_eq!(
        str_field(grant, "enforcement"),
        "broker",
        "spec §31.19: clock.read is broker-enforced"
    );
    assert!(
        ["session", "command", "once", "always"].contains(&str_field(grant, "duration")),
        "capability-grant.v1: `duration` is one of its enum values, got {grant:?}"
    );
}

#[test]
fn should_grant_and_revoke_a_capability_at_runtime() {
    let home = plugin_home();
    let granted = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; grant capability clock.read --plugin {ECHO} | to json; echo:clock | to json"
        ),
    );
    granted.assert_success();
    let lines: Vec<&str> = granted
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "the grant and the clock, got {:?}",
        granted.output()
    );
    let grant = json(lines[0]);
    let record = only(&granted, &grant);
    assert_eq!(
        str_field(record, "capability"),
        "clock.read",
        "capability-grant.v1"
    );
    assert_eq!(
        str_field(record, "decision"),
        "allow",
        "kuang.yaml: `grant capability` creates a scoped grant"
    );
    assert!(
        lines[1].contains("20"),
        "spec §31.16: the granted clock is readable — a timestamp was emitted, got {}",
        lines[1]
    );

    let revoked = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; grant capability clock.read --plugin {ECHO}; revoke capability clock.read --plugin {ECHO} | to json; echo:clock | to json"
        ),
    );
    assert!(
        revoked.stdout().contains("\"status\":\"success\""),
        "kuang.yaml: `revoke capability` streams ono.action-result/1, got {:?}",
        revoked.output()
    );
    assert!(
        !revoked.status().is_success()
            && (revoked.stderr().contains("capability.denied")
                || revoked.stderr().contains("K11301")),
        "spec §31.19: after revocation the broker denies the call (capability.denied), got {:?}",
        revoked.output()
    );
}

#[test]
fn should_record_the_scope_the_operator_named_on_the_grant() {
    // §31.19's precedence is "system deny > user deny > scoped grant > plugin request > default
    // deny": the operator's scope outranks the package's request, so it is the one the grant
    // carries and the one the broker checks. `--scope` is declared in kuang.yaml, and a declared
    // safety control that is read by nothing is the F13 defect class.
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "grant capability filesystem.read --plugin {ECHO} --scope 'paths=/var/log/**' | to json"
        ),
    );
    run.assert_success();
    let document = last_json_document(&run);
    let grant = only(&run, &document);
    let scope = text(field(grant, "scope"));
    assert!(
        scope.contains("paths") && scope.contains("/var/log/**"),
        "capability-grant.v1: `scope` carries the keys the operator named, got {scope}"
    );
}

#[test]
fn should_refuse_a_scope_key_the_capability_does_not_declare() {
    // §31.16: "A key the capability does not declare is invalid, not ignored", and a scope that
    // cannot be enforced MUST NOT be offered as if it were a security boundary.
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!("grant capability filesystem.read --plugin {ECHO} --scope units=nginx.service"),
    );
    assert_refused_with(
        &run,
        "Ono-Sendai-E0202",
        "spec §31.16: a scope key the capability does not declare is invalid",
    );
    assert!(
        run.stderr().contains("paths"),
        "the refusal names the keys `filesystem.read` does declare, got {:?}",
        run.stderr()
    );
}

#[test]
fn should_make_a_lease_that_expires_when_a_grant_is_given_a_span() {
    // §31.18: a grant prompt must state its duration, and §31.49 makes a grant with an expiry a
    // lease. kuang.yaml's own example is `--duration 1h`.
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!("grant capability clock.read --plugin {ECHO} --duration 1h | to json"),
    );
    run.assert_success();
    let document = last_json_document(&run);
    let grant = only(&run, &document);
    let expires = field(grant, "expires_at");
    assert!(
        !expires.is_null(),
        "capability-grant.v1: a grant with a span is a lease and carries `expires_at`, got \
         {grant:?}"
    );
    let granted_at = str_field(grant, "granted_at").to_owned();
    let expires_at = expires.as_str().unwrap_or_default().to_owned();
    assert!(
        expires_at > granted_at,
        "the window closes after it opens: granted {granted_at}, expires {expires_at}"
    );
}

#[test]
fn should_refuse_a_duration_the_broker_cannot_enforce() {
    // §31.18 lists the durations a grant SHOULD support. A word this broker cannot hold itself
    // to is refused by name rather than silently recorded as something else — a duration that
    // does nothing is the control this whole increment exists to remove.
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!("grant capability clock.read --plugin {ECHO} --duration fortnight"),
    );
    assert_refused_with(
        &run,
        "Ono-Sendai-E0201",
        "spec §31.18: a duration outside the vocabulary is refused",
    );
    assert!(
        run.stderr().contains("session") && run.stderr().contains("always"),
        "the refusal names the durations `grant capability` does take, got {:?}",
        run.stderr()
    );
}

#[test]
fn should_read_back_an_always_grant_in_a_later_session() {
    // §31.18: "'Always' grants MUST be inspectable and revocable." §31.19 asks for a policy
    // store kept apart from the packages so a package update cannot rewrite it. A grant the
    // shell forgets at exit is neither inspectable nor a policy.
    let home = plugin_home();
    ono_with_plugins(
        &home,
        &format!("grant capability clock.read --plugin {ECHO} --duration always"),
    )
    .assert_success();

    let later = ono_with_plugins(
        &home,
        &format!("get capability --plugin {ECHO} | where capability == \"clock.read\" | to json"),
    );
    later.assert_success();
    let document = last_json_document(&later);
    let grant = only(&later, &document);
    assert_eq!(
        str_field(grant, "decision"),
        "allow",
        "spec §31.19: the stored grant is the standing answer in a new session, got {grant:?}"
    );
    assert_eq!(
        str_field(grant, "duration"),
        "always",
        "capability-grant.v1: the duration it was made with is what it keeps"
    );
    assert_eq!(
        str_field(grant, "source"),
        "user-policy",
        "spec §31.19: a grant read out of the operator's policy came from that layer"
    );

    let used = ono_with_plugins(&home, &format!("load plugin {ECHO}; echo:clock | to json"));
    assert!(
        used.status().is_success(),
        "spec §31.19: the stored grant is what the broker enforces, got {:?}",
        used.output()
    );
}

#[test]
fn should_forget_a_stored_grant_when_it_is_revoked_in_a_later_session() {
    // §31.18: an "always" grant is revocable, and a revocation that only lasts until the shell
    // exits is not one.
    let home = plugin_home();
    ono_with_plugins(
        &home,
        &format!("grant capability clock.read --plugin {ECHO} --duration always"),
    )
    .assert_success();
    ono_with_plugins(
        &home,
        &format!("revoke capability clock.read --plugin {ECHO}"),
    )
    .assert_success();

    let later = ono_with_plugins(&home, &format!("load plugin {ECHO}; echo:clock"));
    assert!(
        !later.status().is_success()
            && (later.stderr().contains("capability.denied") || later.stderr().contains("K11301")),
        "spec §31.19: after revocation the broker denies the call in every later session, got \
         {:?}",
        later.output()
    );
}

#[test]
fn should_keep_the_audit_trail_across_sessions() {
    // §31.33 makes KUANG/11 itself observable and §31.37 makes capability-sensitive actions
    // auditable. A trail that dies with the process answers "what did that package do?" only
    // for as long as nobody has left the shell.
    let home = plugin_home();
    ono_with_plugins(
        &home,
        &format!("load plugin {ECHO}; grant capability clock.read --plugin {ECHO}; echo:clock"),
    )
    .assert_success();

    let later = ono_with_plugins(&home, "get audit | to json");
    later.assert_success();
    let document = last_json_document(&later);
    let events = items(&document);
    assert!(
        events
            .iter()
            .any(|event| str_field(event, "capability") == "clock.read"
                && str_field(event, "action") == "capability.grant"),
        "spec §31.37: the grant made in the earlier session is still in the trail, got {:?}",
        later.output()
    );
}

#[test]
fn should_refuse_to_grant_an_unknown_capability() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!("grant capability nosuch.thing --plugin {ECHO}"),
    );
    assert_refused_with(
        &run,
        "Ono-Sendai-E0102",
        "spec §31.16: a capability outside capabilities.yaml's kuang_capabilities is not a target the broker knows",
    );
}

// ---------------------------------------------------------------------------------------------
// Audit — spec §31.37, `ono.plugin-audit-event/1`
// ---------------------------------------------------------------------------------------------

#[test]
fn should_record_a_capability_use_in_the_audit_trail() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO} --grant clock.read; echo:clock; get audit --plugin {ECHO} | where capability == \"clock.read\" | to json"
        ),
    );
    run.assert_success();
    let value = last_json_document(&run);
    let events = items(&value);
    let used = events
        .iter()
        .find(|event| event.get("result").and_then(Value::as_str) == Some("success"))
        .unwrap_or_else(|| {
            panic!("spec §31.37: a capability-sensitive host call is audited with its result, got {events:?}")
        });
    assert!(
        text(field(used, "plugin")).contains(ECHO),
        "plugin-audit-event.v1: `plugin` names the package"
    );
    assert!(
        !str_field(used, "action").is_empty(),
        "plugin-audit-event.v1: `action` is the command or host call"
    );
    assert!(
        !str_field(used, "at").is_empty(),
        "plugin-audit-event.v1: `at` is a timestamp"
    );
    assert_eq!(
        str_field(used, "enforcement"),
        "broker",
        "plugin-audit-event.v1: the broker enforced clock.read"
    );
}

#[test]
fn should_record_a_denied_capability_use_in_the_audit_trail() {
    let home = plugin_home();
    // `filesystem.read` rather than `clock.read`: the clock is extension-local and included
    // without a question (K11P §7.1), so a denial needs a capability nothing includes.
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; echo:read-file --path /etc/hostname; get audit --plugin {ECHO} | where result == \"denied\" | to json"
        ),
    );
    let value = last_json_document(&run);
    let events = items(&value);
    assert!(
        events
            .iter()
            .any(|event| event.get("capability").and_then(Value::as_str) == Some("filesystem.read")),
        "spec §31.37: a denial is audited as `denied` with the capability that was refused, got {events:?}"
    );
}

#[test]
fn should_give_every_audit_event_an_identity_of_its_own() {
    // `ono.plugin-audit-event/1` declares `identity: [id]`, and §31.37 has a finding cite an
    // event by it. The host's own events and each package's are minted by different counters,
    // so an id has to say which trail it came from or two events claim to be one.
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!("load plugin {ECHO}; echo:clock; get audit | select id | to json"),
    );
    let document = last_json_document(&run);
    let ids: Vec<&str> = items(&document)
        .iter()
        .map(|record| str_field(record, "id"))
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        ids.len(),
        "plugin-audit-event.v1 identifies an event by `id`, got {ids:?}"
    );
    assert!(
        ids.len() > 1,
        "the load and the denial are two events, got {ids:?}"
    );
}

#[test]
fn should_filter_the_audit_trail_by_package() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO} --grant clock.read; echo:clock; get audit --plugin dev.example.nosuch | to json"
        ),
    );
    run.assert_success();
    assert_eq!(
        last_line(&run),
        "[]",
        "kuang.yaml: `--plugin` restricts to one package, got {:?}",
        run.output()
    );
}

#[test]
fn should_reject_an_unknown_field_on_the_audit_stream() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get audit | where plugn == \"x\"");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0202",
        "plugin-audit-event.v1 is the wired output schema, so a misspelt field is type.unknown_field",
    );
    assert!(
        run.stderr().contains("plugin"),
        "spec §43: the error suggests the field that exists, got {:?}",
        run.stderr()
    );
}

// ---------------------------------------------------------------------------------------------
// Hot reload — spec §31.72, lifecycle.v1 `hot_reload`; ADR-0065 §6 "re-loading replaces"
// ---------------------------------------------------------------------------------------------

#[test]
fn should_show_the_new_version_when_a_loaded_package_is_reloaded() {
    let home = plugin_home();
    let manifest_path = format!("plugins/{ECHO}/manifest.yaml");
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO}; get plugin {ECHO} | select version | to json; cp {stale} {live}; load plugin {ECHO}; get plugin {ECHO} | select version state | to json",
            stale = home
                .write(
                    "staged-manifest.yaml",
                    manifest(ECHO, "echo", "0.2.0", ">=11.1 <12")
                )
                .display(),
            live = home.path().join(&manifest_path).display(),
        ),
    );
    run.assert_success();
    let lines: Vec<&str> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "two `to json` documents, got {:?}",
        run.output()
    );
    assert!(
        lines[0].contains("0.1.0"),
        "the version before the reload, got {}",
        lines[0]
    );
    let after = json(lines[1]);
    let record = only(&run, &after);
    assert_eq!(
        str_field(record, "version"),
        "0.2.0",
        "spec §31.72: a stateless package with no jobs reloads immediately and its records show the reloaded manifest"
    );
    assert!(
        ["loaded", "degraded"].contains(&str_field(record, "state")),
        "lifecycle.v1 hot_reload: the reloaded instance is running, got {record:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Assistants, models, findings — spec §31.41–§31.52
// ---------------------------------------------------------------------------------------------

#[test]
fn should_report_no_assistants_when_none_is_loaded() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get assistant | to json");
    run.assert_success();
    assert_eq!(
        last_line(&run),
        "[]",
        "spec §31.42: an assistant is an object of a loaded assistant package; with none loaded the stream is empty, not unimplemented, got {:?}",
        run.output()
    );
}

#[test]
fn should_report_no_model_providers_when_none_is_configured() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get model | to json");
    run.assert_success();
    assert_eq!(
        last_line(&run),
        "[]",
        "spec §31.43: the operator configures providers; none configured is an empty stream, got {:?}",
        run.output()
    );
}

#[test]
fn should_report_a_structured_not_found_when_asking_an_unknown_assistant() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "ask assistant nobody \"hello\"");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0102",
        "spec §31.42, §7.1: the assistant is selected explicitly and an unknown one is resolve.target_not_found",
    );
    assert!(
        run.stderr().contains("nobody"),
        "the error names the assistant that was asked for, got {:?}",
        run.stderr()
    );
}

#[test]
fn should_refuse_an_autonomy_level_the_shell_does_not_define() {
    // Spec §31.48: "Assistant packages SHOULD declare supported autonomy modes, but Ono controls
    // policy", and there is to be no unrestricted level. The level vocabulary is therefore the
    // shell's, and a word outside it is refused rather than passed on: a turn must never run
    // under a policy nothing can enforce.
    let home = plugin_home();
    let run = ono_with_plugins(&home, "ask assistant nobody \"hello\" --autonomy L9");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0201",
        "spec §31.48: `L9` is not one of the autonomy levels Ono defines",
    );
    assert!(
        run.stderr().contains("L4") && run.stderr().contains("L0"),
        "the refusal names the levels there are, got {:?}",
        run.stderr()
    );

    let accepted = ono_with_plugins(&home, "ask assistant nobody \"hello\" --autonomy L2");
    assert!(
        accepted.stderr().contains("Ono-Sendai-E0102"),
        "a level the shell defines is accepted, and what is missing is then the assistant, got \
         {:?}",
        accepted.output()
    );
}

#[test]
fn should_report_no_findings_when_nothing_was_analysed() {
    let home = plugin_home();
    let run = ono_with_plugins(
        &home,
        "get finding | to json; get finding | where severity == \"high\" | to json",
    );
    run.assert_success();
    let lines: Vec<&str> = run
        .stdout()
        .lines()
        .filter(|line| line.starts_with('['))
        .collect();
    assert_eq!(
        lines,
        vec!["[]", "[]"],
        "spec §31.24: findings are emitted by analyses; none ran, and `severity` is a finding.v1 field so the filter composes, got {:?}",
        run.output()
    );
}

#[test]
fn should_refuse_a_severity_the_finding_schema_does_not_carry() {
    // kuang.yaml declares `--severity` on `get finding` as a minimum. `ono.finding/1` closes the
    // set at five levels (spec §31.24) so that findings from unrelated packages sort against each
    // other honestly; a sixth word is a filter nobody can apply, and a filter nobody applied
    // answers with everything (ADR-0233).
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get finding --severity urgent | count");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0201",
        "spec §31.24: `urgent` is not one of the five severities",
    );
    assert!(
        run.stderr().contains("critical") && run.stderr().contains("info"),
        "the refusal names the levels there are, got {:?}",
        run.stderr()
    );

    let accepted = ono_with_plugins(&home, "get finding --severity high | count | to json");
    accepted.assert_success();
    assert_eq!(
        last_line(&accepted),
        "[0]",
        "a level the schema carries is a filter over the findings, of which there are none, got \
         {:?}",
        accepted.output()
    );
}

#[test]
fn should_reject_an_unknown_field_on_the_finding_stream() {
    let home = plugin_home();
    let run = ono_with_plugins(&home, "get finding | where sevrity == \"x\"");
    assert_refused_with(
        &run,
        "Ono-Sendai-E0202",
        "finding.v1 is the wired output schema, so a misspelt field is type.unknown_field",
    );
    assert!(
        run.stderr().contains("severity"),
        "spec §43: the error suggests the field that exists, got {:?}",
        run.stderr()
    );
}

#[test]
fn should_refuse_a_brokered_read_of_a_device_or_a_fifo_and_read_only_the_bytes_asked_for() {
    // #328: the host reads for a package only what it asked for, from a regular file. A device
    // has no end and a FIFO waits for a writer while the instance answers nothing else, so both
    // are refused by what they are, before a byte is read. `/dev/null` first: without the check
    // it reads as an empty file and the test stops there, before a FIFO could hold it or
    // `/dev/zero` fill its memory.
    let home = ono_testkit::scratch();
    let fifo = home.path().join("gate");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).expect("a FIFO");
    let large = home.path().join("large.bin");
    std::fs::write(&large, vec![b'x'; 200 * 1024]).expect("a file larger than one read");
    lay_out_package_reading(&home.path().join("plugins"), ECHO, "/**");

    for path in [
        Path::new("/dev/null"),
        fifo.as_path(),
        Path::new("/dev/zero"),
    ] {
        let run = ono_with_plugins(
            &home,
            &format!(
                "load plugin {ECHO} --grant filesystem.read; echo:read-file --path {} | to json",
                path.display()
            ),
        );
        assert!(
            !run.status().is_success()
                && (run.stderr().contains("provider.unsupported")
                    || run.stderr().contains("E0402")),
            "{}: a brokered read of something that is not a regular file is refused, got {:?}",
            path.display(),
            run.output()
        );
    }

    // A regular file larger than the host's per-call ceiling: the package gets the ceiling's
    // worth, read as such.
    let run = ono_with_plugins(
        &home,
        &format!(
            "load plugin {ECHO} --grant filesystem.read; echo:read-file --path {} | to json",
            large.display()
        ),
    );
    run.assert_success();
    assert!(
        run.stdout().contains("65536"),
        "a read returns at most the per-call ceiling of 64 KiB, got {:?}",
        run.output()
    );
}

#[test]
fn should_refuse_a_packages_audit_records_past_the_instances_bound_and_keep_the_trail_on_disk_bounded()
 {
    // #325: what a package adds to the audit trail lives in the shell's memory and in
    // `audit.jsonl`, so the host bounds it: an instance may add a thousand records, and the next
    // is refused with `resource.item_limit`. The file on disk is moved aside as `audit.jsonl.1`
    // once it would grow past its bound, rather than growing — and being read whole at every
    // start — for ever.
    let home = plugin_home();
    let trail = home.path().join("state/ono/kuang/audit.jsonl");
    std::fs::create_dir_all(trail.parent().expect("a directory")).expect("the state directory");
    let line = format!("{{\"padding\":\"{}\"}}\n", "x".repeat(1000));
    std::fs::write(&trail, line.repeat(17 * 1024)).expect("an audit file past the bound");

    let mut script = format!("load plugin {ECHO}; ");
    for _ in 0..1_000 {
        script.push_str("echo:audit | count; ");
    }
    script.push_str("try { echo:audit } catch e { $e | select code | to json }");
    let run = ono_with_plugins(&home, &script);
    run.assert_success();
    assert!(
        run.stdout()
            .trim()
            .lines()
            .last()
            .is_some_and(|last| last.contains("Ono-Sendai-E1101")),
        "the record past the instance's thousand is refused as an item limit, got {:?}",
        run.output()
    );

    let current = std::fs::metadata(&trail)
        .expect("the trail is written")
        .len();
    assert!(
        current < 16 * 1024 * 1024,
        "the trail that would have grown past its bound was moved aside, now {current} bytes"
    );
    assert!(
        home.path().join("state/ono/kuang/audit.jsonl.1").exists(),
        "the earlier trail is kept as the one previous generation"
    );
}

#[test]
fn should_keep_earlier_generations_of_the_trail_when_the_current_one_is_moved_aside() {
    // #325, ADR-1437: moving the trail aside replaced the one previous generation, so whatever
    // pushed the current file past its bound also pushed the earlier trail out. Three earlier
    // generations are kept, each moved one step older.
    let home = plugin_home();
    let state = home.path().join("state/ono/kuang");
    std::fs::create_dir_all(&state).expect("the state directory");
    let line = format!("{{\"padding\":\"{}\"}}\n", "x".repeat(1000));
    std::fs::write(state.join("audit.jsonl"), line.repeat(17 * 1024))
        .expect("an audit file past the bound");
    std::fs::write(state.join("audit.jsonl.1"), "{\"generation\":1}\n").expect("generation 1");
    std::fs::write(state.join("audit.jsonl.2"), "{\"generation\":2}\n").expect("generation 2");

    let run = ono_with_plugins(&home, &format!("load plugin {ECHO}; echo:audit | count"));
    run.assert_success();

    let read = |name: &str| std::fs::read_to_string(state.join(name)).unwrap_or_default();
    assert!(
        read("audit.jsonl.1").starts_with("{\"padding\""),
        "the trail that was moved aside is the newest earlier generation"
    );
    assert_eq!(
        read("audit.jsonl.2"),
        "{\"generation\":1}\n",
        "the generation before it moved one step older, not out"
    );
    assert_eq!(
        read("audit.jsonl.3"),
        "{\"generation\":2}\n",
        "and so did the one before that"
    );
}
