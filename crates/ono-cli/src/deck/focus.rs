//! Which surface of the Deck takes the keys (v0.8 §3.7, §10.1, §10.2, §10.5, §25.3; ADR-1456).
//!
//! Focus is ephemeral presentation state: a value of this module and nothing else. Moving it
//! pushes no context frame, changes no directory or link, makes no reference and runs nothing
//! (§3.7) — which is structural here, since the type holds no handle to anything semantic.

/// A focusable surface (§10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The command editor.
    Command,
    /// The primary view.
    Primary,
    /// The auxiliary view, when it is shown.
    Auxiliary,
    /// The transient view, when one is open.
    Transient,
}

/// The focus and the surface it returns to when a transient view closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    current: Surface,
    before_transient: Surface,
}

impl Default for Focus {
    fn default() -> Self {
        // §10.2: the command surface after startup.
        Self {
            current: Surface::Command,
            before_transient: Surface::Command,
        }
    }
}

/// What can receive focus right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visible {
    /// Whether the primary view holds anything one can move in.
    pub primary: bool,
    /// Whether the auxiliary view is shown.
    pub auxiliary: bool,
    /// Whether a transient view is open.
    pub transient: bool,
}

impl Focus {
    /// The focused surface.
    #[must_use]
    pub const fn current(self) -> Surface {
        self.current
    }

    /// The next surface in `command → primary → auxiliary`, skipping what is not visible; a
    /// transient view keeps the focus while it is open.
    #[must_use]
    pub fn next(self, visible: Visible) -> Self {
        if visible.transient {
            return self;
        }
        let order = [Surface::Command, Surface::Primary, Surface::Auxiliary];
        let at = order
            .iter()
            .position(|surface| *surface == self.current)
            .unwrap_or(0);
        for step in 1..=order.len() {
            let candidate = order[(at + step) % order.len()];
            if self.can_hold(candidate, visible) {
                return Self {
                    current: candidate,
                    ..self
                };
            }
        }
        self
    }

    /// Back to the command surface (§10.5).
    #[must_use]
    pub fn command(self) -> Self {
        Self {
            current: Surface::Command,
            ..self
        }
    }

    /// Focus on `surface` when it can hold it.
    #[must_use]
    pub fn to(self, surface: Surface, visible: Visible) -> Self {
        if self.can_hold(surface, visible) {
            Self {
                current: surface,
                ..self
            }
        } else {
            self
        }
    }

    /// A transient view opened: it takes the focus and remembers where to give it back (§25.3).
    #[must_use]
    pub fn open_transient(self) -> Self {
        Self {
            current: Surface::Transient,
            before_transient: if self.current == Surface::Transient {
                self.before_transient
            } else {
                self.current
            },
        }
    }

    /// The transient view closed: the focus goes back to where it was, if that is still visible,
    /// otherwise to the command surface (§25.3).
    #[must_use]
    pub fn close_transient(self, visible: Visible) -> Self {
        let back = self.before_transient;
        let visible = Visible {
            transient: false,
            ..visible
        };
        Self {
            current: if self.can_hold(back, visible) {
                back
            } else {
                Surface::Command
            },
            before_transient: Surface::Command,
        }
    }

    /// The focus after the surfaces changed — a resize collapsed the auxiliary, a view closed:
    /// kept where it still can be, the command surface otherwise (§19.2).
    #[must_use]
    pub fn revalidated(self, visible: Visible) -> Self {
        if self.can_hold(self.current, visible) {
            self
        } else {
            self.command()
        }
    }

    const fn can_hold(self, surface: Surface, visible: Visible) -> bool {
        match surface {
            Surface::Command => true,
            Surface::Primary => visible.primary,
            Surface::Auxiliary => visible.auxiliary,
            Surface::Transient => visible.transient,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visibilities() -> Vec<Visible> {
        let mut all = Vec::new();
        for primary in [false, true] {
            for auxiliary in [false, true] {
                for transient in [false, true] {
                    all.push(Visible {
                        primary,
                        auxiliary,
                        transient,
                    });
                }
            }
        }
        all
    }

    #[test]
    fn should_always_land_on_a_surface_that_can_hold_the_focus() {
        // Every sequence of focus moves from every visibility ends somewhere that is shown.
        let mut state: u64 = 7;
        for visible in visibilities() {
            let mut focus = Focus::default();
            for _ in 0..500 {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                focus = match state >> 61 {
                    0 | 1 => focus.next(visible),
                    2 => focus.command(),
                    3 => focus.to(Surface::Auxiliary, visible),
                    4 => focus.to(Surface::Primary, visible),
                    5 if visible.transient => focus.open_transient(),
                    _ => focus.close_transient(visible),
                };
                let effective = Visible {
                    transient: visible.transient && focus.current() == Surface::Transient,
                    ..visible
                };
                assert!(
                    focus.can_hold(focus.current(), effective)
                        || focus.current() == Surface::Transient,
                    "{focus:?} under {visible:?}"
                );
            }
        }
    }

    #[test]
    fn should_return_to_the_previous_surface_when_a_transient_view_closes() {
        let visible = Visible {
            primary: true,
            auxiliary: true,
            transient: true,
        };
        let focus = Focus::default()
            .to(Surface::Primary, visible)
            .open_transient();
        assert_eq!(focus.current(), Surface::Transient);
        assert_eq!(focus.close_transient(visible).current(), Surface::Primary);
        let gone = Visible {
            primary: false,
            ..visible
        };
        assert_eq!(focus.close_transient(gone).current(), Surface::Command);
    }

    #[test]
    fn should_start_on_the_command_surface() {
        assert_eq!(Focus::default().current(), Surface::Command);
    }
}
