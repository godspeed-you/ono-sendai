//! How a person sees what went wrong (v0.7 §26, §10.6, §7.8; ADR-1135, ADR-1236).
//!
//! Parse, type, provider, execution and refusal diagnostics are already structured; these goldens
//! fix how each one reads in the three projections a person meets — rich (a colour terminal),
//! no-colour (a terminal with `NO_COLOR`) and plain (standard error redirected) — with the
//! severity as a word, the stable code, the message, the span, the causes, the related reference
//! and the help, each only where the diagnostic carries it (§26.2).
//!
//! The goldens are presentation snapshots, never a data contract (§47's closing sentence): the
//! error value a script catches is the same whatever is drawn here.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::path::Path;

use ono_cli::report::Reporter;
use ono_core::ErrorCode;
use ono_render::Presentation;
use ono_testkit::Shell;
use ono_value::{ErrorValue, Value, ValueRef};

/// The rich projection: a colour terminal.
const RICH: Presentation = Presentation::Terminal;
/// A terminal a person reads without colour (`NO_COLOR`, `--no-color`).
const NO_COLOUR: Presentation = Presentation::Plain;
/// Standard error redirected to a file.
const PLAIN: Presentation = Presentation::Redirect;

/// The colour the default theme gives `ui.danger` and `ui.error.code`, and `ui.error.hint`.
const RED: &str = "\u{1b}[1;38;5;203m";
const DIM: &str = "\u{1b}[2;38;5;244m";
const RESET: &str = "\u{1b}[0m";

fn error_lines(presentation: Presentation, error: &ErrorValue) -> Vec<String> {
    Reporter::new(presentation).error_lines(error)
}

fn parse_lines(presentation: Presentation, source: &str) -> Vec<String> {
    let parsed = ono_parser::parse(source);
    let reporter = Reporter::new(presentation);
    parsed
        .diagnostics()
        .iter()
        .flat_map(|diagnostic| reporter.diagnostic_lines(source, diagnostic))
        .collect()
}

/// A type error: a message and the help the type rules know, no span — an error value carries
/// none of its own (`ono.error/1` `span` is null).
fn type_error() -> ErrorValue {
    ErrorValue::new(
        ErrorCode::TypeMismatch,
        "`+` cannot add a string to an integer",
    )
    .with_help("convert one side first: `($x | into int) + 1`")
}

/// A provider error: the provider is named in metadata, which is machine detail, and the error
/// carries no help.
fn provider_error() -> ErrorValue {
    ErrorValue::new(
        ErrorCode::ProviderUnavailable,
        "no service manager answers on this host",
    )
    .with_metadata("provider", Value::string("systemd"))
}

/// An execution error raised from another one: the target it is about and its cause.
fn execution_error() -> ErrorValue {
    ErrorValue::new(ErrorCode::IoNotFound, "the configuration could not be read")
        .with_target(ValueRef::path(Path::new("/etc/ono/config.toml")))
        .with_source(
            ErrorValue::new(ErrorCode::IoPermissionDenied, "permission denied")
                .with_target(ValueRef::path(Path::new("/etc/ono"))),
        )
        .with_help("the shell starts with its defaults; nothing has changed")
}

/// A refusal: the census of `refusals.yaml` names the metadata that says which boundary decided.
fn refusal() -> ErrorValue {
    ErrorValue::new(
        ErrorCode::ResourceItemLimit,
        "`sort` holds more values than the pipeline allows",
    )
    .with_metadata("stage", Value::string("sort"))
    .with_metadata("ceiling", Value::string("pipeline.max_items"))
    .with_metadata("limit", Value::Int(100))
    .with_help("raise `pipeline.max_items`, or narrow the stream before `sort`")
}

#[test]
fn should_render_every_diagnostic_kind_in_every_profile() {
    // Parse: the span is shown under the source it points at, by display width (§10.6).
    let source = "get process | where cpu >";
    let parse_plain = vec![
        "ono: error: Ono-Sendai-E0002 parse.incomplete expected a value, found the end of the \
         input (line 1, column 26)"
            .to_owned(),
        "  get process | where cpu >".to_owned(),
        "                           ^".to_owned(),
    ];
    assert_eq!(parse_lines(PLAIN, source), parse_plain, "parse, plain");
    assert_eq!(
        parse_lines(NO_COLOUR, source),
        parse_plain,
        "parse, no colour"
    );
    let mut parse_rich = parse_plain.clone();
    parse_rich[0] = format!(
        "ono: {RED}error{RESET}: {RED}Ono-Sendai-E0002 parse.incomplete{RESET} expected a value, \
         found the end of the input (line 1, column 26)"
    );
    assert_eq!(parse_lines(RICH, source), parse_rich, "parse, rich");

    // Type: no span, a help line.
    let type_plain = vec![
        "ono: error: Ono-Sendai-E0201 type.mismatch `+` cannot add a string to an integer"
            .to_owned(),
        "  help: convert one side first: `($x | into int) + 1`".to_owned(),
    ];
    assert_eq!(error_lines(PLAIN, &type_error()), type_plain, "type, plain");
    assert_eq!(
        error_lines(NO_COLOUR, &type_error()),
        type_plain,
        "type, no colour"
    );
    assert_eq!(
        error_lines(RICH, &type_error()),
        vec![
            format!(
                "ono: {RED}error{RESET}: {RED}Ono-Sendai-E0201 type.mismatch{RESET} `+` cannot \
                 add a string to an integer"
            ),
            format!("  help: {DIM}convert one side first: `($x | into int) + 1`{RESET}"),
        ],
        "type, rich"
    );

    // Provider: nothing but the headline — no help is invented for symmetry (§26.2).
    let provider_plain = vec![
        "ono: error: Ono-Sendai-E0401 provider.unavailable no service manager answers on this host"
            .to_owned(),
    ];
    assert_eq!(error_lines(PLAIN, &provider_error()), provider_plain);
    assert_eq!(error_lines(NO_COLOUR, &provider_error()), provider_plain);
    assert_eq!(
        error_lines(RICH, &provider_error()),
        vec![format!(
            "ono: {RED}error{RESET}: {RED}Ono-Sendai-E0401 provider.unavailable{RESET} no \
             service manager answers on this host"
        )]
    );

    // Execution: the related reference and the whole cause chain, then the help.
    let execution_plain = vec![
        "ono: error: Ono-Sendai-E0301 io.not_found the configuration could not be read".to_owned(),
        "  target: /etc/ono/config.toml".to_owned(),
        "  caused by: Ono-Sendai-E0302 io.permission_denied permission denied".to_owned(),
        "    target: /etc/ono".to_owned(),
        "  help: the shell starts with its defaults; nothing has changed".to_owned(),
    ];
    assert_eq!(error_lines(PLAIN, &execution_error()), execution_plain);
    assert_eq!(error_lines(NO_COLOUR, &execution_error()), execution_plain);
    assert_eq!(
        error_lines(RICH, &execution_error()),
        vec![
            format!(
                "ono: {RED}error{RESET}: {RED}Ono-Sendai-E0301 io.not_found{RESET} the \
                 configuration could not be read"
            ),
            "  target: /etc/ono/config.toml".to_owned(),
            format!(
                "  caused by: {RED}Ono-Sendai-E0302 io.permission_denied{RESET} permission denied"
            ),
            "    target: /etc/ono".to_owned(),
            format!("  help: {DIM}the shell starts with its defaults; nothing has changed{RESET}"),
        ]
    );

    // Refusal: the boundary's own metadata, in the census's order.
    let refusal_plain = vec![
        "ono: error: Ono-Sendai-E1101 resource.item_limit `sort` holds more values than the \
         pipeline allows"
            .to_owned(),
        "  stage: sort".to_owned(),
        "  ceiling: pipeline.max_items".to_owned(),
        "  limit: 100".to_owned(),
        "  help: raise `pipeline.max_items`, or narrow the stream before `sort`".to_owned(),
    ];
    assert_eq!(error_lines(PLAIN, &refusal()), refusal_plain);
    assert_eq!(error_lines(NO_COLOUR, &refusal()), refusal_plain);
    let rich = error_lines(RICH, &refusal());
    assert_eq!(
        strip(&rich),
        refusal_plain,
        "colour only supplements the text (§7.8)"
    );
    assert!(rich[0].contains(&format!("{RED}error{RESET}")));
}

#[test]
fn should_place_the_caret_under_wide_and_combining_text() {
    // Before the error: a CJK string, two cells per character, and a decomposed `é`, two
    // characters in one cell. Under it: a CJK character, three bytes in two cells. The caret is
    // measured with the renderers' one display width (§10.6, §20.3, ADR-1143).
    let source = "echo \"日本e\u{301}\" | where 語 >";
    let lines = parse_lines(PLAIN, source);
    assert_eq!(lines[1], format!("  {source}"));
    assert_eq!(
        lines[2],
        format!("{}^^", " ".repeat(2 + 21)),
        "the caret starts after 21 cells and covers the two of `語`:\n{}",
        lines.join("\n")
    );

    // Each character of a wide token is diagnosed on its own, and the run covers its two cells
    // and nothing after it.
    let source = "echo 1 | where 日本 >";
    let lines = parse_lines(PLAIN, source);
    assert_eq!(lines[1], format!("  {source}"));
    assert_eq!(
        lines[2],
        format!("{}^^", " ".repeat(2 + 15)),
        "the run covers `日` and not the bytes after it:\n{}",
        lines.join("\n")
    );

    // An emoji joined of three, two cells, and ambiguous-width text, one cell each, before the
    // error: the caret still starts where the terminal draws `語` (v0.7 §47 Unicode).
    let source = "echo \"👨\u{200d}👩\u{200d}👧½→\" | where 語 >";
    let lines = parse_lines(PLAIN, source);
    assert_eq!(lines[1], format!("  {source}"));
    assert_eq!(
        lines[2],
        format!("{}^^", " ".repeat(2 + 20)),
        "the caret starts after 20 cells — the family emoji is two:\n{}",
        lines.join("\n")
    );
}

#[test]
fn should_keep_the_order_of_several_diagnostics() {
    // The parser reports two problems in this line; the reporter shows them in its order (§26.5).
    let source = "echo \"日本語\" | where é >";
    let produced: Vec<String> = ono_parser::parse(source)
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.message().to_owned())
        .collect();
    assert!(produced.len() >= 2, "the fixture has several diagnostics");

    let run = Shell::new().env("NO_COLOR", "1").args(["-c", source]).run();
    let headlines: Vec<&str> = run
        .stderr()
        .lines()
        .filter(|line| line.starts_with("ono: error: "))
        .collect();
    assert_eq!(headlines.len(), produced.len(), "{}", run.stderr());
    for (headline, message) in headlines.iter().zip(&produced) {
        assert!(
            headline.contains(message.as_str()),
            "the diagnostics keep the parser's order: {}",
            run.stderr()
        );
    }
}

#[test]
fn should_render_no_hint_where_none_exists() {
    for presentation in [RICH, NO_COLOUR, PLAIN] {
        let lines = error_lines(presentation, &provider_error());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines.iter().all(|line| !line.contains("help")),
            "a diagnostic without help shows none (§26.2, §26.4): {lines:?}"
        );
        let lines = parse_lines(presentation, "get process | where cpu >");
        assert!(
            lines.iter().all(|line| !line.contains("help")),
            "a parse diagnostic without help shows none: {lines:?}"
        );
        // No target, no cause, no metadata line is synthesised either.
        assert!(
            lines
                .iter()
                .all(|line| !line.contains("target:") && !line.contains("caused by:")),
            "{lines:?}"
        );
    }
}

#[test]
fn should_keep_value_text_in_a_diagnostic_inert() {
    // A target, a cause and a help line all carry text a user does not control (§32.1).
    let error = ErrorValue::new(ErrorCode::IoNotFound, "gone\u{1b}]0;owned\u{7}")
        .with_target(ValueRef::name("evil\u{1b}[2Jname"))
        .with_source(ErrorValue::new(ErrorCode::IoNotFound, "cause\u{1b}[31m"))
        .with_help("help\u{9b}31m");
    for presentation in [RICH, NO_COLOUR, PLAIN] {
        let lines = strip(&error_lines(presentation, &error));
        for line in &lines {
            assert!(
                !line
                    .chars()
                    .any(|c| c == '\u{1b}' || c == '\u{9b}' || c == '\u{7}'),
                "no control character from a value reaches the terminal: {line:?}"
            );
        }
    }
}

#[test]
fn should_say_error_in_words_on_standard_error() {
    let run = Shell::new()
        .env("NO_COLOR", "1")
        .args(["-c", "cd /nonexistent-directory-of-this-test"])
        .run();
    assert!(
        run.stderr()
            .lines()
            .any(|line| line.starts_with("ono: error: Ono-Sendai-E0301 io.not_found ")),
        "the severity reads as a word before the code (§7.8): {}",
        run.stderr()
    );
}

/// `lines` with the colour sequences the theme added taken out — and only those, so a control
/// character a value smuggled in would still show.
fn strip(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.replace(RED, "").replace(DIM, "").replace(RESET, ""))
        .collect()
}

#[test]
fn should_report_an_error_every_value_raised_alike_once_with_its_count() {
    // Dogfood DF-7 (v0.7 §26.5, §44.1): `get process | where cpu > "x"` printed `type.mismatch
    // cannot compare float and string` 539 times, a `target:` line each. A failure that differs
    // only in the value it is about is one diagnostic, with the first value it was about and how
    // many more raised it (ADR-1296) — whether or not any value survived the stage.
    let mut rows = String::from("let rows = [");
    for index in 0..40 {
        rows.push_str(&format!("{{a: {index}}}, "));
    }
    rows.push_str("{a: 99}]; $rows");
    for (script, survivors) in [
        (format!("{rows} | where a > \"x\""), false),
        (
            "let rows = [{a: 5}, {a: \"y\"}, {a: \"z\"}, {a: \"w\"}]; $rows | where a > 2"
                .to_owned(),
            true,
        ),
    ] {
        let run = Shell::new()
            .env("NO_COLOR", "1")
            .args(["--no-config", "-c", &script])
            .run();
        let stderr = run.stderr();
        let errors = stderr
            .lines()
            .filter(|line| line.contains("type.mismatch"))
            .count();
        assert_eq!(errors, 1, "`{script}`: one diagnostic:\n{stderr}");
        let more = if survivors { 2 } else { 40 };
        assert!(
            stderr.contains(&format!("the same error for {more} more values")),
            "`{script}`: the count of the values it stands for:\n{stderr}"
        );
        assert_eq!(
            stderr
                .lines()
                .filter(|line| line.contains("target:"))
                .count(),
            0,
            "`{script}`: maps have no identity to name:\n{stderr}"
        );
        if survivors {
            assert!(run.stdout().contains('5'), "{}", run.stdout());
        }
    }
}

#[cfg(feature = "temporal")]
#[test]
fn should_read_an_instant_in_an_error_as_the_prompt_reads_it() {
    // Dogfood DF-22 (v0.7 §14.7; ADR-1245): the prompt read `@05:13:47`, local, and the error of
    // the same instant `nothing recorded 2026-12-02T04:13:47.87…Z`. An instant in an error's
    // message or help is read in the session's zone by the one wall-clock formatter; the error
    // value keeps its message (ADR-1307).
    let home = ono_testkit::scratch();
    let run = Shell::new()
        .env("TZ", "Etc/GMT-2")
        .env("HOME", home.path().display().to_string())
        .env("NO_COLOR", "1")
        .args([
            "--no-config",
            "-c",
            "at 2020-01-01T00:00:00Z | count; get process | take 1",
        ])
        .run();
    let stderr = run.stderr();
    assert!(
        stderr.contains("nothing recorded 2020-01-01 02:00:00 +02:00"),
        "the instant reads as the wall clock in the session's zone: {stderr}"
    );
    assert!(!stderr.contains("2020-01-01T00:00:00Z"), "{stderr}");
}

#[test]
fn should_say_no_process_has_a_named_pid_rather_than_that_it_exited() {
    // Dogfood DF-27 (v0.7 §26.4): `inspect process 999999` said "the process was listed and then
    // read; it exited in between" about a pid nothing had listed. The help says what is true.
    for script in ["get process 2147483646", "inspect process 2147483646"] {
        let run = Shell::new()
            .env("NO_COLOR", "1")
            .args(["--no-config", "-c", script])
            .run();
        let stderr = run.stderr();
        assert!(!run.status().is_success(), "`{script}` fails");
        assert!(
            !stderr.contains("listed and then read"),
            "`{script}`: nothing listed it: {stderr}"
        );
        assert!(
            stderr.contains("no process has pid 2147483646"),
            "`{script}`: {stderr}"
        );
    }
}
