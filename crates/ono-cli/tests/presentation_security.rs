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

/// Everything `ono` wrote at a real colour terminal, running `arguments`.
fn at_a_colour_terminal(home: &std::path::Path, arguments: &[&str]) -> String {
    let command = Command::new(ono_testkit::ono_binary())
        .args(arguments)
        .env("HOME", home.display().to_string())
        .env("ONO_CONFIG_DIR", home.join("ono").display().to_string())
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR");
    let mut session = Executor::detached()
        .run_pty(&command, WindowSize::new(30, 160))
        .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
        .expect("a pseudo-terminal");
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut seen = String::new();
    let mut buffer = [0u8; 4096];
    while Instant::now() < deadline {
        match session.read_timeout(&mut buffer, Duration::from_millis(200)) {
            Ok(Some(0)) | Err(_) => break,
            Ok(Some(count)) => seen.push_str(&String::from_utf8_lossy(&buffer[..count])),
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

/// A directory of files whose names carry CSI, OSC (title, 52, 8), C0, C1 and a bare ESC.
fn hostile_names(dir: &Scratch) -> std::path::PathBuf {
    for name in [
        "title\u{1b}]0;pwned\u{7}x",
        "clip\u{1b}]52;c;cm0gLXJm\u{7}x",
        "link\u{1b}]8;;https:evil\u{1b}\\x",
        "clear\u{1b}[2Jx",
        "c1\u{9b}31mx",
        "bare\u{1b}x",
        "bell\u{7}\u{8}\u{d}x",
    ] {
        dir.write(format!("names/{name}"), "");
    }
    dir.path().join("names")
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
    let rich = at_a_colour_terminal(dir.path(), &["-c", &listing]);
    assert!(
        rich.contains("\u{1b}["),
        "the rich projection is coloured: {rich:?}"
    );
    assert!(
        foreign_sequences(&rich).is_empty(),
        "only the renderer's colour reached the terminal: {:?}",
        foreign_sequences(&rich)
    );
    assert!(
        rich.contains("title\\u{1b}]0;pwned"),
        "and the name stayed visible: {rich:?}"
    );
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
