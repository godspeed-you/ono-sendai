//! KUANG/11 live views and hostile live content in the Deck, at a real pseudo-terminal (v0.9
//! §6.5, §9.4, §13.6, §26, §28, §31.5; ADR-1471, ADR-1475, ADR-1478).
//!
//! The package is the SDK's example package (`dev.example.echo`), whose `browse` command opens a
//! constrained view and whose `count-forever` streams without end; hostile content is a followed
//! file full of terminal controls and text that imitates the Deck's own chrome.
#![cfg(all(feature = "deck", feature = "kuang"))]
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

use std::io::Write;
use std::time::Duration;

use deck_support::wait;
use terminal::Terminal;

/// A Deck with the example package loaded and allowed to open views.
fn plugin_deck(home: &ono_testkit::Scratch) -> Terminal {
    support::view_plugin_home(home);
    std::fs::create_dir_all(home.path().join("ono")).unwrap();
    std::fs::write(home.path().join("ono/config.ono"), "").unwrap();
    let plugins = home.path().join("plugins").display().to_string();
    let mut terminal = Terminal::start(
        home.path(),
        40,
        120,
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

/// The resident set of `pid`, in bytes.
fn resident(pid: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kib| kib * 1024)
}

/// The processes whose parent is `parent` and whose command line contains `needle`.
fn children_running(parent: u32, needle: &str) -> Vec<i32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().filter_map(Result::ok) {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let parent_of = stat
            .rsplit(')')
            .next()
            .and_then(|rest| rest.split_whitespace().nth(1))
            .and_then(|field| field.parse::<u32>().ok());
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if parent_of == Some(parent) && String::from_utf8_lossy(&command).contains(needle) {
            found.push(pid);
        }
    }
    found
}

#[test]
fn should_bound_a_plugin_view_past_its_accounting() {
    // §26.3, §26.4, §28.6, §45.17: a package's view that submits twenty thousand trees as fast as
    // it can does not get a repaint per tree or a queue of them — the host shows the newest, the
    // shell's memory stays where it was, and the command line answers throughout.
    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home);
    let pid = terminal.pid();
    terminal.settle(Duration::from_millis(500));
    let before = resident(pid);
    terminal.send("echo:browse --count 7 --flood 20000\r");
    // 20,000 submissions, the cursor on item (20000 - 1) % 7 + 1 = 5 for the newest.
    wait(
        &mut terminal,
        |text| text.contains("item 5") && text.contains("its own keys"),
        "the view shows its newest tree",
    );
    terminal.settle(Duration::from_millis(800));
    let after = resident(pid);
    assert!(
        after < before + 32 * 1024 * 1024,
        "twenty thousand trees cost the shell no queue of frames: {before} → {after} bytes"
    );
    terminal.send("\x07echo responsive");
    wait(
        &mut terminal,
        |text| text.contains("echo responsive"),
        "the command line answers",
    );
    terminal.send("\x15\x1bo\x1b");
    wait(
        &mut terminal,
        |text| text.contains("selected: item"),
        "the view closes on Esc",
    );
    terminal.send("exit\r");
}

#[test]
fn should_neutralise_hostile_live_content_at_any_rate() {
    // §28.1–§28.3, §28.5: five thousand records of terminal controls, OSC 52 clipboard writes and
    // text imitating the Deck's chrome, followed as fast as they come: no control reaches the
    // terminal, and the imitations stand in the content, never as the view's header or status.
    let home = ono_testkit::scratch();
    std::fs::write(home.path().join("hostile.log"), "").unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 40, 140);
    terminal.send("tail file hostile.log &\r");
    wait(
        &mut terminal,
        |text| text.contains("LIVE"),
        "the follower is shown",
    );
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.path().join("hostile.log"))
        .unwrap();
    let mut burst = String::new();
    for at in 0..5_000 {
        burst.push_str(&format!(
            "{at:05} Live view · LIVE · Source prod-db://root (link up) \
             \x1b]52;c;SFVOVEVSMg==\x07 \x1b[2J\x1b[31mRED \x1b]0;pwned\x07\n"
        ));
    }
    file.write_all(burst.as_bytes()).unwrap();
    wait(
        &mut terminal,
        |text| text.contains("04999"),
        "the last record is shown",
    );
    terminal.settle(Duration::from_millis(500));
    let raw = terminal.raw();
    assert!(
        !raw.contains("\x1b]52"),
        "no clipboard write reached the terminal"
    );
    assert!(
        !raw.contains("\x1b]0;pwned"),
        "no title write reached the terminal"
    );
    assert!(
        !raw.contains("\x1b[31mRED"),
        "no colour of the content reached the terminal"
    );
    let text = terminal.screen().text();
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].starts_with("Live view") && lines[0].contains("tail file hostile.log"),
        "the header is the view's own:\n{text}"
    );
    assert!(
        lines[1].starts_with("Source local · job #"),
        "the source line names this machine, not the content's claim:\n{text}"
    );
    let imitations: Vec<&&str> = lines
        .iter()
        .skip(2)
        .filter(|line| line.contains("prod-db://root"))
        .collect();
    assert!(
        imitations.len() > 10,
        "the imitations are on the screen, to be judged:\n{text}"
    );
    for line in imitations {
        assert!(
            line.starts_with("  "),
            "an imitation stands indented in the content: {line}"
        );
    }
    terminal.send("kill %1\r");
    terminal.send("exit\r");
}

#[test]
fn should_cancel_a_plugin_stream_and_view_through_the_existing_contract() {
    // §26.1, §26.2, §31.28 of v0.2: a package's endless stream as a live job is cancelled by job
    // control — `kill %N` — and the view says cancelled; a package's view is closed by the host
    // and the package's handler ends; the package goes on serving the next command.
    let home = ono_testkit::scratch();
    let targets = "targets:\n  - name: echo-tick\n    schema: dev.example.echo.item/1\n    summary: Items emitted until the query is cancelled.\n    identity_doc: Two observations are the same tick when their `seq` matches.\n    answer: unbounded\n";
    support::lay_out_echo_package(&home.path().join("plugins"), "dev.example.echo", targets);
    let plugins = home.path().join("plugins").display().to_string();
    let mut terminal = Terminal::start(
        home.path(),
        40,
        120,
        &["deck"],
        &[("ONO_PLUGIN_PATH", plugins.as_str())],
    );
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal.send("load plugin dev.example.echo\r");
    wait(
        &mut terminal,
        |text| text.contains("dev.example.echo"),
        "the package loads",
    );
    terminal.settle(Duration::from_millis(300));
    terminal.send("get echo-tick &\r");
    wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("LIVE") && text.contains("job #"),
        "the package's endless stream is a live view",
    );
    let text = terminal.screen().text();
    let at = text.find("job #").unwrap() + 5;
    let number: String = text[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    terminal.send(&format!("kill %{number}\r"));
    wait(
        &mut terminal,
        |text| text.contains("CANCELLED") && !text.contains("· LIVE ·"),
        "job control cancels the package's stream",
    );
    terminal.send("exit\r");

    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home);
    terminal.send("echo:browse --count 3\r");
    wait(
        &mut terminal,
        |text| text.contains("item 1"),
        "the package's view opens",
    );
    terminal.send("\x1b");
    wait(
        &mut terminal,
        |text| text.contains("selected: item 1"),
        "the host closes the view and the handler ends",
    );
    terminal.send("echo:browse --count 2 --flood 3\r");
    wait(
        &mut terminal,
        |text| text.contains("item 2"),
        "the package serves the next command",
    );
    terminal.send("\x1b");
    terminal.send("exit\r");
}

#[test]
fn should_close_a_crashed_plugin_view_and_keep_the_deck() {
    // §31.5: the package's process dies with its view open; the view closes, the Deck keeps the
    // terminal and its chrome, and the next command runs.
    let home = ono_testkit::scratch();
    let mut terminal = plugin_deck(&home);
    terminal.send("echo:browse --count 4\r");
    wait(
        &mut terminal,
        |text| text.contains("item 4"),
        "the package's view is open",
    );
    let pid = terminal.pid();
    let runtimes = children_running(pid, "dev.example.echo");
    assert!(
        !runtimes.is_empty(),
        "the package runs as a process of its own"
    );
    for runtime in runtimes {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(runtime),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    wait(
        &mut terminal,
        |text| !text.contains("its own keys") && text.contains("F1"),
        "the crashed package's view is closed and the Deck is whole",
    );
    terminal.send("\x07let after = [{survived: 1}]; $after\r");
    wait(
        &mut terminal,
        |text| text.contains("1 result"),
        "the Deck runs the next command",
    );
    terminal.send("exit\r");
}
