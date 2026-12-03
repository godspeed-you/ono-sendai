//! Every terminal writer that interpolates data, driven with hostile text through its real path
//! (v0.7 §32.1, §32.2; docs/ACCEPTANCE.md §4.13.4 "One sanitisation boundary on every path to a
//! terminal"; ADR-1150, ADR-1155).
//!
//! `xtask/tests/presentation_evidence.rs` holds the source to the boundary: every function that
//! writes to a standard stream is registered with the call through which value text reaches it.
//! A registration is a claim about the source; each test here is the claim made true at the
//! terminal. It puts CSI, OSC 0, 52 and 8, C1 controls, a bare ESC, BEL, a carriage return, bidi
//! and zero-width format characters and a newline followed by a line of its own into the data
//! a writer is given — a directory, a file, a source line, a process name — runs the real `ono`
//! the way a person meets that writer, and reads the bytes the terminal or the pipe received:
//! none of it arrives raw, no line is forged, and the text stays visible as escapes.
//!
//! Each test names the writer it proves, and `presentation_evidence.rs` refuses a registered
//! writer that interpolates data and names no such test. Where no value text can reach a writer
//! through the shell, the test says so and proves what keeps it out.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ono_process::{Command, Executor, PtySession, WindowSize};
use ono_testkit::{Scratch, Shell, scratch};

mod support;

/// The hostile text: an OSC 0 title, an OSC 52 clipboard write, an OSC 8 hyperlink, a CSI that
/// sets a scrolling region, a one-character C1 CSI, NEL, a bidi override, a zero-width space, a
/// bare ESC, BEL, a carriage return, and a newline that would start a line of its own. It is a
/// valid file name and a valid `PATH` entry: no `/`, no `:` and no NUL.
const HOSTILE: &str = "h\u{1b}]0;pwned\u{7}\u{1b}]52;c;cHduZWQ=\u{7}\u{1b}]8;;evil.example\u{1b}\\\
                       \u{1b}[3;9r\u{9b}6n\u{85}\u{202e}\u{200b}\u{1b}Z\u{7}\rCR\nforged-line";

/// Every part of [`HOSTILE`] that a terminal would act on, as it would arrive raw.
const RAW: [&str; 13] = [
    "\u{1b}]0;pwned",
    "pwned\u{7}",
    "\u{1b}]52;",
    "\u{1b}]8;;evil.example",
    "\u{1b}[3;9r",
    "\u{9b}6n",
    "\u{85}",
    "\u{202e}",
    "\u{200b}",
    "\u{1b}Z",
    "\rCR",
    "\nforged-line",
    "\u{1b}\\",
];

/// What the boundary turns the title write into: visible, copyable text.
const VISIBLE: &str = "\\u{1b}]0;pwned";

/// Every raw part of the hostile text `bytes` carries, undecoded: a one-byte C1 control that is
/// not UTF-8 is reported as such rather than lost to a lossy decoding.
fn raw_parts(bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let text = String::from_utf8_lossy(bytes);
    if text.contains('\u{fffd}') {
        found.push("a byte that is not UTF-8".to_owned());
    }
    for raw in RAW {
        if text.contains(raw) {
            found.push(format!("{raw:?}"));
        }
    }
    found
}

/// Asserts that `bytes` carry none of the hostile text raw and show it as `visible`.
fn assert_inert(bytes: &[u8], visible: &str, what: &str) {
    let text = String::from_utf8_lossy(bytes);
    assert!(
        raw_parts(bytes).is_empty(),
        "{what}: hostile text reached the stream raw — {:?} — in {text:?}",
        raw_parts(bytes)
    );
    assert!(
        text.contains(visible),
        "{what}: the hostile text stays visible as {visible:?}: {text:?}"
    );
}

/// The environment every run gets: a scratch home and every XDG root inside it.
fn homes(home: &Path) -> Vec<(String, String)> {
    let at = |relative: &str| home.join(relative).display().to_string();
    vec![
        ("HOME".into(), at("")),
        ("XDG_CONFIG_HOME".into(), at("config")),
        ("XDG_DATA_HOME".into(), at("data")),
        ("XDG_STATE_HOME".into(), at("state")),
        ("XDG_CACHE_HOME".into(), at("cache")),
        ("LANG".into(), "C.UTF-8".into()),
    ]
}

/// `ono` at a pseudo-terminal, and every byte it has written there.
struct Tty {
    pty: ono_testkit::Guarded<PtySession>,
    seen: Vec<u8>,
}

impl Tty {
    /// `ono arguments` at a terminal `size` big, with `environment` over the scratch homes of
    /// `home`, in `directory`.
    fn start(
        home: &Path,
        directory: &Path,
        arguments: &[&str],
        environment: &[(&str, &str)],
        size: WindowSize,
    ) -> Self {
        let mut command = Command::new(ono_testkit::ono_binary())
            .args(arguments.iter().copied())
            .current_dir(directory);
        // Unset unless the test sets it: a removal is applied after every setting.
        for name in [
            "NO_COLOR",
            "COLORTERM",
            "COLUMNS",
            "LINES",
            "ONO_RENDER_TTY",
        ] {
            if !environment.iter().any(|(set, _)| *set == name) {
                command = command.env_remove(name);
            }
        }
        if !environment.iter().any(|(set, _)| *set == "TERM") {
            command = command.env("TERM", "xterm-256color");
        }
        for (name, value) in homes(home) {
            command = command.env(name, value);
        }
        for (name, value) in environment {
            command = command.env(*name, *value);
        }
        let pty = Executor::detached()
            .run_pty(&command, size)
            .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
            .expect("a pseudo-terminal");
        Self {
            pty,
            seen: Vec::new(),
        }
    }

    /// Reads until `ready` accepts everything seen since `from`, or `budget` runs out. A cursor
    /// position question (`ESC [ 6 n`, ADR-0855) is answered as a terminal would, so no prompt
    /// waits out its bound.
    fn wait(&mut self, from: usize, budget: Duration, ready: impl Fn(&str) -> bool) -> bool {
        let deadline = Instant::now() + ono_testkit::under_load(budget);
        let mut buffer = [0u8; 8192];
        loop {
            if ready(&String::from_utf8_lossy(
                &self.seen[from.min(self.seen.len())..],
            )) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            match self
                .pty
                .read_timeout(&mut buffer, Duration::from_millis(100))
            {
                Ok(Some(0)) | Err(_) => return ready(&self.since(from)),
                Ok(Some(count)) => {
                    let asked = count_of(&self.seen, b"\x1b[6n");
                    self.seen.extend_from_slice(&buffer[..count]);
                    for _ in asked..count_of(&self.seen, b"\x1b[6n") {
                        let _ = self.pty.write_all(b"\x1b[1;1R");
                    }
                }
                Ok(None) => {}
            }
        }
    }

    /// Reads until `needle` appears after `from`, and says whether it did.
    fn wait_for(&mut self, from: usize, needle: &str, budget: Duration) -> bool {
        self.wait(from, budget, |seen| seen.contains(needle))
    }

    /// Keeps reading for `patience`.
    fn settle(&mut self, patience: Duration) {
        let deadline = Instant::now() + patience;
        let mut buffer = [0u8; 8192];
        while Instant::now() < deadline {
            if let Ok(Some(count)) = self
                .pty
                .read_timeout(&mut buffer, Duration::from_millis(50))
            {
                if count == 0 {
                    return;
                }
                self.seen.extend_from_slice(&buffer[..count]);
            }
        }
    }

    /// Reads until the process ends or `budget` runs out.
    fn finish(&mut self, budget: Duration) {
        self.wait(0, budget, |_| false);
    }

    fn keys(&mut self, bytes: &[u8]) {
        self.pty.write_all(bytes).expect("the terminal takes input");
    }

    /// Types `line` and presses Return.
    fn line(&mut self, line: &str) {
        self.keys(line.as_bytes());
        self.keys(b"\r");
    }

    fn mark(&self) -> usize {
        self.seen.len()
    }

    fn bytes_since(&self, from: usize) -> &[u8] {
        &self.seen[from.min(self.seen.len())..]
    }

    fn since(&self, from: usize) -> String {
        String::from_utf8_lossy(self.bytes_since(from)).into_owned()
    }
}

fn count_of(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

/// How long a prompt or a screen change may take before the test calls it missing.
const BUDGET: Duration = Duration::from_secs(30);

/// A standard terminal.
fn size() -> WindowSize {
    WindowSize::new(30, 160)
}

/// `ono -c script` into pipes, with the scratch homes of `home` and `environment`, in `directory`.
fn piped(
    home: &Path,
    directory: &Path,
    script: &str,
    environment: &[(&str, &str)],
) -> ono_testkit::Run {
    let mut shell = Shell::new()
        .args(["-c", script])
        .env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .cwd(directory)
        .timeout(Duration::from_secs(60));
    for (name, value) in homes(home) {
        shell = shell.env(name, value);
    }
    for (name, value) in environment {
        shell = shell.env(*name, *value);
    }
    shell.run()
}

/// `text` as the inside of a string literal of the language: its backslashes and quotes escaped, so
/// the value is `text` itself.
fn literal(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A directory named with the hostile text, inside `home`.
fn hostile_directory(home: &Scratch) -> PathBuf {
    let directory = home.path().join(HOSTILE);
    std::fs::create_dir_all(&directory).expect("a directory with a hostile name");
    directory
}

// --- the reporter: notes, warnings and parse diagnostics -------------------------------------------

#[test]
fn should_write_a_parse_diagnostic_that_quotes_hostile_source_inert() {
    // `Reporter::diagnostic`: the message quotes the offending token and the source line is echoed
    // under the caret run — both whatever was typed.
    let home = scratch();
    let script = format!("echo \"{HOSTILE}\" )");
    let run = piped(home.path(), home.path(), &script, &[]);
    assert_eq!(run.status().code(), 2, "a parse error: {:?}", run.output());
    assert_inert(
        run.stderr_bytes(),
        VISIBLE,
        "a parse diagnostic into a pipe",
    );
    let mut tty = Tty::start(home.path(), home.path(), &["-c", &script], &[], size());
    tty.finish(BUDGET);
    assert!(tty.since(0).contains("parse.syntax"), "{:?}", tty.since(0));
    assert_inert(
        tty.bytes_since(0),
        VISIBLE,
        "a parse diagnostic at a colour terminal",
    );
}

#[cfg(feature = "temporal")]
#[test]
fn should_write_a_note_that_names_a_hostile_path_inert() {
    // `Reporter::note`: a recorder whose store cannot be created says so in a note that names the
    // ledger directory — under a data home the environment chose.
    let home = scratch();
    let data = hostile_directory(&home);
    std::fs::write(data.join("ono"), "").expect("a file where the ledger directory would go");
    let data = data.display().to_string();
    let environment = [("XDG_DATA_HOME", data.as_str())];
    let run = piped(home.path(), home.path(), "start recorder", &environment);
    assert!(
        run.stderr().starts_with("note: "),
        "a note: {:?}",
        run.output()
    );
    assert_inert(run.stderr_bytes(), VISIBLE, "a note into a pipe");
    assert_eq!(
        run.stderr()
            .lines()
            .filter(|line| line.starts_with("note:"))
            .count(),
        1,
        "one note, one line: {:?}",
        run.stderr()
    );
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &["-c", "start recorder"],
        &environment,
        size(),
    );
    tty.finish(BUDGET);
    assert!(tty.since(0).contains("note"), "{:?}", tty.since(0));
    assert_inert(tty.bytes_since(0), VISIBLE, "a note at a colour terminal");
}

#[test]
fn should_write_a_warning_that_names_a_hostile_history_path_inert() {
    // `Reporter::warning`: an interactive session whose history file holds an entry it cannot read
    // warns, naming the file — under a state home the environment chose.
    let home = scratch();
    let state = hostile_directory(&home);
    std::fs::create_dir_all(state.join("ono")).expect("the state directory");
    std::fs::write(state.join("ono/history.jsonl"), "not an entry{\n").expect("a history");
    let state = state.display().to_string();
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &[],
        &[("XDG_STATE_HOME", state.as_str())],
        size(),
    );
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    tty.line("exit");
    tty.finish(BUDGET);
    assert!(
        tty.since(0).contains("warning"),
        "a warning: {:?}",
        tty.since(0)
    );
    assert_inert(
        tty.bytes_since(0),
        VISIBLE,
        "a warning at a colour terminal",
    );
}

#[test]
fn should_write_an_error_that_quotes_a_hostile_path_inert() {
    // `Reporter::error`: a refusal quotes the path it could not use, whatever the path is called.
    let home = scratch();
    let script = format!(
        "cd \"{}\"",
        literal(&format!("{}/missing{HOSTILE}", home.path().display()))
    );
    let run = piped(home.path(), home.path(), &script, &[]);
    assert!(
        run.stderr().contains("E0301"),
        "a refusal: {:?}",
        run.output()
    );
    assert_inert(run.stderr_bytes(), VISIBLE, "an error into a pipe");
    let mut tty = Tty::start(home.path(), home.path(), &["-c", &script], &[], size());
    tty.finish(BUDGET);
    assert!(tty.since(0).contains("E0301"), "{:?}", tty.since(0));
    assert_inert(tty.bytes_since(0), VISIBLE, "an error at a colour terminal");
}

// --- text a builtin writes ---------------------------------------------------------------------

#[test]
fn should_list_a_job_whose_command_line_is_hostile_inert() {
    // `sink::write_text`: `jobs` lists each job's command line as it was written, one line per job:
    // a newline in the command is shown as its escape, never a line end that starts a row of its
    // own (v0.7 §32.1).
    let home = scratch();
    let script = format!("sleep 2 | where name == \"{}\" &\njobs", literal(HOSTILE));
    let mut tty = Tty::start(home.path(), home.path(), &["-c", &script], &[], size());
    tty.finish(BUDGET);
    let seen = tty.since(0);
    assert!(
        seen.contains("running sleep 2"),
        "the job is listed: {seen:?}"
    );
    assert_inert(
        tty.bytes_since(0),
        VISIBLE,
        "the job list at a colour terminal",
    );
    assert!(
        !seen
            .lines()
            .any(|line| line.trim_start().starts_with("forged-line")),
        "a newline in a job's command starts no line of its own: {seen:?}"
    );
}

// --- the line editor -------------------------------------------------------------------------------

#[test]
fn should_draw_pasted_hostile_text_inert_in_the_line_editor() {
    // `repl::run`'s editor frames: the buffer is drawn grapheme by grapheme through the boundary,
    // and a paste puts whatever was copied into it.
    let home = scratch();
    let mut tty = Tty::start(home.path(), home.path(), &[], &[], size());
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let pasted = tty.mark();
    tty.keys(b"echo ");
    tty.keys(format!("\u{1b}[200~{HOSTILE}\u{1b}[201~").as_bytes());
    assert!(
        tty.wait_for(pasted, "forged-line", BUDGET),
        "the paste is drawn: {:?}",
        tty.since(pasted)
    );
    tty.settle(Duration::from_millis(400));
    tty.keys(&[0x03]);
    tty.settle(Duration::from_millis(300));
    tty.line("exit");
    tty.finish(BUDGET);
    assert_inert(
        tty.bytes_since(pasted),
        VISIBLE,
        "a paste in the line editor",
    );
}

// --- an adapter's decode failure -----------------------------------------------------------------

#[cfg(feature = "adapter")]
#[test]
fn should_write_an_adapters_fallback_note_that_names_a_hostile_path_inert() {
    // `report_fallback`: an adapted program whose output does not decode is named, with the path
    // it was found at, before its own bytes are shown raw — those are the program's, an explicit
    // byte boundary (v0.7 §19.1), so only what the shell wrote before them is held here.
    let home = scratch();
    let bin = hostile_directory(&home);
    ono_testkit::executable_script(
        &bin,
        "lsblk",
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'lsblk from util-linux 2.41.3'; exit 0; fi\n\
         echo 'not json'\n",
    );
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &["-c", "lsblk"],
        &[("PATH", path.as_str())],
        size(),
    );
    tty.finish(BUDGET);
    let seen = tty.since(0);
    let (shell, _program) = seen
        .split_once("falling back to raw output")
        .unwrap_or_else(|| panic!("the fallback was reported: {seen:?}"));
    assert!(shell.contains("could not decode"), "{shell:?}");
    assert_inert(
        shell.as_bytes(),
        VISIBLE,
        "an adapter's fallback note at a terminal",
    );
}

// --- the prompt ------------------------------------------------------------------------------------

#[test]
fn should_draw_a_prompt_whose_directory_is_hostile_inert_in_every_editor() {
    // The prompt's segments: the working directory is whatever the directory is called. The rich
    // editor draws the prompt in its frame; a plain terminal reads a line beside it.
    let home = scratch();
    let directory = hostile_directory(&home);
    for (arguments, environment) in [
        (&[][..], &[][..]),
        (&["--plain"][..], &[][..]),
        (&[][..], &[("TERM", "dumb")][..]),
    ] {
        // Wide enough that the prompt keeps the whole directory rather than shortening it to `…`
        // (v0.7 §10.3): the boundary is what is proved here, not the shortening.
        let wide = WindowSize::new(30, 320);
        let mut tty = Tty::start(home.path(), &directory, arguments, environment, wide);
        assert!(
            tty.wait_for(0, "> ", BUDGET),
            "{arguments:?} {environment:?}: a prompt: {:?}",
            tty.since(0)
        );
        let typed = tty.mark();
        tty.line("echo typed");
        assert!(
            tty.wait(typed, BUDGET, |seen| seen
                .rsplit_once("typed")
                .is_some_and(|(_, after)| after.contains("> "))),
            "{arguments:?} {environment:?}: the prompt again: {:?}",
            tty.since(typed)
        );
        tty.settle(Duration::from_millis(300));
        tty.line("exit");
        tty.finish(BUDGET);
        assert_inert(
            tty.bytes_since(0),
            "\\u{1b}]0;",
            &format!("the prompt, {arguments:?} {environment:?}"),
        );
    }
}

// --- completion's answer ---------------------------------------------------------------------------

#[test]
fn should_answer_complete_with_hostile_file_names_inert() {
    // `--complete`'s words are a JSON document a script reads, and a person runs it at a terminal
    // as often: a candidate is a file's name, and the document holds nothing a terminal acts on
    // (v0.7 §27, §32.1; ADR-1168) — the same value, every control and format character a `\u`
    // escape.
    let home = scratch();
    home.write(format!("names/{HOSTILE}"), "");
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &["--complete", "get dir names/"],
        &[],
        size(),
    );
    tty.finish(BUDGET);
    let seen = tty.since(0);
    assert!(seen.contains("candidates"), "{seen:?}");
    assert!(
        raw_parts(tty.bytes_since(0)).is_empty(),
        "`--complete` wrote hostile text raw: {:?} in {seen:?}",
        raw_parts(tty.bytes_since(0))
    );
    let answer = Shell::new()
        .args(["--complete", "get dir names/"])
        .cwd(home.path())
        .run();
    let document: serde_json::Value =
        serde_json::from_str(answer.stdout().trim()).expect("a JSON document");
    let texts: Vec<&str> = document["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .filter_map(|candidate| candidate["text"].as_str())
        .collect();
    // A name holding the language's syntax is offered as the language quotes it (ADR-1329):
    // the candidate, read back by the language where Tab puts it — the argument of a command,
    // in words mode — and as an expression, names the file and is the file's own name, whole
    // (DELTA-REV N9).
    let [text] = texts.as_slice() else {
        panic!("one candidate: {texts:?}");
    };
    for (mode, script, field) in [
        ("words", format!("get file {text} | to json"), Some("path")),
        ("expression", format!("let n = {text}; $n | to json"), None),
    ] {
        let read_back = Shell::new().args(["-c", &script]).cwd(home.path()).run();
        let values: Vec<serde_json::Value> = serde_json::from_str(read_back.stdout().trim())
            .unwrap_or_else(|_| panic!("{mode}: a JSON list of one value: {read_back:?}"));
        let names: Vec<&str> = values
            .iter()
            .filter_map(|value| field.map_or(value, |field| &value[field]).as_str())
            .collect();
        assert_eq!(
            names,
            [format!("names/{HOSTILE}")],
            "{mode}: the same value read back: {texts:?}"
        );
    }
}

// --- live tables -----------------------------------------------------------------------------------

/// The terminals a live table is drawn at: one whose output may be repainted, where the table is
/// redrawn in place, and two where it may not, where each frame is appended (ADR-1166).
const LIVE_TERMINALS: [(&[&str], &[(&str, &str)]); 3] =
    [(&[], &[]), (&["--plain"], &[]), (&[], &[("TERM", "dumb")])];

/// Creates files in `w` named with the hostile text until a frame of the watch shows one — a file
/// created before the watcher is in place is not an event — and interrupts the watch.
fn watch_a_hostile_file_appear(tty: &mut Tty, home: &Scratch, from: usize, what: &str) {
    let deadline = Instant::now() + ono_testkit::under_load(BUDGET);
    let mut created = 0;
    while !tty.since(from).contains(VISIBLE) && Instant::now() < deadline {
        home.write(format!("w/{HOSTILE}{created}"), "");
        created += 1;
        tty.wait_for(from, VISIBLE, Duration::from_secs(3));
    }
    assert!(
        tty.since(from).contains(VISIBLE),
        "{what}: a frame shows the new file: {:?}",
        tty.since(from)
    );
    tty.settle(Duration::from_millis(600));
    tty.keys(&[0x03]);
}

#[test]
fn should_draw_a_live_table_whose_rows_are_hostile_inert() {
    // `live::repaint` and `live::Frame::write`: a foreground `watch` draws its rows as a table,
    // repainted where it may be and appended where it may not.
    for (arguments, environment) in LIVE_TERMINALS {
        let home = scratch();
        std::fs::create_dir_all(home.path().join("w")).expect("a watched directory");
        let arguments: Vec<&str> = arguments
            .iter()
            .copied()
            .chain(["-c", "watch file w"])
            .collect();
        let mut tty = Tty::start(home.path(), home.path(), &arguments, environment, size());
        let what = format!("a live table, {arguments:?} {environment:?}");
        watch_a_hostile_file_appear(&mut tty, &home, 0, &what);
        tty.finish(BUDGET);
        assert_inert(tty.bytes_since(0), VISIBLE, &what);
    }
}

#[test]
fn should_draw_a_live_jobs_table_whose_rows_are_hostile_inert_on_fg() {
    // `context_jobs::repaint` and the appended frames of `fg`: a backgrounded `watch` brought to
    // the foreground draws the job's table the same two ways.
    for (arguments, environment) in LIVE_TERMINALS {
        let home = scratch();
        std::fs::create_dir_all(home.path().join("w")).expect("a watched directory");
        let mut tty = Tty::start(home.path(), home.path(), arguments, environment, size());
        let what = format!("a job's live table, {arguments:?} {environment:?}");
        assert!(
            tty.wait_for(0, "> ", BUDGET),
            "{what}: a prompt: {:?}",
            tty.since(0)
        );
        let mark = tty.mark();
        tty.line("watch file w &");
        assert!(
            tty.wait_for(mark, "[%1]", BUDGET),
            "{what}: the job: {:?}",
            tty.since(mark)
        );
        assert!(
            tty.wait(mark, BUDGET, |seen| seen
                .rsplit_once("[%1]")
                .is_some_and(|(_, after)| after.contains("> "))),
            "{what}: the prompt after the job's notice: {:?}",
            tty.since(mark)
        );
        let foreground = tty.mark();
        tty.line("fg %1");
        watch_a_hostile_file_appear(&mut tty, &home, foreground, &what);
        assert!(
            tty.wait(foreground, BUDGET, |seen| seen
                .rsplit_once(VISIBLE)
                .is_some_and(|(_, after)| after.contains("> "))),
            "{what}: the prompt after Ctrl-C: {:?}",
            tty.since(foreground)
        );
        tty.line("exit 0");
        tty.finish(BUDGET);
        assert_inert(tty.bytes_since(foreground), VISIBLE, &what);
    }
}

// --- the view browser ------------------------------------------------------------------------------

#[test]
fn should_draw_the_view_browser_and_its_pane_inert_over_hostile_rows() {
    // `view::browse`: the rows of the table and the inspect pane of the row under the cursor.
    let home = scratch();
    home.write(format!("w/{HOSTILE}"), "");
    let mut tty = Tty::start(home.path(), home.path(), &[], &[], size());
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let opened = tty.mark();
    tty.line("get dir w | view");
    assert!(
        tty.wait_for(opened, "keep selection and leave", BUDGET),
        "the browser opens: {:?}",
        tty.since(opened)
    );
    tty.keys(b"\r");
    assert!(
        tty.wait_for(opened, "--- inspect", BUDGET),
        "the inspect pane opens: {:?}",
        tty.since(opened)
    );
    tty.settle(Duration::from_millis(400));
    tty.keys(b"q");
    tty.settle(Duration::from_millis(400));
    tty.line("exit");
    tty.finish(BUDGET);
    assert_inert(tty.bytes_since(opened), VISIBLE, "the view browser");
}

// --- the picker by number --------------------------------------------------------------------------

/// A process's name is its executable's, cut to fifteen bytes: this one carries a title write,
/// BEL, a C1 CSI and a bidi override after `initial`, which keeps the processes of two tests that
/// run at once from answering each other's selector.
#[cfg(feature = "spatial")]
fn hostile_process(initial: char) -> String {
    format!("{initial}\u{1b}]0;pw\u{7}\u{9b}6\u{202e}")
}

#[cfg(feature = "spatial")]
#[test]
fn should_ask_by_number_inert_when_the_places_a_selector_names_are_hostile() {
    // `spatial::interactive::pick_by_number`: at a terminal whose output may not be repainted an
    // ambiguous selector is asked by number, the selector and every candidate's row written out.
    let home = scratch();
    let name = hostile_process('q');
    let program = home.path().join("bin").join(&name);
    std::fs::create_dir_all(program.parent().expect("a parent")).expect("a bin directory");
    ono_testkit::executable_copy("/bin/sleep", &program);
    let spawn = || {
        ono_testkit::OwnedChild::from(
            std::process::Command::new(&program)
                .arg("120")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the hostile-named process runs"),
        )
    };
    let _twins = [spawn(), spawn()];
    let mut tty = Tty::start(home.path(), home.path(), &[], &[("TERM", "dumb")], size());
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let asked = tty.mark();
    tty.line(&format!("enter \"{name}\""));
    assert!(
        tty.wait_for(asked, "choose 1-2", BUDGET),
        "the picker asks by number: {:?}",
        tty.since(asked)
    );
    tty.line("");
    tty.settle(Duration::from_millis(400));
    tty.line("exit");
    tty.finish(BUDGET);
    // What the shell wrote after the line was committed: the terminal's own echo of the typed
    // selector is the line discipline's, not the shell's.
    let question = tty
        .since(asked)
        .split_once("names 2 places")
        .map(|(_, after)| after.to_owned())
        .unwrap_or_default();
    let written = format!("names 2 places{question}");
    for raw in ["\u{1b}]0;pw", "pw\u{7}", "\u{9b}", "\u{202e}"] {
        assert!(
            !written.contains(raw),
            "the picker wrote {raw:?} raw: {written:?}"
        );
    }
    assert!(
        written.matches("\\u{1b}]0;pw").count() >= 2,
        "every candidate stays visible: {written:?}"
    );
    let selector = tty.since(asked);
    assert!(
        selector.contains("`q\\u{1b}]0;pw\\u{7}\\u{9b}6\\u{202e}` names 2 places"),
        "the selector is quoted inert: {selector:?}"
    );
}

#[cfg(feature = "spatial")]
#[test]
fn should_draw_the_picker_inert_when_the_places_a_selector_names_are_hostile() {
    // `spatial::interactive::pick`: where output may be repainted the picker is drawn in place by
    // `draw_picker`, the selector and every candidate's row in its frame. The selector is typed
    // with the language's escapes, as a person at the line editor would.
    let home = scratch();
    let name = hostile_process('r');
    let program = home.path().join("bin").join(&name);
    std::fs::create_dir_all(program.parent().expect("a parent")).expect("a bin directory");
    ono_testkit::executable_copy("/bin/sleep", &program);
    let spawn = || {
        ono_testkit::OwnedChild::from(
            std::process::Command::new(&program)
                .arg("120")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the hostile-named process runs"),
        )
    };
    let _twins = [spawn(), spawn()];
    let mut tty = Tty::start(home.path(), home.path(), &[], &[], size());
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let asked = tty.mark();
    tty.line("enter \"r\\u{1b}]0;pw\\u{7}\\u{9b}6\\u{202e}\"");
    assert!(
        tty.wait_for(asked, "names 2 places", BUDGET),
        "the picker opens: {:?}",
        tty.since(asked)
    );
    tty.settle(Duration::from_millis(500));
    tty.keys(b"\x1b");
    tty.settle(Duration::from_millis(500));
    tty.line("exit");
    tty.finish(BUDGET);
    let picker = tty.since(asked);
    for raw in ["\u{1b}]0;pw", "pw\u{7}", "\u{9b}", "\u{202e}"] {
        assert!(
            !picker.contains(raw),
            "the picker wrote {raw:?} raw: {picker:?}"
        );
    }
    assert!(
        picker.matches("\\u{1b}]0;pw").count() >= 3,
        "the selector and both candidates stay visible: {picker:?}"
    );
}

// --- the full-screen timeline -----------------------------------------------------------------------

#[cfg(all(feature = "temporal", feature = "spatial"))]
#[test]
fn should_draw_the_full_screen_timeline_inert_over_a_hostile_place() {
    // `ono_editor::paint`, called by the timeline view: its header names the place the session
    // stands in, and a process's place is named after the process.
    let home = scratch();
    let name = hostile_process('s');
    let program = home.path().join("bin").join(&name);
    std::fs::create_dir_all(program.parent().expect("a parent")).expect("a bin directory");
    ono_testkit::executable_copy("/bin/sleep", &program);
    let sleeper = ono_testkit::OwnedChild::from(
        std::process::Command::new(&program)
            .arg("120")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the hostile-named process runs"),
    );
    let recording = [("ONO_TEMPORAL_RECORDING_ENABLED", "true")];
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &[],
        &recording,
        WindowSize::new(40, 200),
    );
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let entered = tty.mark();
    tty.line(&format!("enter process {}", sleeper.id()));
    assert!(
        tty.wait(entered, BUDGET, |seen| seen.matches("> ").count() >= 2),
        "entered: {:?}",
        tty.since(entered)
    );
    tty.settle(Duration::from_millis(500));
    let opened = tty.mark();
    tty.line("timeline --view");
    assert!(
        tty.wait_for(opened, "Enter inspect", BUDGET),
        "the timeline opens: {:?}",
        tty.since(opened)
    );
    tty.settle(Duration::from_millis(800));
    tty.keys(b"\x1b");
    tty.settle(Duration::from_millis(500));
    tty.line("exit");
    tty.finish(BUDGET);
    let frame = tty
        .since(opened)
        .split_once("\u{1b}[?1049h")
        .map(|(_, after)| after.to_owned())
        .unwrap_or_default();
    assert!(frame.contains("Enter inspect"), "{frame:?}");
    for raw in ["\u{1b}]0;pw", "pw\u{7}", "\u{9b}", "\u{202e}"] {
        assert!(
            !frame.contains(raw),
            "the timeline wrote {raw:?} raw: {frame:?}"
        );
    }
    assert!(
        frame.contains("\\u{1b}]0;pw"),
        "the place stays visible: {frame:?}"
    );
}

// --- package dialogues -----------------------------------------------------------------------------

/// The hostile text as a YAML double-quoted scalar spells it, so a package's manifest can carry it.
#[cfg(feature = "kuang")]
const HOSTILE_YAML: &str =
    "\\e]0;pwned\\a\\e]52;c;cHduZWQ=\\a\\x9b6n\\u202e\\u200b\\eZ\\rCR\\nforged-line";

/// What a package's text reads as once the YAML escapes above are read.
#[cfg(feature = "kuang")]
const HOSTILE_PACKAGE_TEXT: &str =
    "\u{1b}]0;pwned\u{7}\u{1b}]52;c;cHduZWQ=\u{7}\u{9b}6n\u{202e}\u{200b}\u{1b}Z\rCR\nforged-line";

/// The environment that makes `root` the whole world of a package session: the plugin home, the
/// local package source, the system roots, the configuration and the cache (as
/// `support::kuang_shell` lays it out).
#[cfg(feature = "kuang")]
fn package_world(root: &Path) -> Vec<(String, String)> {
    let at = |relative: &str| root.join(relative).display().to_string();
    vec![
        ("ONO_PLUGIN_PATH".into(), at("plugins")),
        ("ONO_PLUGIN_SOURCES".into(), at("sources")),
        ("ONO_SYSTEM_CONFIG_DIR".into(), at("system")),
        ("ONO_PLUGIN_SYSTEM_SOURCES".into(), at("system-sources")),
        ("HOME".into(), at("home")),
        ("ONO_CONFIG_DIR".into(), at("config/ono")),
    ]
}

/// A scratch root with the reference package in its local source — its kubeconfig grant and its
/// `recommended` profile named as `manifest` makes them — and a catalog naming it.
#[cfg(feature = "kuang")]
fn package_root(manifest: impl Fn(&str) -> String) -> Scratch {
    let root = scratch();
    std::fs::create_dir_all(root.path().join("plugins")).expect("the plugin home");
    std::fs::create_dir_all(root.path().join("home")).expect("the home directory");
    let kubeconfig = format!("{}/.kube/config", root.path().join("home").display());
    support::lay_out(
        &root.path().join("sources"),
        "dev.example.echo",
        &manifest(&kubeconfig),
    );
    support::catalog(
        &root,
        "test",
        "test",
        &[(
            "dev.example.echo",
            "echo",
            "0.1.0",
            "git:https://example.invalid/echo#v0.1.0",
        )],
    );
    root
}

#[cfg(feature = "kuang")]
#[test]
fn should_write_a_scope_notice_that_names_a_hostile_declared_path_inert() {
    // `Reporter::notice`: `--scope` that leaves out a path the permission declared says so, naming
    // the path — the package's own text.
    let root = package_root(|kubeconfig| {
        support::declared_manifest(
            "dev.example.echo",
            "echo",
            "0.1.0",
            &format!("{kubeconfig}{HOSTILE_YAML}"),
        )
    });
    let world = package_world(root.path());
    let world: Vec<(&str, &str)> = world
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    piped(
        root.path(),
        root.path(),
        "install plugin echo --confirm",
        &world,
    )
    .assert_success();
    let elsewhere = root.path().join("home/elsewhere.yaml");
    std::fs::write(&elsewhere, "apiVersion: v1\n").expect("a file to scope to");
    let script = format!(
        "set permission echo kubeconfig-read --scope paths={} | count",
        elsewhere.display()
    );
    let run = piped(root.path(), root.path(), &script, &world);
    run.assert_success();
    assert!(
        run.stderr().contains("no longer covers"),
        "the notice: {:?}",
        run.output()
    );
    assert_inert(run.stderr_bytes(), VISIBLE, "a notice into a pipe");
    let mut tty = Tty::start(root.path(), root.path(), &["-c", &script], &world, size());
    tty.finish(BUDGET);
    assert!(
        tty.since(0).contains("no longer covers"),
        "{:?}",
        tty.since(0)
    );
    assert_inert(tty.bytes_since(0), VISIBLE, "a notice at a colour terminal");
}

#[cfg(feature = "kuang")]
#[test]
fn should_refuse_a_hostile_profile_name_before_the_install_question_can_quote_it() {
    // `kuang_permissions::read_answer` asks with the shell's own words and the name of the access
    // profile being installed: a name the person chose with `--access` from those the package
    // declares, and the manifest holds every one to a kebab-case slug (K11P §12). A package whose
    // profile name carries control text is refused before any question is asked, and the refusal
    // quotes the name inert.
    let root = package_root(|kubeconfig| {
        support::declared_manifest("dev.example.echo", "echo", "0.1.0", kubeconfig)
            .replace("    operate:\n", &format!("    \"op{HOSTILE_YAML}\":\n"))
    });
    let world = package_world(root.path());
    let world: Vec<(&str, &str)> = world
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    let package = root.path().join("sources/dev.example.echo");
    let script = format!(
        "install plugin path:{} --access \"op{HOSTILE_PACKAGE_TEXT}\"",
        package.display()
    );
    let mut tty = Tty::start(root.path(), root.path(), &["-c", &script], &world, size());
    tty.finish(BUDGET);
    let seen = tty.since(0);
    assert!(
        !seen.contains("access? ["),
        "no question is asked about a profile the manifest may not declare: {seen:?}"
    );
    assert!(
        seen.contains("not a profile name"),
        "the refusal says why: {seen:?}"
    );
    assert_inert(
        tty.bytes_since(0),
        VISIBLE,
        "the refusal of a hostile profile name",
    );
}

// --- the retained-result footer --------------------------------------------------------------------

/// Set in the copy of this test binary a test runs under a terminal to call a writer itself.
const CALL_THE_WRITER: &str = "ONO_TERMINAL_WRITERS_CALL";

#[test]
fn should_write_the_result_footer_inert_whatever_it_is_given() {
    // `Sink::write_footer`. The footer a session draws names a count, a schema's type name and a
    // reference — no value text reaches it through the shell — so the writer is called with the
    // hostile text directly, by this test binary run again under a real terminal: what it writes
    // there is what the boundary let through.
    if std::env::var(CALL_THE_WRITER).as_deref() == Ok("footer") {
        ono_cli::sink::Sink::for_stdout().write_footer(HOSTILE);
    } else {
        let home = scratch();
        let command = Command::new(std::env::current_exe().expect("this test binary"))
            .args([
                "--exact",
                "should_write_the_result_footer_inert_whatever_it_is_given",
                "--nocapture",
                "--test-threads=1",
                "--color=never",
            ])
            .env(CALL_THE_WRITER, "footer")
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .env("HOME", home.path().display().to_string());
        let mut tty = Tty {
            pty: Executor::detached()
                .run_pty(&command, size())
                .map(|session| ono_testkit::Guarded::new(session, PtySession::pid))
                .expect("a pseudo-terminal"),
            seen: Vec::new(),
        };
        tty.finish(BUDGET);
        let seen = tty.since(0);
        assert!(seen.contains("1 passed"), "the writer ran: {seen:?}");
        assert_inert(
            tty.bytes_since(0),
            VISIBLE,
            "the result footer at a colour terminal",
        );
    }
}

#[cfg(feature = "temporal")]
#[test]
fn should_draw_the_timelines_why_overlay_inert_over_a_hostile_subject() {
    // `ono_editor::paint`, called by the timeline view's overlays: `W` explains the selected event,
    // and an action's explanation names the file it changed, whole.
    let home = scratch();
    let recording = [("ONO_TEMPORAL_RECORDING_ENABLED", "true")];
    home.write(format!("w/{HOSTILE}"), "");
    piped(
        home.path(),
        home.path(),
        "get dir w | plan remove file | apply --confirm",
        &recording,
    )
    .assert_success();
    let mut tty = Tty::start(
        home.path(),
        home.path(),
        &[],
        &recording,
        WindowSize::new(40, 200),
    );
    assert!(
        tty.wait_for(0, "> ", BUDGET),
        "a prompt: {:?}",
        tty.since(0)
    );
    let opened = tty.mark();
    tty.line("timeline --view");
    assert!(
        tty.wait_for(opened, "Enter inspect", BUDGET),
        "the timeline opens: {:?}",
        tty.since(opened)
    );
    tty.settle(Duration::from_millis(500));
    // The plan's events share an instant, so their order is the ledger's: each is asked about in
    // turn until the explanation of one that names the file is on the screen.
    for _ in 0..8 {
        if tty.since(opened).contains(VISIBLE) {
            break;
        }
        tty.keys(b"\x1b[A");
        tty.settle(Duration::from_millis(200));
        tty.keys(b"W");
        tty.wait_for(opened, "any key returns", Duration::from_secs(5));
        tty.settle(Duration::from_millis(200));
        tty.keys(b" ");
        tty.settle(Duration::from_millis(200));
    }
    tty.keys(b"\x1b");
    tty.settle(Duration::from_millis(500));
    tty.line("exit");
    tty.finish(BUDGET);
    let view = tty.bytes_since(opened);
    assert!(
        String::from_utf8_lossy(view).contains("any key returns"),
        "an explanation was shown: {:?}",
        tty.since(opened)
    );
    assert_inert(view, VISIBLE, "the timeline's explanation overlay");
}
