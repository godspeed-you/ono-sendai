//! The Guidance Surface: the bounded, transient region below the line being edited (v0.7 §3.7,
//! §12, §13, §41.2).
//!
//! It shows what the completion pipeline answered — each candidate with its kind, its type where
//! a registry declares one and its documentation — and, above them, what the registries say about
//! the command being written. It holds no semantics of its own (§41.2): the candidates and facts
//! are the completer's, the state here is only which of them is highlighted and which page shows.
//!
//! ```text
//! HIDDEN --valid completion information--> VISIBLE --dismiss / commit / stale--> HIDDEN
//! ```
//!
//! Typing stays primary: a character that keeps the word being completed narrows the candidates
//! already in hand when they are the whole set — no completer is asked, so nothing is planned or
//! queried per keystroke (v0.7 §30.2). Backspace, or a character typed over a partial set, asks
//! the completer again, because the set in hand is not the answer for that word (ADR-1228); and
//! anything that leaves the word makes the guidance stale and hides it. A
//! candidate is inserted only when it is accepted explicitly; dismissing leaves the line exactly
//! as it was (§21.2).

use ono_render::{Presentation, Theme, Token};

use crate::complete::{Candidate, Completion, Fact};
use crate::frame::{cell_width, shorten, visible};

/// The fewest rows the region is given, whatever the terminal: a fact and two candidates.
const LEAST_ROWS: usize = 3;
/// The most rows the region takes, however tall the terminal: guidance is not a pane (§13.3).
const MOST_ROWS: usize = 16;
/// The most facts shown above the candidates.
const MOST_FACTS: usize = 5;
/// The line a partial candidate set ends with (v0.4.1 §36.2).
const INCOMPLETE: &str = "…";
/// Cells between the columns of a candidate row.
const GAP: usize = 2;

/// How many rows the region may take on a terminal `height` rows tall: half of it, within
/// [`LEAST_ROWS`] and [`MOST_ROWS`], so it never takes the screen (v0.7 §12.6, §9.5; ADR-1206).
#[must_use]
pub(crate) fn rows_for(height: Option<usize>) -> usize {
    height.map_or(8, |height| (height / 2).clamp(LEAST_ROWS, MOST_ROWS))
}

/// The visible guidance: the answer it was built from and the highlight.
#[derive(Debug, Clone)]
pub(crate) struct Guidance {
    /// Where the word being completed starts, a byte offset into the line.
    start: usize,
    /// The line before `start` when the guidance was shown; a change to it makes it stale.
    head: String,
    candidates: Vec<Candidate>,
    facts: Vec<Fact>,
    incomplete: bool,
    /// Indices into `candidates` that match the word as it is now.
    shown: Vec<usize>,
    /// Index into `shown` of the highlighted candidate.
    selected: Option<usize>,
    /// Index into `shown` of the first row on the page.
    top: usize,
}

impl Guidance {
    /// Guidance over `completion`, for the word starting at `start` in `line`.
    pub(crate) fn new(completion: Completion, line: &str) -> Self {
        let start = (completion.span.start() as usize).min(line.len());
        let shown = (0..completion.candidates.len()).collect();
        Self {
            start,
            head: line.get(..start).unwrap_or_default().to_owned(),
            candidates: completion.candidates,
            facts: completion.facts,
            incomplete: completion.incomplete,
            shown,
            selected: None,
            top: 0,
        }
    }

    /// Where the word being completed starts.
    pub(crate) fn start(&self) -> usize {
        self.start
    }

    /// The highlighted candidate, if one is.
    pub(crate) fn selected(&self) -> Option<&Candidate> {
        let index = *self.shown.get(self.selected?)?;
        self.candidates.get(index)
    }

    /// Highlights the next candidate, wrapping round; the first when none is.
    pub(crate) fn next(&mut self, page: usize) {
        if self.shown.is_empty() {
            return;
        }
        self.selected = Some(match self.selected {
            Some(at) if at + 1 < self.shown.len() => at + 1,
            Some(_) => 0,
            None => 0,
        });
        self.follow(page);
    }

    /// Highlights the previous candidate, wrapping round; the last when none is.
    pub(crate) fn previous(&mut self, page: usize) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() - 1;
        self.selected = Some(match self.selected {
            Some(0) | None => last,
            Some(at) => at - 1,
        });
        self.follow(page);
    }

    /// Moves a page down, or up when `down` is false, highlighting the first row of the page.
    pub(crate) fn turn(&mut self, page: usize, down: bool) {
        if self.shown.is_empty() || page == 0 {
            return;
        }
        let last_top = self.shown.len().saturating_sub(1) / page * page;
        self.top = if down {
            (self.top + page).min(last_top)
        } else {
            self.top.saturating_sub(page)
        };
        self.selected = Some(self.top);
    }

    /// Keeps the highlighted row on the page.
    fn follow(&mut self, page: usize) {
        let Some(at) = self.selected else {
            return;
        };
        if page == 0 {
            return;
        }
        if at < self.top {
            self.top = at;
        } else if at >= self.top + page {
            self.top = at + 1 - page;
        }
    }

    /// Whether the guidance still describes the word under `cursor`: the line before the word is
    /// unchanged, the cursor is inside it, and it has not ended (v0.7 §40.5, §41.2).
    pub(crate) fn describes(&self, line: &str, cursor: usize) -> bool {
        if cursor < self.start || line.get(..self.start) != Some(self.head.as_str()) {
            return false;
        }
        line.get(self.start..cursor)
            .is_some_and(|word| !word.contains(|c: char| c.is_whitespace() || c == '|' || c == ';'))
    }

    /// Whether the candidates in hand are a partial set, cut off at a cap (v0.4.1 §36.2).
    pub(crate) fn is_incomplete(&self) -> bool {
        self.incomplete
    }

    /// Whether the word under `cursor` is already the one candidate the whole set offers for it:
    /// Tab then goes into it (`src/`) rather than highlighting it (ADR-1228).
    pub(crate) fn is_lone_match(&self, line: &str, cursor: usize) -> bool {
        let Some(word) = line.get(self.start..cursor) else {
            return false;
        };
        !self.incomplete
            && matches!(self.shown.as_slice(), [only] if self
                .candidates
                .get(*only)
                .is_some_and(|candidate| candidate.text() == word))
    }

    /// Narrows the candidates to those the word now being typed could still become.
    ///
    /// Returns `false` when the guidance has gone stale — the line before the word changed, the
    /// cursor left the word, the word ended, or nothing matches any more — and must be hidden
    /// rather than shown for text it no longer describes (v0.7 §40.5, §41.2).
    pub(crate) fn refilter(&mut self, line: &str, cursor: usize) -> bool {
        if cursor < self.start || line.get(..self.start) != Some(self.head.as_str()) {
            return false;
        }
        let Some(word) = line.get(self.start..cursor) else {
            return false;
        };
        if word.contains(|c: char| c.is_whitespace() || c == '|' || c == ';') {
            return false;
        }
        self.shown = self
            .candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.text().starts_with(word))
            .map(|(index, _)| index)
            .collect();
        self.selected = None;
        self.top = 0;
        !self.shown.is_empty()
    }

    /// How many fact rows the region shows: at most [`MOST_FACTS`], and never more than half of
    /// `rows`, so the candidates keep the larger part of it.
    ///
    /// The candidates come first (ADR-1206): the facts take the rows the candidates leave, and
    /// keep at least a quarter of the region however many candidates there are. A row for one
    /// candidate and a row for the footer — the page and the partial-set marker — are kept back
    /// before the facts have theirs, so facts never push the marker off the region (FINAL-COD S2).
    fn fact_rows(&self, rows: usize) -> usize {
        // At least one row whenever there are facts: a safety fact outranks a candidate row,
        // which the page shows the rest of (ADR-1341).
        let room = rows.saturating_sub(self.shown.len()).max(rows / 4).max(1);
        let reserved = usize::from(!self.shown.is_empty())
            + usize::from(self.incomplete || self.shown.len() > 1);
        self.facts
            .len()
            .min(MOST_FACTS)
            .min(room)
            .min(rows.saturating_sub(reserved))
    }

    /// The `room` facts shown when not all fit: the safety facts first — a mutation, a missing
    /// requirement, the ones a registry or v0.6 establishes — then the others in their order, and
    /// all of them shown in the order they came (v0.7 §23.2, §23.3, ADR-1232).
    fn kept_facts(&self, room: usize) -> Vec<&Fact> {
        let safety = self.facts.iter().filter(|fact| fact.emphasis).count();
        let mut others = room.saturating_sub(safety);
        let mut safe = room;
        self.facts
            .iter()
            .filter(|fact| {
                let keep = if fact.emphasis { safe > 0 } else { others > 0 };
                if keep {
                    if fact.emphasis {
                        safe -= 1;
                    } else {
                        others -= 1;
                    }
                }
                keep
            })
            .take(room)
            .collect()
    }

    /// How many candidate rows fit `rows` once the facts — and a footer, where the candidates do
    /// not all fit or are a partial set — have theirs.
    pub(crate) fn page(&self, rows: usize) -> usize {
        let room = rows.saturating_sub(self.fact_rows(rows));
        let footer = usize::from(self.shown.len() > room || self.incomplete);
        room.saturating_sub(footer).max(1)
    }

    /// What Tab inserts before it steps through the candidates (v0.7 §21.1, §44.5): while none is
    /// highlighted, the one candidate the word still matches — when the set is whole — or the
    /// longest prefix the candidates it matches share, when that is longer than the word.
    /// `None` when Tab should step instead.
    pub(crate) fn tab_completion(&self, line: &str, cursor: usize) -> Option<(String, bool)> {
        // A partial set's agreement is not the agreement of every candidate the word matches: one
        // beyond the cap may differ, so nothing is inserted from it (v0.4.1 §36.2, ADR-1228).
        if self.selected.is_some() || self.incomplete {
            return None;
        }
        let word = line.get(self.start..cursor)?;
        let shown: Vec<&str> = self
            .shown
            .iter()
            .filter_map(|index| self.candidates.get(*index))
            .map(Candidate::text)
            .collect();
        if let [only] = shown.as_slice()
            && !self.incomplete
        {
            return (*only != word).then(|| ((*only).to_owned(), true));
        }
        let first = shown.first()?;
        let mut end = first.len();
        for other in &shown[1..] {
            let shared = first
                .char_indices()
                .zip(other.char_indices())
                .take_while(|((_, left), (_, right))| left == right)
                .map(|((offset, character), _)| offset + character.len_utf8())
                .last()
                .unwrap_or(0);
            end = end.min(shared);
        }
        let prefix = first.get(..end)?;
        (prefix.len() > word.len() && prefix.starts_with(word)).then(|| (prefix.to_owned(), false))
    }

    /// The region's lines, at most `rows` of them, `width` cells wide.
    pub(crate) fn lines(
        &self,
        rows: usize,
        width: usize,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        let facts = self.kept_facts(self.fact_rows(rows));
        let label_width = facts
            .iter()
            .map(|fact| cell_width(&fact.label))
            .max()
            .unwrap_or(0);
        for fact in &facts {
            let padding = label_width - cell_width(&fact.label) + GAP;
            let line = shorten(
                &format!("{}{}{}", fact.label, " ".repeat(padding), fact.text),
                width,
            );
            let token = if fact.emphasis {
                Token::Warning
            } else {
                Token::Dim
            };
            lines.push(theme.colour(&line, token, presentation));
        }

        let page = self.page(rows);
        let end = (self.top + page).min(self.shown.len());
        let rows_shown: Vec<&Candidate> = self.shown[self.top.min(end)..end]
            .iter()
            .filter_map(|index| self.candidates.get(*index))
            .collect();
        let names = rows_shown
            .iter()
            .map(|candidate| cell_width(candidate.display()))
            .max()
            .unwrap_or(0);
        let kinds = rows_shown
            .iter()
            .map(|candidate| candidate.kind().as_str().len())
            .max()
            .unwrap_or(0);
        for (offset, candidate) in rows_shown.iter().enumerate() {
            let highlighted = self.selected == Some(self.top + offset);
            let mut line = String::from(if highlighted { "> " } else { "  " });
            let name = visible(candidate.display());
            line.push_str(&name);
            if !candidate.has_display() {
                line.push_str(&" ".repeat(names - cell_width(&name) + GAP));
                let kind = candidate.kind().as_str();
                line.push_str(kind);
                line.push_str(&" ".repeat(kinds - kind.len()));
                let typed = candidate.result_type().or(candidate.expected_type());
                if let Some(typed) = typed {
                    line.push_str(&" ".repeat(GAP));
                    line.push_str(&visible(typed));
                }
                if let Some(doc) = candidate.doc() {
                    let doc = doc.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !doc.is_empty() {
                        line.push_str(&" ".repeat(GAP));
                        line.push_str(&visible(&doc));
                    }
                }
            }
            let line = shorten(line.trim_end(), width);
            let token = if highlighted {
                Token::Selection
            } else {
                Token::Foreground
            };
            lines.push(theme.colour(&line, token, presentation));
        }

        let paged = self.shown.len() > page;
        if paged || self.incomplete {
            let mut footer = String::new();
            if paged {
                footer.push_str(&format!("{}-{} of {}", self.top + 1, end, self.shown.len()));
            }
            if self.incomplete {
                if !footer.is_empty() {
                    footer.push(' ');
                }
                footer.push_str(INCOMPLETE);
            }
            lines.push(theme.colour(&shorten(&footer, width), Token::Dim, presentation));
        }
        lines.truncate(rows.max(1));
        lines
    }
}
