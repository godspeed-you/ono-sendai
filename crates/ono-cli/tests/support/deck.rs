//! What the Deck's PTY suites share: waiting for the screen, and the traces that tell whether a
//! command ran again — the marks a fixture leaves and the lines history keeps.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    dead_code,
    reason = "a test helper states its preconditions directly, and not every suite uses every \
              helper (AGENTS.md section 16)"
)]

use std::path::Path;
use std::time::Duration;

use super::terminal::Terminal;

/// How many times the `mark` fixture ran: it appends a line to `$HOME/marks` each time.
pub fn marks(home: &Path) -> usize {
    std::fs::read_to_string(home.join("marks")).map_or(0, |text| text.lines().count())
}

/// How many entries the session's history file holds.
pub fn history_entries(home: &Path) -> usize {
    std::fs::read_to_string(home.join("state/ono/history.jsonl"))
        .map_or(0, |text| text.lines().count())
}

/// The number of history entries once at least `count` are recorded: a result is drawn while its
/// command still runs, and history records the command when it ends, so a count taken the moment
/// the result shows can miss the entry being written.
pub fn recorded(home: &Path, count: usize) -> usize {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while history_entries(home) < count && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let entries = history_entries(home);
    assert!(
        entries >= count,
        "history recorded {entries} of the {count} commands run"
    );
    entries
}

/// Waits until `ready` holds for the screen's text, or fails naming `what` and the screen.
pub fn wait(terminal: &mut Terminal, ready: impl Fn(&str) -> bool, what: &str) {
    assert!(
        terminal.wait_for(Duration::from_secs(20), |screen| ready(&screen.text())),
        "{what}; the screen:\n{}",
        terminal.screen().text()
    );
}

/// Writes `body` as an executable shell script `name` in `home` — a fixture program.
pub fn script(home: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = home.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A Deck at a `rows` × `columns` pseudo-terminal, opened and waiting. History and retention need a
/// configuration layer, so the Deck reads an empty file rather than `--no-config`.
pub fn deck_with_history(home: &Path, rows: u16, columns: u16) -> Terminal {
    std::fs::create_dir_all(home.join("xdg/ono")).unwrap();
    std::fs::write(home.join("xdg/ono/config.ono"), "").unwrap();
    let mut terminal = Terminal::start(home, rows, columns, &["deck"], &[]);
    wait(
        &mut terminal,
        |text| text.contains("No result yet"),
        "the Deck opens",
    );
    terminal
}

/// The threads of the shell `pid` that run a background job's line: a job runs on a thread named
/// `ono-job-N` (ADR-0952), so a re-executed watch is one more, a leaked one one too many.
pub fn job_threads(pid: u32) -> usize {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .map(|tasks| {
            tasks
                .filter_map(Result::ok)
                .filter(|task| {
                    std::fs::read_to_string(task.path().join("comm"))
                        .is_ok_and(|name| name.starts_with("ono-job-"))
                })
                .count()
        })
        .unwrap_or(0)
}
