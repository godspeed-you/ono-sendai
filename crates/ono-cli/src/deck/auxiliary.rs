//! The one auxiliary slot and the existing projections it multiplexes (v0.8 §3.4, §8; ADR-1457).
//!
//! Every view here draws from the snapshot the main thread projected from the session's own
//! owners after the last command, or from help lines it composed from the registries. Switching
//! between them, moving in them and opening one runs nothing and asks no provider (§8.7).

use ono_view_host::Rect;

use super::keys::{self, Action};
use super::message::Snapshot;

/// Which projection the slot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The execution context (§8.2).
    Context,
    /// Command history (§8.3).
    History,
    /// Help for the command being typed, and the Deck's keys (§8.4).
    Help,
    /// Jobs (§8.5).
    Jobs,
    /// Where the primary result comes from (§8.6).
    Provenance,
    /// Nothing: the primary view has the width.
    Hidden,
}

impl Kind {
    /// The order F2 walks.
    pub const CYCLE: [Kind; 6] = [
        Kind::Context,
        Kind::History,
        Kind::Help,
        Kind::Jobs,
        Kind::Provenance,
        Kind::Hidden,
    ];

    /// The name the status line and `deck.auxiliary` use.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Context => "context",
            Kind::History => "history",
            Kind::Help => "help",
            Kind::Jobs => "jobs",
            Kind::Provenance => "provenance",
            Kind::Hidden => "none",
        }
    }

    /// The kind `deck.auxiliary` names; an unknown word is the default, context.
    #[must_use]
    pub fn from_setting(word: Option<&str>) -> Self {
        Self::CYCLE
            .into_iter()
            .find(|kind| Some(kind.name()) == word)
            .unwrap_or(Kind::Context)
    }

    /// The title the slot shows.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Kind::Context => "Current location",
            Kind::History => "Command history",
            Kind::Help => "Help",
            Kind::Jobs => "Jobs",
            Kind::Provenance => "Where this result comes from",
            Kind::Hidden => "",
        }
    }
}

/// The slot: what it shows, the history cursor and the help lines it was given.
#[derive(Debug, Clone)]
pub struct Auxiliary {
    kind: Kind,
    /// The history entry the cursor is on, counted from the newest.
    cursor: usize,
    /// The job the cursor is on in the jobs view.
    job: usize,
    help: Vec<String>,
    provenance: Vec<String>,
}

impl Auxiliary {
    /// A slot showing `kind`.
    #[must_use]
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            cursor: 0,
            job: 0,
            help: Vec::new(),
            provenance: Vec::new(),
        }
    }

    /// What the slot shows.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// Shows `kind`.
    pub fn show(&mut self, kind: Kind) {
        self.kind = kind;
    }

    /// The next projection of [`Kind::CYCLE`].
    pub fn next(&mut self) {
        let at = Kind::CYCLE
            .iter()
            .position(|kind| *kind == self.kind)
            .unwrap_or(0);
        self.kind = Kind::CYCLE[(at + 1) % Kind::CYCLE.len()];
    }

    /// The help lines the main thread composed.
    pub fn set_help(&mut self, lines: Vec<String>) {
        self.help = lines;
    }

    /// The provenance lines of the primary result.
    pub fn set_provenance(&mut self, lines: Vec<String>) {
        self.provenance = lines;
    }

    /// Moves the history cursor towards newer entries, or the jobs cursor up.
    pub fn up(&mut self) -> bool {
        match self.kind {
            Kind::History => self.cursor = self.cursor.saturating_sub(1),
            Kind::Jobs => self.job = self.job.saturating_sub(1),
            _ => return false,
        }
        true
    }

    /// Moves the history cursor towards older entries, or the jobs cursor down.
    pub fn down(&mut self, snapshot: &Snapshot) -> bool {
        match self.kind {
            Kind::History => {
                self.cursor = (self.cursor + 1).min(snapshot.history.len().saturating_sub(1));
            }
            Kind::Jobs => self.job = (self.job + 1).min(snapshot.jobs.len().saturating_sub(1)),
            _ => return false,
        }
        true
    }

    /// The job under the cursor of the jobs view (v0.9 §11.7, §21.4).
    #[must_use]
    pub fn selected_job<'a>(&self, snapshot: &'a Snapshot) -> Option<&'a super::message::JobLine> {
        if self.kind != Kind::Jobs {
            return None;
        }
        snapshot
            .jobs
            .get(self.job.min(snapshot.jobs.len().saturating_sub(1)))
    }

    /// The retained result of the history entry under the cursor, when it can still be opened.
    #[must_use]
    pub fn selected_result(&self, snapshot: &Snapshot) -> Option<u64> {
        if self.kind != Kind::History {
            return None;
        }
        let entry = snapshot.history.iter().rev().nth(self.cursor)?;
        entry.result.map(|(number, _)| number)
    }

    /// The command text of the history entry under the cursor.
    #[must_use]
    pub fn selected_command(&self, snapshot: &Snapshot) -> Option<String> {
        if self.kind != Kind::History {
            return None;
        }
        snapshot
            .history
            .iter()
            .rev()
            .nth(self.cursor)
            .map(|entry| entry.command.clone())
    }

    /// The slot's lines for `area`; every text is sanitised by the screen's fit and here.
    #[must_use]
    pub fn lines(
        &self,
        snapshot: &Snapshot,
        area: Rect,
        focused: bool,
        _unicode: bool,
    ) -> Vec<String> {
        let mut lines = vec![format!(
            "{}{}",
            self.kind.title(),
            if focused { " [focus]" } else { "" }
        )];
        let width = usize::from(area.width);
        match self.kind {
            Kind::Context => {
                let label = snapshot
                    .context
                    .iter()
                    .map(|(label, _)| ono_render::display_width(label))
                    .max()
                    .unwrap_or(0);
                // A long value — a deep directory — keeps its start and its end (§8.2).
                let room = width.saturating_sub(label + 2).max(8);
                for (name, value) in &snapshot.context {
                    lines.push(format!(
                        "{}  {}",
                        ono_render::pad(name, label),
                        ono_render::truncate_middle(&ono_render::sanitise(value), room)
                    ));
                }
            }
            Kind::History => {
                if snapshot.history.is_empty() {
                    lines.push("No commands yet.".to_owned());
                }
                for (index, entry) in snapshot.history.iter().rev().enumerate() {
                    let marker = if index == self.cursor {
                        if focused { ">" } else { "›" }
                    } else {
                        " "
                    };
                    let result = match entry.result {
                        Some((number, true)) => format!(" @{number}"),
                        Some((number, false)) => format!(" @{number} expired"),
                        None => String::new(),
                    };
                    let status = if entry.status == 0 {
                        String::new()
                    } else {
                        format!(" exit {}", entry.status)
                    };
                    lines.push(format!(
                        "{marker} {} {}{result}{status}",
                        entry.time,
                        ono_render::sanitise(&entry.command)
                    ));
                }
                if focused {
                    lines.push(String::new());
                    lines.push("Enter: reopen result · i: copy to command".to_owned());
                }
            }
            Kind::Help => {
                // The keys below always fit: a long help page is cut to the room above them and
                // says where the rest is (the order's §3.2: help, navigation and exit stay
                // discoverable). Lines wider than the slot wrap rather than end mid-word.
                let mut keys = vec![String::new(), "Keys".to_owned()];
                for action in [
                    Action::Help,
                    Action::NextAuxiliary,
                    Action::ShowTerminal,
                    Action::NextFocus,
                    Action::BackToCommand,
                    Action::Redraw,
                    Action::Leave,
                ] {
                    keys.push(format!("{}  {}", keys::keys_of(action), action.describe()));
                }
                keys.push(
                    "Tab  complete · Ctrl-C  stop a command · exit  end the shell".to_owned(),
                );
                let keys = wrap_all(&keys, width);
                let room = usize::from(area.height)
                    .saturating_sub(lines.len() + keys.len())
                    .max(3);
                let help = wrap_all(&self.help, width);
                if help.is_empty() {
                    lines.extend(wrap_all(
                        &["Type a command, then press F1 for its help.".to_owned()],
                        width,
                    ));
                } else if help.len() > room {
                    lines.extend(help.into_iter().take(room - 1));
                    lines.push("… the whole page: `help <command>` at the prompt".to_owned());
                } else {
                    lines.extend(help);
                }
                lines.extend(keys);
            }
            Kind::Jobs => {
                if snapshot.jobs.is_empty() {
                    lines.push("No jobs.".to_owned());
                }
                let at = self.job.min(snapshot.jobs.len().saturating_sub(1));
                for (index, job) in snapshot.jobs.iter().enumerate() {
                    let marker = if index == at && focused { ">" } else { " " };
                    // Live while it runs: a job that ended is shown as what it is now (§14.6).
                    let live = if job
                        .feed
                        .as_ref()
                        .is_some_and(|feed| feed.is_live() && feed.ending().is_none())
                    {
                        " · live"
                    } else {
                        ""
                    };
                    // What the job is doing comes before its command, which the width may cut.
                    lines.push(format!(
                        "{marker} {} {}{live} {}",
                        job.id,
                        job.state,
                        ono_render::sanitise(&job.command)
                    ));
                }
                if focused && !snapshot.jobs.is_empty() {
                    lines.push(String::new());
                    lines.extend(wrap_all(
                        &["Enter: show a live job · kill %N stops one".to_owned()],
                        width,
                    ));
                }
            }
            Kind::Provenance => {
                if self.provenance.is_empty() {
                    lines.push("Nothing shown states where it comes from.".to_owned());
                } else {
                    lines.extend(wrap_all(&self.provenance, width));
                }
            }
            Kind::Hidden => {}
        }
        lines
    }
}

/// `lines`, each wider than `width` cells broken at spaces, the continuation indented two cells
/// further than the line it continues; a word longer than a line is cut.
fn wrap_all(lines: &[String], width: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        if width < 12 || ono_render::display_width(line) <= width {
            out.push(line.clone());
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let continuation = " ".repeat(indent + 2);
        let mut current = line[..indent].to_owned();
        let mut started = false;
        for word in line[indent..].split(' ') {
            let candidate = if started {
                format!("{current} {word}")
            } else {
                format!("{current}{word}")
            };
            if started && ono_render::display_width(&candidate) > width {
                out.push(current);
                current = format!("{continuation}{word}");
            } else {
                current = candidate;
            }
            started = true;
        }
        out.push(ono_render::truncate(&current, width));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_cycle_through_every_projection_and_back() {
        let mut slot = Auxiliary::new(Kind::Context);
        let mut seen = Vec::new();
        for _ in 0..Kind::CYCLE.len() {
            seen.push(slot.kind());
            slot.next();
        }
        assert_eq!(seen, Kind::CYCLE);
        assert_eq!(slot.kind(), Kind::Context);
    }

    #[test]
    fn should_wrap_at_spaces_and_keep_every_word() {
        let lines = wrap_all(
            &["  where  —  Filter a stream by a predicate, keeping what holds".to_owned()],
            24,
        );
        assert!(lines.len() > 1, "a long line wraps: {lines:?}");
        assert!(
            lines
                .iter()
                .all(|line| ono_render::display_width(line) <= 24)
        );
        let joined: Vec<&str> = lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .collect();
        assert_eq!(
            joined.join(" "),
            "where — Filter a stream by a predicate, keeping what holds"
        );
    }

    #[test]
    fn should_show_a_jobs_state_before_its_command_where_the_side_view_is_narrow() {
        // §21, §23: at 140 columns the side view is about 34 wide; what a job is doing — running,
        // live — is what Enter acts on, so it is never what the width cuts off.
        let feed = std::sync::Arc::new(super::super::feed::Feed::for_foreground(None));
        feed.reached_live();
        let snapshot = Snapshot {
            jobs: vec![super::super::message::JobLine {
                id: "#1".to_owned(),
                command: "watch process --every 1s | where process.name == \"postgres\"".to_owned(),
                state: "running".to_owned(),
                number: Some(1),
                feed: Some(feed),
            }],
            ..Snapshot::default()
        };
        let mut slot = Auxiliary::new(Kind::Jobs);
        while slot.kind() != Kind::Jobs {
            slot.next();
        }
        let width = 34;
        let lines = slot.lines(
            &snapshot,
            Rect {
                x: 0,
                y: 0,
                width,
                height: 12,
            },
            true,
            true,
        );
        let shown: Vec<String> = lines
            .iter()
            .map(|line| line.chars().take(usize::from(width)).collect())
            .collect();
        assert!(
            shown
                .iter()
                .any(|line| line.contains("#1 running · live") && line.contains("watch")),
            "the job's state and its liveness are within the side view's width: {shown:?}"
        );
        assert!(
            shown
                .iter()
                .flat_map(|line| line.split_whitespace())
                .collect::<Vec<_>>()
                .join(" ")
                .contains("kill %N stops one"),
            "the key hint is whole: {shown:?}"
        );
    }

    #[test]
    fn should_mark_a_job_live_only_while_it_runs() {
        // §14.6–§14.8: a job that failed, ended or was cancelled is not live any more, and the
        // jobs view does not say it is — Enter would show it, but as what it is now.
        let feed = std::sync::Arc::new(super::super::feed::Feed::for_foreground(None));
        feed.reached_live();
        feed.finished(1, Some("remote.unreachable the link is gone".to_owned()));
        let snapshot = Snapshot {
            jobs: vec![super::super::message::JobLine {
                id: "#1".to_owned(),
                command: "watch file /srv".to_owned(),
                state: "failed".to_owned(),
                number: Some(1),
                feed: Some(feed),
            }],
            ..Snapshot::default()
        };
        let mut slot = Auxiliary::new(Kind::Jobs);
        while slot.kind() != Kind::Jobs {
            slot.next();
        }
        let lines = slot.lines(
            &snapshot,
            Rect {
                x: 0,
                y: 0,
                width: 60,
                height: 12,
            },
            true,
            true,
        );
        let line = lines
            .iter()
            .find(|line| line.contains("#1"))
            .expect("the job's line");
        assert!(
            line.contains("#1 failed") && !line.contains("live"),
            "a failed job is not marked live: {line}"
        );
    }

    #[test]
    fn should_read_the_setting_and_default_to_context() {
        assert_eq!(Kind::from_setting(Some("history")), Kind::History);
        assert_eq!(Kind::from_setting(Some("none")), Kind::Hidden);
        assert_eq!(Kind::from_setting(Some("bogus")), Kind::Context);
        assert_eq!(Kind::from_setting(None), Kind::Context);
    }
}
