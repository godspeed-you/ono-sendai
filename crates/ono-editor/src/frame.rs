//! What the editor draws, and where the terminal cursor belongs within it.

use ono_render::{Presentation, Theme, Token};

/// Cells between two columns of the candidate list, matching the gap `ono-render` puts between
/// table columns.
const COLUMN_GAP: usize = 2;

/// One rendered picture of the editor's state.
///
/// The lines are ready to print. `cursor_row` indexes `lines`, and `cursor_column` counts
/// display cells from the left edge, so a caller can place the real cursor without knowing
/// anything about the characters that got it there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frame {
    /// The lines to print, top to bottom.
    pub lines: Vec<String>,
    /// The row the cursor sits on, as an index into `lines`.
    pub cursor_row: usize,
    /// The column the cursor sits at, in display cells.
    pub cursor_column: usize,
}

/// A display row under construction: a finished prefix and the painted runs after it.
pub(crate) struct RowDraft {
    prefix: String,
    segments: Vec<(String, Token)>,
}

impl RowDraft {
    pub(crate) fn new(prefix: String) -> Self {
        Self {
            prefix,
            segments: Vec::new(),
        }
    }

    /// Appends `text`, joining it to the previous run when the token has not changed so the
    /// finished line carries one escape per run rather than one per character.
    pub(crate) fn push(&mut self, text: &str, token: Token) {
        if let Some(last) = self.segments.last_mut()
            && last.1 == token
        {
            last.0.push_str(text);
            return;
        }
        self.segments.push((text.to_owned(), token));
    }

    pub(crate) fn finish(self, theme: &Theme, presentation: Presentation) -> String {
        let mut line = self.prefix;
        for (text, token) in self.segments {
            line.push_str(&theme.paint(&text, token, presentation));
        }
        line
    }
}

/// The display form of one grapheme cluster, and how many cells it occupies.
///
/// The text goes through the one sanitisation boundary every renderer uses, so a control
/// character, a bidi override or a zero-width character a user pasted shows as the same visible
/// escape it would in a table (v0.7 §32.1, ADR-1149), and its width is the renderers' one display
/// width of what is shown (v0.7 §20.3, ADR-1143). A tab becomes one space, so the reported cursor
/// column is exactly where the cursor is.
pub(crate) fn display_cluster(cluster: &str) -> (String, usize) {
    let shown = if cluster == "\t" {
        " ".to_owned()
    } else {
        ono_render::sanitise(cluster)
    };
    let cells = ono_render::display_width(&shown);
    (shown, cells)
}

/// Lays candidates out in columns that fit `width` display cells.
///
/// Candidates run down each column before moving to the next, the order `ls` uses, so a long
/// alphabetical list stays readable.
pub(crate) fn candidate_lines(candidates: &[String], width: usize) -> Vec<String> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let widest = candidates
        .iter()
        .map(|candidate| cell_width(candidate))
        .max()
        .unwrap_or(0)
        .max(1);
    let columns = ((width + COLUMN_GAP) / (widest + COLUMN_GAP)).max(1);
    let rows = candidates.len().div_ceil(columns);

    let mut lines = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut line = String::new();
        for column in 0..columns {
            let index = column * rows + row;
            let Some(candidate) = candidates.get(index) else {
                continue;
            };
            if column > 0 {
                line.push_str(&" ".repeat(COLUMN_GAP));
            }
            let text = shorten(candidate, width);
            let padding = widest.saturating_sub(cell_width(&text));
            line.push_str(&text);
            if index + rows < candidates.len() {
                line.push_str(&" ".repeat(padding));
            }
        }
        lines.push(line);
    }
    lines
}

/// Lays documented candidates out one to a line, each doc in a column beside its name, the whole
/// line shortened to `width` cells (issue #136).
///
/// A doc is data from a schema or a plugin, so it is flattened to one line and every control
/// character in it is shown as its escape, exactly as a candidate is. Where the names alone
/// leave no room for a doc beside them, the docs are left out rather than squeezed.
pub(crate) fn described_lines(
    candidates: &[crate::complete::Candidate],
    width: usize,
) -> Vec<String> {
    let names: Vec<String> = candidates
        .iter()
        .map(|candidate| visible(candidate.display()))
        .collect();
    let widest = names.iter().map(|name| cell_width(name)).max().unwrap_or(0);
    let room = widest + COLUMN_GAP < width;
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let doc = candidates
                .get(index)
                .and_then(crate::complete::Candidate::doc)
                .map(|doc| doc.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|doc| room && !doc.is_empty());
            let line = match doc {
                Some(doc) => {
                    let padding = widest - cell_width(&name) + COLUMN_GAP;
                    format!("{name}{}{}", " ".repeat(padding), visible(&doc))
                }
                None => name,
            };
            shorten(&line, width)
        })
        .collect()
}

/// `text` — a candidate, a type, a doc, a fact — in its display form: through the one
/// sanitisation boundary whole, a tab and every control character as the visible escape a table
/// shows for it. The one-space tab of [`display_cluster`] is the caret's rule for the line being
/// typed, and a candidate is data (FINAL-COD S3, ADR-1149).
pub(crate) fn visible(text: &str) -> String {
    ono_render::sanitise(text)
}

/// The width of `text` in terminal cells, counting control characters as they are displayed.
pub(crate) fn cell_width(text: &str) -> usize {
    ono_render::display_width(&visible(text))
}

/// Shortens `text` to at most `width` cells with the renderers' one visible marker, never
/// splitting a grapheme cluster (v0.7 §15.3).
pub(crate) fn shorten(text: &str, width: usize) -> String {
    ono_render::truncate(&visible(text), width)
}
