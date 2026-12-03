//! The sanitisation boundary and the secrecy contract seen from the product boundary (v0.7 §32;
//! docs/ACCEPTANCE.md §4.13.4): hostile value text is drawn inert in every profile, no value
//! produces an OSC sequence, and a field the plain projection redacts is redacted in every rich
//! projection of the same value (ADR-1149, ADR-1150, ADR-1152).

#![allow(
    clippy::expect_used,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::{Scratch, Shell, scratch};

mod support;

/// Everything `ono` wrote at a real colour terminal, running `arguments`.
fn at_a_colour_terminal(home: &std::path::Path, arguments: &[&str]) -> String {
    at_a_colour_terminal_with(home, arguments, &[])
}

/// The same, with `environment` added to what the shell is started with.
fn at_a_colour_terminal_with(
    home: &std::path::Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> String {
    String::from_utf8_lossy(&bytes_at_a_colour_terminal(home, arguments, environment)).into_owned()
}

/// The bytes `ono` wrote at a real colour terminal, undecoded: a raw single-byte C1 control would
/// turn into U+FFFD in a lossy decoding and slip past a check for the character.
fn bytes_at_a_colour_terminal(
    home: &std::path::Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> Vec<u8> {
    let mut command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", home.display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .env("XDG_STATE_HOME", home.join("state").display().to_string())
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR");
    for (name, value) in environment {
        command = command.env(name, value);
    }
    let mut session = Executor::detached()
        .run_pty(&command, WindowSize::new(30, 160))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal");
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = Vec::new();
    let mut buffer = [0u8; 4096];
    while Instant::now() < deadline {
        match session.read_timeout(&mut buffer, Duration::from_millis(200)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => seen.extend_from_slice(&buffer[..count]),
            Ok(None) => {}
        }
    }
    seen
}

/// A plain run of `arguments`, its stdout and stderr together.
fn plainly(home: &std::path::Path, arguments: &[&str]) -> String {
    let run = Shell::new()
        .env("HOME", home.display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .args(arguments.iter().copied())
        .run();
    run.output()
}

/// A directory of files whose names carry CSI, OSC (title, 52, 8), C0 (BEL, BS, CR, VT, FF, DEL),
/// C1 (CSI, OSC, DCS, ST, NEL) and a bare ESC.
fn hostile_names(dir: &Scratch) -> std::path::PathBuf {
    for name in [
        "title\u{1b}]0;pwned\u{7}x",
        "clip\u{1b}]52;c;cm0gLXJm\u{7}x",
        "link\u{1b}]8;;https:evil\u{1b}\\x",
        "clear\u{1b}[2Jx",
        "c1\u{9b}31mx",
        "osc1\u{9d}0;pwned\u{9c}x",
        "dcs\u{90}q\u{9c}x",
        "nel\u{85}x",
        "bare\u{1b}x",
        "bell\u{7}\u{8}\u{d}x",
        "ff\u{b}\u{c}\u{7f}x",
    ] {
        dir.write(format!("names/{name}"), "");
    }
    dir.path().join("names")
}

/// Every control a terminal would act on that `bytes` carries outside the renderer's own colour:
/// a C0 control other than a line end and a tab, a carriage return not ending a line, DEL, a C1
/// control written as a character, a single raw byte 0x80–0x9F that is not part of a UTF-8
/// character, and any escape sequence that is not a complete SGR colour sequence.
fn raw_controls(bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            let at = error.valid_up_to();
            found.push(format!(
                "a byte that is not UTF-8 at {at}: {:?}",
                &bytes[at..bytes.len().min(at + 8)]
            ));
            return found;
        }
    };
    let characters: Vec<char> = text.chars().collect();
    for (at, character) in characters.iter().enumerate() {
        let code = u32::from(*character);
        let line_end =
            *character == '\n' || (*character == '\r' && characters.get(at + 1) == Some(&'\n'));
        if (code < 0x20 && *character != '\u{1b}' && *character != '\t' && !line_end)
            || code == 0x7f
            || (0x80..=0x9f).contains(&code)
        {
            found.push(format!("{character:?} at {at}"));
        }
    }
    found.extend(foreign_sequences(text));
    found
}

/// Every escape sequence in `text` that is not a complete SGR colour sequence.
fn foreign_sequences(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let characters: Vec<char> = text.chars().collect();
    for (at, character) in characters.iter().enumerate() {
        if *character == '\u{9b}' || *character == '\u{9d}' {
            found.push(character.to_string());
        }
        if *character != '\u{1b}' {
            continue;
        }
        let rest: String = characters[at..characters.len().min(at + 16)]
            .iter()
            .collect();
        let sgr = rest.strip_prefix("\u{1b}[").is_some_and(|tail| {
            tail.find(|c: char| !c.is_ascii_digit() && c != ';')
                .is_some_and(|end| tail[end..].starts_with('m'))
        });
        // The editor's own cursor and mode sequences are not value text; this test reads `-c`
        // output, which has none.
        if !sgr {
            found.push(rest);
        }
    }
    found
}

#[test]
fn should_render_hostile_value_text_inert_in_every_profile() {
    // v0.7 §32.1: filenames are the first item of the list, and a name may carry anything.
    let dir = scratch();
    let names = hostile_names(&dir);
    let listing = format!("get dir {}", names.display());
    let plain = plainly(dir.path(), &["-c", &listing]);
    assert!(
        !plain.contains('\u{1b}') && !plain.contains('\u{7}') && !plain.contains('\u{9b}'),
        "a control reached plain output raw: {plain:?}"
    );
    assert!(
        plain.contains("title\\u{1b}]0;pwned"),
        "and stayed visible: {plain:?}"
    );
    let plain_bytes = Shell::new()
        .env("HOME", dir.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .args(["-c", listing.as_str()])
        .run();
    let piped = [plain_bytes.stdout_bytes(), plain_bytes.stderr_bytes()].concat();
    assert!(
        raw_controls(&piped).is_empty(),
        "a control reached the pipe raw: {:?}",
        raw_controls(&piped)
    );
    let bytes = bytes_at_a_colour_terminal(dir.path(), &["-c", &listing], &[]);
    let rich = String::from_utf8_lossy(&bytes);
    assert!(
        rich.contains("\u{1b}["),
        "the rich projection is coloured: {rich:?}"
    );
    assert!(
        raw_controls(&bytes).is_empty(),
        "only the renderer's colour and line ends reached the terminal: {:?}",
        raw_controls(&bytes)
    );
    for visible in [
        "title\\u{1b}]0;pwned",
        "bell\\u{7}\\u{8}\\u{d}x",
        "nel\\u{85}x",
    ] {
        assert!(
            rich.contains(visible),
            "and the name stayed visible as {visible:?}: {rich:?}"
        );
    }
    // The other profiles a terminal can be put in: plain, colourless by NO_COLOR, and colour forced.
    for (flags, environment) in [
        (&["--plain"][..], &[][..]),
        (&[][..], &[("NO_COLOR", "1")][..]),
        (&["--color=always"][..], &[][..]),
    ] {
        let arguments: Vec<&str> = flags.iter().copied().chain(["-c", &listing]).collect();
        let bytes = bytes_at_a_colour_terminal(dir.path(), &arguments, environment);
        assert!(
            raw_controls(&bytes).is_empty(),
            "{flags:?} {environment:?}: a control reached the terminal raw: {:?}",
            raw_controls(&bytes)
        );
        assert!(
            String::from_utf8_lossy(&bytes).contains("title\\u{1b}]0;pwned"),
            "{flags:?} {environment:?}: the name stayed visible"
        );
    }
}

#[test]
fn should_emit_no_osc_that_the_renderer_did_not_write() {
    // v0.7 §32.2, §32.3: value text never produces an OSC — no title, no OSC 8 hyperlink, no
    // OSC 52 clipboard write — and the renderer writes none for ordinary results.
    let dir = scratch();
    let names = hostile_names(&dir);
    let listing = format!("get dir {}", names.display());
    for output in [
        plainly(dir.path(), &["-c", &listing]),
        at_a_colour_terminal(dir.path(), &["-c", &listing]),
        at_a_colour_terminal(dir.path(), &["--color=always", "-c", &listing]),
    ] {
        assert!(
            !output.contains("\u{1b}]"),
            "an OSC sequence was emitted: {output:?}"
        );
        assert!(
            !output.contains('\u{9d}'),
            "a one-byte OSC was emitted: {output:?}"
        );
    }
}

const SCRIPT: &str = "echo '[{\"user\": \"ann\", \"note\": \"password=hunter2\"}]' | from json; \
                      @-1; @-1 | format list; @-1 | format tree; @-1 | format raw";

/// The retained result rendered at a colour terminal, in every projection the script asks for.
fn rich(home: &std::path::Path) -> String {
    at_a_colour_terminal(home, &["-c", SCRIPT])
}

#[test]
fn should_redact_in_rich_what_plain_redacts() {
    let dir = scratch();
    let plain = Shell::new()
        .env("HOME", dir.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .args(["-c", SCRIPT])
        .run();
    plain.assert_success();
    let rich = rich(dir.path());
    assert!(
        rich.contains("\u{1b}["),
        "the rich projection is coloured: {rich:?}"
    );
    for (name, output) in [("plain", plain.stdout()), ("rich", rich.as_str())] {
        let (first, retained) = output
            .split_once("password=hunter2")
            .expect("the answer itself is shown as produced");
        let _ = first;
        assert!(
            !retained.contains("hunter2"),
            "the {name} projection of the retained value shows the secret: {retained:?}"
        );
        assert!(
            retained.matches("<redacted>").count() >= 4,
            "every {name} projection — table, list, tree, raw — shows the redaction: {retained:?}"
        );
    }
}

#[test]
fn should_write_json_that_carries_no_raw_c1_del_or_format_character() {
    // F1-SEC S2: `to json` wrote DEL, the one-byte C1 controls (U+009B is a CSI to a terminal that
    // honours C1) and bidi overrides raw, wherever its bytes went — a terminal included. Each is
    // written as a `\u` escape, which is the same JSON value (RFC 8259 §7), so serialisation
    // stays independent of the sink (v0.7 §27; ADR-1168).
    let hostile = "a\u{9b}31mb\u{202e}c\u{7f}d\u{200b}e\u{2028}f\u{e0041}g";
    let document = serde_json::json!([{ "n": hostile, hostile: 1 }]).to_string();
    for serializer in ["to json", "to json --pretty", "to jsonl"] {
        let run = Shell::new()
            .stdin(document.as_bytes())
            .args(["-c", &format!("from json | {serializer}")])
            .run();
        run.assert_success();
        let written = run.stdout();
        for raw in [
            '\u{9b}',
            '\u{7f}',
            '\u{202e}',
            '\u{200b}',
            '\u{2028}',
            '\u{e0041}',
        ] {
            assert!(
                !written.contains(raw),
                "`{serializer}` wrote {raw:?} raw: {written:?}"
            );
        }
        // The same value: read back, it is the document that went in.
        let first = written
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default();
        let read: serde_json::Value = if serializer == "to jsonl" {
            serde_json::from_str(first).expect("a JSON line")
        } else {
            serde_json::from_str::<serde_json::Value>(written).expect("a JSON document")[0].clone()
        };
        assert_eq!(read["n"], hostile, "`{serializer}`: {written:?}");
        assert_eq!(
            read[hostile], 1,
            "a key is escaped the same way: {written:?}"
        );
    }
}

/// Hostile text a peer, a package or an agent's caller can put in front of the shell: an OSC title
/// write, a screen clear and a bell. Only the feature-gated proofs below use it, and the core build
/// lints without them.
#[cfg(any(feature = "remote", feature = "kuang"))]
const HOSTILE: &str = "\u{1b}]0;pwned\u{7}\u{1b}[2J";

/// Asserts that `output` carries no control of `HOSTILE` raw and shows it as visible text, and,
/// for a terminal's output, that the only escape sequences in it are the renderer's colour.
#[cfg(any(feature = "remote", feature = "kuang"))]
fn assert_inert(output: &str, what: &str, terminal: bool) {
    assert!(
        output.contains("\\u{1b}]0;pwned\\u{7}"),
        "{what}: the hostile text is shown as visible escapes: {output:?}"
    );
    if terminal {
        for raw in ["\u{1b}]", "\u{1b}[2J", "\u{7}", "\u{9b}", "\u{9d}"] {
            assert!(
                !output.contains(raw),
                "{what}: {raw:?} reached the terminal raw: {output:?}"
            );
        }
    } else {
        assert!(
            !output.contains('\u{1b}') && !output.contains('\u{7}'),
            "{what}: a control reached the output raw: {output:?}"
        );
    }
}

/// `ono` without a terminal, with every home under `home` and `environment` added; its stdout and
/// stderr together.
#[cfg(any(feature = "remote", feature = "kuang"))]
fn plainly_with(
    home: &std::path::Path,
    arguments: &[&str],
    environment: &[(&str, &str)],
) -> String {
    let mut shell = Shell::new()
        .env("HOME", home.display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .env("XDG_STATE_HOME", home.join("state").display().to_string());
    for (name, value) in environment {
        shell = shell.env(*name, *value);
    }
    shell.args(arguments.iter().copied()).run().output()
}

#[cfg(feature = "remote")]
#[test]
fn should_sanitise_remote_and_plugin_names() {
    // v0.7 §32.1: "No path from a value to the terminal bypasses the boundary, including error
    // messages and diagnostics." What the far side of a link answers — the names of its objects,
    // the errors that quote a path it was asked about, the targets a plan acted on there — and what
    // an agent's caller hands it are as untrusted as a local filename (ADR-1150 S10, S12), at a
    // colour terminal and without one. The link is `--transport local`: the far side is this
    // machine's agent, reached over the same protocol a remote one is.
    let dir = scratch();
    let names = hostile_names(&dir);
    let doomed = dir.path().join(format!("doomed{HOSTILE}x"));
    std::fs::write(&doomed, "data").expect("a file the plan removes");
    let missing = dir.path().join(format!("absent{HOSTILE}x"));
    let doomed_text = doomed.display().to_string();
    let missing_text = missing.display().to_string();
    let environment = [
        ("ONO_TEST_DOOMED", doomed_text.as_str()),
        ("ONO_TEST_MISSING", missing_text.as_str()),
    ];
    let link = "link host here --transport local; enter link here";
    let listing = format!("{link}; get dir {}", names.display());
    let quoted = format!("let p = $env.ONO_TEST_MISSING; {link}; get file $p");
    for (what, script) in [
        ("the far side's object names", listing.as_str()),
        ("an error the far side quotes a path in", quoted.as_str()),
    ] {
        let plain = plainly_with(dir.path(), &["-c", script], &environment);
        assert_inert(&plain, what, false);
        let rich = at_a_colour_terminal_with(dir.path(), &["-c", script], &environment);
        assert!(
            rich.contains("\u{1b}["),
            "{what}: the terminal is coloured: {rich:?}"
        );
        assert_inert(&rich, what, true);
    }
    // The target of a plan, in what `apply` reports — at a terminal, where it is drawn rich.
    let applied = at_a_colour_terminal_with(
        dir.path(),
        &[
            "-c",
            "let p = $env.ONO_TEST_DOOMED; get file $p | plan remove file | apply",
        ],
        &environment,
    );
    assert_inert(&applied, "a plan's target in what apply reports", true);
    // An agent's caller names the address it listens on; the agent's diagnostic quotes it.
    let address = format!("bad{HOSTILE}address");
    let agent = Shell::new()
        .env("HOME", dir.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            dir.path().join("ono").display().to_string(),
        )
        .args(["--agent", "--listen", &address])
        .timeout(std::time::Duration::from_secs(20))
        .run();
    assert_inert(&agent.output(), "the agent's diagnostic", false);
}

#[cfg(feature = "kuang")]
#[test]
fn should_sanitise_a_packages_text_in_help() {
    // v0.7 §32.1, ADR-1150 S9: what a KUANG/11 package declares — here the summary of a target it
    // contributes — is drawn inert by `help`, plain and at a colour terminal.
    let dir = scratch();
    let targets = "targets:\n  - name: echo-item\n    schema: dev.example.echo.item/1\n    summary: \"Items \\e]0;pwned\\a\\e[2J here\"\n    identity_doc: Two observations are the same item when their `seq` matches.\n  - name: echo-tick\n    schema: dev.example.echo.item/1\n    summary: Items emitted until the query is cancelled.\n    identity_doc: Two observations are the same tick when their `seq` matches.\n    answer: unbounded\n";
    support::lay_out_echo_package(&dir.path().join("plugins"), "dev.example.echo", targets);
    let plugins = dir.path().join("plugins").display().to_string();
    let environment = [("ONO_PLUGIN_PATH", plugins.as_str())];
    let script = "load plugin dev.example.echo; help get";
    let plain = plainly_with(dir.path(), &["-c", script], &environment);
    assert_inert(&plain, "a package's target summary in `help`", false);
    let rich = at_a_colour_terminal_with(dir.path(), &["-c", script], &environment);
    assert_inert(
        &rich,
        "a package's target summary in `help` at a terminal",
        true,
    );
}

/// An interactive `ono` at a pseudo-terminal whose state — the history file among it — lives in
/// `home`, rich and coloured or `--plain` without colour.
fn history_session(home: &std::path::Path, rich: bool) -> ono_testkit::Guarded<PtySession> {
    let mut command = Command::new(ono_testkit::ono_binary())
        .env("HOME", home.display().to_string())
        .env("XDG_STATE_HOME", home.join("state").display().to_string())
        .env("XDG_CONFIG_HOME", home.join("xdg").display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .current_dir(home);
    command = if rich {
        command.env("TERM", "xterm-256color").env_remove("NO_COLOR")
    } else {
        command
            .args(["--plain"])
            .env("TERM", "xterm")
            .env("NO_COLOR", "1")
    };
    Executor::detached()
        .run_pty(&command, WindowSize::new(30, 160))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal")
}

#[test]
fn should_hide_in_every_history_projection_what_command_history_redacts() {
    // v0.7 §32.5: "Structured history MUST apply the same or stronger secret-handling rules as
    // legacy command history"; §32.4: rich never surfaces what plain redacts. One session types a
    // secret two ways — in an option, and as a variable whose name says it is one — and every
    // field of the structured entries it leaves is redacted where the command line is; the next
    // sessions, rich and plain, recall and search those entries, and neither shows the secret.
    let dir = scratch();
    let budget = Duration::from_secs(20);
    let mut first = history_session(dir.path(), false);
    let _ = support::read_until(&mut first, "> ", budget);
    first
        .write_all(b"ps -C --token=hunter5\recho secret-is password=hunter7\recho done-typing\r")
        .expect("input");
    let _ = support::read_until(&mut first, "\ndone-typing\r\n", budget);
    first.write_all(b"exit\r").expect("input");
    let _ = first.wait();

    let written = std::fs::read_to_string(dir.path().join("state/ono/history.jsonl"))
        .expect("the history file");
    let entries: Vec<serde_json::Value> = written
        .lines()
        .map(|line| serde_json::from_str(line).expect("one entry per line"))
        .collect();
    let command_of = |needle: &str| {
        entries
            .iter()
            .find(|entry| {
                entry["command"]
                    .as_str()
                    .is_some_and(|c| c.contains(needle))
            })
            .unwrap_or_else(|| panic!("an entry for `{needle}`: {written}"))
    };
    assert_eq!(
        command_of("--token=")["command"],
        "ps -C --token=<redacted>",
        "command history redacts the option's value: {written}"
    );
    assert_eq!(
        command_of("secret-is")["command"],
        "echo secret-is password=<redacted>",
        "and the assignment's: {written}"
    );
    for secret in ["hunter5", "hunter7"] {
        assert!(
            !written.contains(secret),
            "§32.5: no field of a structured entry — its plans, context or result — keeps \
             {secret}: {written}"
        );
    }

    for rich in [true, false] {
        let label = if rich { "rich" } else { "plain" };
        let mut session = history_session(dir.path(), rich);
        let mut seen = support::read_until(&mut session, "> ", budget);
        // Reverse search for the secret's line, then Up through the entries.
        session.write_all(b"\x12secret-is").expect("input");
        seen.push_str(&support::read_until(&mut session, "redacted", budget));
        session.write_all(b"\x03").expect("input");
        seen.push_str(&support::read_until(&mut session, "> ", budget));
        // Back past `exit` (one for each session before this one), `echo done-typing` and
        // `echo secret-is …` to the oldest entry, `ps -C --token=…`.
        for _ in 0..6 {
            session.write_all(b"\x1b[A").expect("input");
            seen.push_str(&support::read_until(
                &mut session,
                "\u{0}never",
                Duration::from_millis(700),
            ));
        }
        seen.push_str(&support::read_until(&mut session, "token", budget));
        session.write_all(b"\x03exit\r").expect("input");
        let _ = session.wait();
        if rich {
            assert!(
                seen.contains("\u{1b}[3"),
                "the rich session is coloured: {seen:?}"
            );
        }
        // What the eye reads: the colour taken out.
        let seen = without_colour(&seen);
        assert!(
            seen.contains("secret-is password=<redacted>"),
            "{label}: reverse search finds the entry and shows it redacted: {seen:?}"
        );
        assert!(
            seen.contains("--token=<redacted>"),
            "{label}: recall shows the option redacted: {seen:?}"
        );
        for secret in ["hunter5", "hunter7"] {
            assert!(
                !seen.contains(secret),
                "{label}: no projection of history shows {secret}: {seen:?}"
            );
        }
    }
}

/// `text` with its SGR colour sequences removed: what the eye reads.
fn without_colour(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\u{1b}[") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        match tail.find(|c: char| !c.is_ascii_digit() && c != ';') {
            Some(end) if tail[end..].starts_with('m') => rest = &tail[end + 1..],
            _ => {
                out.push_str("\u{1b}[");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(feature = "spatial")]
#[test]
fn should_draw_a_hostile_place_name_inert_in_the_full_screen_map() {
    // v0.7 §32.1: "No path from a value to the terminal bypasses the boundary". A process's name is
    // whatever its executable was called, and the map names the place it opens on — a process
    // among them — in its first frame, before the projection is drawn (FINAL-TST S9: the frame
    // painter's callers were exempt from the boundary scan).
    let dir = scratch();
    let program = dir.path().join("e\u{1b}]0;pwned\u{7}x");
    // Copied by the testkit, which leaves no write descriptor for a sibling test's fork to
    // inherit: with `std::fs::copy` the copy could not be executed (ETXTBSY) until that child
    // exec'd (issue #188, ADR-0891).
    ono_testkit::executable_copy("/bin/sleep", &program);
    let mut sleeper = std::process::Command::new(&program)
        .arg("60")
        .spawn()
        .expect("the hostile-named process runs");
    let mut session = history_session(dir.path(), true);
    let budget = Duration::from_secs(20);
    let mut seen = support::read_until(&mut session, "> ", budget);
    session
        .write_all(format!("enter process {}\r", sleeper.id()).as_bytes())
        .expect("input");
    seen.push_str(&support::read_until(&mut session, "> ", budget));
    let mark = seen.len();
    session.write_all(b"map\r").expect("input");
    seen.push_str(&support::read_until(&mut session, "\u{1b}[?1049h", budget));
    std::thread::sleep(Duration::from_millis(1500));
    session.write_all(b"q").expect("input");
    seen.push_str(&support::read_until(&mut session, "> ", budget));
    session.write_all(b"exit\r").expect("input");
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let map = &seen[mark..];
    assert!(
        map.contains("\u{1b}[?1049h"),
        "the full-screen map opened: {map:?}"
    );
    assert!(
        !map.contains("\u{1b}]0;pwned") && !map.contains('\u{7}'),
        "the place's name reached the terminal raw: {map:?}"
    );
    assert!(
        map.contains("\\u{1b}]0;pwned"),
        "and is shown as visible text: {map:?}"
    );
}
