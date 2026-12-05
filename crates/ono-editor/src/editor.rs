//! The editor itself: a state machine fed with key presses.
//!
//! Nothing here touches a terminal. Every behaviour — editing, history, completion, the frame
//! that would be drawn — is reachable by feeding [`KeyPress`] values and reading the result,
//! which is what makes the editor's contract testable and what keeps spec §34's latency budget
//! measurable without a PTY.

use ono_core::Span;
use ono_core::trace::Field;
use ono_render::{Presentation, Theme, Token};

use crate::buffer::LineBuffer;
use crate::complete::{Candidate, Completer, Completion, NoCompleter};
use crate::frame::{Frame, RowDraft, candidate_lines, described_lines, display_cluster};
use crate::guidance::{Guidance, rows_for};
use crate::highlight::{Highlighter, PlainHighlighter};
use crate::key::KeyPress;
use crate::keymap::{EditAction, Keymap};
use crate::prompt::Prompt;

/// The line that ends the listing of a partial completion set (v0.4.1 §36.2).
const INCOMPLETE: &str = "…";

/// What the caller must do after a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Keep editing. Redraw the frame where it stands.
    Continue,
    /// The user submitted this line. It is no longer in the buffer.
    Submit(String),
    /// The user abandoned an empty line. Start a fresh prompt; the shell keeps running.
    Cancelled,
    /// End of input on an empty line: the session is over.
    EndOfInput,
    /// Clear the screen, then draw the frame at the top of it.
    Redraw,
}

/// Where a history walk started and how far it has gone.
struct HistoryNav {
    anchor: String,
    saved: String,
    index: Option<usize>,
}

/// The state of an incremental search backwards through the history.
struct SearchState {
    query: String,
    index: Option<usize>,
    origin: String,
    origin_cursor: usize,
    found: bool,
}

impl SearchState {
    fn prompt_text(&self) -> String {
        if self.found {
            format!("(reverse-i-search)`{}': ", self.query)
        } else {
            format!("(failed reverse-i-search)`{}': ", self.query)
        }
    }
}

/// The interactive line editor.
///
/// ```
/// use ono_editor::{Editor, KeyCode, KeyPress, Outcome};
/// let mut editor = Editor::new();
/// for character in "get process".chars() {
///     editor.feed(KeyPress::char(character));
/// }
/// assert_eq!(
///     editor.feed(KeyPress::key(KeyCode::Enter)),
///     Outcome::Submit("get process".to_owned())
/// );
/// ```
pub struct Editor {
    buffer: LineBuffer,
    keymap: Keymap,
    highlighter: Box<dyn Highlighter>,
    completer: Box<dyn Completer>,
    history: Vec<String>,
    prompt: Prompt,
    continuation: Prompt,
    highlight: Vec<(Span, Token)>,
    navigation: Option<HistoryNav>,
    search: Option<SearchState>,
    /// The candidates listed below the line, each as the completion pipeline gave it.
    listing: Vec<Candidate>,
    /// Whether the listing is a discovery listing, shown by each candidate's display text.
    listing_discovery: bool,
    /// Whether the listed candidates are a partial set (v0.4.1 §36.2).
    listing_incomplete: bool,
    completion_offered: bool,
    /// Whether a listing is drawn as the Guidance Surface (`completion.guidance`, v0.7 §13).
    guidance_enabled: bool,
    /// The visible guidance, while there is some.
    guidance: Option<Guidance>,
    /// How many rows the guidance region may take (v0.7 §12.6).
    guidance_rows: usize,
}

impl Editor {
    /// An editor with the default keymap, no highlighting and no completion.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: LineBuffer::new(),
            keymap: Keymap::emacs(),
            highlighter: Box::new(PlainHighlighter),
            completer: Box::new(NoCompleter),
            history: Vec::new(),
            prompt: Prompt::default(),
            continuation: Prompt::plain(".. "),
            highlight: Vec::new(),
            navigation: None,
            search: None,
            listing: Vec::new(),
            listing_discovery: false,
            listing_incomplete: false,
            completion_offered: false,
            guidance_enabled: false,
            guidance: None,
            guidance_rows: rows_for(None),
        }
    }

    /// Takes the candidate list off the screen.
    fn clear_listing(&mut self) {
        self.listing.clear();
        self.listing_discovery = false;
        self.listing_incomplete = false;
        self.guidance = None;
    }

    /// Draws listings as the bounded, navigable Guidance Surface rather than as v0.6's plain
    /// listing (`completion.guidance`, v0.7 §13). The candidates are the same either way: only
    /// how they are shown differs (v0.7 §12.1, ADR-1137).
    #[must_use]
    pub fn with_guidance(mut self, enabled: bool) -> Self {
        self.set_guidance(enabled);
        self
    }

    /// Turns the Guidance Surface on or off; turning it off hides any guidance shown.
    pub fn set_guidance(&mut self, enabled: bool) {
        self.guidance_enabled = enabled;
        if !enabled {
            self.guidance = None;
        }
    }

    /// Tells the editor how tall the terminal is, which bounds the guidance region to a part of
    /// it — never the whole screen (v0.7 §12.6, §9.5). `None` when nobody can say.
    pub fn set_height(&mut self, rows: Option<usize>) {
        self.guidance_rows = rows_for(rows);
    }

    /// Whether guidance is on the screen.
    #[must_use]
    pub fn guidance_visible(&self) -> bool {
        self.guidance.is_some()
    }

    /// Uses `highlighter` for the colours of the line being typed.
    #[must_use]
    pub fn with_highlighter(mut self, highlighter: impl Highlighter + 'static) -> Self {
        self.highlighter = Box::new(highlighter);
        self.refresh_highlight();
        self
    }

    /// Uses `completer` to answer Tab.
    #[must_use]
    pub fn with_completer(mut self, completer: impl Completer + 'static) -> Self {
        self.completer = Box::new(completer);
        self
    }

    /// Uses `keymap` instead of the default bindings.
    #[must_use]
    pub fn with_keymap(mut self, keymap: Keymap) -> Self {
        self.keymap = keymap;
        self
    }

    /// Shows `prompt` before the first line.
    #[must_use]
    pub fn with_prompt(mut self, prompt: impl Into<Prompt>) -> Self {
        self.prompt = prompt.into();
        self
    }

    /// The bindings in force.
    #[must_use]
    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// The bindings in force, for a configuration to change.
    pub fn keymap_mut(&mut self) -> &mut Keymap {
        &mut self.keymap
    }

    /// Sets the prompt shown before the first line.
    pub fn set_prompt(&mut self, prompt: impl Into<Prompt>) {
        self.prompt = prompt.into();
    }

    /// Sets the prompt shown before every line after the first.
    pub fn set_continuation_prompt(&mut self, prompt: impl Into<Prompt>) {
        self.continuation = prompt.into();
    }

    /// Replaces the history the editor recalls, oldest entry first.
    ///
    /// The editor holds the entries and nothing else: keeping, trimming and persisting them
    /// belongs to `ono-history` (spec §20).
    pub fn set_history(&mut self, entries: Vec<String>) {
        self.history = entries;
        self.navigation = None;
        self.search = None;
    }

    /// Appends one entry to the history the editor recalls.
    pub fn push_history(&mut self, entry: impl Into<String>) {
        self.history.push(entry.into());
        self.navigation = None;
    }

    /// Whether an incremental history search (Ctrl-R) is open.
    #[must_use]
    pub const fn searching(&self) -> bool {
        self.search.is_some()
    }

    /// The text being edited, newlines and all.
    #[must_use]
    pub fn line(&self) -> &str {
        self.buffer.text()
    }

    /// The cursor, as a byte offset into [`Editor::line`].
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.buffer.cursor()
    }

    /// Replaces the line being edited, putting the cursor at its end.
    pub fn set_line(&mut self, text: impl Into<String>) {
        self.buffer.set_text(text);
        self.navigation = None;
        self.search = None;
        self.clear_listing();
        self.completion_offered = false;
        self.refresh_highlight();
    }

    /// Starts a fresh, empty line.
    pub fn reset(&mut self) {
        self.set_line(String::new());
    }

    /// Feeds one key press to the editor and reports what the caller must do.
    pub fn feed(&mut self, key: KeyPress) -> Outcome {
        if self.search.is_some() {
            return self.feed_search(key);
        }
        let action = self
            .keymap
            .lookup(key)
            .or_else(|| key.insertable().map(EditAction::Insert));
        match action {
            Some(action) => self.apply(action),
            None => Outcome::Continue,
        }
    }

    /// Inserts pasted text at the cursor, as text: a newline in it is a line break of the
    /// statement being written, never a key that submits it (v0.7 §20.5, ADR-1145).
    ///
    /// The statement still follows the normal commit rules — Enter submits it when it is complete
    /// — so pasting a script does not run it line by line behind the user's back. Carriage
    /// returns become newlines, as a terminal's line discipline would have made them.
    pub fn paste(&mut self, text: &str) -> Outcome {
        self.clear_listing();
        self.completion_offered = false;
        let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
        self.buffer.insert_str(&normalised);
        self.refresh_highlight();
        Outcome::Continue
    }

    /// Renders the editor's state for a terminal `width` display cells across.
    ///
    /// The lines are soft-wrapped at `width` and the cursor is reported in display cells, so a
    /// caller places the real cursor without knowing anything about the characters before it.
    /// A destination that takes no colour receives a frame with no escape sequence at all,
    /// which is the non-TTY determinism spec §4.6 requires.
    #[must_use]
    pub fn frame(&self, width: usize, presentation: Presentation, theme: &Theme) -> Frame {
        let width = width.max(1);
        let search_prompt = self
            .search
            .as_ref()
            .map(|search| Prompt::plain(search.prompt_text()));
        let prompt = search_prompt.as_ref().unwrap_or(&self.prompt);
        let prompt_rendered = prompt.render(theme, presentation);
        let prompt_width = prompt.width();
        let continuation_rendered = self.continuation.render(theme, presentation);
        let continuation_width = self.continuation.width();

        let cursor = self.buffer.cursor();
        let mut rows = vec![RowDraft::new(prompt_rendered)];
        let mut column = prompt_width;
        let mut cursor_row = 0;
        let mut cursor_column = prompt_width;
        let mut cursor_placed = false;
        let mut span_index = 0;

        // By grapheme cluster, with the renderers' segmentation and width (v0.7 §20.3, §10.6).
        let mut next_offset = 0;
        for cluster in ono_render::graphemes(self.buffer.text()) {
            let offset = next_offset;
            next_offset += cluster.len();
            while span_index < self.highlight.len()
                && (self.highlight[span_index].0.end() as usize) <= offset
            {
                span_index += 1;
            }
            let token = self
                .highlight
                .get(span_index)
                .filter(|(span, _)| (span.start() as usize) <= offset)
                .map_or(Token::Foreground, |(_, token)| *token);

            let at_cursor =
                offset == cursor || (offset < cursor && cursor < offset + cluster.len());
            if cluster == "\n" {
                if at_cursor {
                    cursor_row = rows.len() - 1;
                    cursor_column = column;
                    cursor_placed = true;
                }
                rows.push(RowDraft::new(continuation_rendered.clone()));
                column = continuation_width;
                continue;
            }

            let (display, cells) = display_cluster(cluster);
            if column + cells > width && column > 0 {
                rows.push(RowDraft::new(String::new()));
                column = 0;
            }
            if at_cursor {
                cursor_row = rows.len() - 1;
                cursor_column = column;
                cursor_placed = true;
            }
            if let Some(row) = rows.last_mut() {
                row.push(&display, token);
            }
            column += cells;
        }
        if !cursor_placed {
            cursor_row = rows.len() - 1;
            cursor_column = column;
        }

        let mut lines: Vec<String> = rows
            .into_iter()
            .map(|row| row.finish(theme, presentation))
            .collect();
        if let Some(guidance) = &self.guidance {
            lines.extend(guidance.lines(self.guidance_rows, width, theme, presentation));
        }
        let documented = !self.listing_discovery
            && self
                .listing
                .iter()
                .any(|candidate| candidate.doc().is_some());
        let listed = if documented {
            described_lines(&self.listing, width)
        } else {
            let shown: Vec<String> = self
                .listing
                .iter()
                .map(|candidate| candidate.display().to_owned())
                .collect();
            candidate_lines(&shown, width)
        };
        for line in listed {
            lines.push(theme.paint(&line, Token::Foreground, presentation));
        }
        // v0.4.1 §36.2's marker: the set is partial, and the listing says so on a line of its
        // own that is never a candidate (issue #178).
        if self.listing_incomplete {
            lines.push(theme.paint(INCOMPLETE, Token::Dim, presentation));
        }
        Frame {
            lines,
            cursor_row,
            cursor_column,
        }
    }

    fn apply(&mut self, action: EditAction) -> Outcome {
        if self.guidance.is_some()
            && let Some(outcome) = self.guide(action)
        {
            return outcome;
        }
        if action != EditAction::Complete {
            self.clear_listing();
            self.completion_offered = false;
        }
        if action.changes_text()
            && !matches!(
                action,
                EditAction::HistoryPrevious
                    | EditAction::HistoryNext
                    | EditAction::HistoryPreviousUnanchored
                    | EditAction::HistoryNextUnanchored
            )
        {
            self.navigation = None;
        }

        let outcome = match action {
            EditAction::Insert(character) => {
                self.buffer.insert_char(character);
                Outcome::Continue
            }
            EditAction::MoveCharLeft => {
                self.buffer.move_left();
                Outcome::Continue
            }
            EditAction::MoveCharRight => {
                self.buffer.move_right();
                Outcome::Continue
            }
            EditAction::MoveWordLeft => {
                self.buffer.move_word_left();
                Outcome::Continue
            }
            EditAction::MoveWordRight => {
                self.buffer.move_word_right();
                Outcome::Continue
            }
            EditAction::MoveLineStart => {
                self.buffer.move_line_start();
                Outcome::Continue
            }
            EditAction::MoveLineEnd => {
                self.buffer.move_line_end();
                Outcome::Continue
            }
            EditAction::DeleteCharBackward => {
                self.buffer.delete_backward_char();
                Outcome::Continue
            }
            EditAction::DeleteCharForward => {
                self.buffer.delete_forward_char();
                Outcome::Continue
            }
            EditAction::DeleteCharForwardOrEndOfInput => {
                if self.buffer.is_empty() {
                    return Outcome::EndOfInput;
                }
                self.buffer.delete_forward_char();
                Outcome::Continue
            }
            EditAction::KillLineForward => {
                self.buffer.kill_line_forward();
                Outcome::Continue
            }
            EditAction::KillLineBackward => {
                self.buffer.kill_line_backward();
                Outcome::Continue
            }
            EditAction::KillWordBackward => {
                self.buffer.kill_word_backward();
                Outcome::Continue
            }
            EditAction::KillWordForward => {
                self.buffer.kill_word_forward();
                Outcome::Continue
            }
            EditAction::Yank => {
                self.buffer.yank();
                Outcome::Continue
            }
            EditAction::YankPop => {
                self.buffer.yank_pop();
                Outcome::Continue
            }
            EditAction::TransposeChars => {
                self.buffer.transpose_chars();
                Outcome::Continue
            }
            EditAction::UppercaseWord => {
                self.buffer.uppercase_word();
                Outcome::Continue
            }
            EditAction::LowercaseWord => {
                self.buffer.lowercase_word();
                Outcome::Continue
            }
            EditAction::CapitaliseWord => {
                self.buffer.capitalise_word();
                Outcome::Continue
            }
            EditAction::ClearScreen => Outcome::Redraw,
            EditAction::CancelLine => {
                if self.buffer.is_empty() {
                    return Outcome::Cancelled;
                }
                self.buffer.clear();
                Outcome::Continue
            }
            EditAction::Accept => {
                if self.highlighter.is_complete(self.buffer.text()) {
                    let submitted = self.buffer.text().to_owned();
                    self.buffer.clear();
                    Outcome::Submit(submitted)
                } else {
                    self.buffer.insert_char('\n');
                    Outcome::Continue
                }
            }
            EditAction::InsertNewline => {
                self.buffer.insert_char('\n');
                Outcome::Continue
            }
            EditAction::HistoryPrevious => {
                self.history_previous(true);
                Outcome::Continue
            }
            EditAction::HistoryNext => {
                self.history_next(true);
                Outcome::Continue
            }
            EditAction::HistoryPreviousUnanchored => {
                self.history_previous(false);
                Outcome::Continue
            }
            EditAction::HistoryNextUnanchored => {
                self.history_next(false);
                Outcome::Continue
            }
            EditAction::ReverseSearch => {
                self.navigation = None;
                self.start_search();
                Outcome::Continue
            }
            EditAction::Complete => self.complete(),
            // Nothing is shown to dismiss, page or step back through: the key does nothing, and
            // above all edits nothing (v0.7 §21.2).
            EditAction::Dismiss
            | EditAction::CompletePrevious
            | EditAction::GuidancePageUp
            | EditAction::GuidancePageDown => Outcome::Continue,
        };

        if action.changes_text() {
            self.refresh_highlight();
        }
        outcome
    }

    fn complete(&mut self) -> Outcome {
        let completion: Completion = self.ask();
        if completion.is_empty() {
            // A set with nothing in it, but facts about the command, is still worth the region on
            // the second Tab: the facts say why nothing is offered — a partial set's (ADR-1230),
            // or a session function's, which declares no option (ADR-1367).
            if self.guidance_enabled && !completion.facts.is_empty() {
                if self.completion_offered {
                    self.show(completion);
                } else {
                    self.clear_listing();
                    self.completion_offered = true;
                }
                return Outcome::Continue;
            }
            self.clear_listing();
            // Nothing yet is not nothing at all: a search a budget cut short before it found
            // anything says so, rather than looking like a word nothing completes (§36.2).
            self.listing_incomplete = completion.incomplete;
            self.completion_offered = false;
            return Outcome::Continue;
        }

        let start = completion.span.start() as usize;
        let end = (completion.span.end() as usize).max(start);

        // A lone candidate of a partial set is not the only answer, so it is offered like several
        // would be rather than taken (v0.4.1 §36.2).
        if let [only] = completion.candidates.as_slice()
            && !completion.incomplete
        {
            let candidate = only.text().to_owned();
            self.buffer.replace_range(start..end, &candidate);
            self.clear_listing();
            self.completion_offered = false;
            return Outcome::Continue;
        }

        // A discovery listing is shown as soon as it is offered: it is what the user asked for,
        // not a hint that more typing would resolve. The word is still extended as far as the
        // candidates agree, so Tab does both jobs at once.
        if completion.discovery {
            let prefix = completion.common_prefix().to_owned();
            if prefix.len() > end - start {
                self.buffer.replace_range(start..end, &prefix);
            }
            self.show(completion);
            self.completion_offered = true;
            return Outcome::Continue;
        }

        if self.completion_offered {
            // v0.4.1 §36.2's marker: the set is partial, and the listing says so on a line of
            // its own that is never a candidate (issue #178).
            self.show(completion);
            return Outcome::Continue;
        }

        let prefix = completion.common_prefix().to_owned();
        if prefix.len() > end - start {
            self.buffer.replace_range(start..end, &prefix);
        }
        self.clear_listing();
        self.completion_offered = true;
        Outcome::Continue
    }

    /// Asks the completer about the word under the cursor, and traces that it asked (v0.7 §34.2):
    /// counts and flags only — never a candidate or the line (§34.3, ADR-1268).
    fn ask(&self) -> Completion {
        let completion = self
            .completer
            .complete(self.buffer.text(), self.buffer.cursor());
        ono_core::trace::event(
            "presentation.completion_request",
            &[
                (
                    "candidates",
                    Field::Count(completion.candidates.len() as u64),
                ),
                ("incomplete", Field::Flag(completion.incomplete)),
                ("discovery", Field::Flag(completion.discovery)),
                ("facts", Field::Count(completion.facts.len() as u64)),
            ],
        );
        completion
    }

    /// Asks the completer again for the word under the cursor and shows its answer, or hides the
    /// guidance when there is none (ADR-1228).
    fn ask_again(&mut self) {
        let completion = self.ask();
        if completion.is_empty() {
            self.guidance = None;
            self.completion_offered = false;
            return;
        }
        self.show(completion);
        self.completion_offered = true;
    }

    /// Tab on a word that is already its one candidate: what the completer answers for it now — the
    /// inside of `src/` — inserted when it is one whole candidate, and shown otherwise, with the
    /// word extended as far as the candidates agree (ADR-1228).
    fn descend(&mut self) -> Outcome {
        self.guidance = None;
        let completion: Completion = self.ask();
        if completion.is_empty() {
            self.completion_offered = false;
            return Outcome::Continue;
        }
        let start = completion.span.start() as usize;
        let end = (completion.span.end() as usize).max(start);
        if let [only] = completion.candidates.as_slice()
            && !completion.incomplete
        {
            let candidate = only.text().to_owned();
            self.buffer.replace_range(start..end, &candidate);
            self.completion_offered = false;
            self.refresh_highlight();
            return Outcome::Continue;
        }
        let prefix = completion.common_prefix().to_owned();
        if !completion.incomplete && prefix.len() > end - start {
            self.buffer.replace_range(start..end, &prefix);
            self.refresh_highlight();
        }
        self.show(completion);
        self.completion_offered = true;
        Outcome::Continue
    }

    /// Shows `completion`: as the Guidance Surface when guidance is on, as v0.6's listing when it
    /// is off. The candidates are the same either way (ADR-1137).
    fn show(&mut self, completion: Completion) {
        if self.guidance_enabled {
            ono_core::trace::event(
                "presentation.guidance_request",
                &[
                    (
                        "candidates",
                        Field::Count(completion.candidates.len() as u64),
                    ),
                    ("facts", Field::Count(completion.facts.len() as u64)),
                    ("rows", Field::Count(self.guidance_rows as u64)),
                ],
            );
            self.listing.clear();
            self.listing_discovery = false;
            self.listing_incomplete = false;
            self.guidance = Some(Guidance::new(completion, self.buffer.text()));
        } else {
            self.listing_discovery = completion.discovery;
            self.listing_incomplete = completion.incomplete;
            self.listing = completion.candidates;
        }
    }

    /// What a key does while guidance is shown (v0.7 §21.2), or `None` when it does what it
    /// always does — after the guidance has been hidden.
    ///
    /// Tab and Shift-Tab step through the candidates and Page Down and Page Up turn the page;
    /// Enter on a highlighted candidate inserts it and nothing else — the line is not run;
    /// Escape hides the guidance and edits nothing; a character that keeps the word narrows the
    /// candidates; Ctrl-C keeps its meaning, and any other key hides the guidance first.
    fn guide(&mut self, action: EditAction) -> Option<Outcome> {
        let page = self
            .guidance
            .as_ref()
            .map_or(1, |guidance| guidance.page(self.guidance_rows));
        let guidance = self.guidance.as_mut()?;
        match action {
            EditAction::Complete => {
                let cursor = self.buffer.cursor();
                match guidance.tab_completion(self.buffer.text(), cursor) {
                    Some((text, whole)) => {
                        let start = guidance.start();
                        self.buffer.replace_range(start..cursor.max(start), &text);
                        let mut kept = self.guidance.take();
                        if !whole
                            && let Some(guidance) = kept.as_mut()
                            && guidance.refilter(self.buffer.text(), self.buffer.cursor())
                        {
                            self.guidance = kept;
                        } else {
                            self.completion_offered = false;
                        }
                        self.navigation = None;
                        self.refresh_highlight();
                    }
                    // The word is already the one candidate there is: Tab goes into it, as the
                    // completer answers for it now, rather than highlighting it (ADR-1228).
                    None if guidance.is_lone_match(self.buffer.text(), cursor) => {
                        return Some(self.descend());
                    }
                    None => guidance.next(page),
                }
                Some(Outcome::Continue)
            }
            EditAction::CompletePrevious => {
                guidance.previous(page);
                Some(Outcome::Continue)
            }
            EditAction::GuidancePageDown => {
                guidance.turn(page, true);
                Some(Outcome::Continue)
            }
            EditAction::GuidancePageUp => {
                guidance.turn(page, false);
                Some(Outcome::Continue)
            }
            EditAction::Dismiss => {
                self.guidance = None;
                self.completion_offered = false;
                Some(Outcome::Continue)
            }
            EditAction::Accept => {
                let chosen = guidance.selected()?.text().to_owned();
                let start = guidance.start();
                let end = self.buffer.cursor().max(start);
                self.buffer.replace_range(start..end, &chosen);
                self.guidance = None;
                self.completion_offered = false;
                self.navigation = None;
                self.refresh_highlight();
                Some(Outcome::Continue)
            }
            EditAction::Insert(_) | EditAction::DeleteCharBackward => {
                let narrowing = matches!(action, EditAction::Insert(_));
                let kept = self.guidance.take();
                let outcome = self.apply(action);
                if let Some(mut guidance) = kept
                    && guidance.describes(self.buffer.text(), self.buffer.cursor())
                {
                    // A character typed over the whole set narrows it; the set in hand is not the
                    // answer after Backspace, or over a partial set, so the completer is asked
                    // again (v0.7 §40.5, ADR-1228).
                    if narrowing && !guidance.is_incomplete() {
                        if guidance.refilter(self.buffer.text(), self.buffer.cursor()) {
                            self.guidance = Some(guidance);
                            self.completion_offered = true;
                        }
                    } else {
                        self.ask_again();
                    }
                }
                Some(outcome)
            }
            _ => {
                self.guidance = None;
                None
            }
        }
    }

    /// Steps to the previous entry. An anchored step takes only an entry that starts with what
    /// had been typed when the walk began; an unanchored one takes any (ADR-0564).
    fn history_previous(&mut self, anchored: bool) {
        let (anchor, saved, index) = match self.navigation.take() {
            Some(navigation) => (navigation.anchor, navigation.saved, navigation.index),
            None => {
                let text = self.buffer.text();
                let anchor = text.get(..self.buffer.cursor()).unwrap_or("").to_owned();
                (anchor, text.to_owned(), None)
            }
        };
        let end = index.unwrap_or(self.history.len());
        let found = self
            .history
            .get(..end)
            .unwrap_or(&[])
            .iter()
            .rposition(|entry| !anchored || entry.starts_with(&anchor));
        let index = match found {
            Some(position) => {
                if let Some(entry) = self.history.get(position) {
                    let entry = entry.clone();
                    self.buffer.set_text(entry);
                }
                Some(position)
            }
            None => index,
        };
        self.navigation = Some(HistoryNav {
            anchor,
            saved,
            index,
        });
    }

    fn history_next(&mut self, anchored: bool) {
        let Some(navigation) = self.navigation.take() else {
            return;
        };
        let HistoryNav {
            anchor,
            saved,
            index,
        } = navigation;
        let Some(current) = index else {
            self.navigation = Some(HistoryNav {
                anchor,
                saved,
                index,
            });
            return;
        };
        let found = self
            .history
            .iter()
            .enumerate()
            .skip(current + 1)
            .find(|(_, entry)| !anchored || entry.starts_with(&anchor))
            .map(|(position, _)| position);
        match found {
            Some(position) => {
                if let Some(entry) = self.history.get(position) {
                    let entry = entry.clone();
                    self.buffer.set_text(entry);
                }
                self.navigation = Some(HistoryNav {
                    anchor,
                    saved,
                    index: Some(position),
                });
            }
            None => {
                self.buffer.set_text(saved);
                self.navigation = None;
            }
        }
    }

    fn start_search(&mut self) {
        match self.search.as_ref().map(|search| search.index) {
            Some(index) => {
                let end = index.unwrap_or(self.history.len());
                self.search_within(end);
            }
            None => {
                self.search = Some(SearchState {
                    query: String::new(),
                    index: None,
                    origin: self.buffer.text().to_owned(),
                    origin_cursor: self.buffer.cursor(),
                    found: true,
                });
            }
        }
    }

    fn feed_search(&mut self, key: KeyPress) -> Outcome {
        match self.keymap.lookup(key) {
            Some(EditAction::ReverseSearch) => {
                self.start_search();
                Outcome::Continue
            }
            Some(EditAction::CancelLine) => {
                self.abandon_search();
                Outcome::Continue
            }
            Some(EditAction::DeleteCharBackward) => {
                self.search_backspace();
                Outcome::Continue
            }
            Some(action) => {
                self.search = None;
                self.apply(action)
            }
            None => match key.insertable() {
                Some(character) => {
                    self.search_push(character);
                    Outcome::Continue
                }
                None => {
                    self.search = None;
                    Outcome::Continue
                }
            },
        }
    }

    fn search_push(&mut self, character: char) {
        let end = match self.search.as_mut() {
            Some(search) => {
                search.query.push(character);
                search.index.map_or(self.history.len(), |index| index + 1)
            }
            None => return,
        };
        self.search_within(end);
    }

    fn search_backspace(&mut self) {
        let empty = match self.search.as_mut() {
            Some(search) => {
                search.query.pop();
                search.query.is_empty()
            }
            None => return,
        };
        if empty {
            if let Some(search) = self.search.as_mut() {
                search.index = None;
                search.found = true;
                let origin = search.origin.clone();
                let origin_cursor = search.origin_cursor;
                self.buffer.set_text(origin);
                self.buffer.set_cursor(origin_cursor);
                self.refresh_highlight();
            }
            return;
        }
        self.search_within(self.history.len());
    }

    /// Searches `history[..end]` for the newest entry containing the query.
    fn search_within(&mut self, end: usize) {
        let Some(query) = self.search.as_ref().map(|search| search.query.clone()) else {
            return;
        };
        if query.is_empty() {
            return;
        }
        let found = self
            .history
            .get(..end.min(self.history.len()))
            .unwrap_or(&[])
            .iter()
            .rposition(|entry| entry.contains(&query));
        match found {
            Some(position) => {
                let entry = self.history.get(position).cloned().unwrap_or_default();
                let at = entry.find(&query).unwrap_or(0);
                self.buffer.set_text(entry);
                self.buffer.set_cursor(at);
                self.refresh_highlight();
                if let Some(search) = self.search.as_mut() {
                    search.index = Some(position);
                    search.found = true;
                }
            }
            None => {
                if let Some(search) = self.search.as_mut() {
                    search.found = false;
                }
            }
        }
    }

    fn abandon_search(&mut self) {
        if let Some(search) = self.search.take() {
            self.buffer.set_text(search.origin);
            self.buffer.set_cursor(search.origin_cursor);
            self.refresh_highlight();
        }
    }

    fn refresh_highlight(&mut self) {
        self.highlight = self.highlighter.highlight(self.buffer.text());
        self.highlight
            .sort_by_key(|(span, _)| (span.start(), span.end()));
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}
