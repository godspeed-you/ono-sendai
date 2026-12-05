//! Selection and transient views in the Deck at a real pseudo-terminal (v0.8 §3.9, §7.4, §11.4,
//! §25, §30.2, §39.4, §44.6; ADR-1456).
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

use deck_support::{history_entries, marks, recorded, wait};
use terminal::Terminal;

const ENTER: &str = "\r";
const DOWN: &str = "\x1b[B";
const UP: &str = "\x1b[A";
const FOCUS: &str = "\x1bo";

fn fixture(home: &Path) {
    let script = home.join("mark");
    std::fs::write(
        &script,
        "#!/bin/sh\necho ran >> \"$HOME/marks\"\necho '[{\"n\": 1, \"word\": \"one\"}, {\"n\": 2, \"word\": \"two\"}, {\"n\": 3, \"word\": \"three\"}]'\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
}

fn deck_with_result(home: &Path) -> Terminal {
    fixture(home);
    let mut terminal = Terminal::start(home, 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("./mark | from json");
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("3 results"),
        "the result is shown",
    );
    terminal
}

#[test]
fn should_change_nothing_when_the_selection_moves() {
    // §39.4, §44.6 gate: cursor movement makes no provider call, changes no context, mutates
    // nothing and writes no history entry.
    let home = ono_testkit::scratch();
    let mut terminal = deck_with_result(home.path());
    let entries = recorded(home.path(), 1);
    let prompt_before = terminal
        .screen()
        .lines()
        .iter()
        .rev()
        .nth(1)
        .cloned()
        .unwrap_or_default();
    terminal.send(FOCUS);
    wait(
        &mut terminal,
        |text| text.contains("[focus]") && text.contains("Row 1 of 3"),
        "the result has the focus",
    );
    for key in [
        DOWN, DOWN, UP, DOWN, "\x1b[F", "\x1b[H", "\x1b[6~", "\x1b[5~",
    ] {
        terminal.send(key);
    }
    terminal.send(DOWN);
    wait(
        &mut terminal,
        |text| text.contains("Row 2 of 3"),
        "the selection moved",
    );
    assert_eq!(marks(home.path()), 1, "moving the selection ran nothing");
    assert_eq!(
        history_entries(home.path()),
        entries,
        "moving the selection wrote no history"
    );
    terminal.send("\x07");
    terminal.settle(Duration::from_millis(300));
    let prompt_after = terminal
        .screen()
        .lines()
        .iter()
        .rev()
        .nth(1)
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        prompt_before.split('>').next(),
        prompt_after.split('>').next(),
        "the context is unchanged"
    );
    terminal.send("exit\r");
}

#[test]
fn should_run_the_selected_reference_only_when_asked() {
    // §7.4, §11.4: `i` puts a reference to the selected row into the draft; it runs only when the
    // user runs it, through the normal path.
    let home = ono_testkit::scratch();
    let mut terminal = deck_with_result(home.path());
    terminal.send(FOCUS);
    terminal.send(DOWN);
    wait(
        &mut terminal,
        |text| text.contains("Row 2 of 3"),
        "the second row is selected",
    );
    terminal.send("i");
    wait(
        &mut terminal,
        |text| text.contains("> @2"),
        "the reference is in the draft, not run",
    );
    assert_eq!(marks(home.path()), 1);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("1 result") && text.contains("two"),
        "running it shows the row",
    );
    assert_eq!(
        marks(home.path()),
        1,
        "the reference reads the retained result; nothing ran again"
    );
    terminal.send("exit\r");
}

#[test]
fn should_frame_confirmations_in_host_chrome() {
    // §30.2: a value cannot draw text indistinguishable from the host's own chrome — the host's
    // command rule stands on its own row whatever a value says, and a value's imitation of it is
    // drawn inside the primary view.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("let fake = [{say: \"── Command [focus] ── Details · Esc closes\"}]; $fake");
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("1 result"),
        "the value is shown",
    );
    let lines = terminal.screen().lines();
    let rules: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("── Command"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        rules,
        [lines.len() - 3],
        "only the host's rule starts a row: {lines:#?}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_fall_back_rather_than_clip_a_confirmation() {
    // §25.5: a transient view too tall for the space is not clipped; it takes the primary view's
    // whole height and says what is below.
    let home = ono_testkit::scratch();
    fixture(home.path());
    let fields: Vec<String> = (0..40)
        .map(|index| format!("field{index:02}: {index}"))
        .collect();
    let mut terminal = Terminal::start(home.path(), 18, 70, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    let record = format!("{{{}}}", fields.join(", "));
    terminal.send(&format!("let wide = [{record}, {record}]; $wide"));
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("2 results"),
        "the record is shown",
    );
    terminal.send(FOCUS);
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("Details"),
        "Enter opens the details",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("field00"),
        "the details start at the first field:\n{text}"
    );
    assert!(
        text.contains("more"),
        "the details say there is more below rather than cutting it:\n{text}"
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_select_within_a_display_preview_and_count_what_ran() {
    // §7.6, §9.6, ADR-1461: a result larger than `render.table.max_rows` shows its preview and the
    // selection moves through the rows drawn; the header counts what the command produced and
    // says how many values result history kept (v0.4.1 §24.2), never the kept count as the total.
    let home = ono_testkit::scratch();
    // The harness points ONO_CONFIG_DIR at `$HOME/ono`.
    std::fs::create_dir_all(home.path().join("ono")).unwrap();
    std::fs::write(
        home.path().join("ono/config.ono"),
        "set config render.table.max_rows = 5\nset config limits.history_items_per_result = 8\n",
    )
    .unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    let records: Vec<String> = (1..=12)
        .map(|n| format!("{{n: {n}, word: \"w{n}\"}}"))
        .collect();
    terminal.send(&format!("let many = [{}]; $many", records.join(", ")));
    terminal.send(ENTER);
    wait(
        &mut terminal,
        |text| text.contains("12 results (8 kept)") && text.contains("showing 5 of"),
        "the header counts the twelve values the command produced and says eight were kept",
    );
    terminal.send(FOCUS);
    wait(
        &mut terminal,
        |text| text.contains("Row 1 of 5 shown"),
        "the selection stands on the preview's first row",
    );
    for _ in 0..7 {
        terminal.send(DOWN);
    }
    wait(
        &mut terminal,
        |text| {
            text.contains("Row 5 of 5 shown")
                && text
                    .lines()
                    .any(|line| line.starts_with("> ") && line.contains("w5"))
        },
        "the selection stops on the last row drawn, which is shown",
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_ask_a_gate_question_in_the_deck_and_take_the_answer() {
    // §30.2, §14.5, v0.6 §40.2: a change gate's question is asked in the Deck's own chrome — the
    // command line becomes the answer line — the answer is not a command and not history, and a
    // `n` refuses with nothing changed; the Deck goes on.
    let home = ono_testkit::scratch();
    std::fs::create_dir_all(home.path().join("xdg/ono")).unwrap();
    std::fs::write(home.path().join("xdg/ono/config.ono"), "").unwrap();
    let mut victim = std::process::Command::new("sleep")
        .arg("600")
        .spawn()
        .unwrap();
    let mut terminal = Terminal::start(home.path(), 40, 120, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send(&format!(
        "plan kill process {} --signal SIGKILL | apply\r",
        victim.id()
    ));
    wait(
        &mut terminal,
        |text| text.contains("Apply it?") && text.contains("[y/N]"),
        "the gate asks in the Deck",
    );
    let entries = recorded(home.path(), 0);
    terminal.send("n\r");
    wait(
        &mut terminal,
        |text| text.contains("risk_not_accepted") || text.contains("not accepted"),
        "the answer refuses the change",
    );
    assert!(
        victim.try_wait().unwrap().is_none(),
        "the process was not killed"
    );
    terminal.send("echo still-here\r");
    wait(
        &mut terminal,
        |text| text.contains("still-here"),
        "the Deck runs the next command",
    );
    let history = std::fs::read_to_string(home.path().join("state/ono/history.jsonl")).unwrap();
    assert!(
        !history.lines().any(|line| line.contains("\"n\"")),
        "the answer is not history: {history}"
    );
    let _ = entries;
    victim.kill().unwrap();
    let _ = victim.wait();
    terminal.send("exit\r");
}
