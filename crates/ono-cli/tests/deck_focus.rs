//! Focus and input routing in the Deck at a real pseudo-terminal (v0.8 §3.7, §10, §11, §29.6;
//! ADR-1456, ADR-1460).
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

use deck_support::{history_entries, recorded, wait};
use terminal::Terminal;

const RECORDS: &str = "let r = [{name: \"alpha\"}, {name: \"beta\"}]; $r";

fn deck(home: &Path, environment: &[(&str, &str)]) -> Terminal {
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home, 40, 130, &["deck"], environment);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal
}

fn focus_line(terminal: &Terminal) -> Vec<String> {
    terminal
        .screen()
        .lines()
        .into_iter()
        .filter(|line| line.contains("[focus]"))
        .collect()
}

#[test]
fn should_complete_on_tab_and_return_to_command_on_escape() {
    // §10.4: Tab completes while the command line has the focus; §10.5: Esc (and Ctrl-G) return
    // to the command line from the primary and the side view.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send("expla\t");
    wait(
        &mut terminal,
        |text| text.contains("explain"),
        "Tab completes the command name",
    );
    terminal.send("\x15");
    terminal.send(RECORDS);
    terminal.send("\r");
    wait(
        &mut terminal,
        |text| text.contains("2 results"),
        "a result to move in",
    );
    for (focus, back, what) in [
        ("\x1bo", "\x1b", "Esc from the primary view"),
        ("\x1bo\x1bo", "\x1b", "Esc from the side view"),
        ("\x1bo", "\x07", "Ctrl-G from the primary view"),
        ("\x1bo\x1bo", "\x07", "Ctrl-G from the side view"),
    ] {
        terminal.send(focus);
        assert!(
            terminal.wait_for(Duration::from_secs(20), |screen| !screen
                .lines()
                .iter()
                .any(|line| line.starts_with("── Command [focus]"))),
            "{what}: the focus left the command line first:\n{}",
            terminal.screen().text()
        );
        terminal.send(back);
        assert!(
            terminal.wait_for(Duration::from_secs(20), |screen| screen
                .lines()
                .iter()
                .any(|line| line.starts_with("── Command [focus]"))),
            "{what} returns to the command line:\n{}",
            terminal.screen().text()
        );
    }
    terminal.send("exit\r");
}

#[test]
fn should_run_nothing_pasted_into_a_view() {
    // §10.7: text pasted into a data view never runs as shell input.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send(RECORDS);
    terminal.send("\r");
    wait(&mut terminal, |text| text.contains("2 results"), "a result");
    let entries = recorded(home.path(), 1);
    terminal.send("\x1bo");
    terminal.send("\x1b[200~touch pasted-file\r\x1b[201~");
    wait(
        &mut terminal,
        |text| text.contains("Paste goes to the command line"),
        "the paste is refused with a note",
    );
    terminal.settle(Duration::from_millis(500));
    assert!(
        !home.path().join("pasted-file").exists(),
        "nothing pasted into the view ran"
    );
    assert_eq!(
        history_entries(home.path()),
        entries,
        "no history entry from the paste"
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_mark_the_focus_without_colour() {
    // §29.6: the focused surface is distinguishable without colour — by the words `[focus]`.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[("NO_COLOR", "1")]);
    terminal.send(RECORDS);
    terminal.send("\r");
    wait(&mut terminal, |text| text.contains("2 results"), "a result");
    assert!(
        focus_line(&terminal)
            .iter()
            .any(|line| line.starts_with("── Command [focus]")),
        "the command line carries the mark: {:?}",
        focus_line(&terminal)
    );
    terminal.send("\x1bo");
    wait(
        &mut terminal,
        |text| text.contains("2 results [focus]"),
        "the result view carries the mark",
    );
    assert_eq!(
        focus_line(&terminal).len(),
        1,
        "exactly one surface is marked: {:?}",
        focus_line(&terminal)
    );
    // A colour is an SGR sequence naming one: `ESC[3Nm`, `ESC[9Nm`, or `38;`/`48;` inside one.
    let coloured = terminal.raw().split('\x1b').any(|sequence| {
        sequence.strip_prefix('[').is_some_and(|body| {
            body.find('m').is_some_and(|end| {
                let parameters = &body[..end];
                parameters.chars().all(|c| c.is_ascii_digit() || c == ';')
                    && parameters.split(';').any(|p| {
                        (p.len() == 2 && (p.starts_with('3') || p.starts_with('9')) && p != "39")
                            || p == "38"
                            || p == "48"
                    })
            })
        })
    });
    assert!(!coloured, "no colour was written under NO_COLOR");
    terminal.send("\x07exit\r");
}

#[test]
fn should_change_no_context_whatever_the_focus_does() {
    // §3.7, §41.2: no sequence of focus and navigation keys changes the context stack, the
    // directory, the link or history.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send(RECORDS);
    terminal.send("\r");
    wait(&mut terminal, |text| text.contains("2 results"), "a result");
    let entries = recorded(home.path(), 1);
    let context = |terminal: &Terminal| -> String {
        terminal
            .screen()
            .lines()
            .into_iter()
            .filter(|line| line.contains("Directory") || line.contains("Runs on"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let before = context(&terminal);
    let mut state: u64 = 11;
    let keys = [
        "\x1bo", "\x1b", "\x07", "\x1b[B", "\x1b[A", "\x1bv", "\x1b[6~", "\x1b[5~", "\x1b[H",
        "\x1b[F",
    ];
    for _ in 0..120 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        terminal.send(keys[usize::try_from(state >> 60).unwrap() % keys.len()]);
    }
    terminal.send("\x07");
    while !terminal.screen().text().contains("Current location") {
        terminal.send("\x1bv");
        terminal.settle(Duration::from_millis(100));
    }
    assert_eq!(
        context(&terminal),
        before,
        "the context the side view projects is unchanged"
    );
    assert_eq!(
        history_entries(home.path()),
        entries,
        "no history entry from moving the focus"
    );
    terminal.send("exit\r");
}

#[test]
fn should_mark_the_focus_wherever_it_lands() {
    // §10.2, §29.6: every surface the focus can reach says so; after a program ran in the
    // terminal, the primary view holds nothing to navigate and the focus passes it by.
    let home = ono_testkit::scratch();
    deck_support::script(home.path(), "plain", "echo printed-by-a-program");
    let mut terminal = deck(home.path(), &[]);
    terminal.send("./plain\r");
    wait(
        &mut terminal,
        |text| text.contains("press any key"),
        "the program's output waits for a key",
    );
    terminal.send("\r");
    wait(
        &mut terminal,
        |text| text.contains("plain ran in the terminal"),
        "the primary view says the program ran",
    );
    for step in 1..=3 {
        terminal.send("\x1bo");
        terminal.settle(Duration::from_millis(400));
        assert_eq!(
            focus_line(&terminal).len(),
            1,
            "after {step} Alt-O exactly one surface carries the mark:\n{}",
            terminal.screen().text()
        );
    }
    terminal.send("\x07exit\r");
}

#[cfg(feature = "remote")]
#[test]
fn should_offer_no_local_value_inside_a_link_frame() {
    // §9.3, ADR-1230: in the Deck as at the prompt, completion offers values only from the context
    // the next command runs in — none of this machine's inside a link frame, and this machine's
    // again once the frame is left.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    for line in ["link host testbox --transport local", "enter link testbox"] {
        terminal.send(line);
        terminal.send("\r");
        terminal.settle(Duration::from_millis(800));
    }
    wait(
        &mut terminal,
        |text| text.contains("testbox://"),
        "the prompt is inside the link frame",
    );
    terminal.send("get user ro\t");
    terminal.settle(Duration::from_millis(800));
    let text = terminal.screen().text();
    assert!(
        text.lines().any(|line| line.ends_with("> get user ro")),
        "no value of this machine was inserted under a remote frame:\n{text}"
    );
    terminal.send("\x15leave\r");
    wait(
        &mut terminal,
        |text| text.lines().any(|line| line.starts_with("local://")),
        "back on this machine",
    );
    terminal.send("get user ro\t");
    wait(
        &mut terminal,
        |text| text.lines().any(|line| line.ends_with("> get user root")),
        "this machine's values complete again",
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_list_completion_candidates_as_the_prompt_does() {
    // §10.4, v0.7 §12: Tab on an ambiguous word lists the candidates under the command line in
    // the Deck as at the prompt.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send("get p\t\t");
    wait(
        &mut terminal,
        |text| text.contains("package") && text.contains("plan"),
        "the candidates are listed",
    );
    terminal.send("\x15exit\r");
}

#[test]
fn should_say_where_the_keys_go_when_a_view_ignores_them() {
    // The order's §3.1: a character typed while a view has the focus, which the view does not
    // use, is not dropped without a word — the status line says where the keys are and the way
    // back.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send(RECORDS);
    terminal.send("\r");
    wait(&mut terminal, |text| text.contains("2 results"), "a result");
    terminal.send("\x1bo");
    terminal.send("x");
    wait(
        &mut terminal,
        |text| text.contains("Keys go to the result"),
        "the status line says where the keys go",
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_cancel_a_history_search_with_ctrl_g() {
    // ADR-1456 dispatch, usability review U10: inside a Ctrl-R search Ctrl-G cancels the search,
    // as at the prompt; what is typed next is a fresh command, not more of the search.
    let home = ono_testkit::scratch();
    let mut terminal = deck(home.path(), &[]);
    terminal.send("echo first-command\r");
    wait(
        &mut terminal,
        |text| text.contains("first-command"),
        "a command in history",
    );
    terminal.send("\x12first");
    wait(
        &mut terminal,
        |text| text.contains("reverse-i-search"),
        "the search opens",
    );
    terminal.send("\x07");
    wait(
        &mut terminal,
        |text| !text.contains("reverse-i-search"),
        "Ctrl-G closes the search",
    );
    terminal.send("\x15exit\r");
}
