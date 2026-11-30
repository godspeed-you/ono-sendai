//! The presentation controls of v0.7 §4.6, §28 and §39.1 as settings of the existing catalogue
//! (PHASE-A D2, ADR-1142): `render.tty`, `render.color`, `render.unicode`, `render.density`,
//! `render.progress`, `render.reduced_motion` and `completion.guidance`, the `--plain`,
//! `--no-color`, `--color` and `--rich` spellings of the invocation layer, and `NO_COLOR` as an
//! environment-layer `render.color = never`.
//!
//! Every assertion reads what a user reads: `get config` records through `to json`, exit status,
//! and the bytes a run writes.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use ono_testkit::{Scratch, Shell, scratch};
use serde_json::Value;

/// A shell that sees no configuration and no presentation variable of the developer's own.
fn isolated(dir: &Scratch) -> Shell {
    let mut shell = Shell::new()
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
        .env_remove("NO_COLOR");
    for key in KEYS {
        shell = shell.env_remove(format!(
            "ONO_{}",
            key.0.to_ascii_uppercase().replace('.', "_")
        ));
    }
    shell
}

/// Every key D2 adds, with its built-in default as `get config | to json` writes it.
const KEYS: [(&str, &str); 7] = [
    ("render.tty", "\"auto\""),
    ("render.color", "\"auto\""),
    ("render.unicode", "\"auto\""),
    ("render.density", "\"normal\""),
    ("render.progress", "\"auto\""),
    ("render.reduced_motion", "false"),
    ("completion.guidance", "true"),
];

/// The one `ono.config-setting/1` record `get config <key>` answers with.
fn setting(shell: Shell, key: &str) -> Value {
    let run = shell
        .args(["-c", &format!("get config {key} | to json")])
        .run();
    run.assert_success();
    let parsed: Value = serde_json::from_str(run.stdout().trim())
        .unwrap_or_else(|error| panic!("{error}: {:?} / {:?}", run.stdout(), run.stderr()));
    parsed
        .as_array()
        .and_then(|rows| rows.first())
        .cloned()
        .unwrap_or_else(|| panic!("one record for {key}, got {parsed}"))
}

fn effective(record: &Value) -> (String, String) {
    (
        record["value"].to_string(),
        record["layer"].as_str().unwrap_or_default().to_owned(),
    )
}

#[test]
fn should_declare_every_presentation_setting_with_its_default() {
    let dir = scratch();
    for (key, default) in KEYS {
        let record = setting(isolated(&dir), key);
        assert_eq!(
            effective(&record),
            (default.to_owned(), "default".to_owned()),
            "{key} is in the catalogue at its built-in default: {record}"
        );
        assert!(
            !record["description"]
                .as_str()
                .unwrap_or_default()
                .is_empty(),
            "{key} says what it does"
        );
    }
}

#[test]
fn should_refuse_a_presentation_word_the_setting_does_not_know() {
    let dir = scratch();
    let run = isolated(&dir)
        .args(["-c", "set config render.color = sometimes"])
        .run();
    assert_ne!(run.status().code(), 0, "an unknown word is refused");
    assert!(
        run.stderr().contains("type.mismatch") && run.stderr().contains("always"),
        "the refusal names the words it takes: {}",
        run.stderr()
    );
    let kept = setting(isolated(&dir), "render.color");
    assert_eq!(effective(&kept).0, "\"auto\"");
}

#[test]
fn should_read_no_color_as_the_environment_layers_render_color_never() {
    let dir = scratch();
    for value in ["1", "yes", "0"] {
        let record = setting(isolated(&dir).env("NO_COLOR", value), "render.color");
        assert_eq!(
            effective(&record),
            ("\"never\"".to_owned(), "environment".to_owned()),
            "NO_COLOR={value:?} is render.color=never at the environment layer: {record}"
        );
    }
}

#[test]
fn should_leave_colour_alone_when_no_color_is_set_but_empty() {
    // no-color.org: "when present and not an empty string" (ADR-1129, ADR-1147).
    let dir = scratch();
    let record = setting(isolated(&dir).env("NO_COLOR", ""), "render.color");
    assert_eq!(
        effective(&record),
        ("\"auto\"".to_owned(), "default".to_owned()),
        "an empty NO_COLOR sets nothing: {record}"
    );
}

#[test]
fn should_let_an_ono_variable_name_the_colour_over_no_color() {
    let dir = scratch();
    let record = setting(
        isolated(&dir)
            .env("NO_COLOR", "1")
            .env("ONO_RENDER_COLOR", "always"),
        "render.color",
    );
    assert_eq!(
        effective(&record),
        ("\"always\"".to_owned(), "environment".to_owned())
    );
}

#[test]
fn should_honour_no_color_even_when_no_configuration_is_read() {
    let dir = scratch();
    let record = setting(
        isolated(&dir).env("NO_COLOR", "1").args(["--no-config"]),
        "render.color",
    );
    assert_eq!(effective(&record).0, "\"never\"", "{record}");
}

#[test]
fn should_rank_the_command_line_over_the_environment_over_the_configuration_file() {
    // v0.7 §28.4: deterministic and inspectable precedence; ADR-0010's layer order.
    let dir = scratch();
    dir.write(
        "ono/config.ono",
        "set config render.color = always\nset config render.tty = rich\n",
    );

    let file = setting(isolated(&dir), "render.color");
    assert_eq!(
        effective(&file),
        ("\"always\"".to_owned(), "user".to_owned())
    );

    let environment = setting(isolated(&dir).env("NO_COLOR", "1"), "render.color");
    assert_eq!(
        effective(&environment),
        ("\"never\"".to_owned(), "environment".to_owned())
    );

    let command_line = setting(
        isolated(&dir).env("NO_COLOR", "1").args(["--color=always"]),
        "render.color",
    );
    assert_eq!(
        effective(&command_line),
        ("\"always\"".to_owned(), "invocation".to_owned())
    );

    let plain = setting(
        isolated(&dir)
            .env("ONO_RENDER_TTY", "auto")
            .args(["--plain"]),
        "render.tty",
    );
    assert_eq!(
        effective(&plain),
        ("\"plain\"".to_owned(), "invocation".to_owned())
    );
}

#[test]
fn should_spell_every_presentation_flag_as_an_invocation_layer_setting() {
    let dir = scratch();
    for (flags, key, value) in [
        (&["--plain"][..], "render.tty", "\"plain\""),
        (&["--rich"][..], "render.tty", "\"rich\""),
        (&["--no-color"][..], "render.color", "\"never\""),
        (&["--color=never"][..], "render.color", "\"never\""),
        (&["--color=auto"][..], "render.color", "\"auto\""),
        (&["--color", "always"][..], "render.color", "\"always\""),
    ] {
        let record = setting(isolated(&dir).args(flags.iter().copied()), key);
        assert_eq!(
            effective(&record),
            (value.to_owned(), "invocation".to_owned()),
            "{flags:?} sets {key}: {record}"
        );
    }
}

#[test]
fn should_refuse_a_colour_flag_word_it_does_not_know_as_a_usage_error() {
    let dir = scratch();
    let run = isolated(&dir)
        .args(["--color=sometimes", "-c", "true"])
        .run();
    assert_eq!(run.status().code(), 2, "{}", run.stderr());
    assert!(run.stderr().contains("--color"), "{}", run.stderr());
}

#[test]
fn should_list_every_presentation_flag_in_the_usage_text() {
    let run = Shell::new().args(["--help"]).run();
    run.assert_success();
    for flag in ["--plain", "--rich", "--no-color", "--color="] {
        assert!(
            run.stdout().contains(flag),
            "`--help` names {flag}: {}",
            run.stdout()
        );
    }
}
