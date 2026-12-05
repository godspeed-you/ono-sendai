//! The logical screen: one row of painted text per terminal row, the frame last written, and the
//! writes that bring the terminal from one to the other (v0.8 §18; ADR-1452).
//!
//! A row is text that has passed the v0.7 sanitiser, painted by the v0.7 theme: its only escape
//! sequences are the theme's own SGR switches. [`fit`] places such text into an exact number of
//! cells — the one width function, `ono_render::grapheme_width` (§19.5) — and drops any other escape
//! it meets, so even a row that bypassed the sanitiser cannot move the cursor (§18.6).
//!
//! The previous frame is a presentation cache, never history (§18.1). A full redraw is always
//! possible: [`Screen::invalidate`] forgets it, and the next [`Screen::flush`] writes every row
//! (§18.2, §33.3). Otherwise only the rows that differ are written (§18.3), and a row that is
//! written is written whole, so no cell of an earlier frame can survive on it.

use std::io::{self, Write};

/// A rectangle of cells: column, row, width, height, all from the screen's top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// The leftmost column.
    pub x: u16,
    /// The top row.
    pub y: u16,
    /// How many columns.
    pub width: u16,
    /// How many rows.
    pub height: u16,
}

impl Rect {
    /// A rectangle.
    #[must_use]
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Whether the rectangle holds no cell.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// `text` — sanitised, perhaps painted — as exactly `width` cells: cut at a grapheme boundary or
/// padded with spaces, with the paint switched off at the end when any was on.
///
/// An SGR sequence (`ESC [ … m`) is kept and takes no cell; any other escape sequence or control
/// character is dropped, so a row can never carry a cursor movement, a title or a clipboard write
/// onto the screen.
#[must_use]
pub fn fit(text: &str, width: usize) -> String {
    // What the terminal will draw is the text without its controls and escapes, and two
    // characters a dropped control stood between can join there (a family emoji around a
    // zero-width joiner, a flag's two halves): so the text is cleaned first and measured whole,
    // and each SGR sequence is written at the cluster boundary at or after where it stood.
    let mut visible = String::with_capacity(text.len());
    let mut paints: Vec<(usize, &str)> = Vec::new();
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        if character == '\x1b' {
            let (sequence, remainder) = escape_sequence(&rest[1..]);
            if let Some(sgr) = sequence {
                paints.push((visible.len(), sgr));
            }
            rest = remainder;
            continue;
        }
        rest = &rest[character.len_utf8()..];
        if !character.is_control() {
            visible.push(character);
        }
    }
    let mut out = String::with_capacity(visible.len().min(width * 4) + 8);
    let mut used = 0usize;
    let mut painted = false;
    let mut paints = paints.into_iter().peekable();
    let mut offset = 0usize;
    let mut cut = false;
    for cluster in ono_render::graphemes(&visible) {
        while let Some((_, sgr)) = paints.next_if(|(at, _)| *at <= offset) {
            out.push('\x1b');
            out.push_str(sgr);
            painted = !sgr.ends_with("[0m") && sgr != "[m";
        }
        let cells = ono_render::grapheme_width(cluster);
        offset += cluster.len();
        if cells == 0 && used == 0 {
            // A mark with nothing of this text before it would join whatever the row holds
            // to the left.
            continue;
        }
        if used + cells > width {
            cut = true;
            break;
        }
        out.push_str(standalone(cluster));
        used += cells;
    }
    if !cut {
        for (_, sgr) in paints {
            out.push('\x1b');
            out.push_str(sgr);
            painted = !sgr.ends_with("[0m") && sgr != "[m";
        }
    }
    if painted {
        out.push_str("\x1b[0m");
    }
    for _ in used..width {
        out.push(' ');
    }
    out
}

/// `cluster` without a zero-width joiner at its end: within one text a joiner there joins
/// nothing (the next character would be in the cluster), but on a row the next segment's first
/// character could join it, and a family emoji would take two cells where four were counted.
fn standalone(cluster: &str) -> &str {
    cluster.trim_end_matches('\u{200d}')
}

/// After an `ESC`: the SGR sequence it opens (`[…m`, returned without the `ESC`) or `None` for
/// anything else, and the text after the whole sequence.
fn escape_sequence(after: &str) -> (Option<&str>, &str) {
    let Some(body) = after.strip_prefix('[') else {
        // A lone escape or a non-CSI sequence: drop the escape and one following character.
        let skip = after.chars().next().map_or(0, char::len_utf8);
        return (None, &after[skip..]);
    };
    let end = body
        .char_indices()
        .find(|(_, c)| ('\u{40}'..='\u{7e}').contains(c));
    match end {
        Some((at, 'm')) if body[..at].chars().all(|c| c.is_ascii_digit() || c == ';') => {
            (Some(&after[..at + 2]), &body[at + 1..])
        }
        Some((at, c)) => (None, &body[at + c.len_utf8()..]),
        None => (None, ""),
    }
}

/// One stretch of a row: where it starts, how many cells it covers, and its text fitted to them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    x: u16,
    width: u16,
    text: String,
}

/// The screen the host draws: the frame being built, the frame last written, and the geometry.
#[derive(Debug, Default)]
pub struct Screen {
    width: u16,
    height: u16,
    rows: Vec<Vec<Segment>>,
    written: Vec<Option<String>>,
    /// Bytes the last flush wrote, for the damage measurement of §40.7.
    last_bytes: usize,
    /// Whether a row this screen wrote carried paint. Until one has, the screen writes no
    /// attribute reset of its own either: a view drawn without colour reaches the terminal
    /// without a single SGR sequence (v0.7 §29.1).
    painted: bool,
}

impl Screen {
    /// A screen of `width` × `height` cells, nothing written yet.
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        let mut screen = Self::default();
        screen.resize(width, height);
        screen
    }

    /// The screen's width in cells.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// The screen's height in rows.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// The whole screen as a rectangle.
    #[must_use]
    pub const fn area(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Takes a new geometry. Everything written before is forgotten, since a resized terminal
    /// may have reflowed it (§19.2).
    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        self.rows = vec![Vec::new(); usize::from(height)];
        self.written = vec![None; usize::from(height)];
    }

    /// Forgets what the terminal shows, so the next flush rewrites every row (§33.3).
    pub fn invalidate(&mut self) {
        self.written.iter_mut().for_each(|row| *row = None);
    }

    /// Blanks the frame being built.
    pub fn clear(&mut self) {
        self.rows.iter_mut().for_each(Vec::clear);
    }

    /// Places `lines` into `area`, one per row, each fitted to the area's width; rows of the area
    /// without a line are blanked. Text outside the screen is dropped.
    pub fn put(&mut self, area: Rect, lines: &[String]) {
        for offset in 0..area.height {
            let line = lines.get(usize::from(offset)).map_or("", String::as_str);
            self.put_line(area.x, area.y.saturating_add(offset), area.width, line);
        }
    }

    /// Places one line at column `x` of row `y`, fitted to `width` cells, over whatever stood
    /// there.
    pub fn put_line(&mut self, x: u16, y: u16, width: u16, line: &str) {
        let screen_width = self.width;
        let Some(row) = self.rows.get_mut(usize::from(y)) else {
            return;
        };
        let width = width.min(screen_width.saturating_sub(x));
        if width == 0 {
            return;
        }
        let end = x + width;
        let mut kept: Vec<Segment> = Vec::with_capacity(row.len() + 2);
        for segment in row.drain(..) {
            let segment_end = segment.x + segment.width;
            if segment_end <= x || segment.x >= end {
                kept.push(segment);
                continue;
            }
            // Partly covered: the uncovered ends survive, cut at cell boundaries.
            if segment.x < x {
                let keep = x - segment.x;
                kept.push(Segment {
                    x: segment.x,
                    width: keep,
                    text: cells_of(&segment.text, 0, usize::from(keep)),
                });
            }
            if segment_end > end {
                let from = end - segment.x;
                kept.push(Segment {
                    x: end,
                    width: segment_end - end,
                    text: cells_of(&segment.text, usize::from(from), usize::from(segment.width)),
                });
            }
        }
        kept.push(Segment {
            x,
            width,
            text: fit(line, usize::from(width)),
        });
        kept.sort_by_key(|segment| segment.x);
        *row = kept;
    }

    /// The frame being built, one row per line, as the terminal will show it.
    #[must_use]
    pub fn rows(&self) -> Vec<String> {
        (0..self.rows.len()).map(|index| self.row(index)).collect()
    }

    fn row(&self, index: usize) -> String {
        let mut out = String::new();
        let mut column = 0u16;
        for segment in &self.rows[index] {
            for _ in column..segment.x {
                out.push(' ');
            }
            out.push_str(&segment.text);
            column = segment.x + segment.width;
        }
        for _ in column..self.width {
            out.push(' ');
        }
        out
    }

    /// The frame being built as plain text, without paint: what a reader sees.
    #[must_use]
    pub fn text(&self) -> Vec<String> {
        self.rows().iter().map(|row| unpainted(row)).collect()
    }

    /// Writes the rows that differ from what the terminal shows, then places the cursor at
    /// `cursor` (shown) or leaves it hidden. Returns the bytes written.
    ///
    /// # Errors
    ///
    /// Fails when the terminal cannot be written to.
    pub fn flush(&mut self, out: &mut dyn Write, cursor: Option<(u16, u16)>) -> io::Result<usize> {
        let mut bytes: Vec<u8> = Vec::new();
        // Synchronised update where the terminal supports it, so a frame is never seen half
        // drawn (§18.5); a terminal that does not know the mode ignores it.
        bytes.extend_from_slice(b"\x1b[?2026h\x1b[?25l");
        let rows: Vec<String> = (0..self.rows.len()).map(|index| self.row(index)).collect();
        self.painted = self.painted || rows.iter().any(|row| row.contains('\x1b'));
        let reset = if self.painted { "\x1b[0m" } else { "" };
        if self.written.iter().all(Option::is_none) {
            let _ = write!(bytes, "{reset}\x1b[H\x1b[2J");
        }
        for (index, row) in rows.into_iter().enumerate() {
            if self.written[index].as_deref() == Some(row.as_str()) {
                continue;
            }
            let _ = write!(bytes, "\x1b[{};1H{reset}{row}", index + 1);
            self.written[index] = Some(row);
        }
        if let Some((column, row)) = cursor {
            let _ = write!(bytes, "\x1b[{};{}H\x1b[?25h", row + 1, column + 1);
        }
        bytes.extend_from_slice(b"\x1b[?2026l");
        out.write_all(&bytes)?;
        out.flush()?;
        self.last_bytes = bytes.len();
        Ok(bytes.len())
    }

    /// How many bytes the last flush wrote.
    #[must_use]
    pub const fn last_flush_bytes(&self) -> usize {
        self.last_bytes
    }
}

/// The cells `from..to` of fitted, painted `text`, keeping the paint in force at `from`; a wide
/// character cut by either edge becomes a space.
fn cells_of(text: &str, from: usize, to: usize) -> String {
    let mut out = String::new();
    let mut paint = String::new();
    let mut column = 0usize;
    let mut started = false;
    let mut painted = false;
    let mut rest = text;
    while !rest.is_empty() && column < to {
        if let Some(after) = rest.strip_prefix('\x1b') {
            let (sequence, remainder) = escape_sequence(after);
            if let Some(sgr) = sequence {
                if started {
                    out.push('\x1b');
                    out.push_str(sgr);
                    painted = true;
                } else {
                    paint.push('\x1b');
                    paint.push_str(sgr);
                }
            }
            rest = remainder;
            continue;
        }
        let cluster = ono_render::graphemes(rest).next().unwrap_or(rest);
        rest = &rest[cluster.len()..];
        let cells = ono_render::grapheme_width(cluster);
        let next = column + cells;
        if next <= from {
            column = next;
            continue;
        }
        if !started {
            started = true;
            painted = !paint.is_empty();
            out.push_str(&paint);
        }
        if column < from || next > to {
            for _ in column.max(from)..next.min(to) {
                out.push(' ');
            }
        } else if cells > 0 || column > from {
            out.push_str(standalone(cluster));
        }
        column = next;
    }
    if painted {
        out.push_str("\x1b[0m");
    }
    for _ in column.max(from)..to {
        out.push(' ');
    }
    out
}

/// `row` without its paint switches.
#[must_use]
pub fn unpainted(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    let mut rest = row;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('\x1b') {
            rest = escape_sequence(after).1;
            continue;
        }
        let mut chars = rest.chars();
        if let Some(c) = chars.next() {
            out.push(c);
        }
        rest = chars.as_str();
    }
    out
}
