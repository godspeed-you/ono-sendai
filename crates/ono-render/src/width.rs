//! How wide text is on a terminal, and how it is shortened to fit: one implementation for every
//! renderer, every domain renderer and the editor caret (v0.7 §20.3, §15.3, §10.6; ADR-1143).
//!
//! The unit is the *grapheme cluster* — what a reader sees as one character. `e` followed by a
//! combining acute accent is one cluster one cell wide, a family emoji joined by zero-width
//! joiners is one cluster two cells wide, and a regional-indicator pair is one flag. Counting
//! `char`s gets every one of those wrong, and the renderers that did so drew columns that did not
//! line up and cut a flag in half.
//!
//! East Asian *ambiguous* characters (`½`, `→`, `—`) are one cell. That is what a terminal outside
//! a CJK locale draws, and v0.7 §45.5 asks for an ASCII-safe fallback, not a wider guess, where
//! the terminal's own reading is uncertain: a renderer that must not misalign uses ASCII
//! symbols when the terminal capability says Unicode is not promised.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The one visible mark a shortened text carries (v0.7 §15.3).
///
/// Three ASCII dots rather than `…`: it is one cell on every terminal and in every locale, it
/// survives a copy into an ASCII-only medium, and nobody mistakes it for part of a value the way
/// a lone U+2026 at the end of a path can be.
pub const TRUNCATION_MARKER: &str = "...";

/// The grapheme clusters of `text`, in order.
///
/// ```
/// let clusters: Vec<&str> = ono_render::graphemes("e\u{301}x").collect();
/// assert_eq!(clusters, ["e\u{301}", "x"]);
/// ```
pub fn graphemes(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.graphemes(true)
}

/// How many terminal cells one grapheme cluster occupies.
#[must_use]
pub fn grapheme_width(cluster: &str) -> usize {
    cluster.width()
}

/// How many terminal cells `text` occupies.
///
/// ```
/// use ono_render::display_width;
/// assert_eq!(display_width("nginx"), 5);
/// assert_eq!(display_width("日本"), 4);
/// assert_eq!(display_width("e\u{301}"), 1);
/// ```
#[must_use]
pub fn display_width(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    text.graphemes(true).map(grapheme_width).sum()
}

/// `text` shortened to at most `width` cells, with [`TRUNCATION_MARKER`] where it was cut.
///
/// Text that fits is returned unchanged. A cut never splits a grapheme cluster, so the result may
/// be a cell narrower than `width` when a wide character would have straddled the edge. Where not
/// even the marker fits, as much of the marker as fits is returned: a cut value is never shown as
/// though it were whole (v0.7 §15.3).
///
/// ```
/// use ono_render::truncate;
/// assert_eq!(truncate("postgres: checkpointer", 12), "postgres:...");
/// assert_eq!(truncate("nginx", 12), "nginx");
/// assert_eq!(truncate("nginx", 2), "..");
/// ```
#[must_use]
pub fn truncate(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    let marker = TRUNCATION_MARKER.len();
    if width <= marker {
        return TRUNCATION_MARKER[..width].to_owned();
    }
    let budget = width - marker;
    let mut kept = String::new();
    let mut used = 0;
    for cluster in text.graphemes(true) {
        let cells = grapheme_width(cluster);
        if used + cells > budget {
            break;
        }
        used += cells;
        kept.push_str(cluster);
    }
    kept.push_str(TRUNCATION_MARKER);
    kept
}

/// `text` shortened to at most `width` cells by giving up its *beginning*, with
/// [`TRUNCATION_MARKER`] where it was cut — for a path, whose end is what tells two apart.
///
/// ```
/// use ono_render::truncate_start;
/// assert_eq!(truncate_start("/srv/app/config.bak", 12), "...onfig.bak");
/// assert_eq!(truncate_start("/srv", 12), "/srv");
/// ```
#[must_use]
pub fn truncate_start(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    let marker = TRUNCATION_MARKER.len();
    if width <= marker {
        return TRUNCATION_MARKER[..width].to_owned();
    }
    let budget = width - marker;
    let mut kept: Vec<&str> = Vec::new();
    let mut used = 0;
    for cluster in text.graphemes(true).rev() {
        let cells = grapheme_width(cluster);
        if used + cells > budget {
            break;
        }
        used += cells;
        kept.push(cluster);
    }
    let mut shortened = TRUNCATION_MARKER.to_owned();
    shortened.extend(kept.into_iter().rev());
    shortened
}

/// `text` shortened to at most `width` cells by giving up its *middle*, with
/// [`TRUNCATION_MARKER`] where it was cut — for a value that identifies an object, whose
/// beginning says what it is and whose end often tells two apart (ADR-1246).
///
/// ```
/// use ono_render::truncate_middle;
/// assert_eq!(truncate_middle("very-long-shared-prefix-alpha", 16), "very-lo...-alpha");
/// assert_eq!(truncate_middle("nginx", 12), "nginx");
/// ```
#[must_use]
pub fn truncate_middle(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    let marker = TRUNCATION_MARKER.len();
    if width <= marker {
        return TRUNCATION_MARKER[..width].to_owned();
    }
    let budget = width - marker;
    let tail_budget = budget / 2;
    let mut tail: Vec<&str> = Vec::new();
    let mut used = 0;
    for cluster in text.graphemes(true).rev() {
        let cells = grapheme_width(cluster);
        if used + cells > tail_budget {
            break;
        }
        used += cells;
        tail.push(cluster);
    }
    let head_budget = budget - used;
    let mut head = String::new();
    let mut used = 0;
    for cluster in text.graphemes(true) {
        let cells = grapheme_width(cluster);
        if used + cells > head_budget {
            break;
        }
        used += cells;
        head.push_str(cluster);
    }
    head.push_str(TRUNCATION_MARKER);
    head.extend(tail.into_iter().rev());
    head
}

/// `text` padded with spaces on the right to `width` cells; text already as wide is unchanged.
///
/// ```
/// assert_eq!(ono_render::pad("日本", 6), "日本  ");
/// ```
#[must_use]
pub fn pad(text: &str, width: usize) -> String {
    let used = display_width(text);
    let mut padded = text.to_owned();
    padded.extend(std::iter::repeat_n(' ', width.saturating_sub(used)));
    padded
}

/// `text` occupying exactly `width` cells: shortened with the marker when it is wider, padded
/// when it is narrower.
///
/// ```
/// assert_eq!(ono_render::fit("nginx", 7), "nginx  ");
/// assert_eq!(ono_render::fit("postgres", 7), "post...");
/// ```
#[must_use]
pub fn fit(text: &str, width: usize) -> String {
    pad(&truncate(text, width), width)
}
