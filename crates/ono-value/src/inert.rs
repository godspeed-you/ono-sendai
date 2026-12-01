//! The characters that draw nothing of their own, and JSON text that carries none of them raw
//! (v0.7 §27, §32.1; ADR-1149, ADR-1168).

use std::fmt::Write as _;

/// The Unicode `Cf` (format) characters, and the line and paragraph separators.
///
/// The table is Unicode 16's `Cf` list. A format character draws nothing of its own; each of them
/// either steers how the text around it is drawn or is invisible. The sanitisation boundary of
/// `ono-render` shows them as escapes; [`escape_invisible_json`] writes them as JSON escapes.
#[must_use]
pub fn is_format_character(character: char) -> bool {
    matches!(
        character,
        '\u{00ad}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061c}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// `json` — text a JSON serialiser wrote — with DEL, every C1 control and every format character
/// written as a `\u` escape (a surrogate pair above the Basic Multilingual Plane).
///
/// The JSON value is the same (RFC 8259 §7: any character may be escaped), so whatever reads the
/// document reads what was written; only its bytes no longer hold a one-byte CSI or OSC a terminal
/// honours, a bidi override that reorders the line, or an invisible character, wherever they go.
/// JSON's structure is ASCII, so every such character in the text is inside a string, and an
/// escape is valid there. The C0 controls are escaped by every serialiser already.
///
/// ```
/// let written = ono_value::escape_invisible_json("[\"a\u{9b}b\u{202e}c\"]".to_owned());
/// assert_eq!(written, "[\"a\\u009bb\\u202ec\"]");
/// ```
#[must_use]
pub fn escape_invisible_json(json: String) -> String {
    if !json.chars().any(invisible) {
        return json;
    }
    let mut escaped = String::with_capacity(json.len() + 16);
    for character in json.chars() {
        if invisible(character) {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                let _ = write!(escaped, "\\u{unit:04x}");
            }
        } else {
            escaped.push(character);
        }
    }
    escaped
}

fn invisible(character: char) -> bool {
    matches!(character, '\u{7f}'..='\u{9f}') || is_format_character(character)
}
