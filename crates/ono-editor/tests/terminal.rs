//! The thin layer between the terminal and the editor: it translates and it paints, nothing more.

use crossterm::event::{KeyCode as TerminalKeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ono_editor::{Editor, KeyCode, KeyPress, Outcome, Renderer, key_press};
use ono_render::{Presentation, Theme};

#[test]
fn should_translate_a_control_combination_into_the_binding_a_user_pressed() {
    let event = KeyEvent::new(TerminalKeyCode::Char('a'), KeyModifiers::CONTROL);
    assert_eq!(key_press(event), Some(KeyPress::ctrl('a')));
}

#[test]
fn should_translate_a_named_key_into_its_editor_key() {
    let event = KeyEvent::new(TerminalKeyCode::Home, KeyModifiers::NONE);
    assert_eq!(key_press(event), Some(KeyPress::key(KeyCode::Home)));
}

#[test]
fn should_ignore_a_key_release_so_a_key_is_never_acted_on_twice() {
    let mut event = KeyEvent::new(TerminalKeyCode::Char('a'), KeyModifiers::NONE);
    event.kind = KeyEventKind::Release;
    assert_eq!(key_press(event), None);
}

#[test]
fn should_write_every_line_of_the_frame_when_it_is_drawn() {
    let mut editor = Editor::new().with_prompt("ono> ");
    editor.set_line("get process");
    let frame = editor.frame(80, Presentation::Plain, &Theme::default());

    let mut renderer = Renderer::new(Vec::new());
    renderer.draw(&frame).expect("a vector accepts bytes");
    let written = String::from_utf8(renderer.output().clone()).expect("the frame is valid UTF-8");
    assert!(written.contains("ono> get process"), "got {written:?}");
}

#[test]
fn should_write_each_wrapped_row_on_its_own_terminal_line() {
    let mut editor = Editor::new().with_prompt("> ");
    editor.set_line("a".repeat(20));
    let frame = editor.frame(10, Presentation::Plain, &Theme::default());

    let mut renderer = Renderer::new(Vec::new());
    renderer.draw(&frame).expect("a vector accepts bytes");
    let written = String::from_utf8(renderer.output().clone()).expect("the frame is valid UTF-8");
    assert_eq!(
        written.matches("\r\n").count(),
        frame.lines.len() - 1,
        "one line break between rows and none after the last"
    );
}

#[test]
fn should_clear_the_screen_and_home_the_cursor_before_repainting_at_the_top() {
    let mut editor = Editor::new().with_prompt("ono> ");
    editor.set_line("get process");
    let frame = editor.frame(80, Presentation::Plain, &Theme::default());

    let mut renderer = Renderer::new(Vec::new());
    renderer.draw(&frame).expect("a vector accepts bytes");
    renderer
        .redraw_from_top(&frame)
        .expect("a vector accepts bytes");
    let written = String::from_utf8(renderer.output().clone()).expect("the frame is valid UTF-8");

    let cleared = written
        .rfind("\x1b[2J")
        .expect("the whole screen is cleared, not just the rows below the cursor");
    let homed = written[cleared..]
        .find("\x1b[1;1H")
        .map(|at| cleared + at)
        .expect("the cursor is homed after the clear");
    let repainted = written[homed..]
        .find("ono> get process")
        .expect("the frame is painted again after the cursor is homed");
    assert!(
        repainted > 0,
        "clear, home, paint — in that order; got {written:?}"
    );
}

#[test]
fn should_keep_the_typed_line_when_ctrl_l_clears_the_screen() {
    let mut editor = Editor::new().with_prompt("ono> ");
    editor.set_line("get pro");
    assert_eq!(editor.feed(KeyPress::ctrl('l')), Outcome::Redraw);

    let frame = editor.frame(80, Presentation::Plain, &Theme::default());
    let mut renderer = Renderer::new(Vec::new());
    renderer
        .redraw_from_top(&frame)
        .expect("a vector accepts bytes");
    let written = String::from_utf8(renderer.output().clone()).expect("the frame is valid UTF-8");
    assert!(
        written.ends_with(&format!("ono> get pro\x1b[{}G", "ono> get pro".len() + 1)),
        "the line survives the clear and the cursor stands at its end; got {written:?}"
    );
}

/// A terminal that counts the writes it was handed.
#[derive(Default)]
struct Counting {
    writes: usize,
    bytes: Vec<u8>,
}

impl std::io::Write for Counting {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.writes += 1;
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A frame of `rows` rows, `echo line1` … with the prompt on the first, the cursor on `cursor`.
fn tall_frame(rows: usize, cursor: usize, typed: &str) -> ono_editor::Frame {
    let mut lines: Vec<String> = (1..=rows).map(|row| format!("echo line{row}")).collect();
    lines[0] = format!("> {}", lines[0]);
    lines[cursor].push_str(typed);
    ono_editor::Frame {
        cursor_column: ono_render::display_width(&lines[cursor]),
        lines,
        cursor_row: cursor,
    }
}

#[test]
fn should_write_a_frame_to_the_terminal_in_one_write() {
    // FINAL-PUX S3: each row of a frame was its own write — line-buffered standard output flushes
    // at every newline — so a keystroke with the guidance region open was an erase and seventeen
    // writes after it: a terminal could show the cleared region before the rows arrived, and
    // over SSH each was a packet (v0.7 §10.4, §46.2).
    let mut renderer = Renderer::new(Counting::default());
    renderer
        .draw(&tall_frame(17, 0, ""))
        .expect("a counter accepts bytes");
    assert_eq!(renderer.output().writes, 1, "one frame, one write");
    renderer
        .draw(&tall_frame(17, 0, "x"))
        .expect("a counter accepts bytes");
    assert_eq!(
        renderer.output().writes,
        2,
        "the next frame, the next write"
    );
}

#[test]
fn should_not_copy_a_statement_taller_than_the_screen_into_the_scrollback_on_every_key() {
    // FINAL-COD S1: a frame taller than the terminal was drawn whole, so every redraw scrolled
    // its head into the scrollback again — a pasted 40-line script left one more copy of its
    // first rows per keystroke (v0.7 §9.6, §10.4). The frame is drawn as the rows around the
    // cursor that fit, and the whole statement reaches the scrollback once, when it is committed.
    let mut renderer = Renderer::new(Vec::new());
    renderer.set_height(Some(24));
    let mut screen = ono_testkit::Screen::new(24, 80);
    renderer
        .draw(&tall_frame(40, 39, ""))
        .expect("a vector accepts bytes");
    let mut fed = 0;
    let mut feed = |renderer: &Renderer<Vec<u8>>, screen: &mut ono_testkit::Screen| {
        let written = String::from_utf8_lossy(&renderer.output()[fed..]).into_owned();
        fed = renderer.output().len();
        screen.feed(&written);
    };
    feed(&renderer, &mut screen);
    let after_the_paste = screen.scrollback().len();
    for typed in ["a", "ab", "abc", "abcd", "abcde"] {
        renderer
            .draw(&tall_frame(40, 39, typed))
            .expect("a vector accepts bytes");
        feed(&renderer, &mut screen);
    }
    assert_eq!(
        screen.scrollback().len(),
        after_the_paste,
        "typing copied rows into the scrollback: {:#?}",
        screen.history()
    );
    assert!(
        screen.cursor_line().ends_with("echo line40abcde"),
        "the row being typed is on the screen: {:?}",
        screen.lines()
    );
    // Committed: the statement is drawn whole, once.
    renderer.set_height(None);
    let committed = tall_frame(40, 39, "abcde");
    renderer.draw(&committed).expect("a vector accepts bytes");
    renderer.finish(&committed).expect("a vector accepts bytes");
    feed(&renderer, &mut screen);
    let history = screen.history();
    for row in 1..=40 {
        let copies = history
            .iter()
            .filter(|line| {
                line.trim_start_matches("> ").trim_end_matches("abcde") == format!("echo line{row}")
            })
            .count();
        assert_eq!(copies, 1, "row {row} is in the history once: {history:#?}");
    }
}
