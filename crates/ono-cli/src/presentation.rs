//! The presentation decisions in words: what the presentation trace records (v0.7 §34; ADR-1268).
//!
//! Every word here belongs to a closed vocabulary — a styling, a destination, a colour depth, a
//! precedence source — so a traced event built from them cannot carry a result's payload (§34.3).

use ono_core::trace::{self, Field};
use ono_render::{
    ColorDepth, Density, Presentation, PresentationDescriptor, Progress, Shape, Styling,
    TerminalCapabilities, TerminalProfile, Tier, UnicodeLevel, ViewFamily, WidthTier,
};

/// The styling's word.
#[must_use]
pub const fn styling_word(styling: Styling) -> &'static str {
    match styling {
        Styling::Rich => "rich",
        Styling::Plain => "plain",
    }
}

/// The destination projection's word.
#[must_use]
pub const fn presentation_word(presentation: Presentation) -> &'static str {
    match presentation {
        Presentation::Terminal => "terminal",
        Presentation::Plain => "plain",
        Presentation::Pipe => "pipe",
        Presentation::Redirect => "redirect",
    }
}

/// The colour depth's word.
#[must_use]
pub const fn color_word(depth: ColorDepth) -> &'static str {
    match depth {
        ColorDepth::Ansi16 => "ansi16",
        ColorDepth::Ansi256 => "ansi256",
        ColorDepth::TrueColor => "truecolor",
        _ => "none",
    }
}

/// The density's word, as `render.density` spells it.
#[must_use]
pub const fn density_word(density: Density) -> &'static str {
    match density {
        Density::Normal => "normal",
        Density::Compact => "compact",
    }
}

/// How progress is shown, in a word.
#[must_use]
pub const fn progress_word(progress: Progress) -> &'static str {
    match progress {
        Progress::Off => "off",
        Progress::Static => "static",
        Progress::Live => "live",
    }
}

/// The width tier's word (v0.7 §9.4).
#[must_use]
pub const fn tier_word(tier: WidthTier) -> &'static str {
    match tier {
        WidthTier::Full => "full",
        WidthTier::Compact => "compact",
        WidthTier::Narrow => "narrow",
    }
}

/// The precedence source's word, in v0.7 §5.5's terms: the shape tier is its "generic
/// type-based fallback" (ADR-1266).
#[must_use]
pub const fn source_word(tier: Tier) -> &'static str {
    match tier {
        Tier::UserProjection => "user_projection",
        Tier::CommandHint => "command_hint",
        Tier::Schema => "schema",
        Tier::Shape => "fallback",
    }
}

/// What the values have in common, in a word.
#[must_use]
pub const fn shape_word(shape: Shape) -> &'static str {
    match shape {
        Shape::Empty => "empty",
        Shape::Records => "records",
        Shape::Maps => "maps",
        Shape::Scalars => "scalars",
        _ => "mixed",
    }
}

/// `presentation.capabilities_detected`: what the terminal capability record says (ADR-1141).
pub fn trace_capabilities(capabilities: &TerminalCapabilities) {
    if !trace::enabled() {
        return;
    }
    let facts = capabilities.facts();
    let (columns, rows) = facts.size.unwrap_or((0, 0));
    trace::event(
        "presentation.capabilities_detected",
        &[
            ("stdin_terminal", Field::Flag(facts.stdin_is_tty)),
            ("stdout_terminal", Field::Flag(facts.stdout_is_tty)),
            ("stderr_terminal", Field::Flag(facts.stderr_is_tty)),
            ("interactive", Field::Flag(facts.interactive)),
            ("dumb", Field::Flag(capabilities.is_dumb())),
            ("color", Field::Word(color_word(capabilities.color_depth()))),
            (
                "unicode",
                Field::Flag(capabilities.unicode() == UnicodeLevel::Unicode),
            ),
            (
                "cursor_addressing",
                Field::Flag(capabilities.cursor_addressing()),
            ),
            (
                "bracketed_paste",
                Field::Flag(capabilities.bracketed_paste()),
            ),
            ("columns", count_or_absent(facts.size.map(|_| columns))),
            ("rows", count_or_absent(facts.size.map(|_| rows))),
            ("width", Field::Count(capabilities.width() as u64)),
        ],
    );
}

/// `presentation.profile_selected`: the TTY presentation profile now in force (ADR-1141).
pub fn trace_profile(profile: &TerminalProfile) {
    if !trace::enabled() {
        return;
    }
    trace::event(
        "presentation.profile_selected",
        &[
            ("styling", Field::Word(styling_word(profile.styling()))),
            ("stdout", Field::Word(presentation_word(profile.stdout()))),
            ("stderr", Field::Word(presentation_word(profile.stderr()))),
            ("color", Field::Word(color_word(profile.color_depth()))),
            ("unicode", Field::Flag(profile.unicode())),
            ("density", Field::Word(density_word(profile.density()))),
            ("guidance", Field::Flag(profile.guidance())),
            ("progress", Field::Word(progress_word(profile.progress()))),
            ("width", Field::Count(profile.width() as u64)),
            (
                "width_tier",
                Field::Word(tier_word(WidthTier::of(profile.width(), profile.density()))),
            ),
        ],
    );
}

/// `presentation.descriptor_resolved`: which source won each question for a run of values
/// (ADR-1156). The schema id and the counts only — never a field name, which for a map is data.
pub fn trace_descriptor(descriptor: &PresentationDescriptor, values: usize) {
    if !trace::enabled() {
        return;
    }
    let schema = descriptor.source().map(ToString::to_string);
    trace::event(
        "presentation.descriptor_resolved",
        &[
            ("values", Field::Count(values as u64)),
            (
                "schema",
                schema.as_deref().map_or(Field::Absent, Field::Word),
            ),
            ("shape", Field::Word(shape_word(descriptor.shape()))),
            ("view", Field::Word(descriptor.view().name())),
            (
                "view_source",
                Field::Word(source_word(descriptor.view_tier())),
            ),
            (
                "fields",
                Field::Count(descriptor.field_order().len() as u64),
            ),
            (
                "fields_source",
                Field::Word(source_word(descriptor.columns_tier())),
            ),
        ],
    );
}

/// `presentation.view_selected`: the family that draws a rendering, and in which projection.
pub fn trace_view(family: ViewFamily, rich: bool, presentation: Presentation) {
    trace::event(
        "presentation.view_selected",
        &[
            ("view", Field::Word(family.name())),
            (
                "projection",
                Field::Word(if rich { "rich" } else { "plain" }),
            ),
            ("presentation", Field::Word(presentation_word(presentation))),
        ],
    );
}

/// `presentation.render_fallback`: a step of v0.7 §5.6's chain — to `plain`, or to `unrendered`
/// when nothing could be drawn (ADR-1167).
pub fn trace_fallback(to: &str) {
    trace::event("presentation.render_fallback", &[("to", Field::Word(to))]);
}

/// A count, or `null` where nothing is known.
fn count_or_absent(count: Option<usize>) -> Field<'static> {
    count.map_or(Field::Absent, |count| Field::Count(count as u64))
}
