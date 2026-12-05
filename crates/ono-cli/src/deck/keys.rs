//! The Deck's host actions and their keys (v0.8 §10.3, §10.6, §35.3; ADR-1456).
//!
//! One table, read by the dispatcher and by everything that shows a key — the status line's
//! hints and the help view's key list — so a hint can never name a key the dispatcher does not
//! answer (owner direction: hints derive from the actual bindings).

use ono_editor::{KeyCode, KeyPress, Modifiers};

/// A host action (§10.3's registry, the subset v0.8 needs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Help for what is being typed, or for the focused view, in the auxiliary slot.
    Help,
    /// The next auxiliary view.
    NextAuxiliary,
    /// Show the terminal's normal screen until the next key.
    ShowTerminal,
    /// The next focus.
    NextFocus,
    /// Leave the Deck and continue the session in the normal shell.
    Leave,
    /// Back to the command surface.
    BackToCommand,
    /// Discard the cell cache and draw everything again.
    Redraw,
    /// Suspend the shell like a job, back to the shell that started it (ADR-1459).
    Suspend,
}

impl Action {
    /// The action's short label for a hint.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Action::Help => "Help",
            Action::NextAuxiliary => "Views",
            Action::ShowTerminal => "Terminal",
            Action::NextFocus => "Focus",
            Action::Leave => "Leave Deck",
            Action::BackToCommand => "Back to command",
            Action::Redraw => "Redraw",
            Action::Suspend => "Suspend",
        }
    }

    /// What the action does, for the help view's key list.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Action::Help => "help for the command being typed or the focused view",
            Action::NextAuxiliary => {
                "next side view: context, history, help, jobs, provenance, hidden"
            }
            Action::ShowTerminal => {
                "show what programs printed on the terminal, until the next key"
            }
            Action::NextFocus => "move the focus: command, result, side view",
            Action::Leave => "leave the Deck and continue in the normal shell",
            Action::BackToCommand => "back to the command line",
            Action::Redraw => "draw the whole screen again",
            Action::Suspend => "suspend the shell, back to the shell that started it (fg resumes)",
        }
    }
}

/// One binding: the action, its function key and its Alt twin.
#[derive(Debug, Clone, Copy)]
pub struct Binding {
    /// The action.
    pub action: Action,
    /// The key that triggers it.
    pub key: KeyPress,
    /// How a hint spells the key.
    pub spelled: &'static str,
    /// Whether a focused view may never consume the key first (dispatch step 1, §10.6).
    pub reserved: bool,
}

fn function(number: u8) -> KeyPress {
    KeyPress::new(KeyCode::Function(number), Modifiers::NONE)
}

fn alt(character: char) -> KeyPress {
    KeyPress::new(KeyCode::Char(character), Modifiers::ALT)
}

/// Every binding, in the order hints list them.
#[must_use]
pub fn bindings() -> [Binding; 14] {
    [
        Binding {
            action: Action::Help,
            key: function(1),
            spelled: "F1",
            reserved: false,
        },
        Binding {
            action: Action::Help,
            key: alt('h'),
            spelled: "Alt-H",
            reserved: false,
        },
        Binding {
            action: Action::NextAuxiliary,
            key: function(2),
            spelled: "F2",
            reserved: false,
        },
        Binding {
            action: Action::NextAuxiliary,
            key: alt('v'),
            spelled: "Alt-V",
            reserved: false,
        },
        Binding {
            action: Action::ShowTerminal,
            key: function(4),
            spelled: "F4",
            reserved: false,
        },
        Binding {
            action: Action::ShowTerminal,
            key: alt('s'),
            spelled: "Alt-S",
            reserved: false,
        },
        Binding {
            action: Action::NextFocus,
            key: function(6),
            spelled: "F6",
            reserved: true,
        },
        Binding {
            action: Action::NextFocus,
            key: alt('o'),
            spelled: "Alt-O",
            reserved: true,
        },
        Binding {
            action: Action::Leave,
            key: function(10),
            spelled: "F10",
            reserved: true,
        },
        Binding {
            action: Action::Leave,
            key: alt('q'),
            spelled: "Alt-Q",
            reserved: true,
        },
        Binding {
            action: Action::Redraw,
            key: KeyPress::new(KeyCode::Char('l'), Modifiers::CTRL),
            spelled: "Ctrl-L",
            reserved: true,
        },
        Binding {
            action: Action::BackToCommand,
            key: KeyPress::new(KeyCode::Esc, Modifiers::NONE),
            spelled: "Esc",
            reserved: false,
        },
        Binding {
            action: Action::Suspend,
            key: KeyPress::new(KeyCode::Char('z'), Modifiers::CTRL),
            spelled: "Ctrl-Z",
            reserved: false,
        },
        Binding {
            action: Action::BackToCommand,
            key: KeyPress::new(KeyCode::Char('g'), Modifiers::CTRL),
            spelled: "Ctrl-G",
            reserved: true,
        },
    ]
}

/// The action `key` triggers, if any.
#[must_use]
pub fn action_of(key: KeyPress) -> Option<Binding> {
    bindings().into_iter().find(|binding| binding.key == key)
}

/// The hint for `actions`: each action's first key, as `F1 Help  F2 Views`.
#[must_use]
pub fn hints(actions: &[Action]) -> String {
    actions
        .iter()
        .filter_map(|action| {
            bindings()
                .into_iter()
                .find(|binding| binding.action == *action)
        })
        .map(|binding| format!("{} {}", binding.spelled, binding.action.label()))
        .collect::<Vec<_>>()
        .join("  ")
}

/// Every key of `action`, spelled for the help view: `F1, Alt-H`.
#[must_use]
pub fn keys_of(action: Action) -> String {
    bindings()
        .into_iter()
        .filter(|binding| binding.action == action)
        .map(|binding| binding.spelled)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_bind_no_key_the_editor_already_binds_except_redraw() {
        // §10.4: the Deck does not steal an editor key; Ctrl-L means "draw again" in both.
        let editor = ono_editor::Keymap::emacs();
        for binding in bindings() {
            if matches!(
                binding.action,
                Action::Redraw | Action::BackToCommand | Action::Suspend
            ) {
                continue;
            }
            assert!(
                editor.lookup(binding.key).is_none(),
                "{} is the editor's key already",
                binding.spelled
            );
        }
    }

    #[test]
    fn should_give_every_action_a_function_key_or_an_alt_twin() {
        for action in [
            Action::Help,
            Action::NextAuxiliary,
            Action::ShowTerminal,
            Action::NextFocus,
            Action::Leave,
        ] {
            let keys: Vec<_> = bindings()
                .into_iter()
                .filter(|binding| binding.action == action)
                .collect();
            assert!(
                keys.len() >= 2,
                "{action:?} needs two keys so a terminal that claims one leaves the other"
            );
        }
    }

    #[test]
    fn should_spell_hints_from_the_table() {
        assert_eq!(
            hints(&[Action::Help, Action::NextAuxiliary]),
            "F1 Help  F2 Views"
        );
        for binding in bindings() {
            assert_eq!(
                action_of(binding.key).map(|found| found.action),
                Some(binding.action)
            );
        }
    }
}
