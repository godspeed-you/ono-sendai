//! The prompt as the context surface of v0.7 §10–§11: what it says about where, when and as whom
//! the next command runs, read off a real pseudo-terminal through a screen model, with and without
//! colour (v0.7 §47 "Context"; ADR-1136, ADR-1200).
//!
//! Every assertion is about what a person sees on the prompt row — never about how a segment was
//! assembled (AGENTS.md §11).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "support/terminal.rs"]
mod terminal;

use std::time::Duration;

use ono_testkit::scratch;
use terminal::Terminal;

const PATIENCE: Duration = Duration::from_secs(20);

/// The environment of a terminal without colour, and of one with it.
const WITHOUT_COLOUR: &[(&str, &str)] = &[("NO_COLOR", "1")];
const WITH_COLOUR: &[(&str, &str)] = &[];

/// The prompt row as it stands: the row the cursor is on.
fn prompt_row(terminal: &Terminal) -> String {
    terminal.screen().cursor_line()
}

/// Runs `line` and waits for the next prompt, recognised by `prompt`.
fn run(terminal: &mut Terminal, line: &str, prompt: &str) {
    let before = terminal.mark();
    terminal.send(line);
    terminal.send("\r");
    let seen = terminal.wait_for_prompt_after(before, PATIENCE, |row| {
        row.contains(prompt) && row.trim_end().ends_with('>')
    });
    assert!(
        seen,
        "the prompt after `{line}` should name `{prompt}`; the screen was:\n{}\n(raw since: {:?})",
        terminal.screen().text(),
        terminal.since(before)
    );
    terminal.settle(Duration::from_millis(150));
}

fn tell_remote_from_local(environment: &[(&str, &str)]) {
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], environment);
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .starts_with("local://")),
        "a local session names `local` on its prompt; saw:\n{}",
        terminal.screen().text()
    );
    run(
        &mut terminal,
        "link host testbox --transport local",
        "local://",
    );
    run(&mut terminal, "enter link testbox", "testbox");
    let row = prompt_row(&terminal);
    assert!(
        row.starts_with("testbox://") && !row.contains("local"),
        "§11.6: a linked host takes `local`'s place in the text of the prompt; saw {row:?}"
    );

    // §11.6, §24.4: the full identity is one ordinary inspection away, and it is the semantic
    // record, not the prompt's spelling of it.
    let before = terminal.mark();
    run(&mut terminal, "get context | to json", "testbox");
    let answer = terminal.since(before).to_owned();
    assert!(
        answer.contains("\"kind\":\"link\"") && answer.contains("\"identity\":\"testbox\""),
        "`get context` names the link frame and its identity; saw {answer:?}"
    );
    run(&mut terminal, "leave", "local://");
    terminal.leave();
}

#[test]
fn should_tell_a_remote_link_from_local_without_colour() {
    tell_remote_from_local(WITHOUT_COLOUR);
}

#[test]
fn should_tell_a_remote_link_from_local_with_colour() {
    tell_remote_from_local(WITH_COLOUR);
}

fn past_marker(environment: &[(&str, &str)]) {
    let home = scratch();
    // A recording session, so it has a past to stand in (v0.5 §10.7).
    let mut recording = vec![("ONO_TEMPORAL_RECORDING_ENABLED", "true")];
    recording.extend_from_slice(environment);
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], &recording);
    assert!(terminal.wait_text("local://", PATIENCE));
    terminal.settle(Duration::from_secs(3));
    // What the recorder saw two seconds ago is not complete coverage of everything a place
    // summary needs, so v0.5 §8.6 makes the marker `[PAST?]`, never `[PAST]`.
    run(&mut terminal, "at -2s", "[PAST");
    let row = prompt_row(&terminal);
    assert!(
        row.contains("[PAST?]"),
        "§11.3: materially partial or uncertain coverage is `[PAST?]` on the prompt; saw {row:?}"
    );

    // §11.3: "The marker MUST remain visible … for as long as that historical context is
    // active" — across a command, and with the line being typed beside it, not over it.
    run(&mut terminal, "echo still-here", "[PAST?]");
    terminal.send("echo typed");
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .contains("[PAST?] > echo typed")),
        "the line being typed stands after the whole prompt, marker and all; saw {:?}",
        prompt_row(&terminal)
    );
    terminal.settle(Duration::from_millis(150));
    let row = prompt_row(&terminal);
    assert_eq!(
        terminal.screen().cursor_column(),
        row.chars().count(),
        "the cursor stands at the end of the typed line, not inside the prompt; row {row:?}"
    );
    assert!(
        row.contains(" [PAST?] > echo typed") && !row.contains('!'),
        "the prompt's words carry the meaning, with no marker beside them; row {row:?}"
    );
    terminal.send("\u{15}");
    run(&mut terminal, "now", "local://");
    assert!(
        !prompt_row(&terminal).contains("[PAST"),
        "back in the present the marker is gone; saw {:?}",
        prompt_row(&terminal)
    );
    terminal.leave();
}

#[test]
fn should_keep_past_uncertain_distinct_from_past() {
    past_marker(WITHOUT_COLOUR);
}

#[test]
fn should_keep_past_uncertain_distinct_from_past_with_colour() {
    past_marker(WITH_COLOUR);
}

#[test]
fn should_count_every_job_in_the_prompt() {
    // v0.7 §18.6, ADR-1136 decision 2: `+N` counts every job the shell holds — a process job and a
    // native background pipeline alike.
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_text("local://", PATIENCE));
    run(&mut terminal, "sleep 30 &", "+1");
    run(&mut terminal, "get process | count &", "local://");
    let row = prompt_row(&terminal);
    assert!(
        row.contains("+2"),
        "a native background pipeline is a job the shell holds, and the prompt counts it; \
         saw {row:?}"
    );
    terminal.leave();
}

#[test]
fn should_show_no_plan_marker_v06_does_not_define() {
    // ADR-1136 decision 3: v0.6 defines no session plan context, so planning a change leaves the
    // prompt exactly as it was — plan and risk visibility come from the plan's own result.
    let home = scratch();
    home.write("victim.txt", "x");
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_text("local://", PATIENCE));
    terminal.settle(Duration::from_millis(200));
    let before = prompt_row(&terminal);
    run(&mut terminal, "plan remove file victim.txt", "local://");
    let after = prompt_row(&terminal);
    assert_eq!(
        before, after,
        "§11.4 with nothing to project: the prompt after a plan is the prompt before it"
    );
    terminal.leave();
}

#[test]
fn should_inspect_context_independently_of_the_prompt() {
    // v0.7 §3.8: "If a structured `context` inspection command exists, that command returns the
    // inherited semantic context representation, not the formatted prompt summary." Whatever the
    // prompt is told to show, and however wide the terminal, the record is the same.
    let home = scratch();
    std::fs::create_dir_all(home.path().join("deep/er")).expect("a directory");
    let inspect = |settings: &str, environment: &[(&str, &str)]| {
        let mut shell = ono_testkit::Shell::new()
            .env("HOME", home.path().display().to_string())
            .env(
                "ONO_CONFIG_DIR",
                home.path().join("ono").display().to_string(),
            )
            .cwd(home.path().join("deep/er"))
            .args([
                "-c".to_owned(),
                format!(
                    "{settings}link host testbox --transport local; enter link testbox; \
                     get context | to json"
                ),
            ]);
        for (name, value) in environment {
            shell = shell.env(*name, *value);
        }
        let run = shell.run();
        assert!(run.status().is_success(), "{:?}", run.stderr());
        run.stdout().to_owned()
    };
    let plain = inspect("", &[]);
    let restyled = inspect(
        "set config prompt.path = \"full\"; set config prompt.vcs = false; ",
        &[("NO_COLOR", "1"), ("COLUMNS", "40")],
    );
    assert_eq!(
        plain, restyled,
        "the semantic context does not depend on how the prompt is drawn"
    );
    assert!(
        plain.contains("\"identity\":\"testbox\"") && !plain.contains("://"),
        "the record carries the identity, not the prompt's spelling of it: {plain}"
    );
}
