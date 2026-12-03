//! Ordinary output through the descriptor and the host view tree, at the real binary (v0.7 §5–§8,
//! §15.5–§15.6, §27, §43.2; ADR-1156 … ADR-1160).
//!
//! What a person reads is decided by one resolution — the user's projection, then the command's
//! hint, then the schema contract, then the values' shape — and drawn as plain text that carries
//! no terminal control, cannot be mistaken for a pipeline operation, and never changes what the
//! command did.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::Duration;

use ono_process::{Command, Executor, WindowSize};
use ono_testkit::{Scratch, Shell, scratch};

mod support;
use support::read_until;

/// `script` run by `ono -c`, its standard output a pipe, with no colour asked for.
fn run(script: &str) -> ono_testkit::Run {
    Shell::new()
        .env("NO_COLOR", "1")
        .env_remove("COLUMNS")
        .args(["-c", script])
        .run()
}

#[test]
fn should_draw_the_view_family_the_user_asked_for_over_the_one_the_contract_names() {
    // `ono.execution-plan/1` names the `execution-plan` family (ADR-1157): left alone it draws as
    // spec §42.1's PIPELINE layout. `view tree` is the user's own request, which outranks the
    // contract (v0.7 §5.5, ADR-1156).
    let plain = run("let p = (explain get process); $p");
    plain.assert_success();
    assert!(
        plain.stdout().starts_with("PIPELINE"),
        "the contract's family draws a plan: {}",
        plain.stdout()
    );

    let asked = run("let p = (explain get process); $p | view tree");
    asked.assert_success();
    assert!(
        asked.stdout().starts_with("ono.execution-plan/1"),
        "the user's `view tree` draws the plan record as a tree: {}",
        asked.stdout()
    );
    assert!(!asked.stdout().contains("PIPELINE"), "{}", asked.stdout());
}

/// Everything `ono -c <script>` wrote to a pseudo-terminal as its standard output: the destination
/// a person reads, where the display preview applies.
fn at_a_terminal(home: &Scratch, script: &str) -> String {
    let mut executor = Executor::detached();
    let command = Command::new(ono_testkit::ono_binary())
        .args(["--no-config", "-c", script])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1")
        .env("HOME", home.path().display().to_string())
        .current_dir(home.path());
    let mut session = executor
        .run_pty(&command, WindowSize::new(40, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    // The shell exits after the script; read until the terminal closes.
    let seen = read_until(&mut session, "\u{0}never", Duration::from_secs(30));
    seen.replace("\r\n", "\n")
}

#[test]
fn should_tell_a_display_preview_from_take() {
    // v0.7 §15.6: `take 2` changes the result; a renderer showing two of many changes only the
    // display, and the two MUST look different (ADR-1159).
    let home = scratch();
    let previewed = at_a_terminal(&home, "set config render.table.max_rows = 2; get process");
    let note = previewed
        .lines()
        .find(|line| line.starts_with("showing 2 of "))
        .unwrap_or_else(|| panic!("a bounded display ends with the preview note:\n{previewed}"));
    assert!(
        note.contains("more hidden from display only"),
        "the note says the omission is display-only and how many values exist: {note:?}"
    );

    let taken = at_a_terminal(&home, "get process | take 2");
    assert!(
        !taken.contains("showing") && !taken.contains("hidden from display"),
        "`take 2` is a pipeline operation: its result is two values and nothing says otherwise:\n{taken}"
    );
    let rows = taken.lines().filter(|line| !line.trim().is_empty()).count();
    assert_eq!(rows, 3, "a header and the two values `take` kept:\n{taken}");

    // And a pipe, which is not a display, gets every value with no note.
    let piped = run("set config render.table.max_rows = 2; get process");
    piped.assert_success();
    assert!(!piped.stdout().contains("showing"), "{}", piped.stdout());
    assert!(piped.stdout().lines().count() > 3, "{}", piped.stdout());
}

#[test]
fn should_keep_every_value_in_a_rendering_the_pipeline_carries() {
    // F1-ARC B2: `format table` and `format list` produce a value — a string that a variable, a
    // pipe or a file receives — and a display preview never applies inside a value (v0.7 §15.5,
    // §15.6; ADR-1159, ADR-1163). Only the user's own `--max-rows` bounds it.
    let all = run("get process | count | to json");
    all.assert_success();
    let total: Vec<usize> = serde_json::from_str(all.stdout().trim()).expect("a count");
    assert!(
        total.first().is_some_and(|total| *total > 2),
        "the machine runs more than two processes"
    );

    for view in ["table", "list"] {
        let rendered = run(&format!(
            "set config render.table.max_rows = 2; get process | format {view}"
        ));
        rendered.assert_success();
        assert!(
            !rendered.stdout().contains("hidden from display"),
            "`format {view}` carried a display preview into its value:\n{}",
            rendered.stdout()
        );
    }
    let table = run("set config render.table.max_rows = 2; get process | format table");
    let rows = table
        .stdout()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    assert!(
        rows > 3,
        "`format table` holds every process, not the configured preview of two:\n{}",
        table.stdout()
    );

    let bounded =
        run("set config render.table.max_rows = 2; get process | format table --max-rows 1");
    bounded.assert_success();
    assert!(
        bounded
            .stdout()
            .lines()
            .any(|line| line.starts_with("showing 1 of ")),
        "the user's own `--max-rows` bounds the rendering and says so:\n{}",
        bounded.stdout()
    );
}

/// Whether `bytes` hold anything a terminal acts on: ESC (and with it every CSI, SGR and OSC), the
/// C1 controls CSI and OSC, and BEL.
fn terminal_controls(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Vec::new();
    for (index, character) in text.char_indices() {
        if matches!(character, '\u{1b}' | '\u{9b}' | '\u{9d}' | '\u{7}') {
            let from = index.saturating_sub(20);
            found.push(format!(
                "{character:?} after {:?}",
                text.get(from..index).unwrap_or_default()
            ));
        }
    }
    found
}

/// One script per view family a result can be drawn in, and the ordinary decorations around them.
const EVERY_FAMILY: &[&str] = &[
    "get process | take 3",
    "get process --tree | take 2",
    "get process | take 2 | format list",
    "get process | take 1 | view tree",
    "get process | take 2 | format raw",
    "get process | take 1 | select name | to text | format hex",
    "let p = (explain get process); $p",
    "get context",
    "let x = [{a: 1, b: null}, {a: 2, b: \"\"}]; $x",
    "set config render.table.max_rows = 1; get process | format table",
    "get file /no/such/file",
];

#[test]
fn should_write_no_escape_bytes_to_a_redirect() {
    // v0.7 §8.3, §27.3, §33.5: a pipe and a file get plain text. A terminal-looking environment
    // with colour asked for everywhere must not leak a single control into either.
    let home = scratch();
    for script in EVERY_FAMILY {
        let piped = Shell::new()
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env_remove("NO_COLOR")
            .args(["-c", script])
            .run();
        assert!(
            !piped.stdout().trim().is_empty() || !piped.stderr().trim().is_empty(),
            "`{script}` printed something"
        );
        let leaked = terminal_controls(piped.stdout_bytes());
        assert!(leaked.is_empty(), "`{script}` wrote {leaked:?} to a pipe");
        let leaked = terminal_controls(piped.stderr().as_bytes());
        assert!(
            leaked.is_empty(),
            "`{script}` wrote {leaked:?} to a piped stderr"
        );
    }

    // And Ono's own redirection writes a file the same way.
    let file = home.path().join("redirected.txt");
    Shell::new()
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env_remove("NO_COLOR")
        .args(["-c", &format!("get process --tree > {}", file.display())])
        .run()
        .assert_success();
    let written = std::fs::read(&file).expect("the redirection wrote the file");
    assert!(!written.is_empty(), "the file holds the table");
    let leaked = terminal_controls(&written);
    assert!(leaked.is_empty(), "a redirected file holds {leaked:?}");
}

#[test]
fn should_render_only_the_selected_fields_after_select() {
    // v0.7 §6.6: `select` is the user's projection, and the renderer never reconstructs a field
    // the default view would have shown.
    let table = run("get process | select pid name | take 3");
    table.assert_success();
    let header: Vec<&str> = table
        .stdout()
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    assert_eq!(header, ["PID", "NAME"], "{}", table.stdout());
    for column in ["CPU", "MEMORY", "USER", "TYPE"] {
        assert!(
            !table.stdout().contains(column),
            "`{column}` is not a selected field and is not a column:\n{}",
            table.stdout()
        );
    }

    // At a colour terminal with a preview bound, the result count is said on a line of its own
    // below the rows, and the header is still exactly the selected fields (FINAL-TST NOTE 9).
    let home = scratch();
    let drawn = at_a_capable_terminal(
        &home,
        &[],
        &[("TERM", "xterm-256color")],
        WindowSize::new(40, 120),
        "set config render.table.max_rows = 2; get process | select pid name",
    );
    let readable: Vec<String> = drawn.lines().map(strip_sgr).collect();
    let header: Vec<&str> = readable
        .first()
        .map(|line| line.split_whitespace().collect())
        .unwrap_or_default();
    assert_eq!(header, ["PID", "NAME"], "{readable:#?}");
    let counted = readable
        .iter()
        .position(|line| line.contains("showing 2 of"))
        .unwrap_or_else(|| panic!("the preview says how many values there are: {readable:#?}"));
    assert_eq!(
        counted, 3,
        "the count follows the header and the two rows, on a line of its own: {readable:#?}"
    );

    let list = run("get process | select pid name | take 2 | format list");
    list.assert_success();
    for line in list.stdout().lines().filter(|line| !line.trim().is_empty()) {
        assert!(
            line.starts_with("pid") || line.starts_with("name"),
            "a record shows the selected fields and nothing else: {line:?}"
        );
    }
}

/// The bytes of `script`'s standard output, under each presentation the shell can be in.
fn under_every_profile(script: &str) -> Vec<(String, Vec<u8>)> {
    let mut seen = Vec::new();
    let plain = |label: &str, shell: Shell| {
        let run = shell.run();
        run.assert_success();
        (label.to_owned(), run.stdout_bytes().to_vec())
    };
    seen.push(plain("a pipe", Shell::new().args(["-c", script])));
    seen.push(plain(
        "NO_COLOR",
        Shell::new().env("NO_COLOR", "1").args(["-c", script]),
    ));
    seen.push(plain(
        "TERM=dumb",
        Shell::new().env("TERM", "dumb").args(["-c", script]),
    ));
    seen.push(plain(
        "COLUMNS=20",
        Shell::new().env("COLUMNS", "20").args(["-c", script]),
    ));
    seen.push(plain(
        "COLUMNS=300",
        Shell::new().env("COLUMNS", "300").args(["-c", script]),
    ));
    seen.push(plain(
        "a one-row preview",
        Shell::new().args([
            "-c",
            &format!("set config render.table.max_rows = 1; {script}"),
        ]),
    ));
    seen.push(plain(
        "the neon theme",
        Shell::new().args(["-c", &format!("set config theme.name = \"neon\"; {script}")]),
    ));
    let home = scratch();
    seen.push((
        "a terminal".to_owned(),
        at_a_terminal(&home, script).into_bytes(),
    ));
    // Colour and rich terminals of two sizes, and the flags that choose the profile there
    // (FINAL-TST S3): what a serialiser writes at a terminal is what it writes to a pipe.
    for (label, flags, environment, size) in [
        (
            "a 256-colour terminal, 30x60",
            &[][..],
            &[("TERM", "xterm-256color")][..],
            WindowSize::new(30, 60),
        ),
        (
            "a truecolor terminal, 50x200",
            &[][..],
            &[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")][..],
            WindowSize::new(50, 200),
        ),
        (
            "--color=always at a terminal",
            &["--color=always"][..],
            &[("TERM", "xterm-256color")][..],
            WindowSize::new(40, 120),
        ),
        (
            "--plain at a terminal",
            &["--plain"][..],
            &[("TERM", "xterm-256color")][..],
            WindowSize::new(40, 120),
        ),
        (
            "--rich at a terminal",
            &["--rich"][..],
            &[("TERM", "xterm-256color")][..],
            WindowSize::new(40, 120),
        ),
    ] {
        seen.push((
            label.to_owned(),
            at_a_capable_terminal(&home, flags, environment, size, script).into_bytes(),
        ));
    }
    seen
}

/// Everything `ono -c <script>` wrote to a pseudo-terminal of `size` with `environment` and no
/// `NO_COLOR`, the line discipline's `\r\n` read back as the `\n` the shell wrote.
fn at_a_capable_terminal(
    home: &Scratch,
    flags: &[&str],
    environment: &[(&str, &str)],
    size: WindowSize,
    script: &str,
) -> String {
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(["--no-config"])
        .args(flags.iter().copied())
        .args(["-c", script])
        .env_remove("NO_COLOR")
        .env_remove("COLUMNS")
        .env_remove("COLORTERM")
        .env("HOME", home.path().display().to_string())
        .current_dir(home.path());
    for (name, value) in environment {
        command = command.env(*name, *value);
    }
    let mut session = Executor::detached()
        .run_pty(&command, size)
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    read_until(&mut session, "\u{0}never", Duration::from_secs(30)).replace("\r\n", "\n")
}

#[test]
fn should_serialise_the_same_bytes_under_every_profile() {
    // v0.7 §27.1, §27.2: a serializer reads values, never a view — no profile, width, theme or
    // render setting reaches its bytes.
    // Unit-bearing fields among them: a byte size, a duration and a percentage, which a terminal
    // shows as `1.20 MiB`, `3.00s` and `12.5%` and a serialiser writes as the typed value.
    let data = "let x = [{name: \"alpha\", size: 1258292, took: 3s, used: 1.2MiB, share: 12.5%, note: null, flag: false}, {name: \"\", size: 0, took: 250ms, used: 0B, share: 0%, note: \"x y\", flag: true}]; $x";
    for format in ["to json", "to yaml", "to csv", "to jsonl"] {
        let script = format!("{data} | {format}");
        let seen = under_every_profile(&script);
        let (first_label, first) = &seen[0];
        assert!(!first.is_empty(), "`{format}` wrote something");
        assert!(
            !String::from_utf8_lossy(first).contains("MiB"),
            "`{format}` writes the typed size, not its display: {}",
            String::from_utf8_lossy(first)
        );
        for (label, bytes) in &seen[1..] {
            assert_eq!(
                String::from_utf8_lossy(bytes),
                String::from_utf8_lossy(first),
                "`{format}` wrote different bytes under {label} than under {first_label}"
            );
        }
    }
}

#[test]
fn should_keep_the_exit_status_when_rendering_degrades() {
    // v0.7 §43.2: presentation never overwrites the semantic exit status — not a width too narrow
    // for a table, not a dumb terminal, not a preview bound.
    for (script, expected) in [
        ("get process | take 5", 0),
        ("get file /no/such/file", 1),
        ("let x = [{a: null}]; $x", 0),
    ] {
        for (label, shell) in [
            ("wide", Shell::new().env("COLUMNS", "300")),
            ("too narrow for a table", Shell::new().env("COLUMNS", "20")),
            ("dumb", Shell::new().env("TERM", "dumb")),
            (
                "previewed",
                Shell::new().env("ONO_RENDER_TABLE_MAX_ROWS", "1"),
            ),
        ] {
            let run = shell.args(["-c", script]).run();
            assert_eq!(
                run.status().code(),
                expected,
                "`{script}` exits with its execution's status when the output is {label}"
            );
        }
    }
}

/// `ONO_TEST_RENDER_FAILURE` makes the renderer fail on purpose — `styled` only when it paints
/// colour, `always` in every presentation — so a renderer bug can be stood in for. Release builds
/// read it too, because the binary the acceptance referee runs is one (ADR-1173); it hides only the
/// terminal presentation, never data written to a pipe or a file, and leaves the status unchanged.
/// Only a run with `--no-config` reads it (ADR-1332).
const RENDER_FAILURE: &str = "ONO_TEST_RENDER_FAILURE";

#[cfg(feature = "change")]
#[test]
fn should_not_let_an_inherited_render_failure_hide_a_plan() {
    // FINAL-SEC N2: inherited by an ordinary session, `ONO_TEST_RENDER_FAILURE=always` hid every
    // view — `plan remove file` showed only "the result could not be rendered", its risk and
    // protection with it. The hook is the harness's, read only by a run with `--no-config`.
    let home = scratch();
    let victim = home.path().join("victim");
    std::fs::write(&victim, "x\n").expect("a file to plan the removal of");
    let script = format!("plan remove file {}", victim.display());
    let inherited = Shell::new()
        .env(RENDER_FAILURE, "always")
        .args(["-c", &script])
        .run();
    inherited.assert_success();
    for heading in ["PLAN", "protection", "risk"] {
        assert!(
            inherited.stdout().contains(heading),
            "an inherited hook hides nothing: `{heading}` is drawn: {}",
            inherited.output()
        );
    }
    let harness = Shell::new()
        .env(RENDER_FAILURE, "always")
        .args(["--no-config", "-c", &script])
        .run();
    assert!(
        harness.stderr().contains("could not be rendered"),
        "the harness's run still takes it: {}",
        harness.output()
    );
}

#[test]
fn should_keep_the_exit_status_when_rendering_fails() {
    // v0.7 §5.6, §45.2: "Attempt plain rendering; emit a presentation diagnostic; preserve
    // command result/exit semantics." §43.2: presentation never overwrites the exit code. Until
    // ADR-1167 a renderer panic ended `-c` with 101 and the REPL with it.
    for (script, expected) in [("get process | take 2", 0), ("get file /no/such/file", 1)] {
        // The rich renderer fails: the plain one draws the result, and one diagnostic says so.
        let styled = Shell::new()
            .env(RENDER_FAILURE, "styled")
            .env_remove("NO_COLOR")
            .args(["--no-config", "--color=always", "-c", script])
            .run();
        assert_eq!(
            styled.status().code(),
            expected,
            "`{script}` keeps its status when the rich renderer fails: {}",
            styled.stderr()
        );
        assert!(
            !styled.stderr().contains("panicked"),
            "a renderer failure is a diagnostic, not a crash report: {}",
            styled.stderr()
        );
        if expected == 0 {
            assert!(
                styled.stdout().contains("PID") && !styled.stdout().contains('\u{1b}'),
                "the plain renderer drew the result: {:?}",
                styled.stdout()
            );
            assert!(
                styled.stderr().contains("presentation"),
                "a presentation diagnostic says the rich rendering failed: {}",
                styled.stderr()
            );
        }

        // Every renderer fails: nothing is drawn, the diagnostic says so, the status stands.
        let failed = Shell::new()
            .env(RENDER_FAILURE, "always")
            .args(["--no-config", "-c", script])
            .run();
        assert_eq!(
            failed.status().code(),
            expected,
            "`{script}` keeps its status when no renderer can draw it: {}",
            failed.stderr()
        );
        assert!(!failed.stderr().contains("panicked"), "{}", failed.stderr());
        if expected == 0 {
            assert!(
                failed.stderr().contains("presentation"),
                "a presentation diagnostic says nothing could be drawn: {}",
                failed.stderr()
            );
        }
    }
}

#[test]
fn should_start_no_program_to_measure_a_terminal_when_none_is_attached() {
    // v0.7 §30.5: "Capability detection must be cheap and bounded." Without a controlling
    // terminal — a container, a service, `setsid` — asking for the window size used to fall back
    // to running `tput cols` and `tput lines`, at every read of the profile: a dozen programs for
    // one `ono -c` statement, and a shell that runs programs nobody asked it to (ADR-1153).
    let home = scratch();
    let marker = home.path().join("tput-ran");
    let tools = home.path().join("tools");
    std::fs::create_dir_all(&tools).expect("a tools directory");
    let tput = tools.join("tput");
    std::fs::write(
        &tput,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\necho 80\n",
            marker.display()
        ),
    )
    .expect("a stand-in tput");
    let mut permissions = std::fs::metadata(&tput)
        .expect("the stand-in")
        .permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(&tput, permissions).expect("an executable stand-in");

    let output = std::process::Command::new("setsid")
        .arg("-w")
        .arg(ono_testkit::ono_binary())
        .args(["--no-config", "-c", "get process | take 1 | count"])
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .env("HOME", home.path())
        .env("TERM", "xterm-256color")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("setsid runs the shell without a controlling terminal");
    assert!(
        output.status.success(),
        "the statement ran: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).lines().last(),
        Some("1"),
        "the statement answered"
    );
    let ran = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        ran.is_empty(),
        "measuring a terminal that is not there started programs: {ran:?}"
    );
}

/// What `ono <arguments>` wrote to a pseudo-terminal 120 columns wide, with exactly the
/// presentation environment given, and the status it ended with.
fn at_a_terminal_with(
    home: &Scratch,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> (String, Option<u8>) {
    let mut executor = Executor::detached();
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", home.path().display().to_string())
        .env("LANG", "C.UTF-8")
        .env_remove("NO_COLOR")
        .env_remove("COLUMNS")
        .env_remove("LINES")
        .env_remove("COLORTERM")
        .env_remove("TERM")
        .current_dir(home.path());
    for (name, value) in environment {
        command = command.env(name, value);
    }
    let mut session = executor
        .run_pty(&command, WindowSize::new(40, 120))
        .map(|session| ono_testkit::Guarded::new(session, ono_process::PtySession::pid))
        .expect("a pseudo-terminal must be available");
    let seen = read_until(&mut session, "\u{0}never", Duration::from_secs(30));
    let status = session
        .wait_timeout(Duration::from_secs(10))
        .ok()
        .flatten()
        .map(|status| status.code());
    (seen.replace("\r\n", "\n"), status)
}

/// The words of the first line that starts with `PID`: a process table's header.
fn process_header(seen: &str) -> Vec<String> {
    let line = seen
        .lines()
        .map(strip_sgr)
        .find(|line| line.trim_start().starts_with("PID"))
        .unwrap_or_else(|| panic!("a process table:\n{seen}"));
    line.split_whitespace().map(str::to_owned).collect()
}

/// `line` without its SGR sequences.
fn strip_sgr(line: &str) -> String {
    let mut drawn = String::new();
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            for next in characters.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            drawn.push(character);
        }
    }
    drawn
}

#[test]
fn should_choose_the_rich_projection_by_the_profile_alone() {
    // v0.7 §1.3, §9.4: the same command at a capable terminal too narrow for the full set — 28
    // columns, where five columns need at least 29 — is drawn in the narrow tier's field set:
    // identity, then the label's `name`, then the best-ranked of the rest (ADR-1171, ADR-1292).
    // `--plain` and a pipe keep every default column, at 58 columns as at any other.
    let home = scratch();
    let capable = [("TERM", "xterm-256color"), ("COLUMNS", "58")];
    let (rich, status) = at_a_terminal_with(
        &home,
        &["--no-config", "-c", "get process | take 3"],
        &[("TERM", "xterm-256color"), ("COLUMNS", "28")],
    );
    assert_eq!(status, Some(0), "{rich}");
    assert_eq!(process_header(&rich), ["PID", "NAME", "CPU"], "{rich}");

    let (plain, status) = at_a_terminal_with(
        &home,
        &["--no-config", "--plain", "-c", "get process | take 3"],
        &capable,
    );
    assert_eq!(status, Some(0), "{plain}");
    assert_eq!(
        process_header(&plain),
        ["PID", "NAME", "CPU", "MEMORY", "USER"],
        "{plain}"
    );

    let piped = Shell::new()
        .env("TERM", "xterm-256color")
        .env("COLUMNS", "58")
        .args(["--no-config", "-c", "get process | take 3"])
        .run();
    piped.assert_success();
    assert_eq!(
        process_header(piped.stdout()),
        ["PID", "NAME", "CPU", "MEMORY", "USER"],
        "{}",
        piped.stdout()
    );
}

#[test]
fn should_fall_back_to_plain_when_the_rich_renderer_fails() {
    // v0.7 §5.6, §45.2: "Attempt plain rendering; emit a presentation diagnostic; preserve
    // command result/exit semantics." At a capable terminal the first attempt is the rich
    // projection; when it fails, the plain renderer draws every default column without colour
    // and the status is the command's (ADR-1167).
    let home = scratch();
    let failing = [
        ("TERM", "xterm-256color"),
        ("COLUMNS", "58"),
        ("ONO_TEST_RENDER_FAILURE", "styled"),
    ];
    let (seen, status) = at_a_terminal_with(
        &home,
        &["--no-config", "-c", "get process | take 2"],
        &failing,
    );
    assert_eq!(status, Some(0), "the status is the command's:\n{seen}");
    assert_eq!(
        process_header(&seen),
        ["PID", "NAME", "CPU", "MEMORY", "USER"],
        "the plain projection drew the result:\n{seen}"
    );
    let table: Vec<&str> = seen
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("PID"))
        .take(3)
        .collect();
    assert!(
        table.iter().all(|line| !line.contains('\u{1b}')),
        "the plain projection is not coloured: {table:?}"
    );
    assert!(
        seen.contains("presentation: the styled rendering failed"),
        "a presentation diagnostic says so:\n{seen}"
    );
    assert!(!seen.contains("panicked"), "{seen}");

    let (failed, status) = at_a_terminal_with(
        &home,
        &["--no-config", "-c", "get file /no/such/file"],
        &failing,
    );
    assert_eq!(status, Some(1), "a failure keeps its status:\n{failed}");

    // Without colour the first attempt is still the rich projection, and its failure is still
    // caught and said.
    let (uncoloured, status) = at_a_terminal_with(
        &home,
        &["--no-config", "--no-color", "-c", "get process | take 2"],
        &failing,
    );
    assert_eq!(status, Some(0), "{uncoloured}");
    assert!(
        uncoloured.contains("presentation: the styled rendering failed"),
        "the rich projection failed and the plain one drew the result:\n{uncoloured}"
    );
    assert_eq!(
        process_header(&uncoloured),
        ["PID", "NAME", "CPU", "MEMORY", "USER"],
        "{uncoloured}"
    );
}

#[test]
fn should_keep_the_sort_key_when_a_narrow_terminal_drops_columns() {
    // v0.7 §38.2: "At 58 columns ... CPU is removed because it is less important than identity
    // and memory in the selected presentation descriptor" — the key the user sorted by is their
    // focus (§44.2), kept after identity (ADR-1172). A `take` after the sort keeps it; a sort by
    // an expression names no field. The narrow tier applies where the full set does not fit or
    // where the compact density is asked for (ADR-1292); which processes a host has decides the
    // first, so the density is asked for here.
    let home = scratch();
    let narrow = [("TERM", "xterm-256color"), ("COLUMNS", "58")];
    for (script, expected) in [
        (
            "get process | sort memory desc | take 3",
            ["PID", "NAME", "MEMORY"],
        ),
        (
            "get process | sort memory | where pid > 0 | take 3",
            ["PID", "NAME", "MEMORY"],
        ),
        (
            "get process | sort @.memory desc | take 3",
            ["PID", "NAME", "CPU"],
        ),
        ("get process | take 3", ["PID", "NAME", "CPU"]),
    ] {
        let script = format!("set config render.density = compact | count; {script}");
        let (seen, status) = at_a_terminal_with(&home, &["--no-config", "-c", &script], &narrow);
        assert_eq!(status, Some(0), "`{script}`:\n{seen}");
        assert_eq!(process_header(&seen), expected, "`{script}`:\n{seen}");
    }
    // The values are the same either way: a pipe gets every default column, sorted.
    let piped = Shell::new()
        .env("COLUMNS", "58")
        .args([
            "--no-config",
            "-c",
            "get process | sort memory desc | take 3",
        ])
        .run();
    piped.assert_success();
    assert_eq!(
        process_header(piped.stdout()),
        ["PID", "NAME", "CPU", "MEMORY", "USER"]
    );
}

#[test]
fn should_show_the_compact_field_set_when_density_is_compact() {
    // v0.7 §9.4, §28.2: `render.density = compact` never offers the full tier, so a wide rich
    // terminal shows the compact field set — four at most — while `normal` shows every default
    // column and a pipe is not affected (ADR-1175).
    let home = scratch();
    let wide = [("TERM", "xterm-256color"), ("COLUMNS", "160")];
    let (normal, _) =
        at_a_terminal_with(&home, &["--no-config", "-c", "get process | take 3"], &wide);
    assert_eq!(
        process_header(&normal),
        ["PID", "NAME", "CPU", "MEMORY", "USER"],
        "{normal}"
    );
    let (compact, status) = at_a_terminal_with(
        &home,
        &[
            "--no-config",
            "-c",
            "set config render.density = compact | count; get process | take 3",
        ],
        &wide,
    );
    assert_eq!(status, Some(0), "{compact}");
    assert_eq!(
        process_header(&compact),
        ["PID", "NAME", "CPU", "MEMORY"],
        "{compact}"
    );
    let piped = Shell::new()
        .args([
            "--no-config",
            "-c",
            "set config render.density = compact | count; get process | take 3",
        ])
        .run();
    piped.assert_success();
    assert_eq!(
        process_header(piped.stdout()),
        ["PID", "NAME", "CPU", "MEMORY", "USER"]
    );
}

#[test]
fn should_give_a_command_the_same_output_type_under_every_profile() {
    // v0.7 §2 invariant 4, §50: "changing command output types depending on terminal
    // capabilities" is rejected. Real commands — a provider's record, a directory listing, a
    // pipeline stage — produce the same values, schemas and field types at a rich terminal, a dumb
    // one, a narrow or wide one, without colour and into a pipe; only their drawing differs.
    let files = scratch();
    files.write("listed/a.txt", "a");
    files.write("listed/b.txt", "bb");
    let listed = files.path().join("listed");
    for script in [
        "get user 0 | inspect | select type schema fields | to json".to_owned(),
        format!(
            "get dir {} | sort name | inspect | select type schema fields | to json",
            listed.display()
        ),
        "get group 0 | select gid name | to json".to_owned(),
        "let x = [{a: 1, b: null}, {a: 2, b: \"x\"}]; $x | where a > 1 | inspect | select type fields | to json"
            .to_owned(),
    ] {
        let seen = under_every_profile(&script);
        let (first_label, first) = &seen[0];
        assert!(
            String::from_utf8_lossy(first).contains('['),
            "`{script}` answered: {:?}",
            String::from_utf8_lossy(first)
        );
        for (label, bytes) in &seen[1..] {
            assert_eq!(
                String::from_utf8_lossy(bytes).trim_end(),
                String::from_utf8_lossy(first).trim_end(),
                "`{script}` answered other values under {label} than under {first_label}"
            );
        }
    }
}

/// A value no width of the test can hold whole, whose two ends say which piece of it a line shows.
const SENTINEL: &str =
    "BEGIN-sentinel-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-END";

/// The lines of `output` that show a piece of the sentinel but not the whole of it, and do not
/// carry the one truncation marker: a cut nobody can tell from a whole value (v0.7 §15.3).
fn silent_cuts(output: &str) -> Vec<String> {
    output
        .lines()
        .filter(|line| {
            let piece = line.contains("BEGIN-sen") || line.contains("xxxx-END");
            piece && !line.contains(SENTINEL) && !line.contains(ono_render::TRUNCATION_MARKER)
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn should_mark_every_cut_in_every_renderer() {
    // v0.7 §15.3: "Truncation MUST be visibly marked." The plain renderer's table, list and tree,
    // the plan view and the temporal change view each lay a value too wide for 40 columns out,
    // and every line that shows a piece of it carries the marker. (The spatial views' cut is
    // `ono-spatial-render`'s `should_mark_a_line_it_had_to_cut_at_the_right_edge`.)
    let home = scratch();
    let directory = home.path().join(SENTINEL);
    std::fs::create_dir_all(&directory).expect("a directory named for the sentinel");
    std::fs::write(directory.join(format!("{SENTINEL}.conf")), "x\n").expect("a file");
    let record = format!("[{{\"name\": \"{SENTINEL}\", \"n\": 1}}]");
    let change = format!(
        "{{\"$record\":{{\"schema\":\"ono.temporal-change/1\",\"fields\":{{\"change_id\":\"c-1\",\
         \"kind\":\"changed\",\"subject\":{{\"label\":\"service/{SENTINEL}\",\"object_type\":\
         \"service\"}},\"from_time\":{{\"$timestamp\":\"2026-08-31T12:17:00Z\"}},\"to_time\":\
         {{\"$timestamp\":\"2026-08-31T12:25:00Z\"}},\"field_changes\":[{{\"field\":\"state\",\
         \"before\":\"{SENTINEL}\",\"after\":\"failed\",\"certainty\":\"observed\"}}],\
         \"relation\":null,\"coverage\":{{\"headline\":\"complete\"}},\"provenance\":{{}}}}}}}}"
    );
    std::fs::write(home.path().join("record.json"), &record).expect("a document");
    std::fs::write(home.path().join("change.json"), &change).expect("a document");
    let mut scripts = vec![
        "cat record.json | from json".to_owned(),
        "cat record.json | from json | format list".to_owned(),
        "cat record.json | from json | view tree".to_owned(),
    ];
    if cfg!(feature = "change") {
        // Named from the home, so the intent line repeats a name that has to be cut.
        scripts.push(format!("plan remove file '{SENTINEL}/{SENTINEL}.conf'"));
    }
    if cfg!(feature = "temporal") {
        scripts.push("cat change.json | from json".to_owned());
    }
    for script in scripts {
        let run = Shell::new()
            .env("NO_COLOR", "1")
            .env("COLUMNS", "40")
            .env("TZ", "UTC")
            .env("HOME", home.path().display().to_string())
            .cwd(home.path())
            .args(["--no-config", "-c", &script])
            .run();
        run.assert_success();
        assert!(
            run.stdout().contains("BEGIN-sen") || run.stdout().contains("xxxx-END"),
            "`{script}` drew the value at all: {}",
            run.output()
        );
        let silent = silent_cuts(run.stdout());
        assert!(
            silent.is_empty(),
            "`{script}`: a cut without the marker: {silent:#?}\n{}",
            run.stdout()
        );
    }
}
