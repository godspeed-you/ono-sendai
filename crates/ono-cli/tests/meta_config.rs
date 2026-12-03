//! Outcome tests for the meta family: `resolve command`, `get config` and `set config`, and
//! the settings behind them.
//!
//! Contracts: `docs/contracts/commands/meta.yaml` (`ono.command.resolve`, `ono.config.get`,
//! `ono.config.set`), `docs/contracts/schemas/config-setting.v1.yaml`, spec §6.5 (resolution order),
//! §13.3 (truncation is visible), §15.4 (discovery suggestions), §30 (configuration with
//! provenance), ADR-0010 (the five layers, `ONO_*` mapping, a bad setting never stops the shell)
//! and ADR-0011 (resolution order and namespaces).
//!
//! Every test asserts what a user sees — values through `to json`, exit status, structured
//! error codes, rendered output — never how the shell produces them (AGENTS.md §11).

// Some tests here exercise a tier the core build of #127 leaves out, and carry that tier's `cfg`;
// the helpers only they use are then unused in the core build (ADR-0925).
#![cfg_attr(not(feature = "full"), allow(dead_code, unused_imports))]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::path::PathBuf;

use ono_testkit::{Scratch, Shell, scratch};
use serde_yaml_ng::Value;

/// Runs a one-liner in a shell that sees no configuration but its built-in defaults.
fn ono(script: &str) -> ono_testkit::Run {
    let dir = scratch();
    isolated(&dir).args(["-c", script]).run()
}

/// A shell whose configuration tree lives entirely in `dir`, so neither this machine's
/// `~/.config/ono` nor an `ONO_*` variable of the developer's environment leaks in (ADR-0010).
fn isolated(dir: &Scratch) -> Shell {
    Shell::new()
        .env("HOME", dir.path().display().to_string())
        .env(
            "XDG_CONFIG_HOME",
            dir.path().join("xdg").display().to_string(),
        )
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .env_remove("ONO_CONFIG")
        // `NO_COLOR` is the environment layer's `render.color = never` (ADR-1142).
        .env_remove("NO_COLOR")
        .env_remove("ONO_RENDER_TABLE_MAX_ROWS")
        .env_remove("ONO_LIMITS_MATERIALIZE_ITEMS")
        .env_remove("ONO_LIMITS_MATERIALIZE_BYTES")
        .env_remove("ONO_LIMITS_COMMAND_CAPTURE_BYTES")
        .env_remove("ONO_LIMITS_HISTORY_RESULTS")
        .env_remove("ONO_LIMITS_HISTORY_ITEMS_PER_RESULT")
        .env_remove("ONO_LIMITS_HISTORY_BYTES_PER_RESULT")
        .env_remove("ONO_LIMITS_HISTORY_BYTES_TOTAL")
        .env_remove("ONO_HISTORY_RESULT_CACHE")
        .env_remove("ONO_LIMITS_COMPLETION_SOFT_MS")
        .env_remove("ONO_LIMITS_COMPLETION_HARD_MS")
        .env_remove("ONO_LIMITS_REMOTE_CONNECTIONS")
        .env_remove("ONO_LIMITS_REMOTE_PENDING_HANDSHAKES")
        .env_remove("ONO_LIMITS_REMOTE_CONNECTIONS_PER_CLIENT")
        .env_remove("ONO_LIMITS_REMOTE_HANDSHAKE_TIMEOUT_MS")
}

/// Parses a `to json` document (spec §33.5); JSON is YAML, so the YAML parser reads it.
fn rows(run: &ono_testkit::Run) -> Vec<Value> {
    let text = run.stdout().trim();
    let parsed: Value = serde_yaml_ng::from_str(text).unwrap_or_else(|error| {
        panic!(
            "`to json` must emit a JSON document, got {text:?} ({error}); stderr: {}",
            run.stderr()
        )
    });
    parsed
        .as_sequence()
        .unwrap_or_else(|| panic!("`to json` emits the stream as a JSON array, got {text:?}"))
        .clone()
}

/// The one record a single-value command emits.
fn single(run: &ono_testkit::Run) -> Value {
    let rows = rows(run);
    assert_eq!(
        rows.len(),
        1,
        "a single-value output is a one-element array (spec §33.5), got {rows:?}"
    );
    rows.into_iter().next().expect("one row")
}

fn field<'a>(record: &'a Value, name: &str) -> &'a Value {
    let value = &record[name];
    assert!(
        !value.is_null() || record.get(name).is_some(),
        "the record must carry the field `{name}`, got {record:?}"
    );
    value
}

fn text(record: &Value, name: &str) -> String {
    field(record, name)
        .as_str()
        .unwrap_or_else(|| panic!("`{name}` must be a string, got {record:?}"))
        .to_owned()
}

/// What a head word resolved to. `ono.command/1` has no dedicated resolution field in the
/// registry today; the deferred contract and ADR-0011 name the stages `keyword`, `function`,
/// `alias`, `native` and `external`, and this reads whichever of `kind` or `namespace` the
/// record uses to carry that name.
fn resolution_kind(record: &Value) -> String {
    record
        .get("kind")
        .or_else(|| record.get("namespace"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| {
            panic!("spec §6.5 / ADR-0011: a resolution names its stage in `kind`, got {record:?}")
        })
        .to_owned()
}

/// The first executable named `program` on this test's `PATH`, as `which` would find it.
fn on_path(program: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("PATH is set in a test environment");
    std::env::split_paths(&path)
        .map(|directory| directory.join(program))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| panic!("`{program}` must exist on PATH for this test"))
}

fn assert_not_the_placeholder(run: &ono_testkit::Run) {
    assert!(
        !run.stderr().contains("implements nothing"),
        "the command must do its job rather than answer with the not-implemented placeholder: {}",
        run.stderr()
    );
}

// --- resolve command, spec §6.5 and ADR-0011 ----------------------------------------------

#[test]
fn should_resolve_an_external_program_to_its_path_when_nothing_earlier_claims_the_name() {
    let run = ono("resolve command ls | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let record = single(&run);
    assert_eq!(
        resolution_kind(&record),
        "external",
        "spec §6.5 step 4: `ls` is an external executable on PATH, got {record:?}"
    );
    let expected = on_path("ls");
    let reported = text(&record, "path");
    assert!(
        std::path::Path::new(&reported) == expected
            || std::fs::canonicalize(&reported).ok() == std::fs::canonicalize(&expected).ok(),
        "ADR-0011: an external hit reports its absolute path; expected {}, got {reported}",
        expected.display()
    );
}

#[test]
fn should_resolve_a_native_verb_to_the_registry_when_the_head_word_is_one() {
    let run = ono("resolve command get | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let record = single(&run);
    assert_eq!(
        resolution_kind(&record),
        "native",
        "spec §6.5 step 3: `get` is a native Ono command, got {record:?}"
    );
    assert_eq!(
        text(&record, "verb"),
        "get",
        "ono.command/1 carries the verb the head word names, got {record:?}"
    );
}

#[test]
fn should_resolve_a_language_keyword_before_anything_else() {
    let run = ono("resolve command if | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let record = single(&run);
    assert_eq!(
        resolution_kind(&record),
        "keyword",
        "spec §6.5 step 1: `if` is a language control form, got {record:?}"
    );
}

#[test]
fn should_resolve_a_function_declared_in_the_same_script_before_the_registry_and_path() {
    let run = ono("fn hi() { echo hi }\nresolve command hi | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let record = single(&run);
    assert_eq!(
        resolution_kind(&record),
        "function",
        "spec §6.5 step 2: a user function shadows natives and PATH, got {record:?}"
    );
}

#[test]
fn should_report_command_not_found_with_suggestions_when_no_stage_answers() {
    let run = ono("resolve command lss | to json");
    assert_not_the_placeholder(&run);
    assert_ne!(
        run.status().code(),
        0,
        "a head word nothing answers to is an error, not a success"
    );
    assert!(
        run.stderr().contains("Ono-Sendai-E0101"),
        "spec §6.5 step 5 / ADR-0011: the failure is resolve.command_not_found: {}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("lss"),
        "the error names the word that was not found: {}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("did you mean") && run.stderr().contains("ls"),
        "spec §15.4 / ADR-0011: the error carries discovery suggestions, got: {}",
        run.stderr()
    );
    assert_eq!(
        run.stdout().trim(),
        "",
        "a resolution failure produces no record"
    );
}

#[test]
#[cfg(feature = "graph")]
fn should_name_the_target_when_a_known_verb_was_given_one_it_does_not_have() {
    // `trace` is a verb the registry knows; `group` is not one of its targets. Falling through
    // to PATH and reporting the verb as missing hides what was actually wrong (spec §15.4).
    let run = ono("trace group root");
    assert_ne!(run.status().code(), 0, "the line does not run");
    assert!(
        run.stderr().contains("Ono-Sendai-E0102"),
        "spec §43: a known verb with an unknown target is resolve.target_not_found, got: {}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("group"),
        "the refusal names the target that was not found, got: {}",
        run.stderr()
    );
    assert!(
        !run.stderr().contains("command not found: trace"),
        "`trace` exists; reporting the verb as missing is the wrong answer, got: {}",
        run.stderr()
    );

    // `explain` plans what would happen, and what would happen is that refusal.
    let planned = ono("explain trace group root");
    planned.assert_success();
    assert!(
        planned.stdout().contains("has no target `group`"),
        "spec §17.1: the plan says what the line would do, got: {}",
        planned.stdout()
    );
}

#[test]
fn should_still_report_an_unknown_head_word_as_a_command_that_was_not_found() {
    // The verb has to be known for the target to be the answer. `frobnicate` is not.
    let run = ono("frobnicate group root");
    assert!(
        run.stderr().contains("Ono-Sendai-E0101"),
        "an unknown head word stays resolve.command_not_found, got: {}",
        run.stderr()
    );
}

#[test]
fn should_not_retry_another_namespace_when_the_head_word_forces_one() {
    // `ono:ls` asks for a native command only; ADR-0011 forbids falling back to PATH.
    let run = ono("resolve command ono:ls | to json");
    assert_not_the_placeholder(&run);
    assert!(
        run.stderr().contains("Ono-Sendai-E0101"),
        "ADR-0011: a qualified name that misses is resolve.command_not_found: {}",
        run.stderr()
    );
    assert!(
        !run.output().contains("/bin/ls"),
        "a forced namespace is never silently retried on PATH: {}",
        run.output()
    );
}

// --- get config, spec §30, ADR-0010 and config-setting.v1 ---------------------------------

const LAYERS: [&str; 5] = ["default", "system", "user", "environment", "invocation"];

#[test]
fn should_list_every_setting_at_the_default_layer_when_no_config_file_exists() {
    let run = ono("get config | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let settings = rows(&run);
    assert!(
        !settings.is_empty(),
        "spec §30: the shell has built-in settings to report"
    );
    for setting in &settings {
        let key = text(setting, "key");
        let layer = text(setting, "layer");
        assert!(
            LAYERS.contains(&layer.as_str()),
            "config-setting.v1: `layer` is one of {LAYERS:?}, got {layer:?} for {key}"
        );
        assert_eq!(
            layer, "default",
            "ADR-0010: with no file and no ONO_* variable every value is the built-in default ({key})"
        );
        assert!(
            field(setting, "source").is_null() && field(setting, "line").is_null(),
            "config-setting.v1: the default layer has no file and no line ({key}): {setting:?}"
        );
        assert!(
            !text(setting, "type").is_empty(),
            "config-setting.v1: every setting declares its type ({key})"
        );
        assert!(
            setting.get("value").is_some(),
            "config-setting.v1: `value` is required ({key})"
        );
    }
    assert!(
        settings
            .iter()
            .any(|setting| text(setting, "key") == "render.table.max_rows"),
        "spec §30 names `render.table.max_rows`; the settings were {settings:?}"
    );
}

#[test]
fn should_return_one_typed_setting_when_given_an_exact_key() {
    let run = ono("get config render.table.max_rows | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(text(&setting, "key"), "render.table.max_rows");
    assert!(
        field(&setting, "value").as_i64().is_some(),
        "config-setting.v1: the value keeps its own type — an int, not a string: {setting:?}"
    );
    assert!(
        text(&setting, "type").contains("int"),
        "config-setting.v1: `type` is the declared type of the setting: {setting:?}"
    );
}

#[test]
fn should_return_the_settings_under_a_dotted_prefix() {
    let run = ono("get config safety. | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let settings = rows(&run);
    assert!(
        !settings.is_empty(),
        "spec §30 lists `safety` among the configuration domains"
    );
    for setting in &settings {
        assert!(
            text(setting, "key").starts_with("safety."),
            "meta.yaml: the selector is a dotted prefix, got {setting:?}"
        );
    }
    assert!(
        settings
            .iter()
            .any(|setting| text(setting, "key") == "safety.confirm.bulk_threshold"),
        "spec §30 names `safety.confirm.bulk_threshold`; got {settings:?}"
    );
}

#[test]
fn should_report_the_user_file_and_line_that_set_a_value() {
    let dir = scratch();
    let file = dir.write(
        "ono/config.ono",
        "# the user's configuration\nset config render.table.max_rows = 3\n",
    );
    let run = isolated(&dir)
        .args(["-c", "get config render.table.max_rows | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_i64(),
        Some(3),
        "the file's value is the effective one: {setting:?}"
    );
    assert_eq!(
        text(&setting, "layer"),
        "user",
        "ADR-0010: `$ONO_CONFIG_DIR/config.ono` is the user layer: {setting:?}"
    );
    assert_eq!(
        text(&setting, "source"),
        file.display().to_string(),
        "spec §30: the user can see which file set the value: {setting:?}"
    );
    assert_eq!(
        field(&setting, "line").as_i64(),
        Some(2),
        "config-setting.v1: `line` is the line within `source`: {setting:?}"
    );
}

#[test]
fn should_report_the_environment_layer_when_an_ono_variable_sets_a_value() {
    let dir = scratch();
    let run = isolated(&dir)
        .env("ONO_RENDER_TABLE_MAX_ROWS", "4")
        .args(["-c", "get config render.table.max_rows | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_i64(),
        Some(4),
        "ADR-0010: `ONO_RENDER_TABLE_MAX_ROWS` sets `render.table.max_rows`, typed as the setting declares: {setting:?}"
    );
    assert_eq!(
        text(&setting, "layer"),
        "environment",
        "spec §30: the user can see which environment variable set the value: {setting:?}"
    );
    assert!(
        field(&setting, "source").is_null(),
        "config-setting.v1: the environment layer has no file: {setting:?}"
    );
}

#[test]
fn should_report_the_invocation_layer_after_set_config_in_the_same_script() {
    let run =
        ono("set config render.table.max_rows = 2\nget config render.table.max_rows | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_i64(),
        Some(2),
        "`set config` changes the setting in the current scope (meta.yaml): {setting:?}"
    );
    assert_eq!(
        text(&setting, "layer"),
        "invocation",
        "ADR-0010: a value set in the running shell is the invocation layer: {setting:?}"
    );
    assert!(
        field(&setting, "source").is_null() && field(&setting, "line").is_null(),
        "config-setting.v1: the invocation layer has no file and no line: {setting:?}"
    );
}

#[test]
fn should_let_a_later_layer_override_an_earlier_one_and_show_the_overridden_value_when_asked() {
    let dir = scratch();
    dir.write("ono/config.ono", "set config render.table.max_rows = 3\n");
    let shell = || isolated(&dir).env("ONO_RENDER_TABLE_MAX_ROWS", "4");

    let run = shell()
        .args(["-c", "get config render.table.max_rows | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();
    let setting = single(&run);
    assert_eq!(
        (field(&setting, "value").as_i64(), text(&setting, "layer")),
        (Some(4), "environment".to_owned()),
        "ADR-0010: later layers override earlier ones: {setting:?}"
    );

    let run = shell()
        .args([
            "-c",
            "get config render.table.max_rows --overridden | to json",
        ])
        .run();
    run.assert_success();
    let document = run.stdout();
    assert!(
        document.contains("user") && document.contains('3'),
        "meta.yaml `--overridden`: the user layer's 3 is shown beside the effective value: {document}"
    );
}

#[test]
fn should_start_anyway_and_expose_the_problem_when_a_config_file_sets_an_unknown_key() {
    let dir = scratch();
    dir.write("ono/config.ono", "set config no.such.key = 1\n");
    let run = isolated(&dir).args(["-c", "echo started"]).run();
    run.assert_success();
    assert_eq!(
        run.stdout(),
        "started\n",
        "ADR-0010: a bad setting never stops the shell from starting"
    );
    assert!(
        run.stderr().contains("no.such.key"),
        "ADR-0010: the unknown key is reported as a diagnostic at startup: {:?}",
        run.stderr()
    );

    let run = isolated(&dir)
        .args(["-c", "get config --problems | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();
    let problems = rows(&run);
    assert!(
        !problems.is_empty(),
        "meta.yaml `--problems`: the load diagnostics stay available as values"
    );
    assert!(
        run.stdout().contains("no.such.key"),
        "the problem names the offending key: {}",
        run.stdout()
    );

    // A problem is an `ono.error/1`, so its own fields are readable — and the pre-flight check
    // of spec §11.3 must admit them, because the contract says the stage can produce them
    // (ADR-0218).
    let selected = isolated(&dir)
        .args(["-c", "get config --problems | select code name | to json"])
        .run();
    selected.assert_success();
    let problems = rows(&selected);
    let first = problems.first().expect("one problem at least");
    assert!(
        text(first, "code").starts_with("Ono-Sendai-E"),
        "spec §43: a problem carries the stable code, got {first:?}"
    );
    assert!(
        text(first, "name").contains('.'),
        "spec §16.1: a problem carries the dotted selector, got {first:?}"
    );
}

#[test]
fn should_still_refuse_a_field_neither_side_of_the_declared_union_has() {
    // The union widens what the check admits; it does not switch the check off. `get config`
    // streams settings or problems, and `nosuchfield` is a field of neither.
    let run = ono("get config | select nosuchfield");
    assert!(
        run.stderr().contains("Ono-Sendai-E0202"),
        "spec §11.3: the typo is caught before the stage runs, got: {}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("ConfigSetting"),
        "the refusal still names a schema the stage declares, got: {}",
        run.stderr()
    );
}

#[test]
fn should_keep_the_earlier_layers_value_when_a_config_file_gives_the_wrong_type() {
    let dir = scratch();
    dir.write(
        "ono/config.ono",
        "set config render.table.max_rows = \"many\"\n",
    );
    let run = isolated(&dir)
        .args(["-c", "get config render.table.max_rows | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        text(&setting, "layer"),
        "default",
        "ADR-0010: a wrongly typed setting leaves the previous layer's value in force: {setting:?}"
    );
    assert!(
        field(&setting, "value").as_i64().is_some(),
        "the built-in default is still an int, not the rejected string: {setting:?}"
    );
    assert!(
        run.stderr().contains("Ono-Sendai-E0201") && run.stderr().contains("render.table.max_rows"),
        "ADR-0010: the rejected assignment is a structured type.mismatch diagnostic naming the key: {:?}",
        run.stderr()
    );
}

// --- set config, spec §30 and meta.yaml ----------------------------------------------------

#[test]
fn should_answer_set_config_with_an_action_result() {
    let run = ono("set config render.table.max_rows = 2 | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let result = single(&run);
    assert_eq!(
        text(&result, "status"),
        "success",
        "meta.yaml: `set config` emits an ono.action-result/1 row: {result:?}"
    );
    assert_eq!(
        field(&result, "changed").as_bool(),
        Some(true),
        "the default was replaced, so the row says something changed: {result:?}"
    );
    assert!(
        run.stdout().contains("render.table.max_rows"),
        "action-result/1: `target` names what was changed: {}",
        run.stdout()
    );
}

#[test]
fn should_reject_an_unknown_key_with_a_structured_error() {
    let run = ono("set config no.such.key = 1");
    run.assert_status(1);
    // Configuration is a record of declared, typed settings (config-setting.v1 carries the
    // declared `type` of each); a key that is not declared is a field the schema does not have,
    // which errors.yaml calls type.unknown_field. resolve.target_not_found is about the verb's
    // *target*, and `config` is a perfectly good target of `set`.
    assert!(
        run.stderr().contains("Ono-Sendai-E0202"),
        "errors.yaml: an undeclared setting is type.unknown_field: {:?}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("no.such.key"),
        "the error names the key: {:?}",
        run.stderr()
    );
}

#[test]
fn should_reject_a_value_of_the_wrong_type_with_type_mismatch() {
    let run = ono("set config render.table.max_rows = \"many\"");
    run.assert_status(1);
    assert!(
        run.stderr().contains("Ono-Sendai-E0201"),
        "errors.yaml: a string where the setting declares an int is type.mismatch: {:?}",
        run.stderr()
    );
    assert!(
        run.stderr().contains("render.table.max_rows"),
        "the error names the setting: {:?}",
        run.stderr()
    );
}

#[test]
fn should_leave_the_setting_untouched_when_an_assignment_is_rejected() {
    let run = ono(
        "set config render.table.max_rows = \"many\"\nget config render.table.max_rows | to json",
    );
    assert_not_the_placeholder(&run);

    let setting = single(&run);
    assert_eq!(
        text(&setting, "layer"),
        "default",
        "a rejected `set config` changes nothing: {setting:?}"
    );
    assert!(
        field(&setting, "value").as_i64().is_some(),
        "the built-in int survives the rejected string: {setting:?}"
    );
}

#[test]
fn should_store_a_bytesize_setting_as_a_bytesize() {
    let run = ono(
        "set config limits.history_bytes_total = 64MiB\nget config limits.history_bytes_total | to json",
    );
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_i64(),
        Some(64 * 1024 * 1024),
        "config-setting.v1: `64MiB` is a bytesize, serialised as its byte count, not the string \"64MiB\": {setting:?}"
    );
    assert!(
        text(&setting, "type").contains("byte"),
        "the declared type of `limits.history_bytes_total` is a byte size (spec §30): {setting:?}"
    );
}

#[test]
fn should_store_a_string_setting_as_a_string() {
    let run = ono("set config prompt.path = \"smart\"\nget config prompt.path | to json");
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_str(),
        Some("smart"),
        "spec §30: `set config prompt.path = \"smart\"` is read back as that string: {setting:?}"
    );
    assert_eq!(
        text(&setting, "type"),
        "string",
        "config-setting.v1: the declared type is reported: {setting:?}"
    );
}

// --- the settings do something: rendering reads render.table.max_rows (spec §13.3) ----------
//
// The row limit bounds a display and only a display (v0.7 §15.5, §15.6, §27.3; ADR-1159): these
// runs write to a pipe, so `get process` writes every row, and so does `format table`, whose
// value is bounded only by its own `--max-rows` (ADR-1163). The terminal half is
// `presentation.rs::should_tell_a_display_preview_from_take`, case 518, and the user file's
// setting read at a terminal below.

/// The data rows of a rendered table, and the preview note if one was printed.
fn table_rows_and_marker(stdout: &str) -> (Vec<&str>, Option<&str>) {
    let mut lines: Vec<&str> = stdout.lines().filter(|line| !line.is_empty()).collect();
    assert!(
        lines.len() >= 2,
        "a rendered table has a header and at least one row, got {stdout:?}"
    );
    lines.remove(0); // the header
    let marker = lines
        .last()
        .copied()
        .filter(|line| line.starts_with("showing ") && line.contains("hidden from display only"));
    if marker.is_some() {
        lines.pop();
    }
    (lines, marker)
}

#[test]
fn should_write_every_row_to_a_pipe_whatever_the_configured_row_count() {
    // `get process` sees far more than two rows on any machine; the shell itself is one of them.
    let run = ono("set config render.table.max_rows = 2\nget process");
    run.assert_success();

    let (rows, marker) = table_rows_and_marker(run.stdout());
    assert!(
        rows.len() > 2 && marker.is_none(),
        "ADR-1159: `render.table.max_rows` bounds a display; a pipe gets every row and no preview \
         note, got {} rows:\n{}",
        rows.len(),
        run.stdout()
    );
}

#[test]
fn should_keep_every_row_in_an_explicit_table_whatever_the_configured_row_count() {
    // ADR-1163: `format table` is a value, and a display preview never applies inside one; until
    // ADR-1163 it read the configured count (ADR-0094 §6, ADR-1159 decision 1).
    let run = ono("set config render.table.max_rows = 2\nget process | format table");
    run.assert_success();

    let (rows, marker) = table_rows_and_marker(run.stdout());
    assert!(
        rows.len() > 2 && marker.is_none(),
        "ADR-1163: `format table` without `--max-rows` holds every row and no preview note:\n{}",
        run.stdout()
    );
}

#[test]
fn should_read_the_row_count_the_user_file_sets() {
    // The setting bounds a display, so it is read where there is one: at a terminal. Until
    // ADR-1163 this was proven through `format table` into a pipe.
    let dir = scratch();
    dir.write("ono/config.ono", "set config render.table.max_rows = 1\n");
    let command = ono_process::Command::new(ono_testkit::ono_binary())
        .args(["-c", "get process"])
        .env("HOME", dir.path().display().to_string())
        .env(
            "XDG_CONFIG_HOME",
            dir.path().join("xdg").display().to_string(),
        )
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env_remove("ONO_CONFIG")
        .env_remove("ONO_RENDER_TABLE_MAX_ROWS")
        .env_remove("COLUMNS");
    let mut session = ono_process::Executor::detached()
        .run_pty(&command, ono_process::WindowSize::new(40, 160))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    let mut seen = String::new();
    let mut buffer = [0u8; 4096];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        match session.read_timeout(&mut buffer, std::time::Duration::from_millis(200)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => seen.push_str(&String::from_utf8_lossy(&buffer[..count])),
            Ok(None) => {}
        }
    }
    let seen = seen.replace("\r\n", "\n");
    let (rows, marker) = table_rows_and_marker(&seen);
    assert!(
        rows.len() <= 1 && marker.is_some_and(|marker| marker.starts_with("showing 1 of ")),
        "spec §30: a setting from the user's config.ono is read by the renderer, and truncation is visible (§13.3):\n{seen}"
    );
}

// --- the hardening limits of v0.4.1 §55.1 (issue #74) -----------------------------------------

/// The twelve canonical keys of v0.4.1 §55.1, plus the §23.4 capture ceiling Appendix A fixes.
///
/// Written out rather than read from the registry, so that a key silently dropped from both the
/// registry and the catalogue still fails here. The registry-to-catalogue comparison is
/// `resource_limits.rs`'s, and this is the third opinion that keeps the two honest.
const LIMIT_KEYS: [(&str, i64); 13] = [
    ("limits.materialize_items", 100_000),
    ("limits.materialize_bytes", 134_217_728),
    ("limits.command_capture_bytes", 268_435_456),
    ("limits.history_results", 16),
    ("limits.history_items_per_result", 10_000),
    ("limits.history_bytes_per_result", 16_777_216),
    ("limits.history_bytes_total", 67_108_864),
    ("limits.completion_soft_ms", 50),
    ("limits.completion_hard_ms", 150),
    ("limits.remote_connections", 32),
    ("limits.remote_pending_handshakes", 16),
    ("limits.remote_connections_per_client", 4),
    ("limits.remote_handshake_timeout_ms", 10_000),
];

#[test]
#[cfg(feature = "remote")]
fn should_accept_every_documented_limits_key_and_reject_an_unknown_one() {
    let dir = scratch();
    let run = isolated(&dir)
        .args(["-c", "get config limits. | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let declared = rows(&run);
    for (key, default) in LIMIT_KEYS {
        let setting = declared
            .iter()
            .find(|row| text(row, "key") == key)
            .unwrap_or_else(|| {
                panic!("v0.4.1 §55.1 requires `{key}`; `get config limits.` answered {declared:?}")
            });
        assert_eq!(
            field(setting, "value").as_i64(),
            Some(default),
            "Appendix A fixes the default of `{key}`: {setting:?}"
        );
        assert_eq!(
            text(setting, "layer"),
            "default",
            "an isolated shell reads Appendix A's value, not a file's: {setting:?}"
        );
    }

    // A key that looks like one of the family but is not declared is still refused (ADR-0094).
    let refused = isolated(&dir)
        .args(["-c", "set config limits.materialize_everything = 1"])
        .run();
    assert!(
        refused.stderr().contains("Ono-Sendai-E0202"),
        "an undeclared `limits.` key is an unknown setting, not a silent no-op: {:?}",
        refused.stderr()
    );
}

#[test]
#[cfg(feature = "remote")]
fn should_refuse_a_limits_value_outside_its_permitted_range_and_name_the_range() {
    let dir = scratch();
    dir.write(
        "ono/config.ono",
        "set config limits.materialize_items = -1\n",
    );
    let run = isolated(&dir)
        .args(["-c", "get config limits.materialize_items | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(
        field(&setting, "value").as_i64(),
        Some(100_000),
        "§55.2: a limit outside its range leaves the earlier layer's value in force: {setting:?}"
    );
    assert_eq!(text(&setting, "layer"), "default");
    let diagnostic = run.stderr();
    assert!(
        diagnostic.contains("limits.materialize_items")
            && diagnostic.contains('0')
            && diagnostic.contains("1000000000"),
        "§55.2: the diagnostic names the key and the range it is outside: {diagnostic:?}"
    );

    // §55.2's binding sentence: "A security-sensitive agent limit MUST NOT silently become
    // unlimited because a value failed to parse."
    for garbage in ["not-a-number", "0", "-5", "99999999999"] {
        let dir = scratch();
        dir.write(
            "ono/config.ono",
            format!("set config limits.remote_connections = {garbage}\n"),
        );
        let run = isolated(&dir)
            .args(["-c", "get config limits.remote_connections | to json"])
            .run();
        run.assert_success();
        let setting = single(&run);
        assert_eq!(
            field(&setting, "value").as_i64(),
            Some(32),
            "`limits.remote_connections = {garbage}` must leave Appendix A's 32 in force and \
             never resolve to unlimited: {setting:?}"
        );
    }
}

#[test]
#[cfg(feature = "remote")]
fn should_apply_the_documented_environment_override_for_a_limits_key() {
    // §55.4: no new security-sensitive variable is invented. Every `limits.*` key is reachable
    // through the mechanical `ONO_*` mapping ADR-0010 already documents, and through nothing else.
    let dir = scratch();
    let run = isolated(&dir)
        .env("ONO_LIMITS_MATERIALIZE_ITEMS", "500")
        .args(["-c", "get config limits.materialize_items | to json"])
        .run();
    assert_not_the_placeholder(&run);
    run.assert_success();

    let setting = single(&run);
    assert_eq!(field(&setting, "value").as_i64(), Some(500));
    assert_eq!(
        text(&setting, "layer"),
        "environment",
        "§55.4: the precedence follows the existing architecture, and says so: {setting:?}"
    );

    // The same variable carrying an out-of-range value is refused at the same place a file is.
    let refused = isolated(&dir)
        .env("ONO_LIMITS_REMOTE_HANDSHAKE_TIMEOUT_MS", "0")
        .args([
            "-c",
            "get config limits.remote_handshake_timeout_ms | to json",
        ])
        .run();
    refused.assert_success();
    assert_eq!(
        field(&single(&refused), "value").as_i64(),
        Some(10_000),
        "an environment variable is not a way around the range check (§55.2)"
    );
    assert!(
        refused
            .stderr()
            .contains("ONO_LIMITS_REMOTE_HANDSHAKE_TIMEOUT_MS"),
        "the diagnostic names the variable that set it (ADR-0010): {:?}",
        refused.stderr()
    );
}

// --- the retired history key, issue #175 and ADR-0933 -------------------------------------------

/// The notice a retired key earns, as the shell words it on standard error.
const RETIRED_NOTICE: &str =
    "`history.result_cache` is a retired name for `limits.history_bytes_total`";

#[test]
fn should_set_the_history_ceiling_when_the_retired_key_is_set_at_the_prompt() {
    let run = ono("set config history.result_cache = 32MiB | to json\n\
         get config limits.history_bytes_total | select value layer | to json");
    run.assert_success();
    let documents: Vec<&str> = run.stdout().lines().collect();
    assert!(
        documents
            .first()
            .is_some_and(|result| result.contains("limits.history_bytes_total")
                && result.contains("\"status\":\"success\"")),
        "the action result names the key that now holds the value: {}",
        run.stdout()
    );
    assert!(
        documents
            .last()
            .is_some_and(|row| row.contains("\"value\":33554432") && row.contains("invocation")),
        "one key names the ceiling, and it holds what the retired name was given: {}",
        run.stdout()
    );
    assert!(
        run.stderr().contains(RETIRED_NOTICE),
        "the retired name is noticed, naming its replacement: {}",
        run.stderr()
    );
}

#[test]
fn should_start_and_apply_a_config_file_naming_the_retired_key_with_one_notice() {
    // v0.6.1 §32: a configuration that parsed yesterday does not stop the shell starting. Two
    // assignments of the retired key in one file earn one notice per load, not one per line.
    let dir = scratch();
    dir.write(
        "ono/config.ono",
        "set config history.result_cache = 16MiB\nset config history.result_cache = 32MiB\n",
    );
    let run = isolated(&dir)
        .args([
            "-c",
            "get config limits.history_bytes_total | select value layer | to json",
        ])
        .run();
    run.assert_success();
    assert_eq!(
        run.stdout().trim(),
        "[{\"value\":33554432,\"layer\":\"user\"}]",
        "the file's value reaches the one ceiling key at the user layer"
    );
    assert_eq!(
        run.stderr().matches(RETIRED_NOTICE).count(),
        1,
        "one notice per load: {}",
        run.stderr()
    );
    let problems = isolated(&dir)
        .args(["-c", "get config --problems | count | to json"])
        .run();
    assert_eq!(
        problems.stdout().trim(),
        "[0]",
        "a retired name that was applied is not a configuration problem: {}",
        problems.stderr()
    );
}

#[test]
fn should_read_the_retired_environment_variable_as_the_history_ceiling() {
    let dir = scratch();
    let run = isolated(&dir)
        .env("ONO_HISTORY_RESULT_CACHE", "8MiB")
        .args([
            "-c",
            "get config limits.history_bytes_total | select value layer | to json",
        ])
        .run();
    run.assert_success();
    assert_eq!(
        run.stdout().trim(),
        "[{\"value\":8388608,\"layer\":\"environment\"}]",
        "ADR-0010's mechanical mapping of the retired key still reaches the ceiling"
    );
    assert!(run.stderr().contains(RETIRED_NOTICE), "{}", run.stderr());
}

#[test]
fn should_list_one_key_for_the_history_ceiling() {
    let run = ono("get config | where key ~= /result_cache/ | count | to json");
    run.assert_success();
    assert_eq!(
        run.stdout().trim(),
        "[0]",
        "issue #175: one key names the ceiling, and `get config` lists only it"
    );
    let run = ono("get config history.result_cache | select key | to json");
    run.assert_success();
    assert_eq!(
        run.stdout().trim(),
        "[{\"key\":\"limits.history_bytes_total\"}]",
        "reading the retired name answers the setting that replaced it"
    );
}

// --- the presentation settings of v0.7 §28 (ADR-1129, ADR-1142) ---------------------------------

#[test]
fn should_order_the_render_settings_invocation_environment_configuration() {
    // v0.7 §28.4: deterministic, inspectable precedence. A file says `always`, `NO_COLOR` says
    // `never` at the environment layer, and the command line says `auto`; `get config` names the
    // layer that won each time.
    let dir = scratch();
    dir.write(
        "ono/config.ono",
        "set config render.color = always\nset config render.tty = rich\n",
    );
    let effective = |shell: Shell, key: &str| {
        let run = shell
            .args(["-c", &format!("get config {key} | to json")])
            .run();
        run.assert_success();
        let setting = single(&run);
        (text(&setting, "value"), text(&setting, "layer"))
    };
    assert_eq!(
        effective(isolated(&dir), "render.color"),
        ("always".to_owned(), "user".to_owned())
    );
    assert_eq!(
        effective(isolated(&dir).env("NO_COLOR", "1"), "render.color"),
        ("never".to_owned(), "environment".to_owned())
    );
    assert_eq!(
        effective(
            isolated(&dir).env("NO_COLOR", "1").args(["--color=auto"]),
            "render.color"
        ),
        ("auto".to_owned(), "invocation".to_owned())
    );
    assert_eq!(
        effective(isolated(&dir).args(["--plain"]), "render.tty"),
        ("plain".to_owned(), "invocation".to_owned())
    );
    let all = isolated(&dir).args(["-c", "get config | to json"]).run();
    all.assert_success();
    assert!(
        rows(&all)
            .iter()
            .all(|setting| !text(setting, "key").starts_with("console.")),
        "no console.* key exists (v0.7 §28.1)"
    );
}

#[test]
fn should_start_with_a_bad_render_setting_and_say_so() {
    // v0.7 §28.3 and ADR-0010: a configuration that sets every render key runs no command at
    // startup, and a word a setting does not know is reported and never stops the shell.
    let dir = scratch();
    let marker = dir.path().join("ran");
    dir.write(
        "ono/config.ono",
        format!(
            "set config render.tty = plain\nset config render.color = sometimes\n\
             set config render.unicode = off\nset config render.density = compact\n\
             set config render.progress = off\nset config render.reduced_motion = true\n\
             set config completion.guidance = false\n\
             set config prompt.path = \"$(touch {})\"\n",
            marker.display()
        ),
    );
    let run = isolated(&dir)
        .args(["-c", "get config render.color | to json"])
        .run();
    run.assert_success();
    assert!(
        run.stderr().contains("type.mismatch") && run.stderr().contains("render.color"),
        "the bad word is reported: {}",
        run.stderr()
    );
    let setting = single(&run);
    assert_eq!(
        text(&setting, "value"),
        "auto",
        "and the earlier layer stays in force"
    );
    assert!(!marker.exists(), "a setting runs nothing at startup");
}

/// The seven presentation settings of v0.7 §28.2, each with a word a configuration file gives it
/// and a different word its environment variable gives it.
const RENDER_SETTINGS: [(&str, &str, &str); 7] = [
    ("render.tty", "rich", "plain"),
    ("render.color", "always", "never"),
    ("render.unicode", "off", "on"),
    ("render.density", "compact", "normal"),
    ("render.progress", "off", "on"),
    ("render.reduced_motion", "true", "false"),
    ("completion.guidance", "false", "true"),
];

/// The word a `get config` row's `value` holds, whether a string or a flag.
fn word(setting: &Value) -> String {
    match field(setting, "value") {
        Value::Bool(flag) => flag.to_string(),
        other => other
            .as_str()
            .unwrap_or_else(|| panic!("a word or a flag, got {setting:?}"))
            .to_owned(),
    }
}

#[test]
fn should_layer_every_render_setting_and_name_the_layer_that_won() {
    // v0.7 §28.1, §28.2, §28.4: each of the seven settings is in the catalogue as a typed
    // `config-setting/1` row, a configuration file sets it at the user layer, its environment
    // variable outranks the file, and `get config` names the layer that won — for every one of
    // them, not only the two that have a command-line flag.
    let dir = scratch();
    let file: String = RENDER_SETTINGS
        .iter()
        .map(|(key, configured, _)| format!("set config {key} = {configured}\n"))
        .collect();
    dir.write("ono/config.ono", file);
    let effective = |shell: Shell, key: &str| {
        let run = shell
            .args(["-c", &format!("get config {key} | to json")])
            .run();
        run.assert_success();
        assert_eq!(run.stderr(), "", "the file is read without a problem");
        single(&run)
    };
    for (key, configured, environment) in RENDER_SETTINGS {
        let variable = format!("ONO_{}", key.to_ascii_uppercase().replace('.', "_"));
        let shell = || isolated(&dir).env_remove(&variable);

        let defaulted = effective(isolated(&scratch()).env_remove(&variable), key);
        assert_eq!(text(&defaulted, "key"), key, "{key} is in the catalogue");
        assert_eq!(text(&defaulted, "layer"), "default", "{defaulted:?}");
        let typed = text(&defaulted, "type");
        assert!(
            typed == "string" || typed == "bool",
            "{key} is typed: {defaulted:?}"
        );

        let filed = effective(shell(), key);
        assert_eq!(
            (word(&filed), text(&filed, "layer")),
            (configured.to_owned(), "user".to_owned()),
            "{key}: the configuration file's word, at the user layer"
        );

        let overridden = effective(shell().env(&variable, environment), key);
        assert_eq!(
            (word(&overridden), text(&overridden, "layer")),
            (environment.to_owned(), "environment".to_owned()),
            "{key}: `{variable}` outranks the configuration file"
        );
    }

    // `NO_COLOR` is the environment layer's `render.color = never`, and the two flags outrank
    // the environment.
    let no_color = effective(isolated(&dir).env("NO_COLOR", "1"), "render.color");
    assert_eq!(
        (word(&no_color), text(&no_color, "layer")),
        ("never".to_owned(), "environment".to_owned())
    );
    let flagged = effective(
        isolated(&dir).env("NO_COLOR", "1").args(["--color=always"]),
        "render.color",
    );
    assert_eq!(
        (word(&flagged), text(&flagged, "layer")),
        ("always".to_owned(), "invocation".to_owned())
    );
    let plain = effective(
        isolated(&dir)
            .env("ONO_RENDER_TTY", "rich")
            .args(["--plain"]),
        "render.tty",
    );
    assert_eq!(
        (word(&plain), text(&plain, "layer")),
        ("plain".to_owned(), "invocation".to_owned())
    );
}

#[test]
fn should_run_no_command_a_render_setting_names_at_startup() {
    // v0.7 §28.3: "Presentation settings MUST remain declarative and MUST NOT create a new route
    // for arbitrary command execution during startup." A configuration file tries every route a
    // render setting could open — a subexpression as its value, a program run beside it, a value
    // that is a command line in ono's or a POSIX shell's spelling — for every render key. None
    // runs, each refused value is reported, the shell starts and the settings the file gave
    // correctly are in force.
    let dir = scratch();
    let marker = |name: &str| dir.path().join(format!("ran-{name}"));
    let mut file = String::new();
    for (key, configured, _) in RENDER_SETTINGS {
        let slug = key.replace('.', "-");
        let quoted = |route: &str| format!("\"{}\"", route.replace('"', "\\\""));
        let touch = |route: &str| format!("touch {}", marker(&format!("{slug}-{route}")).display());
        file.push_str(&format!("set config {key} = {configured}\n"));
        file.push_str(&format!(
            "set config {key} = ({})\n",
            touch("subexpression")
        ));
        file.push_str(&format!("set config {key} = {}\n", quoted(&touch("word"))));
        file.push_str(&format!(
            "set config {key} = {}\n",
            quoted(&format!("$({})", touch("substitution")))
        ));
        file.push_str(&format!(
            "set config {key} = {}\n",
            quoted(&format!("({})", touch("parenthesised")))
        ));
        file.push_str(&format!("{}\n", touch("statement")));
    }
    dir.write("ono/config.ono", &file);

    let run = isolated(&dir)
        .args([
            "-c",
            "get config | where key ~= /^(render|completion)\\./ | to json",
        ])
        .run();
    run.assert_success();
    let ran: Vec<String> = std::fs::read_dir(dir.path())
        .expect("the scratch directory")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("ran-"))
        .collect();
    assert!(
        ran.is_empty(),
        "a render setting ran a command at startup: {ran:?}\n{}",
        run.output()
    );
    for (key, _, _) in RENDER_SETTINGS {
        assert!(
            run.stderr().contains(key),
            "the refused value of {key} is reported: {}",
            run.stderr()
        );
    }
    let settings = rows(&run);
    for (key, configured, _) in RENDER_SETTINGS {
        let setting = settings
            .iter()
            .find(|setting| text(setting, "key") == key)
            .unwrap_or_else(|| panic!("{key} is listed: {settings:?}"));
        assert_eq!(
            (word(setting), text(setting, "layer")),
            (configured.to_owned(), "user".to_owned()),
            "{key}: the word the file gave correctly stays in force"
        );
    }
}
