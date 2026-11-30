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
