//! `view` (spec §13.5, §31.55, ADR-0050): the interactive browser over a stream of values.
//!
//! The view owns the terminal until dismissed and mutates nothing: selection can never change
//! pipeline data, and leaving keeps the selected row as the `@` reference, so the next command
//! acts on what was picked. Where stdout is not a terminal, the same values render plainly and
//! deterministically instead — §31.55's own fallback, and §17.4's law that nothing interactive
//! hides in a pipeline.

use std::io::Write;

use ono_core::{ErrorCode, ExitStatus};
use ono_editor::{KeyCode, RawMode, read_key};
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
    if !profile.cursor_movement() {
        let sink = crate::sink::Sink::for_stdout().with_theme(session.theme());
        let sink = if tree {
            sink.with_view(View::Tree)
        } else {
            sink
        };
        sink.write(&values);
        crate::report::retention_notice(session.retain(&values));
        return Ok(ExitStatus::SUCCESS);
    }

    let selected = browse(&values, tree, profile.stdout()).map_err(|error| {
        Flow::Failed(ErrorValue::new(
            ErrorCode::IoPermissionDenied,
            format!("the terminal refused the view: {error}"),
        ))
    })?;

    // Leaving the view keeps what was picked: bare `@` now names it (§6.4, ADR-0033), and the
    // rows join the retained results exactly as if they had been printed.
    if let Some(value) = selected {
        session.select(value);
    }
    crate::report::retention_notice(session.retain(&values));
    Ok(ExitStatus::SUCCESS)
}

/// The interactive loop: a cursor, a pane, and three keys' worth of contract.
fn browse(
    values: &[Value],
    tree: bool,
    presentation: Presentation,
) -> std::io::Result<Option<Value>> {
    let theme = crate::terminal::theme();
    let renderer = Renderer::new();
    let (width, height) = crate::eval::native::live_geometry();
    let page = height.saturating_sub(6).max(4);
    let layout = Layout::new(width);

    let raw = RawMode::enter()?;
    let mut out = std::io::stdout().lock();
    let mut cursor = 0usize;
    let mut offset = 0usize;
    let mut pane = false;
    let mut painted = 0usize;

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
        if pane && let Some(value) = values.get(cursor) {
            lines.push(theme.paint("--- inspect", Token::Dim, presentation));
            for line in layout.render_view_styled(
                &renderer,
                std::slice::from_ref(value),
                View::List,
                &theme,
                presentation,
            ) {
                lines.push(line);
            }
        }
        lines.push(theme.paint(
            "[up/down] move   [enter] inspect   [q] keep selection and leave",
            Token::Dim,
            presentation,
        ));

        if painted > 0 {
            write!(out, "\x1b[{painted}A\x1b[0J")?;
        }
        for line in &lines {
            writeln!(out, "{line}")?;
        }
        out.flush()?;
        painted = lines.len();

        match read_key()?.code() {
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
            KeyCode::Char('q') | KeyCode::Esc => break values.get(cursor).cloned(),
            KeyCode::Char('c') if false => break None,
            _ => {}
        }
    };
    drop(raw);
    Ok(outcome)
}
