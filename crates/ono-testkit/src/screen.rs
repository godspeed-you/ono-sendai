//! A small terminal model for pseudo-terminal tests: what a person would see on the screen and in
//! the scrollback after a program wrote its bytes (v0.7 §10.4, §10.5, §33.4).
//!
//! A PTY test that searches the raw byte stream can say that a sequence was written; it cannot say
//! whether the rows a listing occupied were cleared before the command's output arrived, or whether
//! a line was overwritten. Those are facts about the screen, so this replays the bytes onto one.
//! It knows the sequences the shell's editor and renderers use — cursor movement, line and region
//! clears, carriage return, line feed with scrolling, and auto-wrap — and the ones a multiplexer
//! redraws with — a scroll region, scrolling within it, inserting and deleting lines and cells, a
//! saved cursor and reverse index — and ignores colour, modes and operating-system commands, which
//! change nothing a person reads.

use unicode_width::UnicodeWidthChar;

/// A screen of `rows` × `columns` cells with the lines scrolled off its top kept in order.
#[derive(Debug, Clone)]
pub struct Screen {
    rows: usize,
    columns: usize,
    cells: Vec<Vec<char>>,
    row: usize,
    column: usize,
    /// The cursor stands past the last column; the next printable character wraps first.
    pending_wrap: bool,
    scrollback: Vec<String>,
    /// Bytes of an escape sequence not complete yet, carried into the next `feed`.
    partial: String,
    /// The scroll region's first and last row (`ESC [ top ; bottom r`), the whole screen by default.
    top: usize,
    bottom: usize,
    /// The cursor `ESC 7` saved, for `ESC 8`.
    saved: (usize, usize),
    /// The main screen and its cursor while the alternate screen is shown (`ESC [ ? 1049 h`).
    main: Option<(Vec<Vec<char>>, (usize, usize))>,
}

/// A cell nobody has written, or one a clear emptied.
const BLANK: char = ' ';
/// The second cell of a double-width character.
const CONTINUATION: char = '\0';

impl Screen {
    /// An empty screen.
    #[must_use]
    pub fn new(rows: usize, columns: usize) -> Self {
        Self {
            rows: rows.max(1),
            columns: columns.max(1),
            cells: vec![vec![BLANK; columns.max(1)]; rows.max(1)],
            row: 0,
            column: 0,
            pending_wrap: false,
            scrollback: Vec::new(),
            partial: String::new(),
            top: 0,
            bottom: rows.max(1) - 1,
            saved: (0, 0),
            main: None,
        }
    }

    /// Whether the alternate screen is shown (`ESC [ ? 1049 h` without its `l`).
    #[must_use]
    pub const fn alternate(&self) -> bool {
        self.main.is_some()
    }

    /// Replays `text` onto the screen and returns what the terminal would answer: a cursor
    /// position report for every `ESC [ 6 n` it asked.
    pub fn feed(&mut self, text: &str) -> String {
        let mut answers = String::new();
        let mut input: String = std::mem::take(&mut self.partial);
        input.push_str(text);
        let chars: Vec<char> = input.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let character = chars[at];
            match character {
                '\u{1b}' => match self.escape(&chars[at..], &mut answers) {
                    Some(length) => at += length,
                    None => {
                        self.partial = chars[at..].iter().collect();
                        return answers;
                    }
                },
                '\r' => {
                    self.column = 0;
                    self.pending_wrap = false;
                    at += 1;
                }
                '\n' => {
                    self.line_feed();
                    at += 1;
                }
                '\u{8}' => {
                    self.column = self.column.saturating_sub(1);
                    self.pending_wrap = false;
                    at += 1;
                }
                '\u{7}' => at += 1,
                other => {
                    self.print(other);
                    at += 1;
                }
            }
        }
        answers
    }

    /// Resizes the screen as a terminal does when its window changes, without reflowing text: a
    /// screen that gets shorter keeps the cursor's row on it by moving the rows above into the
    /// scrollback, and drops the rows below the cursor that no longer fit; a narrower one cuts
    /// every row at its new width.
    pub fn resize(&mut self, rows: usize, columns: usize) {
        let rows = rows.max(1);
        let columns = columns.max(1);
        if self.row >= rows {
            let lost = self.row + 1 - rows;
            for top in self.cells.drain(..lost) {
                self.scrollback.push(render(&top));
            }
            self.row -= lost;
        }
        self.cells.truncate(rows);
        while self.cells.len() < rows {
            self.cells.push(vec![BLANK; columns]);
        }
        for row in &mut self.cells {
            row.resize(columns, BLANK);
        }
        // The main screen kept behind the alternate one changes size with the terminal too.
        if let Some((main, (row, column))) = self.main.as_mut() {
            main.truncate(rows);
            while main.len() < rows {
                main.push(vec![BLANK; columns]);
            }
            for line in main.iter_mut() {
                line.resize(columns, BLANK);
            }
            *row = (*row).min(rows - 1);
            *column = (*column).min(columns - 1);
        }
        self.rows = rows;
        self.columns = columns;
        self.column = self.column.min(columns - 1);
        self.pending_wrap = false;
        self.top = 0;
        self.bottom = rows - 1;
    }

    /// The visible rows, trailing blanks trimmed, trailing empty rows dropped.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.cells.iter().map(|row| render(row)).collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    }

    /// The visible rows as one text, a newline between rows.
    #[must_use]
    pub fn text(&self) -> String {
        self.lines().join("\n")
    }

    /// The rows scrolled off the top, oldest first.
    #[must_use]
    pub fn scrollback(&self) -> &[String] {
        &self.scrollback
    }

    /// Everything a person could scroll through: the scrollback, then the visible rows.
    #[must_use]
    pub fn history(&self) -> Vec<String> {
        let mut all = self.scrollback.clone();
        all.extend(self.lines());
        all
    }

    /// The row the cursor stands on, from the top of the visible screen.
    #[must_use]
    pub fn cursor_row(&self) -> usize {
        self.row
    }

    /// The column the cursor stands in, counted in cells from the left edge.
    #[must_use]
    pub fn cursor_column(&self) -> usize {
        self.column
    }

    /// The text of the row the cursor stands on.
    #[must_use]
    pub fn cursor_line(&self) -> String {
        render(&self.cells[self.row])
    }

    fn print(&mut self, character: char) {
        let width = character.width().unwrap_or(0);
        if width == 0 {
            return;
        }
        if self.pending_wrap || self.column + width > self.columns {
            self.column = 0;
            self.line_feed();
        }
        self.cells[self.row][self.column] = character;
        if width == 2 && self.column + 1 < self.columns {
            self.cells[self.row][self.column + 1] = CONTINUATION;
        }
        self.column += width;
        if self.column >= self.columns {
            self.column = self.columns - 1;
            self.pending_wrap = true;
        }
    }

    fn line_feed(&mut self) {
        self.pending_wrap = false;
        if self.row == self.bottom {
            self.scroll_up(1);
        } else if self.row + 1 < self.rows {
            self.row += 1;
        }
    }

    /// Scrolls the region up by `count` lines: its top rows leave it — into the scrollback when the
    /// region starts at the top of the screen, as a terminal keeps them — and blank rows enter at
    /// its bottom.
    fn scroll_up(&mut self, count: usize) {
        for _ in 0..count.min(self.bottom + 1 - self.top) {
            let gone = self.cells.remove(self.top);
            if self.top == 0 {
                self.scrollback.push(render(&gone));
            }
            self.cells.insert(self.bottom, vec![BLANK; self.columns]);
        }
    }

    /// Scrolls the region down by `count` lines: blank rows enter at its top.
    fn scroll_down(&mut self, count: usize) {
        for _ in 0..count.min(self.bottom + 1 - self.top) {
            self.cells.remove(self.bottom);
            self.cells.insert(self.top, vec![BLANK; self.columns]);
        }
    }

    /// Interprets the escape sequence at the start of `chars`; its length, or `None` when it is
    /// not complete yet.
    fn escape(&mut self, chars: &[char], answers: &mut String) -> Option<usize> {
        let kind = *chars.get(1)?;
        match kind {
            '[' => {
                let mut end = 2;
                while let Some(&character) = chars.get(end) {
                    if ('\u{40}'..='\u{7e}').contains(&character) {
                        let parameters: String = chars[2..end].iter().collect();
                        self.control(&parameters, character, answers);
                        return Some(end + 1);
                    }
                    end += 1;
                }
                None
            }
            ']' | 'P' | '_' | '^' => {
                // An operating-system command or a string: up to BEL or ST.
                let mut end = 2;
                while let Some(&character) = chars.get(end) {
                    if character == '\u{7}' {
                        return Some(end + 1);
                    }
                    if character == '\u{1b}' && chars.get(end + 1) == Some(&'\\') {
                        return Some(end + 2);
                    }
                    end += 1;
                }
                None
            }
            '(' | ')' => chars.get(2).map(|_| 3),
            '7' => {
                self.saved = (self.row, self.column);
                Some(2)
            }
            '8' => {
                (self.row, self.column) = self.saved;
                self.pending_wrap = false;
                Some(2)
            }
            'M' => {
                // Reverse index: up a row, or the region down one at its top.
                if self.row == self.top {
                    self.scroll_down(1);
                } else {
                    self.row = self.row.saturating_sub(1);
                }
                Some(2)
            }
            'D' => {
                self.line_feed();
                Some(2)
            }
            'E' => {
                self.column = 0;
                self.line_feed();
                Some(2)
            }
            _ => Some(2),
        }
    }

    fn control(&mut self, parameters: &str, command: char, answers: &mut String) {
        // The alternate screen (v0.8 §13.3, §15): entering saves the main screen and its cursor
        // and shows a blank one; leaving brings them back, as xterm's mode 1049 does.
        if parameters == "?1049" && command == 'h' && self.main.is_none() {
            let blank = vec![vec![BLANK; self.columns]; self.rows];
            let main = std::mem::replace(&mut self.cells, blank);
            self.main = Some((main, (self.row, self.column)));
            self.pending_wrap = false;
            return;
        }
        if parameters == "?1049" && command == 'l' {
            if let Some((main, (row, column))) = self.main.take() {
                self.cells = main;
                self.row = row.min(self.rows - 1);
                self.column = column.min(self.columns - 1);
                self.pending_wrap = false;
            }
            return;
        }
        if parameters.starts_with('?') || parameters.starts_with('>') {
            return;
        }
        let numbers: Vec<usize> = parameters
            .split(';')
            .map(|part| part.parse().unwrap_or(0))
            .collect();
        let first = numbers.first().copied().unwrap_or(0);
        let count = first.max(1);
        self.pending_wrap = false;
        match command {
            'A' => self.row = self.row.saturating_sub(count),
            'B' => self.row = (self.row + count).min(self.rows - 1),
            'C' => self.column = (self.column + count).min(self.columns - 1),
            'D' => self.column = self.column.saturating_sub(count),
            'E' => {
                self.row = (self.row + count).min(self.rows - 1);
                self.column = 0;
            }
            'F' => {
                self.row = self.row.saturating_sub(count);
                self.column = 0;
            }
            'G' => self.column = (count - 1).min(self.columns - 1),
            'H' | 'f' => {
                self.row = (count - 1).min(self.rows - 1);
                let column = numbers.get(1).copied().unwrap_or(0).max(1);
                self.column = (column - 1).min(self.columns - 1);
            }
            'J' => match first {
                0 => {
                    self.clear_line_from(self.row, self.column);
                    for row in self.row + 1..self.rows {
                        self.clear_line_from(row, 0);
                    }
                }
                1 => {
                    for row in 0..self.row {
                        self.clear_line_from(row, 0);
                    }
                    for column in 0..=self.column.min(self.columns - 1) {
                        self.cells[self.row][column] = BLANK;
                    }
                }
                _ => {
                    for row in 0..self.rows {
                        self.clear_line_from(row, 0);
                    }
                }
            },
            'K' => match first {
                0 => self.clear_line_from(self.row, self.column),
                1 => {
                    for column in 0..=self.column.min(self.columns - 1) {
                        self.cells[self.row][column] = BLANK;
                    }
                }
                _ => self.clear_line_from(self.row, 0),
            },
            'n' if first == 6 => {
                answers.push_str(&format!("\u{1b}[{};{}R", self.row + 1, self.column + 1));
            }
            'd' => self.row = (count - 1).min(self.rows - 1),
            'r' => {
                let bottom = numbers.get(1).copied().filter(|row| *row > 0);
                let bottom = bottom.unwrap_or(self.rows).min(self.rows) - 1;
                let top = count - 1;
                if top < bottom {
                    self.top = top;
                    self.bottom = bottom;
                } else {
                    self.top = 0;
                    self.bottom = self.rows - 1;
                }
                self.row = 0;
                self.column = 0;
            }
            'S' => self.scroll_up(count),
            'T' => self.scroll_down(count),
            'L' | 'M' if (self.top..=self.bottom).contains(&self.row) => {
                // Insert or delete lines at the cursor: the rows between it and the region's
                // bottom move down or up.
                for _ in 0..count.min(self.bottom + 1 - self.row) {
                    if command == 'L' {
                        self.cells.remove(self.bottom);
                        self.cells.insert(self.row, vec![BLANK; self.columns]);
                    } else {
                        self.cells.remove(self.row);
                        self.cells.insert(self.bottom, vec![BLANK; self.columns]);
                    }
                }
                self.column = 0;
            }
            '@' => {
                let row = &mut self.cells[self.row];
                for _ in 0..count.min(self.columns - self.column) {
                    row.pop();
                    row.insert(self.column, BLANK);
                }
            }
            'P' => {
                let row = &mut self.cells[self.row];
                for _ in 0..count.min(self.columns - self.column) {
                    row.remove(self.column);
                    row.push(BLANK);
                }
            }
            'X' => {
                let end = (self.column + count).min(self.columns);
                for cell in &mut self.cells[self.row][self.column..end] {
                    *cell = BLANK;
                }
            }
            _ => {}
        }
    }

    fn clear_line_from(&mut self, row: usize, column: usize) {
        for cell in self.cells[row].iter_mut().skip(column) {
            *cell = BLANK;
        }
    }
}

fn render(row: &[char]) -> String {
    let text: String = row.iter().filter(|cell| **cell != CONTINUATION).collect();
    text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_clear_what_a_frame_repaints_over() {
        let mut screen = Screen::new(5, 20);
        screen.feed("> get pro\r\nprocess  procfs\u{1b}[1F\u{1b}[10G");
        screen.feed("\u{1b}[1G\u{1b}[J> get process\r\n");
        assert_eq!(screen.lines(), vec!["> get process".to_owned()]);
    }

    #[test]
    fn should_keep_what_scrolls_off_the_top() {
        let mut screen = Screen::new(2, 10);
        screen.feed("one\r\ntwo\r\nthree");
        assert_eq!(screen.scrollback(), ["one".to_owned()]);
        assert_eq!(screen.lines(), vec!["two".to_owned(), "three".to_owned()]);
    }

    #[test]
    fn should_answer_a_cursor_position_question() {
        let mut screen = Screen::new(5, 20);
        assert_eq!(screen.feed("ab\u{1b}[6n"), "\u{1b}[1;3R");
    }

    #[test]
    fn should_scroll_only_the_region_a_multiplexer_sets() {
        // tmux clears below a line by scrolling a region up rather than erasing it.
        let mut screen = Screen::new(5, 20);
        screen.feed("> line\r\none\r\ntwo\r\nthree\r\nstatus");
        screen.feed("\u{1b}[2;4r\u{1b}[3S\u{1b}[1;5r\u{1b}[1;7H");
        assert_eq!(
            screen.lines(),
            vec![
                "> line".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                "status".to_owned()
            ]
        );
        assert!(
            screen.scrollback().is_empty(),
            "a region below the top keeps nothing"
        );
    }

    #[test]
    fn should_insert_and_delete_lines_and_cells_where_the_cursor_stands() {
        let mut screen = Screen::new(4, 10);
        screen.feed("a\r\nb\r\nc\r\nd\u{1b}[2;1H\u{1b}[L");
        assert_eq!(screen.lines(), vec!["a", "", "b", "c"]);
        screen.feed("\u{1b}[M\u{1b}[M");
        assert_eq!(screen.lines(), vec!["a", "c"]);
        screen.feed("\u{1b}[1;1Hxyz\u{1b}[1;2H\u{1b}[P");
        assert_eq!(screen.lines()[0], "xz");
        screen.feed("\u{1b}[@\u{1b}[1X");
        assert_eq!(screen.lines()[0], "x z");
    }

    #[test]
    fn should_return_to_the_saved_cursor_and_index_in_reverse() {
        let mut screen = Screen::new(3, 10);
        screen.feed("one\u{1b}7\r\ntwo\u{1b}8!\u{1b}[1;1H\u{1b}Mtop");
        assert_eq!(screen.lines(), vec!["top", "one!", "two"]);
    }

    #[test]
    fn should_wrap_at_the_last_column() {
        let mut screen = Screen::new(3, 4);
        screen.feed("abcdef");
        assert_eq!(screen.lines(), vec!["abcd".to_owned(), "ef".to_owned()]);
    }
}
