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

use deck_support::{history_entries, marks, recorded, script, wait};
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
    let entries = recorded(home.path(), 1);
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

/// A Deck whose session can load the example KUANG/11 package, which is loaded with `ui.view`.
fn plugin_deck(home: &ono_testkit::Scratch, rows: u16, columns: u16) -> Terminal {
    support::view_plugin_home(home);
    home_with_config(home.path());
    let plugins = home.path().join("plugins").display().to_string();
    let mut terminal = Terminal::start(
        home.path(),
        rows,
        columns,
        &["deck"],
        &[("ONO_PLUGIN_PATH", plugins.as_str())],
    );
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send(
        "grant capability ui.view --plugin dev.example.echo | count; load plugin dev.example.echo\r",
    );
    wait(
        &mut terminal,
        |text| text.contains("dev.example.echo"),
        "the package loads",
    );
    terminal
}

/// The size the package says its view was given: the `· RxC` of its status line.
fn view_size(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (_, after) = line.split_once("/3 · ")?;
        let size = after.split(' ').next()?;
        size.contains('x').then(|| size.to_owned())
    })
}

/// The Deck's own rows are on the screen: the command rule, and the status line under the editor.
fn deck_chrome(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .position(|line| line.starts_with("── Command"))
        .is_some_and(|rule| {
            lines
                .iter()
                .skip(rule + 2)
                .any(|line| line.starts_with("local · "))
        })
}

#[test]
fn should_mount_a_plugin_view_as_the_primary_view() {
    // §24.1, §24.4: the example package's view is the primary view, and it receives the
    // established events — keys, resize, focus and background, cancellation — and nothing else.
    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home, 40, 120);
    terminal.send("echo:browse --count 3\r");
    wait(
        &mut terminal,
        |text| {
            text.contains("1/3")
                && text.contains("item 3")
                && deck_chrome(text)
                && text
                    .lines()
                    .any(|line| line.starts_with("echo:browse --count 3 · its own keys [focus]"))
        },
        "the package's view is mounted inside the Deck, which marks its focus",
    );
    terminal.send("\x1b[B");
    wait(
        &mut terminal,
        |text| text.contains("2/3"),
        "the key reached the package",
    );
    let before = view_size(&terminal.screen().text())
        .unwrap_or_else(|| panic!("the package names its size:\n{}", terminal.screen().text()));
    terminal.resize(36, 110);
    wait(
        &mut terminal,
        |text| view_size(text).is_some_and(|size| size != before) && deck_chrome(text),
        "the package hears the resize and draws at its new size",
    );
    terminal.send("\x07");
    wait(
        &mut terminal,
        |text| text.contains("in background") && text.contains("── Command [focus]"),
        "back to the command line, the package hears it is in the background",
    );
    terminal.send("\x1bo");
    wait(
        &mut terminal,
        |text| text.contains("2/3") && !text.contains("in background"),
        "the focus returns and the package hears it",
    );
    terminal.send("\x1b");
    wait(
        &mut terminal,
        |text| text.contains("selected: item 2"),
        "Esc cancels the view and the package's answer is the result",
    );
    terminal.send("exit\r");
}

#[test]
fn should_degrade_an_oversized_plugin_view() {
    // §24.5: a tree that cannot be drawn is refused and the view closed; a tree larger than the
    // primary view is cut to it. Either way the Deck keeps the terminal and its chrome.
    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home, 20, 100);
    terminal.send("echo:browse --count 3 --broken 1\r");
    wait(
        &mut terminal,
        |text| text.contains("refused") && deck_chrome(text),
        "an invalid tree is refused and the Deck stays",
    );
    terminal.send("echo:browse --count 500\r");
    wait(
        &mut terminal,
        |text| text.contains("1/500") && deck_chrome(text),
        "a tree taller than the primary view is cut to it",
    );
    let text = terminal.screen().text();
    let rule = text
        .lines()
        .position(|line| line.starts_with("── Command"))
        .expect("the command rule");
    assert!(
        !text.lines().skip(rule).any(|line| line.contains("item ")),
        "nothing of the package's view is drawn over the command line or the status line:\n{text}"
    );
    terminal.send("\x1b");
    wait(
        &mut terminal,
        |text| text.contains("selected: item 1"),
        "the view closes",
    );
    terminal.send("let after = [{a: 1}]; $after\r");
    wait(
        &mut terminal,
        |text| text.contains("1 result"),
        "the Deck runs the next command",
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_recovery_keys_from_plugin_views() {
    // §10.6, §24.2: while a package's view has the focus, Ctrl-G and F6 still belong to the
    // Deck — the package never receives them — and what is typed at the command line afterwards
    // goes to the editor, not to the view.
    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home, 40, 120);
    terminal.send("echo:browse --count 3\r");
    wait(
        &mut terminal,
        |text| text.contains("1/3"),
        "the view is mounted",
    );
    terminal.send("\x07");
    wait(
        &mut terminal,
        |text| {
            text.lines()
                .any(|line| line.starts_with("── Command [focus]"))
        },
        "Ctrl-G returns to the command line",
    );
    terminal.send("jj");
    terminal.settle(Duration::from_millis(400));
    let text = terminal.screen().text();
    assert!(
        text.contains("1/3"),
        "the keys went to the editor, not to the package:\n{text}"
    );
    assert!(
        text.lines().any(|line| line.contains("> jj")),
        "the editor has them:\n{text}"
    );
    terminal.send("\x15\x1bo");
    wait(
        &mut terminal,
        |text| {
            !text
                .lines()
                .any(|line| line.starts_with("── Command [focus]"))
        },
        "Alt-O gives the view the focus",
    );
    terminal.send("\x1b[17~");
    wait(
        &mut terminal,
        |text| {
            text.lines().any(|line| line.contains("[focus]"))
                && !text
                    .lines()
                    .any(|line| line.starts_with("── Command [focus]"))
                && text.contains("1/3")
        },
        "F6 moves the focus on from the view; the package's selection is untouched",
    );
    terminal.send("\x07\x1bo\x1b");
    wait(
        &mut terminal,
        |text| text.contains("selected: item 1"),
        "the view closes on Esc",
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_a_mounted_view_open_when_a_job_prints() {
    // §24.4, §17.4: what a background job writes while a full-screen view is mounted is kept and
    // never closes the view or takes the primary view from it.
    let home = ono_testkit::scratch();
    script(home.path(), "late", "sleep 1.5; echo LATE-JOB-OUTPUT");
    let mut terminal = deck(home.path(), 120);
    terminal.send("./late &\r");
    terminal.send("map\r");
    assert!(
        terminal.wait_for(Duration::from_secs(30), |screen| map_nodes(&screen.text())
            .len()
            >= 3),
        "the map opens in the primary view:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(3000));
    let text = terminal.screen().text();
    assert!(
        map_nodes(&text).len() >= 3 && !text.contains("LATE-JOB-OUTPUT"),
        "the map is still the primary view after the job printed:\n{text}"
    );
    terminal.send("\x1b");
    terminal.settle(Duration::from_millis(500));
    terminal.send("exit\r");
}

#[test]
fn should_pick_in_view_inside_the_deck_as_at_the_prompt() {
    // §2 invariant 1, §25.1, §39.2: `view`'s interactive browser opens in the Deck — hosted in the
    // primary view — and what it picks is `@` afterwards, as at the prompt.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 120);
    terminal.send("let r = [{n: 1}, {n: 2}]; $r | view table\r");
    wait(
        &mut terminal,
        |text| text.contains("keep selection and leave"),
        "the browser opens inside the Deck",
    );
    terminal.send("\x1b[B");
    terminal.settle(Duration::from_millis(400));
    terminal.send("q");
    terminal.settle(Duration::from_millis(500));
    terminal.send("@ | to json\r");
    wait(
        &mut terminal,
        |text| text.contains("\"n\": 2") || text.contains("\"n\":2"),
        "the picked row is `@`",
    );
    terminal.send("exit\r");
}

#[test]
fn should_open_the_ambiguity_picker_inside_the_deck() {
    // §25.1, §39.2, v0.4 §27.2: an ambiguous selector opens the picker in the Deck, as at the
    // prompt, and the choice becomes the current place.
    let home = ono_testkit::scratch();
    let name = format!("onoamb{}", std::process::id());
    // Two processes sharing a name nothing else has: a script, whose process takes its name.
    script(home.path(), &name, "sleep 300");
    let twin = home.path().join(&name);
    // Each in a process group of its own, so the script's `sleep` ends with it below.
    let twins: Vec<std::process::Child> = (0..2)
        .map(|_| {
            std::os::unix::process::CommandExt::process_group(
                std::process::Command::new(&twin)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null()),
                0,
            )
            .spawn()
            .unwrap()
        })
        .collect();
    let mut terminal = deck(home.path(), 120);
    terminal.send(&format!("enter {name}\r"));
    wait(
        &mut terminal,
        |text| text.contains("Up/Down to choose") && !text.contains("ambiguous_selector"),
        "the picker opens inside the Deck",
    );
    terminal.send("\x1b[B");
    terminal.settle(Duration::from_millis(300));
    terminal.send("\r");
    wait(
        &mut terminal,
        |text| {
            text.lines().any(|line| {
                line.split('│')
                    .nth(1)
                    // The side view's column cuts the name; its start is the twins' own.
                    .is_some_and(|side| {
                        side.starts_with("Place") && side.contains("process/onoamb")
                    })
            })
        },
        "the chosen place is current, as the side view's Place says",
    );
    for mut twin in twins {
        let group = nix::unistd::Pid::from_raw(-i32::try_from(twin.id()).unwrap());
        let _ = nix::sys::signal::kill(group, nix::sys::signal::Signal::SIGKILL);
        let _ = twin.wait();
    }
    terminal.send("exit\r");
}

#[test]
fn should_keep_the_last_state_of_a_line_a_program_redraws() {
    // §28.2: captured text is shown as a terminal would show it — a line a job redraws with a
    // carriage return (a progress counter) shows its last state, not every state side by side.
    let home = ono_testkit::scratch();
    script(
        home.path(),
        "progress",
        "printf 'step 1/3\\rstep 2/3\\rstep 3/3 DONE\\n'",
    );
    let mut terminal = deck(home.path(), 120);
    terminal.send("./progress &\r");
    wait(
        &mut terminal,
        |text| text.contains("step 3/3 DONE"),
        "the last state is shown",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("step 1/3") && !text.contains("step 2/3"),
        "earlier states are not kept beside it:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_scroll_a_long_result_and_keep_a_plans_facts_in_its_header() {
    // §19.2, the order's mockup B: a result longer than the primary view says how much more there
    // is and scrolls when it has the focus; a plan keeps NOT APPLIED, its risk and its protection
    // in the header line, visible however little of the body fits.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("plan.json"), PLAN).unwrap();
    home_with_config(home.path());
    let mut terminal = Terminal::start(home.path(), 20, 80, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens at 80×20",
    );
    terminal.send("cat plan.json | from json\r");
    wait(
        &mut terminal,
        |text| {
            text.lines().any(|line| {
                line.contains("NOT APPLIED")
                    && line.contains("MODERATE")
                    && line.contains("PARTIALLY PROTECTED")
            })
        },
        "the header carries the plan's facts",
    );
    wait(
        &mut terminal,
        |text| text.contains("more lines"),
        "the view says there is more",
    );
    terminal.send("\x1bo");
    terminal.send("\x1b[F");
    wait(
        &mut terminal,
        |text| text.contains("NOT EXECUTED"),
        "End scrolls to the plan's last line",
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_say_a_live_view_stopped_once_it_has() {
    // §20.2, §27.3, §27.6: a live view that ended keeps its last frame and says it stopped and
    // when it last updated — never "live" or "Ctrl-C stops it" once nothing updates it.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), 120);
    terminal.send("watch process --every 300ms\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view"),
        "the live view runs",
    );
    terminal.send("\x03");
    wait(
        &mut terminal,
        |text| text.contains("Live view stopped") && !text.contains("Ctrl-C stops it"),
        "it says it stopped",
    );
    terminal.send("exit\r");
}
