//! The one sanitisation boundary between value text and the terminal (v0.7 §32.1–§32.3,
//! §2 invariant 20; ADR-1149).

use ono_render::sanitise;

/// Whether `text` carries anything that could drive or deceive a terminal.
fn raw_control(text: &str) -> Option<char> {
    text.chars().find(|character| {
        character.is_control()
            || matches!(character, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{061c}' | '\u{00ad}')
    })
}

#[test]
fn should_neutralise_csi_osc_and_bare_escape_sequences() {
    for hostile in [
        "\u{1b}[2J\u{1b}[H",
        "\u{1b}]0;pwned\u{7}",
        "\u{1b}]52;c;cm0gLXJmIH4=\u{7}",
        "\u{1b}]8;;https://evil.example\u{1b}\\click\u{1b}]8;;\u{1b}\\",
        "plain\u{1b}",
        "\u{9b}31m",
        "\u{9d}0;title\u{9c}",
    ] {
        let safe = sanitise(hostile);
        assert_eq!(raw_control(&safe), None, "{hostile:?} became {safe:?}");
        assert!(
            safe.contains("\\u{"),
            "the reader can see a control was there: {safe:?}"
        );
    }
}

#[test]
fn should_make_every_c0_c1_and_del_visible() {
    for code in (0u32..0x20).chain(0x7f..0xa0) {
        let character = char::from_u32(code).expect("a scalar");
        let safe = sanitise(&format!("a{character}b"));
        assert_eq!(safe, format!("a\\u{{{code:x}}}b"));
    }
}

#[test]
fn should_make_bidi_overrides_and_isolates_visible() {
    // Trojan Source: an override reorders what is drawn so a reader sees a different name.
    for code in [
        0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069, 0x200e, 0x200f,
        0x061c,
    ] {
        let character = char::from_u32(code).expect("a scalar");
        let safe = sanitise(&format!("invoice{character}fdp.exe"));
        assert_eq!(safe, format!("invoice\\u{{{code:x}}}fdp.exe"));
    }
}

#[test]
fn should_make_zero_width_and_invisible_format_characters_visible() {
    for code in [0x200b, 0x200c, 0x2060, 0xfeff, 0x00ad, 0x2028, 0x2029] {
        let character = char::from_u32(code).expect("a scalar");
        assert_eq!(
            sanitise(&format!("ng{character}inx")),
            format!("ng\\u{{{code:x}}}inx")
        );
    }
    assert_eq!(
        sanitise("a\u{200d}b"),
        "a\\u{200d}b",
        "a joiner that joins nothing is shown"
    );
}

#[test]
fn should_show_a_joiner_that_joins_no_picture_and_an_endless_flag() {
    // F1-SEC N2, found again by the strengthened `rendered-values` oracle: a joiner followed by
    // another joiner, by a variation selector or by a combining mark stays inside the cluster
    // (UAX #29 GB9), so it was kept though it joins no picture — `root\u{200d}\u{fe0f}` drew as
    // `root`. A flag's tags are a few letters and a cancel tag, not an unbounded hidden run.
    for (hostile, shown) in [
        ("root\u{200d}\u{fe0f}", "root\\u{200d}\u{fe0f}"),
        ("a\u{200d}\u{200d}b", "a\\u{200d}\\u{200d}b"),
        ("x\u{200d}\u{301}", "x\\u{200d}\u{301}"),
        (
            "\u{1f468}\u{200d}\u{200d}\u{1f469}",
            "\u{1f468}\\u{200d}\\u{200d}\u{1f469}",
        ),
    ] {
        assert_eq!(sanitise(hostile), shown, "{hostile:?}");
    }
    let smuggled: String = std::iter::once('\u{1f3f4}')
        .chain(std::iter::repeat_n('\u{e0061}', 40))
        .collect();
    let drawn = sanitise(&smuggled);
    assert!(
        !drawn.contains('\u{e0061}'),
        "forty hidden tag letters after a flag are shown: {drawn:?}"
    );
}

#[test]
fn should_show_the_invisible_letters_a_name_can_hide_behind() {
    // F1-SEC N2: the combining grapheme joiner and the Hangul fillers draw nothing, so two names
    // differing only by them look the same (ADR-1169).
    for code in [0x034f, 0x115f, 0x1160, 0x3164, 0xffa0] {
        let character = char::from_u32(code).expect("a scalar");
        assert_eq!(
            sanitise(&format!("root{character}")),
            format!("root\\u{{{code:x}}}"),
            "U+{code:04X}"
        );
    }
}

#[test]
fn should_keep_emoji_sequences_and_ordinary_text_as_they_are() {
    for ordinary in [
        "nginx",
        "café",
        "cafe\u{301}",
        "日本語",
        "👨\u{200d}👩\u{200d}👧",
        "🏳\u{fe0f}\u{200d}🌈",
        "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        "مرحبا",
    ] {
        assert_eq!(sanitise(ordinary), ordinary);
    }
}

#[test]
fn should_keep_the_original_text_recoverable_from_what_is_shown() {
    // v0.7 §2 invariant 20: copyable and inspectable — the spelling names the code point.
    let shown = sanitise("x\u{1b}[31my\u{202e}z");
    assert_eq!(shown, "x\\u{1b}[31my\\u{202e}z");
}

#[test]
fn should_show_format_characters_rather_than_obey_them() {
    // docs/ACCEPTANCE.md §4.13.4: bidi overrides and isolates, zero-width characters and the line
    // and paragraph separators are shown as their spelling, so none of them can reorder, hide or
    // break what a reader sees (v0.7 §32.1, ADR-1149).
    for (code, name) in [
        (0x202e, "right-to-left override"),
        (0x2067, "right-to-left isolate"),
        (0x200f, "right-to-left mark"),
        (0x200b, "zero-width space"),
        (0x2060, "word joiner"),
        (0xfeff, "zero-width no-break space"),
        (0x2028, "line separator"),
        (0x2029, "paragraph separator"),
    ] {
        let character = char::from_u32(code).expect("a scalar");
        let shown = sanitise(&format!("before{character}after"));
        assert_eq!(
            shown,
            format!("before\\u{{{code:x}}}after"),
            "the {name} is shown, not obeyed"
        );
        assert!(
            !shown.contains(character),
            "the {name} itself is gone: {shown:?}"
        );
    }
}
