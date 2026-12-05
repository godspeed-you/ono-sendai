//! Existing live, spatial, temporal and change views hosted in the Deck, at a real pseudo-terminal
//! (v0.8 §20–§23, §27, §28, §39.7–§39.10, §44.8; ADR-1455, ADR-1460).
//!
//! The fixtures are the typed records earlier releases already define — a sealed change plan, a
//! causal explanation with partial coverage — read with `from json`, so what the Deck shows is the
//! v0.6 and v0.5 objects' own facts.
#![cfg(feature = "deck")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "support/deck.rs"]
mod deck_support;
mod support;
#[path = "support/terminal.rs"]
mod terminal;

use std::path::Path;
use std::time::Duration;

use deck_support::{history_entries, marks, script, wait};
use terminal::Terminal;

const PLAN: &str = r#"{"$record":{"schema":"ono.change-plan/1","fields":{"id":"91ab5c0d9e4b7a63","revision":1,"state":"sealed","intent":"restart service nginx","risk":"moderate","protection_level":"partially-protected","targets":[{"label":"service nginx"}],"impact_summary":{"direct_targets":1,"dependents":4,"boundaries":1,"complete":true}}}}"#;

const PARTIAL: &str = r#"{"$record":{"schema":"ono.causal-explanation/1","fields":{"subject":"id:nginx.service","explained_event":"e0b","state_or_change":"nginx.service failed","at":{"$timestamp":"2026-08-31T14:03:17.004Z"},"cause":{"relation":"caused_by","rule":"ono.systemd-job-result","summary":"process/1827 exited"},"causal_chain":[],"correlations":[],"preceding":[],"gaps":[],"coverage":{"headline":"partial"},"provenance":{}}}}"#;

fn home_with_config(home: &Path) {
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
}

fn deck(home: &Path, columns: u16) -> Terminal {
    home_with_config(home);
    let mut terminal = Terminal::start(home, 40, columns, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal
}

#[test]
fn should_update_a_live_view_while_the_draft_is_edited() {
    // §20.2, §39.8: the live view updates while command input stays responsive, and Ctrl-C ends
    // it by the existing rules.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 120);
    terminal.send("watch process --every 200ms\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view"),
        "the live view is the primary view",
    );
    let first = terminal.mark();
    terminal.send("echo typed-meanwhile");
    wait(
        &mut terminal,
        |text| text.contains("typed-meanwhile"),
        "the draft is edited while it runs",
    );
    terminal.settle(Duration::from_millis(2500));
    assert!(
        terminal.since(first).matches("updated ").count() >= 2,
        "the live view kept updating while the draft was typed"
    );
    terminal.send("\x03");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| !screen
            .text()
            .contains("Running")),
        "Ctrl-C stops the live command:\n{}",
        terminal.screen().text()
    );
    assert!(
        terminal.screen().text().contains("typed-meanwhile"),
        "the draft survives the stop"
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_keep_a_gap_and_staleness_visible() {
    // §22.1, §22.2, §27.3, §39.9: partial coverage is shown as partial, never as complete.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("partial.json"), PARTIAL).unwrap();
    let mut terminal = deck(home.path(), 120);
    terminal.send("cat partial.json | from json\r");
    wait(
        &mut terminal,
        |text| text.contains("nginx.service failed"),
        "the explanation is shown",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("partial"),
        "the partial coverage is visible:\n{text}"
    );
    assert!(
        !text.contains("complete"),
        "nothing calls it complete:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_show_plan_facts_and_apply_nothing() {
    // §23, §39.10: a sealed plan with partial protection and an unknown boundary shows both facts,
    // and no UI action applies it.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("plan.json"), PLAN).unwrap();
    let mut terminal = deck(home.path(), 120);
    terminal.send("cat plan.json | from json\r");
    wait(
        &mut terminal,
        |text| text.contains("MODERATE"),
        "the plan is shown",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("PARTIALLY_PROTECTED"),
        "the partial protection is visible:\n{text}"
    );
    assert!(
        text.contains("1 unknown boundary"),
        "the unknown boundary is visible:\n{text}"
    );
    let entries = history_entries(home.path());
    // Every key a person might try on a plan in the result view: focus, Enter, `i`, the arrows.
    terminal.send("\x1bo");
    for key in ["\r", "\x1b[B", "\x1b[A", "\r", "\x1b", "\x07"] {
        terminal.send(key);
    }
    terminal.settle(Duration::from_millis(800));
    assert_eq!(
        history_entries(home.path()),
        entries,
        "no key ran a command, `apply` least of all"
    );
    assert!(
        terminal.screen().text().contains("MODERATE"),
        "the plan stays shown"
    );
    terminal.send("exit\r");
}

#[test]
fn should_never_refresh_a_static_result() {
    // §27.2, §46.6: a static result mounted for a while is neither re-executed nor redrawn.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "mark",
        "echo ran >> \"$HOME/marks\"\necho '[{\"n\": 1}, {\"n\": 2}]'",
    );
    let mut terminal = deck(home.path(), 120);
    terminal.send("./mark | from json\r");
    wait(
        &mut terminal,
        |text| text.contains("2 results"),
        "the result is shown",
    );
    terminal.settle(Duration::from_millis(800));
    let mark = terminal.mark();
    terminal.settle(Duration::from_secs(3));
    assert_eq!(marks(home.path()), 1, "nothing ran again");
    assert!(
        terminal.since(mark).is_empty(),
        "nothing was redrawn: {:?}",
        terminal.since(mark)
    );
    assert!(
        terminal.screen().text().contains("captured"),
        "the header says when it was captured"
    );
    terminal.send("exit\r");
}

#[test]
fn should_show_captured_text_as_text() {
    // §28.1, §28.2: an external program's captured output is shown as text, its control
    // sequences inert, with no structure inferred from its columns.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "colours",
        "printf '\\033[31mRED\\033[0m  col-a  col-b\\n'\nprintf '\\033]0;evil-title\\007after\\n'",
    );
    let mut terminal = deck(home.path(), 120);
    let mark = terminal.mark();
    // A background job inherits the Deck's captured standard output: its text arrives through
    // the capture, never straight on the screen (ADR-1455 decision 3).
    terminal.send("./colours &\r");
    wait(
        &mut terminal,
        |text| text.contains("col-a"),
        "the captured lines are shown",
    );
    let raw = terminal.since(mark);
    assert!(
        !raw.contains("\x1b]0;evil-title"),
        "no title sequence reaches the terminal"
    );
    assert!(
        !raw.contains("\x1b[31mRED"),
        "no colour from the program reaches the terminal"
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("COL-A") && text.contains("col-a  col-b"),
        "the text stays as it was:\n{text}"
    );
    terminal.send("exit\r");
}

/// The node names a map frame shows, in order.
fn map_nodes(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let tree = line.find("├─").or_else(|| line.find("└─"))?;
            Some(
                line[tree + "├─".len()..]
                    .split_whitespace()
                    .next()?
                    .to_owned(),
            )
        })
        .collect()
}

#[test]
fn should_host_the_map_inside_and_outside_the_deck_alike() {
    // §21.2, §39.7: the same map, through the same host, with the same spatial semantics — the
    // same nodes, and Esc closing it — inside the Deck as at the normal prompt.
    let home = ono_testkit::scratch();
    home_with_config(home.path());
    let mut outside = Terminal::start(home.path(), 40, 120, &["--no-config"], &[]);
    wait(&mut outside, |text| text.contains(">"), "the prompt");
    outside.send("map\r");
    assert!(
        outside.wait_for(Duration::from_secs(30), |screen| screen.alternate()
            && map_nodes(&screen.text()).len() >= 3),
        "the map opens full screen:\n{}",
        outside.screen().text()
    );
    let nodes_outside = map_nodes(&outside.screen().text());
    outside.send("\x1b");
    assert!(
        outside.wait_for(Duration::from_secs(20), |screen| !screen.alternate()),
        "Esc closes it"
    );
    outside.send("exit\r");

    let mut terminal = deck(home.path(), 120);
    terminal.send("map\r");
    assert!(
        terminal.wait_for(Duration::from_secs(30), |screen| map_nodes(&screen.text())
            .len()
            >= 3
            && screen.text().contains("map SYSTEM")),
        "the map opens in the primary view:\n{}",
        terminal.screen().text()
    );
    let nodes_inside = map_nodes(&terminal.screen().text());
    assert_eq!(
        nodes_inside[..3],
        nodes_outside[..3],
        "the same map, the same nodes"
    );
    terminal.send("\x1b");
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| !screen
            .text()
            .contains("map SYSTEM")
            && screen.text().contains("No result yet")),
        "Esc closes the map inside the Deck too, and the slot shows what it showed before:\n{}",
        terminal.screen().text()
    );
    terminal.send("exit\r");
}
