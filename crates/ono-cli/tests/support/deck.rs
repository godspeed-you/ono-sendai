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
