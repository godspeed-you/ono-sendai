//! The logical screen against a model terminal (v0.8 §18, §19.5, §30.1, §33.3, §40.7).
//!
//! The terminal is modelled by the few sequences the screen writes — cursor position, erase
//! display, SGR — and every byte the screen writes is fed to it, so each assertion is about what a
//! person would see, not about which rows the screen chose to write.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_view_host::{Rect, Screen, fit, unpainted};

/// A terminal that understands what the screen writes: `ESC [ r ; c H`, `ESC [ H`, `ESC [ 2 J`,
/// SGR and the private modes, which it ignores; it fails the test on anything else.
struct Model {
    width: usize,
    cells: Vec<Vec<String>>,
    row: usize,
    column: usize,
}

impl Model {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            cells: vec![vec![" ".to_owned(); width]; height],
            row: 0,
            column: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        let text = std::str::from_utf8(bytes).expect("the screen writes UTF-8");
        let mut rest = text;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("\x1b[") {
                let end = after
                    .find(|c: char| ('\u{40}'..='\u{7e}').contains(&c))
                    .expect("a complete control sequence");
                let (parameters, final_byte) = (&after[..end], &after[end..=end]);
                match final_byte {
                    "H" => {
                        let mut numbers = parameters
                            .split(';')
                            .map(|n| n.parse::<usize>().unwrap_or(1));
                        self.row = numbers.next().unwrap_or(1).saturating_sub(1);
                        self.column = numbers.next().unwrap_or(1).saturating_sub(1);
                    }
                    "J" if parameters == "2" => {
                        for row in &mut self.cells {
                            row.iter_mut().for_each(|cell| *cell = " ".to_owned());
                        }
                    }
                    "m" | "h" | "l" => {}
                    other => panic!(
                        "the screen wrote a sequence a terminal would act on: ESC[{parameters}{other}"
                    ),
                }
                rest = &after[end + 1..];
                continue;
            }
            assert!(
                !rest.starts_with('\x1b'),
                "a bare escape reached the terminal: {rest:?}"
            );
            let cluster = ono_render::graphemes(rest).next().unwrap();
            rest = &rest[cluster.len()..];
            let cells = ono_render::grapheme_width(cluster);
            if self.column < self.width {
                self.cells[self.row][self.column] = cluster.to_owned();
                for extra in 1..cells {
                    if self.column + extra < self.width {
                        self.cells[self.row][self.column + extra] = String::new();
                    }
                }
            }
            self.column += cells;
        }
    }

    fn text(&self) -> Vec<String> {
        self.cells.iter().map(|row| row.concat()).collect()
    }
}

fn frame(seed: u64, width: u16, height: u16) -> Vec<String> {
    let words = [
        "nginx",
        "postgres",
        "日本語",
        "e\u{301}cole",
        "\x1b[1mbold\x1b[0m",
        "",
        "🙂ok",
        "x",
    ];
    (0..height)
        .map(|row| {
            let mut line = String::new();
            let mut state = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(u64::from(row));
            for _ in 0..(state % 6) {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                line.push_str(words[usize::try_from(state >> 61).unwrap()]);
                line.push(' ');
            }
            let _ = width;
            line
        })
        .collect()
}

#[test]
fn should_leave_no_stale_cell_after_any_frame_sequence() {
    // §18.3: "Optimization MUST NOT allow stale cells from a previous result/view to remain
    // visible."
    let (width, height) = (40u16, 12u16);
    let mut screen = Screen::new(width, height);
    let mut terminal = Model::new(width.into(), height.into());
    for seed in 0..200u64 {
        screen.clear();
        let lines = frame(seed, width, height);
        if seed % 3 == 0 {
            screen.put(Rect::new(0, 0, width / 2, height), &lines);
            screen.put(
                Rect::new(width / 2, 0, width / 2, height),
                &frame(seed + 7, width, height),
            );
        } else {
            screen.put(screen.area(), &lines);
        }
        let mut bytes = Vec::new();
        screen.flush(&mut bytes, None).unwrap();
        terminal.feed(&bytes);
        assert_eq!(
            terminal.text(),
            screen.text(),
            "after frame {seed} the terminal shows exactly the frame"
        );
    }
}

#[test]
fn should_rewrite_every_row_after_invalidate() {
    // §18.2, §33.3: a full redraw discards all cached cells and reconstructs the screen.
    let mut screen = Screen::new(30, 6);
    let lines = frame(3, 30, 6);
    screen.put(screen.area(), &lines);
    let mut bytes = Vec::new();
    screen.flush(&mut bytes, None).unwrap();
    let full = bytes.len();
    bytes.clear();
    screen.flush(&mut bytes, None).unwrap();
    assert!(
        bytes.len() < full / 2,
        "an unchanged frame writes almost nothing ({} of {full})",
        bytes.len()
    );

    // A terminal someone else scribbled on is brought back by the full redraw alone.
    let mut terminal = Model::new(30, 6);
    terminal.feed("\x1b[3;1Hgarbage left by someone".as_bytes());
    screen.invalidate();
    bytes.clear();
    screen.flush(&mut bytes, None).unwrap();
    terminal.feed(&bytes);
    assert_eq!(terminal.text(), screen.text());
}

#[test]
fn should_write_fewer_bytes_for_one_changed_row_than_for_a_full_frame() {
    // §18.3, §31.6, §40.7: damage-based redraw materially reduces traffic after the first frame.
    let mut screen = Screen::new(120, 40);
    let lines = frame(11, 120, 40);
    screen.put(screen.area(), &lines);
    let full = screen.flush(&mut Vec::new(), None).unwrap();
    screen.put_line(0, 39, 120, "one changed status line");
    let damage = screen.flush(&mut Vec::new(), None).unwrap();
    assert!(
        damage * 5 < full,
        "one changed row ({damage} bytes) must cost far less than the frame ({full})"
    );
}

#[test]
fn should_sanitise_every_cell() {
    // §18.6, §30.1: user data cannot move the cursor, change the title, write the clipboard or
    // clear the screen through a cell.
    let hostile = [
        "\x1b]0;owned title\x07visible",
        "\x1b]52;c;c2VjcmV0\x07clip",
        "\x1b[2J\x1b[H\x1b[10;10Hmove",
        "\u{9b}2Jc1",
        "tab\there",
        "bell\x07",
        "\x1b[31mred\x1b[0m",
    ];
    let mut screen = Screen::new(40, hostile.len() as u16);
    for (row, text) in hostile.iter().enumerate() {
        screen.put_line(0, row as u16, 40, text);
    }
    let mut bytes = Vec::new();
    screen.flush(&mut bytes, None).unwrap();
    // The model panics on any sequence other than position, erase-display it was told about, SGR
    // and private modes; erase-display and positioning come only from the screen's own frame.
    let mut terminal = Model::new(40, hostile.len());
    terminal.feed(&bytes);
    let shown = terminal.text().join("\n");
    // What was a control sequence is shown, if at all, as inert text.
    assert!(
        !shown.contains('\x07') && !shown.contains('\x1b'),
        "no control character is shown: {shown:?}"
    );
    let written = String::from_utf8(bytes).unwrap();
    assert!(
        !written.contains("\x1b]"),
        "no OSC sequence may reach the terminal: {written:?}"
    );
    assert!(
        !written.contains('\u{9b}'),
        "no C1 control may reach the terminal"
    );
    assert!(
        !written.contains("10;10H"),
        "no cursor movement from a cell"
    );
    assert!(shown.contains("red"), "paint is kept as paint");
}

#[test]
fn should_fit_text_to_the_cell_with_one_width_function() {
    // §19.5: wide, combining and emoji text is placed with v0.7's width policy, so a column never
    // drifts.
    for (text, width) in [
        ("日本語テキスト", 7),
        ("e\u{301}e\u{301}e\u{301}", 2),
        ("🙂🙂🙂", 5),
        ("abc", 6),
    ] {
        let fitted = fit(text, width);
        assert_eq!(
            ono_render::display_width(&unpainted(&fitted)),
            width,
            "{text:?} fitted to {width} cells: {fitted:?}"
        );
    }
}

#[test]
fn should_keep_the_uncovered_ends_of_a_partly_covered_line() {
    let mut screen = Screen::new(20, 1);
    screen.put_line(0, 0, 20, "abcdefghijklmnopqrst");
    screen.put_line(5, 0, 4, "XYZ");
    assert_eq!(screen.text(), ["abcdeXYZ jklmnopqrst"]);
}

/// Whether `bytes` hold an SGR sequence (`ESC [ digits ; … m`).
fn holds_sgr(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.split('\u{1b}').skip(1).any(|rest| {
        rest.strip_prefix('[').is_some_and(|rest| {
            rest.split_once('m')
                .is_some_and(|(codes, _)| codes.chars().all(|c| c.is_ascii_digit() || c == ';'))
        })
    })
}

#[test]
fn should_write_no_colour_switch_when_no_line_is_painted() {
    // v0.7 §29.1: where colour is off — `NO_COLOR`, a profile without colour — no SGR sequence is
    // written at all, and a view drawn on the screen is drawn in such a profile with unpainted
    // lines. The screen adds no reset of its own to them: not on the first frame, not on a
    // changed row, not where a line partly covers another, not after a full redraw.
    let mut screen = Screen::new(20, 3);
    screen.put(
        screen.area(),
        &["first".to_owned(), "second".to_owned(), "third".to_owned()],
    );
    let mut bytes = Vec::new();
    screen.flush(&mut bytes, None).unwrap();
    screen.put_line(0, 1, 20, "changed");
    screen.put_line(4, 2, 3, "XYZ");
    screen.flush(&mut bytes, None).unwrap();
    screen.invalidate();
    screen.flush(&mut bytes, None).unwrap();
    assert!(
        !holds_sgr(&bytes),
        "unpainted lines reach the terminal without a colour switch: {:?}",
        String::from_utf8_lossy(&bytes)
    );

    // Paint the view chose is still written, and switched off behind it.
    screen.put_line(0, 0, 20, "\x1b[31mred\x1b[0m");
    let mut painted = Vec::new();
    screen.flush(&mut painted, None).unwrap();
    assert!(holds_sgr(&painted), "paint is kept as paint");
}

#[test]
fn should_fill_the_cells_when_a_dropped_control_lets_two_characters_join() {
    // §18.6, §19.5: what the text becomes once its controls and escapes are gone is what the
    // terminal draws — `👨`, controls, a zero-width joiner and `👩` join into one two-cell family
    // there — so that is what is measured, and the row is still its width. Found by the
    // `deck-input` fuzz target (v0.8 §41.5).
    for text in [
        "\u{1f468}\u{1}\u{1}\u{200d}\u{1f469} x",
        "\u{1f468}\x1b[31m\u{200d}\u{1f469} x",
        "\u{1f1e9}\u{7}\u{1f1ea}flag",
        "\u{2764}\x1b]0;t\x07\u{fe0f}heart",
    ] {
        for width in [1, 2, 3, 5, 8] {
            let fitted = fit(text, width);
            assert_eq!(
                ono_render::display_width(&unpainted(&fitted)),
                width,
                "{text:?} fitted to {width} cells is {fitted:?}"
            );
        }
    }
}

#[test]
fn should_keep_each_line_to_its_own_cells_where_lines_meet() {
    // §18.6, §19.5: two lines side by side on a row cannot join into one character at the seam —
    // a joiner ending the left one, or a mark starting the right one — so the row keeps its
    // width, and the right line stays where it was put. Found by the `deck-input` fuzz target.
    for (left, right) in [
        ("ab\u{1f468}\u{200d}", "\u{1f469}cd"),
        ("ab\u{1f468}", "\u{200d}\u{1f469}cd"),
        ("ab\u{2764}", "\u{fe0f}cd"),
        ("abc", "\u{301}\u{301}d"),
    ] {
        let mut screen = Screen::new(12, 1);
        screen.put_line(0, 0, 4, left);
        screen.put_line(4, 0, 8, right);
        screen.put_line(2, 0, 3, "\u{200d}x\u{200d}");
        let row = &screen.rows()[0];
        assert_eq!(
            ono_render::display_width(&unpainted(row)),
            12,
            "{left:?} beside {right:?} is the row {row:?}"
        );
    }
}
