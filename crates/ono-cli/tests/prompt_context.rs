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
#[cfg(any(feature = "remote", feature = "spatial"))]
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

#[cfg(feature = "remote")]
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

#[cfg(feature = "remote")]
#[test]
fn should_tell_a_remote_link_from_local_without_colour() {
    tell_remote_from_local(WITHOUT_COLOUR);
}

#[cfg(feature = "remote")]
#[test]
fn should_tell_a_remote_link_from_local_with_colour() {
    tell_remote_from_local(WITH_COLOUR);
}

#[cfg(feature = "temporal")]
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

#[cfg(feature = "temporal")]
#[test]
fn should_keep_past_uncertain_distinct_from_past() {
    past_marker(WITHOUT_COLOUR);
}

#[cfg(feature = "temporal")]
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
fn should_say_which_jobs_are_stopped_or_failed() {
    // v0.7 §18.6: "a compact active/failed job summary derived from existing job-control state".
    // ADR-1187: after `+N`, the jobs that wait on the person are counted in words — a stopped one
    // and one that ended with a failure nobody collected — so neither depends on colour.
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_text("local://", PATIENCE));
    run(&mut terminal, "sleep 30 &", "+1");
    let row = prompt_row(&terminal);
    assert!(
        !row.contains("stopped") && !row.contains("failed"),
        "a running job is only counted; saw {row:?}"
    );
    run(&mut terminal, "sh -c 'exit 3' &", "+2");
    // The failing job has ended once a command that outlasts it has run.
    run(&mut terminal, "sleep 0.5", "(1 failed)");
    let row = prompt_row(&terminal);
    assert!(
        row.contains("+2 (1 failed)"),
        "the held job that failed is named; saw {row:?}"
    );
    let before = terminal.mark();
    terminal.send("sleep 30\r");
    terminal.settle(Duration::from_millis(500));
    terminal.send("\u{1a}");
    let stopped = terminal.wait_for_prompt_after(before, PATIENCE, |row| {
        row.contains("stopped") && row.trim_end().ends_with('>')
    });
    assert!(
        stopped,
        "Ctrl-Z stops the program and the prompt says so; the screen was:\n{}",
        terminal.screen().text()
    );
    let row = prompt_row(&terminal);
    assert!(
        row.contains("+3 (1 stopped, 1 failed)"),
        "both are counted, in words; saw {row:?}"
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

#[cfg(feature = "remote")]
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

/// A session standing on a linked host, in a deep directory inside a checkout, in the past and
/// holding a job — every segment of the prompt asking for room at once.
#[cfg(feature = "remote")]
fn crowded(columns: u16, environment: &[(&str, &str)]) -> String {
    let home = scratch();
    home.write(".git/HEAD", "ref: refs/heads/a-rather-long-branch-name\n");
    let deep = home.path().join("one/two/three/four/five");
    std::fs::create_dir_all(&deep).expect("a deep directory");
    // A recording session, so it has a past to stand in (v0.5 §10.7).
    let mut recording = vec![("ONO_TEMPORAL_RECORDING_ENABLED", "true")];
    recording.extend_from_slice(environment);
    let mut terminal = Terminal::start(home.path(), 30, columns, &[], &recording);
    assert!(terminal.wait_text("local", PATIENCE));
    terminal.settle(Duration::from_secs(3));
    run(&mut terminal, "cd one/two/three/four/five", "five");
    run(&mut terminal, "sleep 30 &", "local");
    run(
        &mut terminal,
        "link host testbox --transport local",
        "local",
    );
    run(&mut terminal, "at -2s", "[PAST");
    run(&mut terminal, "enter link testbox", "testbox");
    let row = prompt_row(&terminal);
    terminal.leave();
    row
}

#[cfg(feature = "remote")]
#[test]
fn should_keep_the_link_identity_at_every_width() {
    // v0.7 §10.3 and invariant 13: under width pressure decoration goes first, and a non-local
    // link identity and the historical marker are never dropped before it. The prompt fits the
    // budget the editor leaves for typing instead of wrapping the line away.
    let mut seen = Vec::new();
    // §47 Width's columns.
    for columns in [40u16, 59, 60, 79, 80, 120, 200] {
        for environment in [WITHOUT_COLOUR, WITH_COLOUR] {
            let row = crowded(columns, environment);
            assert!(
                row.starts_with("testbox"),
                "at {columns} columns the link identity leads the prompt; saw {row:?}"
            );
            assert!(
                row.contains("[PAST?]"),
                "at {columns} columns the historical marker stays; saw {row:?}"
            );
            assert!(
                row.trim_end().ends_with('>'),
                "at {columns} columns the whole prompt fits on its row; saw {row:?}"
            );
            if row.contains("git:") {
                assert!(
                    row.contains("+1"),
                    "the jobs summary outranks the source-control decoration: at {columns} \
                     columns the branch must go before the job count does; saw {row:?}"
                );
            }
            seen.push(row);
        }
    }
    let (narrow, wide) = (&seen[0], &seen[seen.len() - 2]);
    assert!(
        !narrow.contains("git:") && !narrow.contains('@'),
        "at 40 columns the decoration has given way; saw {narrow:?}"
    );
    assert!(
        wide.contains("git:") && wide.contains("+1") && wide.contains('@'),
        "with room for everything, everything is shown; saw {wide:?}"
    );
}

#[test]
fn should_show_the_working_directory_the_way_prompt_path_asks() {
    // v0.2 §30's `prompt.path`: `smart` shortens the leading components of a long path, `full`
    // shows it whole and `name` shows only where you are.
    let home = ono_testkit::scratch_outside_any_checkout();
    let deep = home.path().join("alpha/bravo/charlie/delta/echo/foxtrot");
    std::fs::create_dir_all(&deep).expect("a deep directory");
    let mut terminal = Terminal::start(home.path(), 30, 120, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_text("local://", PATIENCE));
    run(
        &mut terminal,
        "cd alpha/bravo/charlie/delta/echo/foxtrot",
        "foxtrot",
    );
    run(
        &mut terminal,
        "set config prompt.path = \"name\"",
        "foxtrot",
    );
    let named = prompt_row(&terminal);
    assert!(
        named.starts_with("local://foxtrot >"),
        "`name` shows the last component alone; saw {named:?}"
    );
    run(
        &mut terminal,
        "set config prompt.path = \"full\"",
        "foxtrot",
    );
    let full = prompt_row(&terminal);
    assert!(
        full.contains("~/alpha/bravo/charlie/delta/echo/foxtrot"),
        "`full` shows the path whole; saw {full:?}"
    );
    run(
        &mut terminal,
        "set config prompt.path = \"smart\"",
        "foxtrot",
    );
    let smart = prompt_row(&terminal);
    assert!(
        smart.contains("/foxtrot") && !smart.contains("alpha") && smart != full,
        "`smart` shortens what leads to the last component; saw {smart:?}"
    );
    terminal.leave();
}

/// The rows from the one that begins with `head` on, through everything a person can scroll to.
fn rows_from(terminal: &Terminal, head: &str) -> Vec<String> {
    let history = terminal.screen().history();
    let start = history
        .iter()
        .rposition(|row| row.contains(head))
        .unwrap_or_else(|| panic!("no row shows {head:?}: {history:#?}"));
    history[start..].to_vec()
}

#[test]
fn should_commit_a_wrapped_multiline_command_intact() {
    // v0.7 §10.4: "Commands longer than terminal width and multiline commands MUST render without
    // corrupting prior scrollback", and §10.5: "committed command text becomes stable scrollback".
    // Committing with the cursor on the first row of a command that spans several must leave
    // every row of it where it was, and the output must start below the last one.
    //
    // Outside any checkout: inside one the prompt carries the checkout's git segment, whose
    // length moves where the command wraps — and a wrap that falls on a space is joined back
    // without it below, failing the test for the branch's name rather than the shell's behaviour.
    let home = ono_testkit::scratch_outside_any_checkout();
    let mut terminal = Terminal::start(home.path(), 24, 40, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with('>')));

    // Longer than the terminal is wide, committed with the cursor at its start.
    let mark = terminal.mark();
    terminal.send("echo aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd");
    terminal.send("\u{1}\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
    let rows = rows_from(&terminal, "> echo aaaa");
    let typed: String = rows[0]
        .split_once("> ")
        .map_or("", |(_, rest)| rest)
        .to_owned()
        + &rows[1];
    assert_eq!(
        typed, "echo aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd",
        "the wrapped command stays whole in scrollback; rows were {rows:#?}"
    );
    assert_eq!(
        format!("{}{}", rows[2], rows[3]),
        "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd",
        "the output starts below the command's last row (and wraps itself); rows were {rows:#?}"
    );

    // Two lines, committed from the first.
    let mark = terminal.mark();
    terminal.send("echo first-of-two\u{1b}\recho second-of-two");
    terminal.send(&"\u{2}".repeat("echo second-of-two".len() + 1));
    terminal.send("\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
    let rows = rows_from(&terminal, "> echo first-of-two");
    assert_eq!(
        rows[1], ".. echo second-of-two",
        "the second line of the command stays in scrollback; rows were {rows:#?}"
    );
    assert!(
        rows[2..].iter().any(|row| row == "first-of-two")
            && rows[2..].iter().any(|row| row == "second-of-two"),
        "both lines ran, below the command; rows were {rows:#?}"
    );
    terminal.leave();
}

#[cfg(feature = "spatial")]
fn spatial_place(environment: &[(&str, &str)]) {
    // v0.7 §24.1, v0.4 §21.1–§21.2: the current place stands beside the link in the prompt's own
    // words, as `<host>/<place-kind>`, with and without colour — and leaving it takes it away.
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], environment);
    assert!(terminal.wait_for(PATIENCE, |screen| {
        screen.cursor_line().starts_with("local://")
    }));
    run(&mut terminal, "enter compute", "local/compute://");
    let row = prompt_row(&terminal);
    assert!(
        row.starts_with("local/compute://"),
        "the place follows the link on the prompt; saw {row:?}"
    );
    run(&mut terminal, "home", "local://");
    assert!(
        prompt_row(&terminal).starts_with("local://"),
        "at the root the place adds nothing; saw {:?}",
        prompt_row(&terminal)
    );
    terminal.leave();
}

#[cfg(feature = "spatial")]
#[test]
fn should_show_the_spatial_place_without_colour() {
    spatial_place(WITHOUT_COLOUR);
}

#[cfg(feature = "spatial")]
#[test]
fn should_show_the_spatial_place_with_colour() {
    spatial_place(WITH_COLOUR);
}

/// Every descendant of `pid`, as `/proc` lists children.
#[cfg(feature = "remote")]
fn descendants(pid: u32) -> Vec<u32> {
    let mut found = Vec::new();
    let mut queue = vec![pid];
    while let Some(parent) = queue.pop() {
        let Ok(tasks) = std::fs::read_dir(format!("/proc/{parent}/task")) else {
            continue;
        };
        for task in tasks.flatten() {
            let children =
                std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
            for child in children
                .split_whitespace()
                .filter_map(|c| c.parse::<u32>().ok())
            {
                found.push(child);
                queue.push(child);
            }
        }
    }
    found
}

#[cfg(feature = "remote")]
fn tell_a_dead_link_from_a_live_one(environment: &[(&str, &str)]) {
    // v0.7 §11.2 (MUST): "degraded link state … MUST receive stronger presentation", in the
    // vocabulary of the specification that owns it — v0.4 §35.2's link states, `connected` and
    // `disconnected` (ADR-1227). The far side of a `--transport local` link is an agent this shell
    // started; killing it is a link whose connection died under its frame.
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], environment);
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .starts_with("local://")),
        "a local session names `local`; saw:\n{}",
        terminal.screen().text()
    );
    run(
        &mut terminal,
        "link host testbox --transport local",
        "local://",
    );
    run(&mut terminal, "enter link testbox", "testbox");
    let live = prompt_row(&terminal);
    assert!(
        live.starts_with("testbox://") && !live.contains("disconnected"),
        "a live link reads as the host alone; saw {live:?}"
    );
    let agents = descendants(terminal.pid());
    assert!(!agents.is_empty(), "the link's agent runs under the shell");
    for agent in agents {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(i32::try_from(agent).expect("a pid")),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    run(&mut terminal, "", "testbox");
    let dead = prompt_row(&terminal);
    assert!(
        dead.starts_with("testbox disconnected://"),
        "§11.2: a link whose connection died reads differently from a live one, in v0.4 §35.2's \
         word; saw {dead:?}"
    );
    run(&mut terminal, "leave", "local://");
    terminal.leave();
}

#[cfg(feature = "remote")]
#[test]
fn should_tell_a_dead_link_from_a_live_one_without_colour() {
    tell_a_dead_link_from_a_live_one(WITHOUT_COLOUR);
}

#[cfg(feature = "remote")]
#[test]
fn should_tell_a_dead_link_from_a_live_one_with_colour() {
    tell_a_dead_link_from_a_live_one(WITH_COLOUR);
}

#[cfg(feature = "spatial")]
#[test]
fn should_project_the_place_and_no_trail_however_deep_the_walk() {
    // v0.7 §24.1, §24.3, §10.3 (T-REV N3): the prompt projects the place the session stands in,
    // as v0.4 §21.2 spells it, and never the trail that led there — a walk three places deep
    // leaves a prompt no longer than the place itself, inside the budget of ADR-1200.
    let home = scratch();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], WITHOUT_COLOUR);
    assert!(terminal.wait_for(PATIENCE, |screen| {
        screen.cursor_line().starts_with("local://")
    }));
    run(&mut terminal, "enter compute", "local/compute://");
    run(&mut terminal, "enter processes", "://");
    let deep = prompt_row(&terminal);
    run(&mut terminal, "home", "local://");
    run(&mut terminal, "enter compute", "local/compute://");
    let shallow = prompt_row(&terminal);
    assert!(
        deep.starts_with("local/") && !deep.contains("compute/processes/compute"),
        "the place, as v0.4 spells it; saw {deep:?}"
    );
    assert!(
        !deep.contains(" > local") && deep.matches("://").count() == 1,
        "one place and no trail of the places before it; saw {deep:?}"
    );
    assert!(
        ono_render::display_width(&deep) <= 100 * 2 / 3,
        "the prompt stays inside its budget; saw {deep:?}"
    );
    assert!(
        shallow.starts_with("local/compute://"),
        "coming back by another way shows the same place; saw {shallow:?}"
    );
    terminal.leave();
}

/// A store under `home` whose recorder claims `completeness` for the existence of processes and of
/// services — the two kinds the session's own recorder watches — from half an hour ago to half an
/// hour ahead: the coverage a recorder writes (v0.5 §8.3), put there the way
/// `tests/temporal_objects.rs` writes its fixtures. No source the shell ships claims `complete`,
/// so this is the one way to stand where `[PAST]` is the honest marker (ADR-1355).
#[cfg(feature = "temporal")]
fn covered(home: &ono_testkit::Scratch, completeness: ono_temporal_core::TemporalCompleteness) {
    use std::sync::Arc;
    let around = |minutes: i64| {
        jiff::Timestamp::now()
            .checked_add(jiff::Span::new().minutes(minutes))
            .expect("an instant minutes from now")
    };
    let ledger = ono_temporal_ledger::Ledger::persistent(&ono_temporal_ledger::StoreOptions::at(
        &home.path().join("data/ono/temporal/ledger.sqlite3"),
    ))
    .expect("the store the shell will open");
    let coverage: Vec<ono_temporal_core::TemporalCoverage> =
        ["process.existence", "service.existence"]
            .into_iter()
            .map(|capability| ono_temporal_core::TemporalCoverage {
                scope: ono_cli::spatial::local_scope(),
                capability: Arc::from(capability),
                from: around(-30),
                until: around(30),
                completeness,
                sampling_interval: None,
                source: ono_temporal_core::EvidenceSource::recorder(),
                permission: ono_spatial_core::PermissionState::Available,
            })
            .collect();
    ono_temporal_core::LedgerWrite::record_coverage(&ledger, &coverage)
        .expect("the store accepts the coverage");
}

#[cfg(feature = "temporal")]
#[test]
fn should_show_past_only_where_the_coverage_is_complete() {
    // v0.7 §11.3, v0.5 §8.6: the prompt writes the context's own marker. Over a window a recorder
    // covered completely it is `[PAST]` — reached end to end from a ledger, not set in a unit
    // test — and over the same window covered partially it is `[PAST?]`; neither is ever shown
    // for the other, and back in the present there is none.
    for (completeness, shown, never) in [
        (
            ono_temporal_core::TemporalCompleteness::Complete,
            "[PAST]",
            "[PAST?]",
        ),
        (
            ono_temporal_core::TemporalCompleteness::Partial,
            "[PAST?]",
            "[PAST]",
        ),
    ] {
        let home = scratch();
        covered(&home, completeness);
        let mut terminal = Terminal::start(
            home.path(),
            30,
            100,
            &[],
            &[
                ("ONO_TEMPORAL_RECORDING_ENABLED", "true"),
                ("NO_COLOR", "1"),
            ],
        );
        assert!(terminal.wait_text("local://", PATIENCE));
        run(&mut terminal, "at -5m", "[PAST");
        let row = prompt_row(&terminal);
        assert!(
            row.contains(shown) && !row.contains(never),
            "{completeness:?} coverage is {shown} on the prompt, never {never}; saw {row:?}"
        );
        run(&mut terminal, "echo still-here", shown);
        assert!(
            prompt_row(&terminal).contains(shown),
            "the marker stays while the context is active; saw {:?}",
            prompt_row(&terminal)
        );
        run(&mut terminal, "now", "local://");
        assert!(
            !prompt_row(&terminal).contains("[PAST"),
            "back in the present the marker is gone; saw {:?}",
            prompt_row(&terminal)
        );
        terminal.leave();
    }
}

#[test]
fn should_answer_get_context_the_same_beside_a_drawn_prompt_and_without_one() {
    // v0.7 §3.8, §46.4: the inspection returns the semantic context, not the prompt's summary. At
    // a terminal where a prompt is drawn — in colour, then re-told what to show and narrowed to 40
    // columns — `get context` writes the same record a script without any prompt gets, and none
    // of the prompt's spelling is in it.
    let home = scratch();
    std::fs::create_dir_all(home.path().join("deep/er")).expect("a directory");
    let file = |name: &str| home.path().join(name).display().to_string();
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], &[]);
    assert!(terminal.wait_text("local://", PATIENCE));
    run(&mut terminal, "cd deep/er", "er");
    let drawn = prompt_row(&terminal);
    run(
        &mut terminal,
        &format!("get context | to json > '{}'", file("wide.json")),
        "er",
    );
    run(&mut terminal, "set config prompt.path = \"full\"", ">");
    run(&mut terminal, "set config prompt.vcs = false", ">");
    terminal.resize(30, 40);
    terminal.settle(Duration::from_millis(300));
    run(
        &mut terminal,
        &format!("get context | to json > '{}'", file("narrow.json")),
        ">",
    );
    let redrawn = prompt_row(&terminal);
    terminal.leave();

    let script = ono_testkit::Shell::new()
        .env("HOME", home.path().display().to_string())
        .env(
            "ONO_CONFIG_DIR",
            home.path().join("ono").display().to_string(),
        )
        .env("NO_COLOR", "1")
        .cwd(home.path().join("deep/er"))
        .args(["-c", "get context | to json"])
        .run();
    script.assert_success();
    let read = |name: &str| std::fs::read_to_string(file(name)).expect("the record was written");
    let (wide, narrow) = (read("wide.json"), read("narrow.json"));
    assert_ne!(
        drawn, redrawn,
        "the prompt did change: {drawn:?} / {redrawn:?}"
    );
    assert_eq!(
        wide.trim(),
        script.stdout().trim(),
        "beside a drawn prompt the record is the one a script gets"
    );
    assert_eq!(
        wide, narrow,
        "re-telling the prompt what to show and narrowing it changes no byte of the record"
    );
    for spelling in ["local://", "> ", "\u{1b}"] {
        assert!(
            !wide.contains(spelling),
            "the record carries the prompt's spelling {spelling:?}: {wide}"
        );
    }
    assert!(
        wide.contains("\"kind\":\"local\""),
        "the record is the session's frame: {wide}"
    );
}
