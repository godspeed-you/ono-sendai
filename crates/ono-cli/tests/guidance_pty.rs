//! The Guidance Surface at a real terminal, read off a screen model (v0.7 §3.7, §10.5, §12,
//! §13, §21.2, §41.2, §45.3; ADR-1202).
//!
//! What is asserted is what a person sees: the region below the line, the highlighted row, the
//! line after a key, and what stays in scrollback once the command is committed.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

#[path = "support/terminal.rs"]
mod terminal;

use std::time::Duration;
#[cfg(feature = "remote")]
use std::time::Instant;

use ono_testkit::scratch_outside_any_checkout;
use terminal::Terminal;

const PATIENCE: Duration = Duration::from_secs(20);
const TAB: &str = "\t";
const ESCAPE: &str = "\u{1b}";
const CTRL_C: &str = "\u{3}";
const PAGE_DOWN: &str = "\u{1b}[6~";

fn shell(rows: u16, environment: &[(&str, &str)]) -> (ono_testkit::Scratch, Terminal) {
    let home = scratch_outside_any_checkout();
    let mut environment = environment.to_vec();
    environment.push(("NO_COLOR", "1"));
    let mut terminal = Terminal::start(home.path(), rows, 100, &[], &environment);
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with('>')),
        "the shell reaches a prompt; saw:\n{}",
        terminal.screen().text()
    );
    terminal.settle(Duration::from_millis(300));
    (home, terminal)
}

/// The rows below the one the cursor is on — where the guidance region is drawn.
fn below_cursor(terminal: &Terminal) -> Vec<String> {
    let lines = terminal.screen().lines();
    lines
        .get(terminal.screen().cursor_row() + 1..)
        .unwrap_or_default()
        .to_vec()
}

/// Types `text` and waits until the screen has settled.
fn type_and_settle(terminal: &mut Terminal, text: &str) {
    terminal.send(text);
    terminal.settle(Duration::from_millis(250));
}

#[test]
fn should_show_navigate_accept_and_clear_guidance() {
    // §3.7, §41.2: the region appears on request, shows the candidates with their kind and type
    // and what the command expects, moves its highlight with Tab, inserts on an explicit Enter,
    // and is gone from the screen — and from scrollback — once the command is committed.
    let (home, mut terminal) = shell(30, &[]);
    home.write("alpha-one.txt", "1");
    home.write("alpha-two.txt", "2");
    type_and_settle(&mut terminal, "get process | where cp");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let region = below_cursor(&terminal);
    assert!(
        region
            .iter()
            .any(|row| row.contains("cpu") && row.contains("field")),
        "a candidate row names the field and its kind; region {region:#?}"
    );
    assert!(
        region
            .iter()
            .any(|row| row.starts_with("piped") && row.contains("ono.process/1")),
        "the facts say what the stage reads; region {region:#?}"
    );
    type_and_settle(&mut terminal, TAB);
    let highlighted = below_cursor(&terminal);
    assert!(
        highlighted.iter().any(|row| row.starts_with("> cpu")),
        "Tab highlights a candidate, in text; region {highlighted:#?}"
    );
    type_and_settle(&mut terminal, "\r");
    assert!(
        terminal.screen().cursor_line().ends_with("where cpu"),
        "Enter inserted the highlighted candidate and ran nothing; row {:?}",
        terminal.screen().cursor_line()
    );
    assert!(
        below_cursor(&terminal).is_empty(),
        "accepting hides the region; below {:#?}",
        below_cursor(&terminal)
    );

    // A listing on the screen when Enter commits the line: the region must not survive, in the
    // screen or in scrollback (§10.5).
    terminal.send("\u{15}");
    type_and_settle(&mut terminal, "echo alpha");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    assert!(
        below_cursor(&terminal)
            .iter()
            .any(|row| row.contains("alpha-one.txt")),
        "the region is showing; below {:#?}",
        below_cursor(&terminal)
    );
    let mark = terminal.mark();
    terminal.send("\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
    let history = terminal.screen().history();
    let at = history
        .iter()
        .rposition(|row| row.ends_with("> echo alpha-"))
        .expect("the committed line is in scrollback");
    assert_eq!(
        history.get(at + 1).map(String::as_str),
        Some("alpha-"),
        "§10.5: the output follows the committed line, and no guidance row is left between \
         them; scrollback {history:#?}"
    );
    assert!(
        !history
            .iter()
            .any(|row| row.contains("alpha-one.txt") || row.starts_with("usage")),
        "no guidance row anywhere in scrollback: {history:#?}"
    );
    terminal.leave();
}

#[test]
fn should_leave_the_buffer_unchanged_on_escape() {
    // §21.2: Escape dismisses with the line exactly as it was, highlighted candidate or not;
    // Ctrl-C keeps its cancel-input meaning; neither runs anything.
    let (_home, mut terminal) = shell(30, &[]);
    type_and_settle(&mut terminal, "get process | where c");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    assert!(
        below_cursor(&terminal)
            .iter()
            .any(|row| row.starts_with("> "))
    );
    type_and_settle(&mut terminal, ESCAPE);
    assert!(
        terminal
            .screen()
            .cursor_line()
            .ends_with("> get process | where c"),
        "Escape leaves the line as it was; row {:?}",
        terminal.screen().cursor_line()
    );
    assert!(below_cursor(&terminal).is_empty(), "and the region is gone");

    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let before = terminal.mark();
    type_and_settle(&mut terminal, CTRL_C);
    assert!(
        terminal.screen().cursor_line().trim_end().ends_with('>'),
        "Ctrl-C cancels the input; row {:?}",
        terminal.screen().cursor_line()
    );
    assert!(below_cursor(&terminal).is_empty(), "and the region is gone");
    assert!(
        !terminal.since(before).contains("\u{1b}[6n"),
        "nothing was run: no new prompt was started"
    );
    terminal.leave();
}

#[test]
fn should_page_a_large_candidate_set() {
    // §12.6: a set taller than the region is paged inside it, and the region keeps to a part of
    // the screen at every height (§47 "Height").
    for rows in [10u16, 24, 50, 80] {
        let (_home, mut terminal) = shell(rows, &[]);
        type_and_settle(&mut terminal, "get process | sort ");
        type_and_settle(&mut terminal, TAB);
        type_and_settle(&mut terminal, TAB);
        let region = below_cursor(&terminal);
        assert!(
            !region.is_empty() && region.len() <= usize::from(rows) / 2,
            "at {rows} rows the region keeps to half the screen (ADR-1206); region {region:#?}"
        );
        let footer = region.last().cloned().unwrap_or_default();
        assert!(
            footer.contains(" of "),
            "the region says it shows a page of a larger set; region {region:#?}"
        );
        type_and_settle(&mut terminal, PAGE_DOWN);
        let turned = below_cursor(&terminal);
        assert_ne!(turned, region, "Page Down turns the page");
        assert!(turned.iter().any(|row| row.starts_with("> ")));
        terminal.leave();
    }
}

#[test]
fn should_draw_no_region_when_guidance_is_off() {
    // `completion.guidance = off` removes the region: the second Tab draws v0.6's listing, with
    // no facts, no kinds and no highlight — and Enter still commits it cleanly (§10.5).
    let (_home, mut terminal) = shell(30, &[("ONO_COMPLETION_GUIDANCE", "false")]);
    type_and_settle(&mut terminal, "get process | where c");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let listing = below_cursor(&terminal);
    assert!(
        listing.iter().any(|row| row.contains("cpu")),
        "the candidates are listed; {listing:#?}"
    );
    assert!(
        !listing
            .iter()
            .any(|row| row.starts_with("types") || row.contains(" field ")),
        "without guidance there are no facts and no kinds; {listing:#?}"
    );
    let mark = terminal.mark();
    terminal.send("\u{15}echo committed\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
    let history = terminal.screen().history();
    let at = history
        .iter()
        .rposition(|row| row.contains("> echo committed"))
        .expect("the committed line is in scrollback");
    assert_eq!(
        history.get(at + 1).map(String::as_str),
        Some("committed"),
        "the listing is cleared on commit, not overwritten by the output: {history:#?}"
    );
    terminal.leave();
}

/// The default of `limits.completion_hard_ms`: the most a completion may cost the line (§30.3).
#[cfg(feature = "remote")]
const HARD_BUDGET: Duration = Duration::from_millis(150);

#[cfg(feature = "remote")]
#[test]
fn should_keep_typing_responsive_beside_a_slow_provider() {
    // §12.5, §30.3, §45.3: a provider that does not answer cannot freeze the line. The fixture is
    // the outside world being slow: `~/.ssh/config` is a pipe nobody writes yet, so the host
    // provider's read blocks for as long as the test likes.
    let home = scratch_outside_any_checkout();
    std::fs::create_dir_all(home.path().join(".ssh")).expect("a .ssh directory");
    let fifo = home.path().join(".ssh/config");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "a pipe stands in for the slow source");
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with('>')));
    terminal.settle(Duration::from_millis(300));

    // The slowest echo of three keystrokes typed after `prefix`, in this session as it is now.
    let echoes = |terminal: &mut Terminal, prefix: &str| {
        type_and_settle(terminal, prefix);
        let mut slowest = Duration::ZERO;
        let mut expected = format!("> {prefix}");
        for character in ["x", "y", "z"] {
            let sent = Instant::now();
            terminal.send(character);
            expected.push_str(character);
            assert!(
                terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with(&expected)),
                "the line shows what was typed; row {:?}",
                terminal.screen().cursor_line()
            );
            slowest = slowest.max(sent.elapsed());
        }
        terminal.send("\u{15}");
        terminal.settle(Duration::from_millis(200));
        slowest
    };
    // What a keystroke costs here with nothing pending: the measure the slow case is held to,
    // taken on the same machine under the same load a moment before.
    let unhurried = echoes(&mut terminal, "echo ");

    type_and_settle(&mut terminal, "get host ");
    for _ in 0..4 {
        terminal.send(TAB);
    }
    // Every keystroke typed into the host's argument while the provider still has not answered
    // is echoed within the hard completion budget of one typed with nothing pending
    // (`limits.completion_hard_ms`, 150 ms by default): a provider that never answers costs
    // typing at most what the budget allows. (What the Tabs themselves inserted — a directory of
    // the home, say — is cleared first.)
    terminal.send("\u{15}");
    let beside = echoes(&mut terminal, "get host ");
    assert!(
        beside <= unhurried + HARD_BUDGET,
        "a keystroke echoed in {beside:?} beside a provider that never answered, against \
         {unhurried:?} with nothing pending and a hard budget of {HARD_BUDGET:?}"
    );

    // The provider answers at last. A completion for newer text offers only what matches it —
    // nothing the stale read found for the empty word is shown for `b`.
    let writer = std::thread::spawn(move || {
        std::fs::write(
            &fifo,
            "Host alpha\n    HostName 192.0.2.1\nHost beta\n    HostName 192.0.2.2\n",
        )
    });
    terminal.send("\u{15}");
    type_and_settle(&mut terminal, "get host b");
    let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(5));
    while Instant::now() < deadline && !terminal.screen().cursor_line().ends_with("get host beta") {
        terminal.send(TAB);
        terminal.settle(Duration::from_millis(300));
    }
    let _ = writer.join();
    assert!(
        terminal.screen().cursor_line().ends_with("get host beta"),
        "the answer that arrived completes the newer text; row {:?}",
        terminal.screen().cursor_line()
    );
    assert!(
        !terminal.screen().text().contains("alpha"),
        "no candidate for the older text is shown for the newer one: {}",
        terminal.screen().text()
    );
    terminal.leave();
}

/// How many threads `pid` has.
#[cfg(feature = "remote")]
fn threads(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .map(|tasks| tasks.count())
        .unwrap_or(0)
}

#[cfg(feature = "remote")]
#[test]
fn should_start_one_read_however_often_tab_is_pressed_at_a_slow_source() {
    // §12.5, §40.5, ADR-1203: a source that does not answer gets one read at a time. Every Tab
    // pressed while it is still reading answers "pending" at once instead of starting another
    // read that would block beside it — so twenty Tabs at a hung source leave one reader, not
    // twenty.
    let home = scratch_outside_any_checkout();
    std::fs::create_dir_all(home.path().join(".ssh")).expect("a .ssh directory");
    let fifo = home.path().join(".ssh/config");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "a pipe stands in for the slow source");
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with('>')));
    terminal.settle(Duration::from_millis(500));
    let pid = terminal.pid();

    type_and_settle(&mut terminal, "get host zz");
    type_and_settle(&mut terminal, TAB);
    let before = threads(pid);
    // Each round asks the completer again: Tab, then an edit that leaves no guidance behind.
    for _ in 0..20 {
        terminal.send(TAB);
        terminal.settle(Duration::from_millis(80));
        terminal.send("\u{7f}z");
        terminal.settle(Duration::from_millis(20));
    }
    terminal.settle(Duration::from_millis(500));
    let after = threads(pid);
    // Open the pipe for writing once, so the blocked reader can finish and the shell can leave.
    let _ = std::fs::write(&fifo, "");
    assert!(
        after <= before + 1,
        "twenty more Tabs at a source that never answered started {} more threads ({before} → \
         {after})",
        after.saturating_sub(before)
    );
    terminal.leave();
}

#[cfg(feature = "remote")]
#[test]
fn should_offer_no_local_value_inside_a_link_frame_and_say_why() {
    // v0.7 §12.2 (MUST): candidates derive from the context execution uses. Inside a link frame
    // the next command runs on the far side, and this machine's providers are not that context;
    // completion offers none of their values there and the region says it does not (ADR-1230).
    let (_home, mut terminal) = shell(30, &[]);
    for line in ["link host testbox --transport local", "enter link testbox"] {
        let mark = terminal.mark();
        terminal.send(line);
        terminal.send("\r");
        assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
        terminal.settle(Duration::from_millis(200));
    }
    assert!(terminal.screen().cursor_line().starts_with("testbox://"));
    type_and_settle(&mut terminal, "get user ro");
    type_and_settle(&mut terminal, TAB);
    assert!(
        terminal.screen().cursor_line().ends_with("get user ro"),
        "no value of this machine's providers was inserted under a remote frame; row {:?}",
        terminal.screen().cursor_line()
    );
    type_and_settle(&mut terminal, TAB);
    let region = below_cursor(&terminal);
    assert!(
        !region.iter().any(|row| row.contains("root")),
        "no local value is offered; region {region:#?}"
    );
    assert!(
        region
            .iter()
            .any(|row| row.starts_with("values") && row.contains("testbox")),
        "the region says why no values are offered; region {region:#?}"
    );
    terminal.send("\u{15}");
    let mark = terminal.mark();
    terminal.send("leave\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.starts_with("local://")));
    terminal.settle(Duration::from_millis(200));
    type_and_settle(&mut terminal, "get user ro");
    type_and_settle(&mut terminal, TAB);
    assert!(
        terminal.screen().cursor_line().ends_with("get user root"),
        "back on this machine its values complete again; row {:?}",
        terminal.screen().cursor_line()
    );
    terminal.leave();
}

#[test]
fn should_state_the_facts_of_what_an_alias_or_a_function_resolves_to() {
    // ADR-0011's order: a function, then an alias, before a native command. Guidance names what
    // the head resolves to and states the facts of that, never those of the native command the
    // name shadows (ADR-1231).
    let (_home, mut terminal) = shell(40, &[]);
    let define = |terminal: &mut Terminal, line: &str| {
        let mark = terminal.mark();
        terminal.send(line);
        terminal.send("\r");
        assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
        terminal.settle(Duration::from_millis(200));
    };
    define(&mut terminal, "alias get = stop");
    type_and_settle(&mut terminal, "get process --");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let aliased = below_cursor(&terminal);
    assert!(
        aliased
            .iter()
            .any(|row| row.starts_with("alias") && row.contains("stop")),
        "the region says `get` is an alias of `stop`; region {aliased:#?}"
    );
    assert!(
        aliased
            .iter()
            .any(|row| row.starts_with("mutation") && row.contains("yes")),
        "and states the facts of `stop process`, not of the native `get`; region {aliased:#?}"
    );
    terminal.send("\u{15}");
    define(&mut terminal, "fn stop() { echo shadowed }");
    type_and_settle(&mut terminal, "stop process --");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let defined = below_cursor(&terminal);
    assert!(
        defined.iter().any(|row| row.starts_with("function")),
        "the region says `stop` is the session's function; region {defined:#?}"
    );
    assert!(
        !defined.iter().any(|row| row.starts_with("mutation")),
        "nothing of the native `stop process` it shadows is stated; region {defined:#?}"
    );
    terminal.leave();
}

#[test]
fn should_leave_no_guidance_row_in_scrollback_when_the_terminal_shrinks_under_it() {
    // v0.7 §10.5, §45.4, ADR-1233: the region is bounded by the terminal it is drawn on, and that
    // is the terminal as it is now — a region sized for thirty rows drawn on ten scrolls its own
    // rows, and the line being edited, into the scrollback.
    let (_home, mut terminal) = shell(30, &[]);
    type_and_settle(&mut terminal, "get process | sort ");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    assert!(
        below_cursor(&terminal).len() > 10,
        "a region taller than the screen will be: {:#?}",
        below_cursor(&terminal)
    );
    terminal.resize(10, 100);
    terminal.settle(Duration::from_millis(300));
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, ESCAPE);
    let mark = terminal.mark();
    terminal.send("\u{15}echo resized\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
    terminal.settle(Duration::from_millis(200));
    let history = terminal.screen().history();
    assert!(
        !history
            .iter()
            .any(|row| row.contains(" field ") || row.contains(" of ") || row.contains("| sort")),
        "no guidance row and no copy of the edited line is left in scrollback: {history:#?}"
    );
    terminal.leave();
}

#[cfg(feature = "remote")]
#[test]
fn should_hold_guidance_beside_a_slow_provider_without_a_stale_candidate() {
    // §12.5, §40.5, §45.3, ADR-1203 (T-REV S10): the held path. The region is up while the
    // provider has not answered; a key typed into it echoes promptly — measured there, not after
    // the line was cleared — and once the answer lands, Tab completes the newer text and no
    // candidate for older text is ever shown below the line: never `alpha` for `be`.
    let home = scratch_outside_any_checkout();
    std::fs::create_dir_all(home.path().join(".ssh")).expect("a .ssh directory");
    let fifo = home.path().join(".ssh/config");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "a pipe stands in for the slow source");
    let mut terminal = Terminal::start(home.path(), 30, 100, &[], &[("NO_COLOR", "1")]);
    assert!(terminal.wait_for(PATIENCE, |screen| screen.cursor_line().ends_with('>')));
    terminal.settle(Duration::from_millis(300));

    type_and_settle(&mut terminal, "get host b");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let pending = below_cursor(&terminal);
    assert!(
        pending.iter().any(|row| row == "…"),
        "the region is up and says its set is not whole yet; region {pending:#?}"
    );
    let sent = Instant::now();
    terminal.send("e");
    assert!(
        terminal.wait_for(PATIENCE, |screen| screen
            .cursor_line()
            .ends_with("get host be")),
        "the key typed into the held region is echoed; row {:?}",
        terminal.screen().cursor_line()
    );
    let echoed = sent.elapsed();
    assert!(
        echoed < ono_testkit::under_load(Duration::from_millis(250)),
        "a key typed while the region waits on a provider echoed in {echoed:?}"
    );

    let writer = std::thread::spawn(move || {
        std::fs::write(
            &fifo,
            "Host alpha\n    HostName 192.0.2.1\nHost beta\n    HostName 192.0.2.2\n",
        )
    });
    let deadline = Instant::now() + ono_testkit::under_load(Duration::from_secs(5));
    let mut stale = None;
    while Instant::now() < deadline && !terminal.screen().cursor_line().ends_with("get host beta") {
        terminal.send(TAB);
        terminal.settle(Duration::from_millis(300));
        if below_cursor(&terminal)
            .iter()
            .any(|row| row.contains("alpha"))
        {
            stale = Some(below_cursor(&terminal));
        }
    }
    let _ = writer.join();
    assert_eq!(
        stale, None,
        "no candidate for older text was ever shown for `be`"
    );
    assert!(
        terminal.screen().cursor_line().ends_with("get host beta"),
        "once the provider answered, Tab completed the newer text; row {:?}",
        terminal.screen().cursor_line()
    );
    terminal.leave();
}

#[cfg(feature = "remote")]
#[test]
fn should_offer_no_local_path_inside_a_link_frame() {
    // Dogfood DF-4 (v0.7 §12.2, §11.6): inside a link frame the region said this machine's values
    // are not offered and then listed this machine's working directory as `path` candidates —
    // files of the wrong machine for a command that runs on the far side. A path is a value of
    // the context the command runs in, and none of this machine's is offered there (ADR-1230,
    // ADR-1294).
    let (home, mut terminal) = shell(30, &[]);
    home.write("zq-local-only.txt", "1");
    for line in ["link host testbox --transport local", "enter link testbox"] {
        let mark = terminal.mark();
        terminal.send(line);
        terminal.send("\r");
        assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.ends_with('>')));
        terminal.settle(Duration::from_millis(200));
    }
    assert!(terminal.screen().cursor_line().starts_with("testbox://"));
    type_and_settle(&mut terminal, "get file zq");
    type_and_settle(&mut terminal, TAB);
    assert!(
        terminal.screen().cursor_line().ends_with("get file zq"),
        "no local path was inserted under a remote frame; row {:?}",
        terminal.screen().cursor_line()
    );
    type_and_settle(&mut terminal, "\u{15}get file ");
    type_and_settle(&mut terminal, TAB);
    type_and_settle(&mut terminal, TAB);
    let region = below_cursor(&terminal);
    assert!(
        !region.iter().any(|row| row.contains("zq-local-only")),
        "no local path is offered; region {region:#?}"
    );
    terminal.send("\u{15}");
    let mark = terminal.mark();
    terminal.send("leave\r");
    assert!(terminal.wait_for_prompt_after(mark, PATIENCE, |row| row.starts_with("local://")));
    terminal.settle(Duration::from_millis(200));
    type_and_settle(&mut terminal, "get file zq");
    type_and_settle(&mut terminal, TAB);
    assert!(
        terminal
            .screen()
            .cursor_line()
            .ends_with("get file zq-local-only.txt"),
        "back on this machine its paths complete again; row {:?}",
        terminal.screen().cursor_line()
    );
    terminal.leave();
}
