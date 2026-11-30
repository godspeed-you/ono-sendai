//! One grapheme and display-width implementation, and one visible truncation marker (v0.7 §20.3,
//! §15.3; ADR-1143).

use ono_render::{TRUNCATION_MARKER, display_width, fit, graphemes, pad, truncate};

#[test]
fn should_measure_ascii_one_cell_a_character() {
    assert_eq!(display_width("nginx"), 5);
    assert_eq!(display_width(""), 0);
}

#[test]
fn should_measure_accented_latin_one_cell_whether_composed_or_decomposed() {
    assert_eq!(display_width("café"), 4);
    assert_eq!(
        display_width("cafe\u{301}"),
        4,
        "e + combining acute is one cell"
    );
    assert_eq!(graphemes("cafe\u{301}").count(), 4);
}

#[test]
fn should_measure_cjk_two_cells_a_character() {
    assert_eq!(display_width("日本語"), 6);
    assert_eq!(display_width("a日b"), 4);
}

#[test]
fn should_measure_combining_marks_as_part_of_their_base() {
    assert_eq!(display_width("a\u{300}\u{301}\u{302}"), 1);
    assert_eq!(
        graphemes("a\u{300}\u{301}\u{302}b").collect::<Vec<_>>(),
        ["a\u{300}\u{301}\u{302}", "b"]
    );
}

#[test]
fn should_measure_an_emoji_and_an_emoji_sequence_as_one_wide_picture() {
    assert_eq!(display_width("👍"), 2);
    assert_eq!(
        display_width("👨\u{200d}👩\u{200d}👧"),
        2,
        "a ZWJ family is one picture"
    );
    assert_eq!(graphemes("👨\u{200d}👩\u{200d}👧").count(), 1);
    assert_eq!(
        display_width("🇩🇪"),
        2,
        "a regional-indicator pair is one flag"
    );
    assert_eq!(
        display_width("❤\u{fe0f}"),
        2,
        "VS16 asks for emoji presentation"
    );
}

#[test]
fn should_measure_ambiguous_width_characters_narrow() {
    // ADR-1143: East Asian ambiguous characters are one cell, what a terminal outside a CJK
    // locale draws; v0.7 §45.5 answers low confidence with ASCII, not with a wider guess.
    for ambiguous in ["½", "→", "—", "±", "°"] {
        assert_eq!(display_width(ambiguous), 1, "{ambiguous}");
    }
}

#[test]
fn should_mark_every_shortened_text_with_the_one_ascii_marker() {
    assert_eq!(TRUNCATION_MARKER, "...");
    assert_eq!(truncate("postgres: checkpointer", 12), "postgres:...");
    assert_eq!(
        truncate("nginx", 5),
        "nginx",
        "text that fits is never marked"
    );
    assert!(
        truncate("abcdef", 2)
            .chars()
            .all(|character| character == '.')
    );
}

#[test]
fn should_never_split_a_grapheme_or_overrun_the_width_when_shortening() {
    for (text, width) in [
        ("日本語テキスト", 7),
        ("日本語テキスト", 6),
        (
            "👨\u{200d}👩\u{200d}👧👨\u{200d}👩\u{200d}👧👨\u{200d}👩\u{200d}👧",
            5,
        ),
        ("cafe\u{301}cafe\u{301}cafe\u{301}", 7),
    ] {
        let cut = truncate(text, width);
        assert!(
            display_width(&cut) <= width,
            "{cut:?} is wider than {width}"
        );
        assert!(
            cut.ends_with(TRUNCATION_MARKER),
            "{cut:?} must say it was cut"
        );
        let kept = cut.trim_end_matches('.');
        assert!(
            text.starts_with(kept),
            "{kept:?} must be whole clusters of {text:?}"
        );
        assert!(
            graphemes(text)
                .scan(String::new(), |acc, g| {
                    acc.push_str(g);
                    Some(acc.clone())
                })
                .any(|prefix| prefix == kept)
                || kept.is_empty()
        );
    }
}

#[test]
fn should_fit_text_to_exactly_the_width_asked_for() {
    assert_eq!(fit("nginx", 8), "nginx   ");
    assert_eq!(display_width(&fit("日本語テキスト", 9)), 9);
    assert_eq!(pad("日本", 6), "日本  ");
}

#[test]
fn should_measure_every_script_of_the_matrix_the_same_way_everywhere() {
    // v0.7 §20.3: one measure for the cell count, the cut, the padding and the table layout. A
    // column laid out over every script of the matrix lines up: each row is as wide as the header.
    use ono_render::{Cell, Column, Layout, Table};
    let matrix = [
        ("ASCII", "nginx", 5),
        ("accented Latin", "cafe\u{301}", 4),
        ("CJK", "日本語", 6),
        ("combining marks", "a\u{300}\u{301}", 1),
        ("emoji", "👨\u{200d}👩\u{200d}👧", 2),
        ("ambiguous width", "½→—", 3),
    ];
    let mut table = Table::new(vec![Column::new("NAME"), Column::new("NEXT")]);
    for (script, text, cells) in matrix {
        assert_eq!(display_width(text), cells, "{script}: {text:?}");
        assert_eq!(display_width(&pad(text, 8)), 8, "{script} pads to the cell");
        assert_eq!(fit(text, cells), text, "{script} fits its own width");
        table.push_row(vec![Cell::new(text), Cell::new("|")]);
    }
    let lines = Layout::new(80).render(&table);
    let bar = |line: &str| display_width(&line[..line.find('|').expect("the marker column")]);
    let header = lines[0]
        .find("NEXT")
        .map(|at| display_width(&lines[0][..at]));
    for line in &lines[1..] {
        assert_eq!(
            Some(bar(line)),
            header,
            "the next column lines up after {line:?}"
        );
    }
}
