//! `view` (spec §13.5, §31.55, ADR-0050): the interactive browser over a stream of values.
//!
//! The view owns the terminal until dismissed and mutates nothing: selection can never change
//! pipeline data, and leaving keeps the selected row as the `@` reference, so the next command
//! acts on what was picked. Where stdout is not a terminal, the same values render plainly and
//! deterministically instead — §31.55's own fallback, and §17.4's law that nothing interactive
//! hides in a pipeline.

use ono_core::{ErrorCode, ExitStatus};
use ono_editor::{KeyCode, read_key};
use ono_render::{Layout, Presentation, Renderer, Token, View};
use ono_value::{ErrorValue, Value};

use crate::eval::{Eval, Flow};
use crate::session::Session;

/// Runs the view over already-collected values, answering when the user leaves it.
///
/// # Errors
///
/// A structured error for an unknown view name or a terminal that cannot enter raw mode.
pub fn run(session: &mut Session, name: &str, values: Vec<Value>) -> Eval<ExitStatus> {
    let tree = match name {
        "table" => false,
        "tree" => true,
        other => {
            return Err(Flow::Failed(
                ErrorValue::new(
                    ErrorCode::ResolveTargetNotFound,
                    format!("no view answers to `{other}`"),
                )
                .with_help("the built-in views are `table` and `tree` (spec §13.6)"),
            ));
        }
    };

    // The browser repaints in place and reads keys, so it needs a terminal whose cursor may be
    // moved; anywhere else — redirection, `TERM=dumb`, `--plain` — the view falls back to the
    // plain rendering of the same values (§31.55, v0.7 §4.8, ADR-1141).
    let profile = crate::terminal::profile();
    let Some(region) = crate::live::Region::at(&profile) else {
        let sink = crate::sink::Sink::for_stdout().with_theme(session.theme());
        let sink = if tree {
            sink.with_view(View::Tree)
        } else {
            sink
        };
        sink.write(&values);
        crate::report::retention_notice(session.retain(&values));
        return Ok(ExitStatus::SUCCESS);
    };

    // The browser reads keys, so the terminal is raw while it draws.
    let selected = browse(&values, tree, profile.stdout(), region.raw()).map_err(|error| {
        Flow::Failed(ErrorValue::new(
            ErrorCode::IoPermissionDenied,
            format!("the terminal refused the view: {error}"),
        ))
    })?;

    // Leaving the view keeps what was picked: bare `@` now names it (§6.4, ADR-0033), and the
    // rows join the retained results exactly as if they had been printed. Ctrl-C picks nothing
    // and answers as an interrupt does (§43.3).
    let status = match selected {
        Left::Picked(value) => {
            if let Some(value) = value {
                session.select(value);
            }
            ExitStatus::SUCCESS
        }
        Left::Interrupted => ExitStatus::from_signal(2),
    };
    crate::report::retention_notice(session.retain(&values));
    Ok(status)
}

/// How a person left the browser.
enum Left {
    /// With `q` or Esc, keeping the row under the cursor, if there is one.
    Picked(Option<Value>),
    /// With Ctrl-C, picking nothing.
    Interrupted,
}

/// `lines` in at most `room` rows: the first ones, and a last row that counts the rest.
fn capped(mut lines: Vec<String>, room: usize) -> Vec<String> {
    if lines.len() > room {
        let kept = room.saturating_sub(1);
        let more = lines.len() - kept;
        lines.truncate(kept);
        lines.push(format!(
            "  {} {more} more rows",
            ono_render::TRUNCATION_MARKER
        ));
    }
    lines
}

/// The interactive loop at the prompt: drawn in place below it, with raw input for the keys.
fn browse(
    values: &[Value],
    tree: bool,
    presentation: Presentation,
    mut region: crate::live::Region,
) -> std::io::Result<Left> {
    // In the Deck the terminal is the host's: the browser is a view hosted in its primary view,
    // as the map is (v0.8 §25.1, §39.2).
    #[cfg(feature = "deck")]
    if crate::deck::output::active() {
        return browse_hosted(values, tree, presentation);
    }
    let lease = ono_editor::lease::Lease::acquire(ono_editor::lease::Mode::inline())?;
    let mut out = std::io::stdout().lock();
    let outcome = browse_with(
        values,
        tree,
        presentation,
        crate::eval::native::live_geometry(),
        |lines| region.draw(&mut out, lines),
        read_key,
    );
    drop(lease);
    outcome
}

/// The browser as a view the Deck hosts: its frames go to the surface, its keys come from it.
#[cfg(feature = "deck")]
fn browse_hosted(
    values: &[Value],
    tree: bool,
    presentation: Presentation,
) -> std::io::Result<Left> {
    let mut surface = ono_view_host::open()?;
    let (columns, rows) = surface.size();
    let geometry = (usize::from(columns), usize::from(rows));
    let events = std::cell::RefCell::new(&mut surface);
    browse_with(
        values,
        tree,
        presentation,
        geometry,
        |lines| events.borrow_mut().present(lines),
        || loop {
            match events
                .borrow_mut()
                .next_event(std::time::Duration::from_millis(200))?
            {
                Some(ono_view_host::HostEvent::Key(key)) => return Ok(key),
                // The host closed the view: the browser leaves as Esc leaves it.
                Some(ono_view_host::HostEvent::Close) => {
                    return Ok(ono_editor::KeyPress::key(KeyCode::Esc));
                }
                _ => {}
            }
        },
    )
}

/// The interactive loop: a cursor, a pane, and three keys' worth of contract, drawn by `draw` and
/// driven by the keys `key` reads.
fn browse_with(
    values: &[Value],
    tree: bool,
    presentation: Presentation,
    (width, height): (usize, usize),
    mut draw: impl FnMut(&[String]) -> std::io::Result<()>,
    mut key: impl FnMut() -> std::io::Result<ono_editor::KeyPress>,
) -> std::io::Result<Left> {
    let theme = crate::terminal::theme();
    let renderer = Renderer::new();
    let page = height.saturating_sub(6).max(4);
    let layout = Layout::new(width);

    let mut cursor = 0usize;
    let mut offset = 0usize;
    let mut pane = false;

    let outcome = loop {
        // The frame: a viewport of rows, the cursor marked, the pane below when open.
        let mut lines = Vec::new();
        if tree {
            for value in values {
                for line in layout.render_view_styled(
                    &renderer,
                    std::slice::from_ref(value),
                    View::Tree,
                    &theme,
                    presentation,
                ) {
                    lines.push(line);
                }
            }
        } else {
            let visible = &values[offset..(offset + page).min(values.len())];
            let table =
                layout.render_view_styled(&renderer, visible, View::Table, &theme, presentation);
            for (index, line) in table.into_iter().enumerate() {
                // Line 0 is the header; row i sits on line i+1 while the table stays unwrapped.
                let marked = if index == cursor - offset + 1 {
                    format!("{} {line}", theme.paint(">", Token::Accent, presentation))
                } else {
                    format!("  {line}")
                };
                lines.push(marked);
            }
        }
        // The frame fits the screen less the row the cursor waits on: the rows above, the pane
        // in what they leave — a tree no more than half of it when the pane is open — and the
        // key line (v0.7 §2 invariant 8, §9.5; FINAL-ARC S1, ADR-1337).
        let budget = height.saturating_sub(2).max(3);
        if pane && let Some(value) = values.get(cursor) {
            if tree {
                lines = capped(lines, budget / 2);
            }
            let mut inspect = vec![theme.paint("--- inspect", Token::Dim, presentation)];
            inspect.extend(layout.render_view_styled(
                &renderer,
                std::slice::from_ref(value),
                View::List,
                &theme,
                presentation,
            ));
            let room = budget.saturating_sub(lines.len()).max(2);
            lines.extend(capped(inspect, room));
        } else {
            lines = capped(lines, budget);
        }
        lines.push(theme.paint(
            "[up/down] move   [enter] inspect   [q] keep selection and leave",
            Token::Dim,
            presentation,
        ));

        draw(&lines)?;

        let press = key()?;
        match press.code() {
            KeyCode::Up => {
                cursor = cursor.saturating_sub(1);
                if cursor < offset {
                    offset = cursor;
                }
            }
            KeyCode::Down => {
                cursor = (cursor + 1).min(values.len().saturating_sub(1));
                if cursor >= offset + page {
                    offset = cursor + 1 - page;
                }
            }
            KeyCode::Enter => pane = !pane,
            // Raw mode turns Ctrl-C into a key rather than a signal, so the view answers it.
            KeyCode::Char('c') if press.modifiers().has_ctrl() => break Left::Interrupted,
            KeyCode::Char('q') | KeyCode::Esc => break Left::Picked(values.get(cursor).cloned()),
            _ => {}
        }
    };
    Ok(outcome)
}
