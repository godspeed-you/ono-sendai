//! Currentness, continuity and gaps of live views (v0.9 §4.10, §9, §14, §15, §20, §36.7, §36.15,
//! §44.4, §44.5; ADR-1476).
//!
//! What a live view may claim depends on facts the execution has: how it ended, whether the link
//! it ran over stayed up, whether the source reported a coverage gap. These tests take the facts
//! from real executions — a watch over a link to a local agent whose agent is then killed, a
//! stream that ends, a canonical v0.5 gap record — and check that nothing shown outruns them.
#![cfg(all(feature = "deck", feature = "remote"))]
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

use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The processes whose parent is `parent` and whose command line names `--agent`.
fn agents_of(parent: u32) -> Vec<i32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().filter_map(Result::ok) {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        let parent_of = stat
            .rsplit(')')
            .next()
            .and_then(|rest| rest.split_whitespace().nth(1))
            .and_then(|field| field.parse::<u32>().ok());
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if parent_of == Some(parent) && String::from_utf8_lossy(&command).contains("--agent") {
            found.push(pid);
        }
    }
    found
}

#[test]
fn should_end_a_remote_watch_with_a_failure_when_its_link_is_lost() {
    // §14.9, §20.2, §44.4, §42.16: a watch over a link whose agent dies did not end — its source
    // became unreachable, and what happened after is unknown. The execution says so as a failure;
    // it never ends as if the source had finished.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut command = ono_testkit::ono_command();
    for (name, value) in support::scratch_homes(&home) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut shell = command
        .args([
            "-c",
            &format!(
                "link host testbox --transport local; enter link testbox; watch file {} | to jsonl",
                watched.display()
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = shell.id();
    let mut lines = BufReader::new(shell.stdout.take().unwrap()).lines();
    // The link announces itself first; the watch's snapshot follows.
    let snapshot = lines
        .by_ref()
        .map_while(Result::ok)
        .find(|line| line.contains("snapshot"));
    assert!(snapshot.is_some(), "the watch delivers its snapshot");

    let deadline = Instant::now() + Duration::from_secs(20);
    let agents = loop {
        let found = agents_of(pid);
        if !found.is_empty() || Instant::now() > deadline {
            break found;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(!agents.is_empty(), "the link runs a local agent");
    for agent in agents {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(agent),
            nix::sys::signal::Signal::SIGKILL,
        );
    }

    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = shell.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the watch ends once its link is gone"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    shell
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(
        !status.success(),
        "a watch whose link was lost does not end as a success; stderr: {stderr}"
    );
    assert!(
        stderr.contains("link"),
        "the failure names the link that was lost: {stderr}"
    );
}

/// Kills the local agents `parent` runs; answers how many.
fn kill_agents(parent: u32) -> usize {
    let deadline = Instant::now() + Duration::from_secs(20);
    let agents = loop {
        let found = agents_of(parent);
        if !found.is_empty() || Instant::now() > deadline {
            break found;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    for agent in &agents {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(*agent),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    agents.len()
}

#[test]
fn should_tell_an_uninterrupted_link_from_a_lost_one() {
    // §14.9, §20.2, §36.15, §44.4: a live view over a link says the link is up while it is — the
    // only continuity Ono can prove, since it has no reconnect (ADR-1476) — and once the link is
    // lost it says so, and that what followed is unknown; it never says the source ended.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    let pid = terminal.pid();
    terminal.send("link host testbox --transport local\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("testbox"),
        "the link is made",
    );
    terminal.send("enter link testbox\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("testbox://"),
        "the session stands on the link",
    );
    terminal.send(&format!("watch file {} &\r", watched.display()));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Source testbox (link up)") && text.contains("LIVE"),
        "the live view names its link and says it is up",
    );
    assert_eq!(kill_agents(pid), 1, "the link's agent is killed");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("LINK LOST") && text.contains("unknown"),
        "the view says the link was lost and what followed is unknown",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("ENDED"),
        "a lost link is not an ending:\n{text}"
    );
    assert!(
        !text.contains("LIVE ·") && !text.contains("· LIVE"),
        "nor live:\n{text}"
    );
    assert!(
        text.contains("Source testbox (link lost)"),
        "the source line says the link was lost:\n{text}"
    );
    terminal.send("exit\r");
}

#[test]
fn should_say_a_foreground_watch_lost_its_link() {
    // §14.9, §20.2, §28.5: the same for a foreground watch over a link — the link's loss is read
    // from the failure's code, and the view says LINK LOST over the link it ran on.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    let pid = terminal.pid();
    terminal.send(&format!(
        "link host testbox --transport local; enter link testbox; watch file {}\r",
        watched.display()
    ));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Source testbox (link up)") && text.contains("LIVE"),
        "the foreground watch runs over the link",
    );
    assert_eq!(kill_agents(pid), 1, "the link's agent is killed");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("LINK LOST") && text.contains("Source testbox (link lost)"),
        "the view says the link was lost, over the link it ran on",
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("ENDED") && !text.contains("FAILED"),
        "a lost link is neither an ending nor another failure:\n{text}"
    );
    terminal.send("exit\r");
}

/// The instant `PAUSED @…` names on the screen.
fn paused_at(text: &str) -> Option<String> {
    let at = text.find("PAUSED @")? + "PAUSED @".len();
    Some(
        text[at..]
            .chars()
            .take_while(|c| !c.is_whitespace())
            .collect(),
    )
}

#[test]
fn should_keep_the_live_map_temporal_controls_in_the_deck() {
    // §9.2, §19.5, §35.9, §44.5: `map --live` in the Deck keeps v0.5's controls — Space freezes
    // the view's temporal cursor and the HUD names its instant, which time passing does not move;
    // `N` returns to now. That the providers and the recorder go on while it is paused, that a
    // cursor in a gap has the gap to show and that now summarises through `changes` are v0.5's
    // own proofs (`crates/ono-cli/tests/spatial_temporal_view.rs`); here the same view is hosted.
    let home = ono_testkit::scratch();
    let mut terminal = deck_support::deck_with_history(home.path(), 40, 140);
    terminal.send("map --live\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("map SYSTEM"),
        "the live map opens in the primary view",
    );
    terminal.send(" ");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("PAUSED @"),
        "Space pauses the view's temporal cursor",
    );
    let frozen = paused_at(&terminal.screen().text()).expect("the paused instant");
    terminal.settle(Duration::from_millis(2_500));
    assert_eq!(
        paused_at(&terminal.screen().text()).as_deref(),
        Some(frozen.as_str()),
        "the paused cursor stays where it was while time passes"
    );
    terminal.send("N");
    deck_support::wait(
        &mut terminal,
        |text| !text.contains("PAUSED @"),
        "N returns the cursor to now",
    );
    terminal.send("\x1b");
    terminal.send("\x07exit\r");
}

#[test]
fn should_stop_claiming_live_when_the_execution_ends() {
    // §14.6–§14.8: a live job that is cancelled says CANCELLED — not FAILED — and no longer LIVE.
    // (Ending normally: the binding's unit test of currentness; failing: the lost link above. A
    // line that ends in `take` is not live at all — its result is finite, §6.1.)
    let home = ono_testkit::scratch();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    terminal.send("watch process --every 200ms &\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("· LIVE ·") && text.contains("job #"),
        "a second live job is shown",
    );
    let text = terminal.screen().text();
    let at = text.find("job #").unwrap() + 5;
    let number: String = text[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    terminal.send(&format!("kill %{number}\r"));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("CANCELLED") && !text.contains("FAILED") && !text.contains("· LIVE ·"),
        "a cancelled job says CANCELLED, not FAILED",
    );
    terminal.send("exit\r");
}

#[test]
fn should_keep_the_source_of_a_view_when_the_context_changes() {
    // §20.3, §20.4, §28.5: a live view started on this machine stays this machine's when the
    // shell moves onto a link — reopened from the jobs view, it still names its own source.
    let home = ono_testkit::scratch();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    terminal.send("watch process --every 300ms &\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Source local") && text.contains("job #"),
        "the local watch names its source",
    );
    terminal.send("link host testbox --transport local\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("linked testbox"),
        "the link is made",
    );
    terminal.send("enter link testbox\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("testbox://"),
        "the shell stands on the link",
    );
    for _ in 0..6 {
        if terminal.screen().text().contains("Jobs") {
            break;
        }
        terminal.send("\x1bOQ");
        terminal.settle(Duration::from_millis(150));
    }
    terminal.send("\x1bo\x1bo\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("Source local"),
        "reopened on the link, the view still names this machine as its source",
    );
    assert!(
        !terminal.screen().text().contains("Source testbox"),
        "it never adopts the shell's new link"
    );
    terminal.send("\x07exit\r");
}

/// The `HH:MM:SS` after `word` on the screen, as seconds of the day.
fn clock_after(text: &str, word: &str) -> Option<u32> {
    let at = text.find(word)? + word.len();
    let digits: String = text[at..].trim_start().chars().take(8).collect();
    let mut parts = digits.split(':').map(|part| part.parse::<u32>().ok());
    Some(parts.next()?? * 3600 + parts.next()?? * 60 + parts.next()??)
}

/// The local time of day, in seconds, as the Deck's clock shows it.
fn local_now() -> u32 {
    let now = jiff::Zoned::now();
    u32::from(now.hour().unsigned_abs()) * 3600
        + u32::from(now.minute().unsigned_abs()) * 60
        + u32::from(now.second().unsigned_abs())
}

#[test]
fn should_state_when_the_link_was_lost_not_when_the_view_saw_it() {
    // §14.9, §44.4, ADR-1476 decisions 3 and 4: a live view over a link, replaced by another
    // result, loses its link while it is not shown. Shown again seconds later, it says when the
    // link was lost — not when it was looked at, which would claim continuity nobody saw.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    let pid = terminal.pid();
    terminal.send("link host testbox --transport local\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("testbox"),
        "the link is made",
    );
    terminal.send("enter link testbox\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("testbox://"),
        "the session stands on the link",
    );
    terminal.send(&format!("watch file {} &\r", watched.display()));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("(link up)") && text.contains("LIVE"),
        "the remote watch is shown",
    );
    terminal.send("let shown = [{instead: 1}]; $shown\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("1 result") && !text.contains("Live view"),
        "another result replaces the live view",
    );
    let lost = local_now();
    assert_eq!(kill_agents(pid), 1, "the link's agent is killed");
    std::thread::sleep(Duration::from_secs(5));
    for _ in 0..6 {
        if terminal.screen().text().contains("Jobs") {
            break;
        }
        terminal.send("\x1bOQ");
        terminal.settle(Duration::from_millis(150));
    }
    for _ in 0..4 {
        if terminal.screen().text().contains("Jobs [focus]") {
            break;
        }
        terminal.send("\x1bo");
        terminal.settle(Duration::from_millis(150));
    }
    terminal.send("\r");
    deck_support::wait(
        &mut terminal,
        |text| text.contains("LINK LOST"),
        "the job shown again says its link was lost",
    );
    let text = terminal.screen().text();
    let said = clock_after(&text, "LINK LOST").expect("a time after LINK LOST");
    assert!(
        said.abs_diff(lost) <= 2,
        "the view states when the link was lost ({lost} s of the day), not when it was shown \
         again five seconds later; it said {said}:\n{text}"
    );
    terminal.send("\x07exit\r");
}

#[test]
fn should_name_the_link_a_foreground_watch_runs_over() {
    // §20.3, §28.5: a foreground live view names the source it runs on — the link the line
    // entered before the watch started, not the machine the line was typed on.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    terminal.send(&format!(
        "link host testbox --transport local; enter link testbox; watch file {}\r",
        watched.display()
    ));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Live view") && text.contains("LIVE") && text.contains("Source "),
        "the foreground watch is shown",
    );
    let text = terminal.screen().text();
    assert!(
        text.contains("Source testbox (link up)") && !text.contains("Source local"),
        "the view names the link it runs over:\n{text}"
    );
    terminal.send("\x03");
    terminal.send("exit\r");
}

#[test]
fn should_poll_a_remote_target_its_agent_cannot_subscribe_to() {
    // §18.2, ADR-0034, ADR-1476: over a link, `watch process` — a target the agent answers but
    // cannot subscribe to — goes on by polling: a process started after the snapshot arrives as
    // `added`, said to be polled, and the watch ends as `take` asks, without an error.
    let home = ono_testkit::scratch();
    // A process the test starts, by a name nothing else has: a script's name is its process name
    // (within the fifteen characters the kernel keeps).
    let marker = format!("onopoll{}", std::process::id() % 100_000);
    let script = home.path().join(&marker);
    std::fs::write(&script, "#!/bin/sh\nwhile :; do sleep 1; done\n").unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut command = ono_testkit::ono_command();
    for (name, value) in support::scratch_homes(&home) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let shell = command
        .args([
            "-c",
            &format!(
                "link host testbox --transport local; enter link testbox; \
                 watch process --every 300ms | where kind == \"added\" | \
                 where process.name == \"{marker}\" | take 1 | to jsonl"
            ),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let sleeper = std::process::Command::new(&script).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut shell = shell;
    let status = loop {
        if let Some(status) = shell.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the remote watch delivered the new process"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut sleeper = sleeper;
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let mut stdout = String::new();
    let mut stderr = String::new();
    shell
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    shell
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(
        status.success(),
        "the watch ends without an error: {stderr}"
    );
    assert!(
        stdout.contains("\"kind\":\"added\"") && stdout.contains("\"source\":\"poll\""),
        "the process started later arrives, polled: {stdout}"
    );
}

#[test]
fn should_say_the_link_was_lost_while_the_line_runs_on() {
    // §14.6, §14.9, ADR-1476: the line goes on after the watch — eight more seconds of native
    // work, which keeps the terminal in the Deck — and the view says LINK LOST as soon as the
    // watch's stream ended over the lost link, not when the line ends, and never ENDED.
    let home = ono_testkit::scratch();
    let watched = home.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let mut terminal = deck_support::deck_with_history(home.path(), 30, 140);
    let pid = terminal.pid();
    terminal.send(&format!(
        "link host testbox --transport local; enter link testbox; watch file {}; leave; \
         watch process --every 1s | take 8 | count\r",
        watched.display()
    ));
    deck_support::wait(
        &mut terminal,
        |text| text.contains("Source testbox (link up)") && text.contains("LIVE"),
        "the foreground watch runs over the link",
    );
    assert_eq!(kill_agents(pid), 1, "the link's agent is killed");
    let lost = Instant::now();
    deck_support::wait(
        &mut terminal,
        |text| text.contains("LINK LOST") && text.contains("(link lost)"),
        "the view says the link was lost while the line runs on",
    );
    assert!(
        lost.elapsed() < Duration::from_secs(8),
        "it said so before the rest of the line ended"
    );
    let text = terminal.screen().text();
    assert!(
        !text.contains("ENDED"),
        "a lost link is not an ending:\n{text}"
    );
    terminal.send("\x03");
    terminal.send("exit\r");
}
