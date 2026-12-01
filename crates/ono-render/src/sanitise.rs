//! The one boundary between untrusted text and the terminal (v0.7 §32.1, §32.2; ADR-1149).
//!
//! Everything a value carries — a filename, a process name, a container label, a field an adapter
//! read from another program, a string a plugin or a remote peer sent — is data, and data must
//! not be able to drive the terminal it is shown on. This module is where that is decided, for
//! the rich path and the plain path alike, and every other place that shows such text calls it.
//!
//! It is a *presentation* boundary. A pipeline, `to json` and every serialiser keep the original
//! bytes: a value is only made safe at the moment it becomes characters on a screen.

use std::fmt::Write as _;

use unicode_segmentation::UnicodeSegmentation;

/// Replaces every character that could drive or deceive a terminal with a visible, inert
/// spelling of itself.
///
/// What is replaced, by `\u{…}` with the character's code point in hexadecimal:
///
/// - every C0 control (U+0000–U+001F) — `ESC`, so neither a CSI nor an OSC sequence (window
///   title, OSC 8 hyperlink, OSC 52 clipboard) can begin; `BEL` and `ST`'s parts, so none can end;
///   carriage return and backspace, which overwrite what came before; **and newline and tab**;
/// - DEL (U+007F) and every C1 control (U+0080–U+009F), among them the one-byte CSI (U+009B),
///   OSC (U+009D) and ST (U+009C) some terminals still honour;
/// - the Unicode bidirectional controls (U+061C, U+200E, U+200F, U+202A–U+202E, U+2066–U+2069),
///   which reorder what is drawn so a reader sees text that is not there (Trojan Source);
/// - the invisible format characters (zero-width space U+200B, zero-width non-joiner U+200C, word
///   joiner U+2060–U+2064, U+FEFF, the soft hyphen U+00AD, the other `Cf` characters) and the line
///   and paragraph separators U+2028 and U+2029, which make two different values look the same
///   or end a line where no line ends.
///
/// Two uses of a format character are what they look like and are kept: a zero-width joiner
/// *inside* an emoji sequence (`👨‍👩‍👧` is one picture, and escaping its joiners would show three
/// people and two codes), and the tag characters of a subdivision flag after U+1F3F4. Every other
/// joiner — one that joins nothing — is shown.
///
/// **A newline and a tab are escaped too.** A table cell holding `"evil\nroot      1"` would
/// otherwise render as two terminal lines, the second indistinguishable from a real row, and a
/// filename may contain a newline. A caller with genuinely multi-line output splits it into lines
/// and sanitises each, which is what every renderer in this crate does: the layout decides where
/// lines end, never a value.
///
/// The replacement keeps the meaning visible and copyable (v0.7 §2 invariant 20): a reader can
/// see that the value held a control character, and which.
///
/// ```
/// use ono_render::sanitise;
/// assert_eq!(sanitise("nginx"), "nginx");
/// assert_eq!(sanitise("a\u{1b}[31mb"), "a\\u{1b}[31mb");
/// assert_eq!(sanitise("evil\u{202e}gpj.exe"), "evil\\u{202e}gpj.exe");
/// ```
#[must_use]
pub fn sanitise(text: &str) -> String {
    if text.is_ascii() && !text.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return text.to_owned();
    }
    if !text.chars().any(unsafe_character) {
        return text.to_owned();
    }
    let mut safe = String::with_capacity(text.len() + 8);
    let escape = |safe: &mut String, character: char| {
        let _ = write!(safe, "\\u{{{:x}}}", character as u32);
    };
    // Grapheme clusters are only needed to tell a joiner inside an emoji sequence, and a flag's
    // tags, from one that joins nothing; text without either is checked a character at a time.
    let joins = text.chars().any(|character| {
        character == '\u{200d}' || ('\u{e0020}'..='\u{e007f}').contains(&character)
    });
    if !joins {
        for character in text.chars() {
            if unsafe_character(character) {
                escape(&mut safe, character);
            } else {
                safe.push(character);
            }
        }
        return safe;
    }
    for cluster in text.graphemes(true) {
        let first = cluster.chars().next();
        // A subdivision flag is U+1F3F4, a few tag letters and the cancel tag: a longer run of
        // tags is text hidden behind a flag, not a flag (F1-SEC N2).
        let tags = cluster
            .chars()
            .filter(|character| ('\u{e0020}'..='\u{e007f}').contains(character))
            .count();
        let flag = first == Some('\u{1f3f4}') && tags <= FLAG_TAGS;
        let mut characters = cluster.chars().peekable();
        while let Some(character) = characters.next() {
            let kept = match character {
                // A joiner followed, inside its cluster, by a picture is joining an emoji
                // sequence (UAX #29 GB11). One followed by another joiner, a variation selector
                // or a mark stays in the cluster by GB9 and joins nothing.
                '\u{200d}' => characters.peek().is_some_and(|next| {
                    !unsafe_character(*next)
                        && crate::grapheme_width(next.encode_utf8(&mut [0u8; 4])) > 0
                }),
                // The tag characters of a subdivision flag (U+1F3F4 + tags + U+E007F).
                '\u{e0020}'..='\u{e007f}' => flag,
                _ => !unsafe_character(character),
            };
            if kept {
                safe.push(character);
            } else {
                escape(&mut safe, character);
            }
        }
    }
    safe
}

/// The most tag characters a subdivision flag carries: the region, the subdivision and the
/// cancel tag (`gbsct` and U+E007F).
const FLAG_TAGS: usize = 7;

/// Whether `character` is one the terminal must never receive raw from a value.
fn unsafe_character(character: char) -> bool {
    character.is_control() || format_character(character) || invisible_letter(character)
}

/// Characters that are not format characters but draw nothing a reader can see: the combining
/// grapheme joiner and the Hangul fillers, behind which one name can pass for another
/// (F1-SEC N2, ADR-1169).
fn invisible_letter(character: char) -> bool {
    matches!(
        character,
        '\u{034f}' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}'
    )
}

/// The Unicode `Cf` (format) characters, and the line and paragraph separators: the one table,
/// kept beside the JSON writer that escapes the same characters (ADR-1168).
fn format_character(character: char) -> bool {
    ono_value::is_format_character(character)
}
