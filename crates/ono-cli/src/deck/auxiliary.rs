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

    /// Moves the history cursor towards newer entries.
    pub fn up(&mut self) -> bool {
        if self.kind != Kind::History {
            return false;
        }
        self.cursor = self.cursor.saturating_sub(1);
        true
    }

    /// Moves the history cursor towards older entries.
    pub fn down(&mut self, snapshot: &Snapshot) -> bool {
        if self.kind != Kind::History {
            return false;
        }
        self.cursor = (self.cursor + 1).min(snapshot.history.len().saturating_sub(1));
        true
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
                for (name, value) in &snapshot.context {
                    lines.push(format!(
                        "{}  {}",
                        ono_render::pad(name, label),
                        ono_render::sanitise(value)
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
                // discoverable).
                const KEYS_BLOCK: usize = 10;
                let room = usize::from(area.height)
                    .saturating_sub(lines.len() + KEYS_BLOCK)
                    .max(3);
                if self.help.is_empty() {
                    lines.push("Type a command, then press F1 for its help.".to_owned());
                } else if self.help.len() > room {
                    lines.extend(self.help.iter().take(room - 1).cloned());
                    lines.push("… the whole page: `help <command>` at the prompt".to_owned());
                } else {
                    lines.extend(self.help.iter().cloned());
                }
                lines.push(String::new());
                lines.push("Keys".to_owned());
                for action in [
                    Action::Help,
                    Action::NextAuxiliary,
                    Action::ShowTerminal,
                    Action::NextFocus,
                    Action::BackToCommand,
                    Action::Redraw,
                    Action::Leave,
                ] {
                    lines.push(format!("{}  {}", keys::keys_of(action), action.describe()));
                }
                lines.push(
                    "Tab  complete · Ctrl-C  stop a command · exit  end the shell".to_owned(),
                );
            }
            Kind::Jobs => {
                if snapshot.jobs.is_empty() {
                    lines.push("No jobs.".to_owned());
                }
                for job in &snapshot.jobs {
                    lines.push(format!(
                        "{} {} {}",
                        job.id,
                        ono_render::sanitise(&job.command),
                        job.state
                    ));
                }
            }
            Kind::Provenance => {
                if self.provenance.is_empty() {
                    lines.push("Nothing shown states where it comes from.".to_owned());
                } else {
                    lines.extend(self.provenance.iter().cloned());
                }
            }
            Kind::Hidden => {}
        }
        let _ = width;
        lines
    }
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
    fn should_read_the_setting_and_default_to_context() {
        assert_eq!(Kind::from_setting(Some("history")), Kind::History);
        assert_eq!(Kind::from_setting(Some("none")), Kind::Hidden);
        assert_eq!(Kind::from_setting(Some("bogus")), Kind::Context);
        assert_eq!(Kind::from_setting(None), Kind::Context);
    }
}
