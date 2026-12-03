//! The terminal capability record and the TTY presentation profile (v0.7 §4.7, §4.8, §20;
//! ADR-1128; ADR-1141).
//!
//! Presentation is chosen from inspectable facts, the same facts always choose the same thing,
//! and unknown means the safer choice.

#![allow(
    clippy::expect_used,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_render::{
    ColorDepth, ColorPreference, Density, Preferences, Presentation, Progress, Styling,
    TerminalCapabilities, TerminalFacts, TerminalProfile, TtyPreference, UnicodeLevel, WidthTier,
};

fn at_a_terminal() -> TerminalFacts {
    TerminalFacts {
        stdin_is_tty: true,
        stdout_is_tty: true,
        stderr_is_tty: true,
        interactive: true,
        size: Some((120, 40)),
    }
}

fn redirected() -> TerminalFacts {
    TerminalFacts {
        stdin_is_tty: false,
        stdout_is_tty: false,
        stderr_is_tty: false,
        interactive: false,
        size: None,
    }
}

const CAPABLE: &[(&str, &str)] = &[("TERM", "xterm-256color"), ("LANG", "en_US.UTF-8")];

fn profile(
    facts: TerminalFacts,
    environment: &[(&str, &str)],
    preferences: Preferences,
) -> TerminalProfile {
    TerminalProfile::derive(
        &TerminalCapabilities::detect(facts, environment),
        &preferences,
    )
}

#[test]
fn should_present_a_capable_terminal_richly_and_in_colour_when_nothing_is_forced() {
    let chosen = profile(at_a_terminal(), CAPABLE, Preferences::default());
    assert_eq!(chosen.styling(), Styling::Rich);
    assert_eq!(chosen.stdout(), Presentation::Terminal);
    assert_eq!(chosen.stderr(), Presentation::Terminal);
    assert_eq!(chosen.color_depth(), ColorDepth::Ansi256);
    assert!(chosen.cursor_movement());
    assert!(chosen.unicode());
}

#[test]
fn should_keep_a_dumb_terminal_plain_line_oriented_and_uncoloured() {
    // v0.7 §4.8: "Ono MUST use a plain, line-oriented presentation and MUST NOT emit color or
    // cursor movement."
    for term in ["dumb", "", "unknown"] {
        let capabilities = TerminalCapabilities::detect(at_a_terminal(), &[("TERM", term)]);
        assert!(capabilities.is_dumb(), "TERM={term:?} promises nothing");
        assert_eq!(capabilities.color_depth(), ColorDepth::None);
        assert!(!capabilities.cursor_addressing());
        assert!(!capabilities.clear_region());
        assert!(!capabilities.bracketed_paste());
        assert!(
            !capabilities.cursor_position_report(),
            "a dumb terminal is never asked"
        );
        assert_eq!(capabilities.unicode(), UnicodeLevel::Ascii);
        let chosen = TerminalProfile::derive(&capabilities, &Preferences::default());
        assert_eq!(chosen.styling(), Styling::Plain, "TERM={term:?}");
        assert_eq!(
            chosen.stdout(),
            Presentation::Plain,
            "a person still reads it: markers, no colour"
        );
        assert!(
            !chosen.cursor_movement(),
            "TERM={term:?} gets no cursor movement"
        );
        assert!(!chosen.bracketed_paste());
    }
}

#[test]
fn should_give_neither_colour_nor_cursor_control_when_output_is_not_a_terminal() {
    let capabilities = TerminalCapabilities::detect(redirected(), CAPABLE);
    assert_eq!(capabilities.color_depth(), ColorDepth::None);
    assert!(!capabilities.cursor_addressing());
    let chosen = TerminalProfile::derive(&capabilities, &Preferences::default());
    assert_eq!(chosen.stdout(), Presentation::Pipe);
    assert_eq!(chosen.stderr(), Presentation::Pipe);
    assert!(!chosen.cursor_movement());
    assert_eq!(chosen.progress(), Progress::Off);
    assert_eq!(
        chosen.width(),
        80,
        "redirected bytes do not depend on a terminal"
    );
}

#[test]
fn should_not_move_the_cursor_when_stdout_is_redirected_even_though_a_person_types_at_stdin() {
    // audit interaction.md Risk 5: `ono > file` started the editor, which wrote cursor motion
    // into the file.
    let facts = TerminalFacts {
        stdout_is_tty: false,
        ..at_a_terminal()
    };
    let chosen = profile(facts, CAPABLE, Preferences::default());
    assert!(!chosen.cursor_movement());
    assert!(!chosen.bracketed_paste());
    assert_eq!(chosen.stdout(), Presentation::Pipe);
    assert_eq!(
        chosen.stderr(),
        Presentation::Terminal,
        "stderr is still the terminal"
    );
}

#[test]
fn should_turn_colour_off_and_nothing_else_when_colour_is_refused() {
    // ADR-1128: NO_COLOR (read as render.color=never) turns colour off only; a person still
    // reads, so the markers of ADR-0558 carry the meaning.
    let mut preferences = Preferences::default();
    preferences.color = ColorPreference::Never;
    let chosen = profile(at_a_terminal(), CAPABLE, preferences);
    assert_eq!(chosen.stdout(), Presentation::Plain);
    assert_eq!(chosen.stderr(), Presentation::Plain);
    assert_eq!(chosen.color_depth(), ColorDepth::None);
    assert_eq!(
        chosen.styling(),
        Styling::Rich,
        "no colour is not no editing"
    );
    assert!(chosen.cursor_movement());
}

#[test]
fn should_keep_a_forced_plain_presentation_plain_at_a_capable_terminal() {
    let mut preferences = Preferences::default();
    preferences.tty = TtyPreference::Plain;
    let chosen = profile(at_a_terminal(), CAPABLE, preferences);
    assert_eq!(chosen.styling(), Styling::Plain);
    assert_eq!(chosen.stdout(), Presentation::Plain);
    assert!(!chosen.cursor_movement(), "no output is repainted in place");
    assert!(!chosen.guidance());
    // ADR-1165: plain is conservative formatting, not a lesser editor (v0.7 §4.4, §16.4): the
    // line editor and its bracketed paste stay. Until ADR-1165 `--plain` removed both.
    assert!(
        chosen.line_editing(),
        "the line editor stays at a capable terminal"
    );
    assert!(chosen.bracketed_paste());
}

#[test]
fn should_let_a_dumb_terminal_win_over_every_override() {
    // v0.7 §4.8: "For TERM=dumb, Ono MUST ... NOT emit color or cursor movement" — an explicit
    // `--rich` or `--color=always` included (ADR-1165). A pipe is not that terminal, so a forced
    // colour still reaches it.
    let unnamed: &[(&str, &str)] = &[];
    for environment in [
        &[("TERM", "dumb")][..],
        &[("TERM", "")][..],
        &[("TERM", "unknown")][..],
        unnamed,
    ] {
        let mut preferences = Preferences::default();
        preferences.tty = TtyPreference::Rich;
        preferences.color = ColorPreference::Always;
        let chosen = profile(at_a_terminal(), environment, preferences);
        assert_eq!(chosen.color_depth(), ColorDepth::None, "{environment:?}");
        assert_eq!(chosen.stdout(), Presentation::Plain, "{environment:?}");
        assert_eq!(chosen.stderr(), Presentation::Plain, "{environment:?}");
        assert_eq!(chosen.styling(), Styling::Plain, "{environment:?}");
        assert!(!chosen.cursor_movement(), "{environment:?}");
        assert!(!chosen.line_editing(), "{environment:?}");
        assert!(!chosen.bracketed_paste(), "{environment:?}");

        let piped = profile(redirected(), environment, preferences);
        assert_eq!(
            piped.stdout(),
            Presentation::Terminal,
            "a pipe is not the dumb terminal: {environment:?}"
        );
    }
}

#[test]
fn should_colour_even_a_pipe_when_colour_is_forced() {
    let mut preferences = Preferences::default();
    preferences.color = ColorPreference::Always;
    let chosen = profile(redirected(), CAPABLE, preferences);
    assert_eq!(chosen.stdout(), Presentation::Terminal);
    assert_ne!(chosen.color_depth(), ColorDepth::None);
    assert!(!chosen.cursor_movement(), "colour is not cursor control");
}

#[test]
fn should_select_the_same_profile_from_the_same_facts() {
    let mut preferences = Preferences::default();
    for facts in [at_a_terminal(), redirected()] {
        for environment in [CAPABLE, &[("TERM", "dumb")][..], &[][..]] {
            for color in [
                ColorPreference::Auto,
                ColorPreference::Always,
                ColorPreference::Never,
            ] {
                for tty in [
                    TtyPreference::Auto,
                    TtyPreference::Rich,
                    TtyPreference::Plain,
                ] {
                    preferences.color = color;
                    preferences.tty = tty;
                    assert_eq!(
                        profile(facts, environment, preferences),
                        profile(facts, environment, preferences),
                        "{facts:?} {environment:?} {preferences:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn should_read_the_colour_depth_the_terminal_declares() {
    let depth = |environment: &[(&str, &str)]| {
        TerminalCapabilities::detect(at_a_terminal(), environment).color_depth()
    };
    assert_eq!(depth(&[("TERM", "xterm")]), ColorDepth::Ansi16);
    assert_eq!(depth(&[("TERM", "linux")]), ColorDepth::Ansi16);
    assert_eq!(depth(&[("TERM", "screen-256color")]), ColorDepth::Ansi256);
    assert_eq!(
        depth(&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]),
        ColorDepth::TrueColor
    );
    assert_eq!(depth(&[("TERM", "xterm-direct")]), ColorDepth::TrueColor);
    // An unset TERM names no terminal, so it is promised no colour (v0.7 §20.2, ADR-1165; until
    // then it was given the least colour, sixteen).
    assert_eq!(depth(&[]), ColorDepth::None);
}

#[test]
fn should_read_the_width_columns_states_before_the_terminals_own() {
    // ADR-0979: COLUMNS is the width of every view.
    let capabilities =
        TerminalCapabilities::detect(at_a_terminal(), &[("COLUMNS", "64"), ("LINES", "20")]);
    assert_eq!(capabilities.width(), 64);
    assert_eq!(capabilities.height(), Some(20));
    // The editor wraps at the live terminal, which a stale COLUMNS must not override.
    assert_eq!(capabilities.editor_width(), 120);
    // An implausibly narrow COLUMNS is no answer.
    assert_eq!(
        TerminalCapabilities::detect(at_a_terminal(), &[("COLUMNS", "3")]).width(),
        120
    );
    assert_eq!(
        TerminalCapabilities::detect(redirected(), &[("COLUMNS", "100")]).width(),
        100
    );
}

#[test]
fn should_emit_a_hyperlink_only_when_detected_and_enabled() {
    // v0.7 §20.4: OSC 8 only when detected and enabled; v0.7 detects none (ADR-1141).
    let capabilities = TerminalCapabilities::detect(at_a_terminal(), CAPABLE);
    assert!(!capabilities.hyperlinks());
    assert!(!capabilities.focus_events());
    assert!(!TerminalProfile::derive(&capabilities, &Preferences::default()).hyperlinks());
}

#[test]
fn should_stop_asking_where_the_cursor_is_once_the_terminal_did_not_answer() {
    // issue #228's note: the `ESC [ 6 n` question is part of the capability layer, bounded and
    // asked of a terminal that answers.
    let mut capabilities = TerminalCapabilities::detect(at_a_terminal(), CAPABLE);
    assert!(capabilities.cursor_position_report());
    capabilities.cursor_position_unanswered();
    assert!(!capabilities.cursor_position_report());
    let facts = TerminalFacts {
        stdin_is_tty: false,
        ..at_a_terminal()
    };
    assert!(
        !TerminalCapabilities::detect(facts, CAPABLE).cursor_position_report(),
        "nobody can answer through a pipe"
    );
}

#[test]
fn should_draw_ascii_unless_the_locale_promises_utf8_or_unicode_is_forced() {
    let ascii = TerminalCapabilities::detect(at_a_terminal(), &[("TERM", "xterm"), ("LANG", "C")]);
    assert_eq!(ascii.unicode(), UnicodeLevel::Ascii);
    assert!(!TerminalProfile::derive(&ascii, &Preferences::default()).unicode());
    let mut preferences = Preferences::default();
    preferences.unicode = ono_render::UnicodePreference::On;
    assert!(TerminalProfile::derive(&ascii, &preferences).unicode());
    // A named terminal: one nobody named draws ASCII whatever the locale (ADR-1165).
    let utf8 = TerminalCapabilities::detect(
        at_a_terminal(),
        &[("TERM", "xterm"), ("LC_ALL", "de_DE.utf8")],
    );
    assert_eq!(utf8.unicode(), UnicodeLevel::Unicode);
}

#[test]
fn should_show_progress_statically_when_motion_is_reduced() {
    let mut preferences = Preferences::default();
    preferences.reduced_motion = true;
    assert_eq!(
        profile(at_a_terminal(), CAPABLE, preferences).progress(),
        Progress::Static
    );
    preferences.reduced_motion = false;
    assert_eq!(
        profile(at_a_terminal(), CAPABLE, preferences).progress(),
        Progress::Live
    );
}

#[test]
fn should_compact_at_the_documented_width_tiers() {
    // v0.7 §9.4: thresholds MUST be centralized and deterministic.
    assert_eq!(WidthTier::of(120, Density::Normal), WidthTier::Full);
    assert_eq!(WidthTier::of(80, Density::Normal), WidthTier::Full);
    assert_eq!(WidthTier::of(79, Density::Normal), WidthTier::Compact);
    assert_eq!(WidthTier::of(60, Density::Normal), WidthTier::Compact);
    assert_eq!(WidthTier::of(59, Density::Normal), WidthTier::Narrow);
    assert_eq!(WidthTier::of(200, Density::Compact), WidthTier::Compact);
}

#[test]
fn should_read_every_preference_word_its_setting_documents() {
    for word in TtyPreference::WORDS {
        assert!(TtyPreference::from_word(word).is_some());
    }
    assert_eq!(
        ColorPreference::from_word("always"),
        Some(ColorPreference::Always)
    );
    assert_eq!(ColorPreference::from_word("sometimes"), None);
}

#[test]
fn should_open_an_interactive_view_only_where_keys_are_read_and_the_cursor_moves() {
    assert!(profile(at_a_terminal(), CAPABLE, Preferences::default()).interactive_views());
    let piped_in = TerminalFacts {
        stdin_is_tty: false,
        ..at_a_terminal()
    };
    assert!(!profile(piped_in, CAPABLE, Preferences::default()).interactive_views());
    assert!(
        !profile(at_a_terminal(), &[("TERM", "dumb")], Preferences::default()).interactive_views()
    );
}

#[test]
fn should_choose_the_safer_value_for_an_unknown_capability() {
    // v0.7 §20.2: "If a capability is not known, Ono SHOULD choose the safer fallback."
    // A terminal that names itself `unknown` promises nothing; neither does one that names nothing
    // at all (ADR-1165; until then an absent `TERM` was read as a sixteen-colour terminal that
    // could be driven); an unknown size is the assumed one; a locale that promises nothing gets
    // ASCII; a terminal that has not been asked has no focus events or hyperlinks.
    let unknown = TerminalCapabilities::detect(at_a_terminal(), &[("TERM", "unknown")]);
    assert_eq!(unknown.color_depth(), ColorDepth::None);
    assert!(!unknown.cursor_addressing());
    let unnamed = TerminalCapabilities::detect(
        TerminalFacts {
            size: None,
            ..at_a_terminal()
        },
        &[],
    );
    assert_eq!(
        unnamed.color_depth(),
        ColorDepth::None,
        "a terminal nobody named is promised no colour"
    );
    assert!(
        !unnamed.cursor_addressing() && !unnamed.bracketed_paste(),
        "nor cursor addressing or bracketed paste"
    );
    assert!(
        !unnamed.cursor_position_report(),
        "and it is never asked where its cursor is"
    );
    assert_eq!(
        unnamed.unicode(),
        UnicodeLevel::Ascii,
        "no locale, no promise of UTF-8"
    );
    assert_eq!(unnamed.width(), 80, "an unknown size is the assumed width");
    assert_eq!(
        unnamed.height(),
        None,
        "and an unknown height stays unknown"
    );
    assert!(!unnamed.focus_events() && !unnamed.hyperlinks());
}

#[test]
fn should_show_progress_only_at_a_standard_error_that_is_a_terminal() {
    // v0.7 §18.5 and ADR-1186: progress is written beside the diagnostics, so a standard error
    // that is a file or a pipe never receives it, whatever `render.progress` says.
    let mut log = at_a_terminal();
    log.stderr_is_tty = false;
    for asked in [
        ono_render::ProgressPreference::Auto,
        ono_render::ProgressPreference::On,
    ] {
        let mut preferences = Preferences::default();
        preferences.progress = asked;
        assert_eq!(
            profile(log, CAPABLE, preferences).progress(),
            Progress::Off,
            "{asked:?} with standard error redirected"
        );
    }
    // A standard output that is redirected does not take a terminal's progress away.
    let mut piped = at_a_terminal();
    piped.stdout_is_tty = false;
    assert_eq!(
        profile(piped, CAPABLE, Preferences::default()).progress(),
        Progress::Live
    );
}

#[test]
fn should_move_no_cursor_for_the_progress_of_a_script_at_a_terminal() {
    // v0.7 §4.3: non-interactive execution "MUST NOT emit cursor-motion control sequences unless
    // an explicit human-rendering command intentionally targets a terminal sink" (R-REV item 1,
    // ADR-1247). `ono -c` and a script at a terminal get no progress by default, and the static
    // lines — which move no cursor — when `render.progress = on` asks for them.
    let mut script = at_a_terminal();
    script.interactive = false;
    assert_eq!(
        profile(script, CAPABLE, Preferences::default()).progress(),
        Progress::Off,
        "auto, in a script"
    );
    let mut preferences = Preferences::default();
    preferences.progress = ono_render::ProgressPreference::On;
    assert_eq!(
        profile(script, CAPABLE, preferences).progress(),
        Progress::Static,
        "on, in a script"
    );
}

#[test]
fn should_show_progress_statically_where_the_terminal_cannot_be_driven_and_it_is_asked_for() {
    // v0.7 §4.8, §29.3: a dumb terminal and `--plain` never get a line drawn over itself; `on`
    // gives them the static form, `auto` nothing, and `off` is off everywhere (ADR-1186).
    let dumb = &[("TERM", "dumb")][..];
    let mut preferences = Preferences::default();
    assert_eq!(
        profile(at_a_terminal(), dumb, preferences).progress(),
        Progress::Off
    );
    preferences.progress = ono_render::ProgressPreference::On;
    assert_eq!(
        profile(at_a_terminal(), dumb, preferences).progress(),
        Progress::Static
    );
    preferences.tty = ono_render::TtyPreference::Plain;
    assert_eq!(
        profile(at_a_terminal(), CAPABLE, preferences).progress(),
        Progress::Static
    );
    preferences.progress = ono_render::ProgressPreference::Off;
    preferences.tty = ono_render::TtyPreference::Auto;
    assert_eq!(
        profile(at_a_terminal(), CAPABLE, preferences).progress(),
        Progress::Off
    );
}

/// Six fields of thirteen cells, none of them identity or safety state: 88 columns wide in full,
/// so every tier's width has to give some up, and below the full tier the tier decides how many.
fn six_fields() -> Vec<ono_value::Value> {
    use ono_value::{FieldDef, FieldType, Provenance, RecordValue, Schema, SchemaId, Value};
    use std::sync::Arc;
    let mut builder = Schema::builder(SchemaId::new("ono.test.tiers", 1), "Tiers");
    for name in ["aa", "bb", "cc", "dd", "ee", "ff"] {
        builder = builder.field(FieldDef::new(name, FieldType::String).nullable());
    }
    let schema = Arc::new(builder.build().expect("a valid schema"));
    (0..3)
        .map(|row| {
            let mut record = RecordValue::builder(
                Arc::clone(&schema),
                Provenance::local("test", schema.id().clone()),
            );
            for name in ["aa", "bb", "cc", "dd", "ee", "ff"] {
                record = record
                    .set(name, Value::string(&format!("{row}-{name}-value-x")))
                    .expect("a declared field");
            }
            Value::Record(Arc::new(record.build()))
        })
        .collect()
}

#[test]
fn should_compact_at_the_tier_thresholds_and_never_switch_a_mode() {
    // v0.7 §9.4: "There is no normative width at which Ono changes \"mode\"", and the thresholds
    // MUST be centralised and deterministic; ADR-1129: the tiers are density defaults over
    // ADR-0073 and ADR-0979, never a mode.
    let at = |width: usize, density: Density| {
        let facts = TerminalFacts {
            size: Some((width, 40)),
            ..at_a_terminal()
        };
        let mut preferences = Preferences::default();
        preferences.density = density;
        profile(facts, CAPABLE, preferences)
    };
    let reference = at(120, Density::Normal);
    let bands = [
        (20, WidthTier::Narrow),
        (40, WidthTier::Narrow),
        (59, WidthTier::Narrow),
        (60, WidthTier::Compact),
        (79, WidthTier::Compact),
        (80, WidthTier::Full),
        (120, WidthTier::Full),
        (200, WidthTier::Full),
    ];
    for (width, tier) in bands {
        for density in [Density::Normal, Density::Compact] {
            let chosen = at(width, density);
            assert_eq!(chosen.width(), width);
            // The tier is a function of the width and the density alone, the same every time.
            let expected = if density == Density::Compact && tier == WidthTier::Full {
                WidthTier::Compact
            } else {
                tier
            };
            assert_eq!(WidthTier::of(chosen.width(), chosen.density()), expected);
            assert_eq!(WidthTier::of(width, density), WidthTier::of(width, density));
            // And it switches no mode: styling, the streams' presentations, colour, Unicode,
            // cursor movement, line editing, interactive views, guidance and paste are those of a
            // wide terminal.
            assert_eq!(
                (
                    chosen.styling(),
                    chosen.stdout(),
                    chosen.stderr(),
                    chosen.color_depth(),
                    chosen.unicode(),
                    chosen.cursor_movement(),
                    chosen.line_editing(),
                    chosen.interactive_views(),
                    chosen.guidance(),
                    chosen.bracketed_paste(),
                ),
                (
                    reference.styling(),
                    reference.stdout(),
                    reference.stderr(),
                    reference.color_depth(),
                    reference.unicode(),
                    reference.cursor_movement(),
                    reference.line_editing(),
                    reference.interactive_views(),
                    reference.guidance(),
                    reference.bracketed_paste(),
                ),
                "{width} columns at {density:?} density changed a mode"
            );
        }
    }

    // The rich table compacts exactly where the tiers say — from 80 columns every field stays and
    // the width only shortens them, from 60 the tier keeps four, below 60 three — and is still
    // the same table of the same rows on both sides of each threshold.
    let values = six_fields();
    let renderer = ono_render::Renderer::in_zone(jiff::tz::TimeZone::UTC);
    let columns = |width: usize, density: Density| {
        let lines = ono_render::Layout::new(width)
            .rich(true, density)
            .render_view(&renderer, &values, ono_render::View::Table);
        let header = lines.first().cloned().unwrap_or_default();
        let rows = lines
            .iter()
            .skip(1)
            .filter(|line| line.contains("-value-x"))
            .count();
        (header.split_whitespace().count(), rows, lines)
    };
    for (width, density, shown) in [
        (200, Density::Normal, 6),
        (80, Density::Normal, 6),
        (79, Density::Normal, 4),
        (60, Density::Normal, 4),
        (59, Density::Normal, 3),
        (40, Density::Normal, 3),
        (200, Density::Compact, 4),
    ] {
        let (count, rows, lines) = columns(width, density);
        assert_eq!(
            count, shown,
            "{width} columns at {density:?}: the tier's field set: {lines:#?}"
        );
        assert_eq!(
            rows, 3,
            "{width} columns: every row is still drawn: {lines:#?}"
        );
    }
}
