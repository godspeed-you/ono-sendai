//! Tracing of presentation decisions (v0.7 §34; ADR-1268).
//!
//! A developer who wants to know why output was drawn the way it was sets
//! `ONO_PRESENTATION_TRACE` to a file before starting the shell; each decision then appends one
//! JSON object to it — the profile selected, the terminal capabilities detected, a descriptor
//! resolved, a view selected, a fallback taken, a completion or guidance request, a resize, a
//! retained result evicted. Nothing is traced otherwise, and nothing ever depends on the trace: a
//! file that cannot be written is simply not written (v0.7 §5.8).
//!
//! A [`Field`] is a word, a count or a flag. There is no variant for a value of the language, so a
//! trace cannot carry a result's payload (§34.3): callers pass the words of closed vocabularies,
//! schema ids, counts and sizes.

use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

/// The process-environment variable naming the trace file.
pub const VARIABLE: &str = "ONO_PRESENTATION_TRACE";

/// One field of a traced event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field<'a> {
    /// A word of a closed vocabulary — `rich`, `table`, `user_projection` — or a schema id.
    /// Never a value, a field name of a map, a command line or a path.
    Word(&'a str),
    /// A count, a size or a number such as a result reference.
    Count(u64),
    /// A yes or no.
    Flag(bool),
    /// Nothing known: written as `null`.
    Absent,
}

/// The trace file, opened once for appending; `None` when tracing is off or the file could not be
/// opened.
///
/// The variable is inherited by every `ono` a session starts, so the file is opened as one the
/// person owns or nothing: a symlink is not followed, a FIFO or a device is not waited on or
/// written to, a file another account owns is left alone, and an existing file is made private
/// before the first line goes in (FINAL-SEC N1, ADR-1331).
fn sink() -> Option<&'static Mutex<File>> {
    static SINK: OnceLock<Option<Mutex<File>>> = OnceLock::new();
    SINK.get_or_init(|| {
        let path = std::env::var_os(VARIABLE).filter(|path| !path.is_empty())?;
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(
                (nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK).bits(),
            );
        }
        let file = options.open(path).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let metadata = file.metadata().ok()?;
            if !metadata.is_file() || metadata.uid() != nix::unistd::geteuid().as_raw() {
                return None;
            }
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .ok()?;
        }
        Some(Mutex::new(file))
    })
    .as_ref()
}

/// Whether events are being traced — so a caller can skip assembling fields nobody will read.
#[must_use]
pub fn enabled() -> bool {
    sink().is_some()
}

/// Appends one event, `name` and `fields`, to the trace; does nothing when tracing is off.
///
/// The line is written whole, in one append, so the events of two processes tracing to one file
/// do not interleave inside a line. A failed write is ignored: the trace is never a reason to
/// fail (ADR-0549).
pub fn event(name: &str, fields: &[(&str, Field<'_>)]) {
    let Some(sink) = sink() else {
        return;
    };
    let line = encode(name, std::process::id(), fields);
    if let Ok(mut file) = sink.lock() {
        let _ = file.write_all(line.as_bytes());
    }
}

/// One event as a line of JSON: the event's name, the process id, then the fields in order.
fn encode(name: &str, pid: u32, fields: &[(&str, Field<'_>)]) -> String {
    let mut line = String::from("{\"event\":");
    quote(name, &mut line);
    line.push_str(",\"pid\":");
    line.push_str(&pid.to_string());
    for (key, field) in fields {
        line.push(',');
        quote(key, &mut line);
        line.push(':');
        match field {
            Field::Word(word) => quote(word, &mut line),
            Field::Count(count) => line.push_str(&count.to_string()),
            Field::Flag(flag) => line.push_str(if *flag { "true" } else { "false" }),
            Field::Absent => line.push_str("null"),
        }
    }
    line.push_str("}\n");
    line
}

/// `text` as a JSON string, every character JSON requires escaped.
fn quote(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // JSON's own rule (RFC 8259 §7): every character below the space is escaped. The
            // trace is a file for a program to read, not a terminal, so this is encoding — the
            // terminal's sanitiser is `ono_render::sanitise`.
            control if control < ' ' => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_encode_an_event_as_one_line_of_json() {
        let line = encode(
            "presentation.profile_selected",
            7,
            &[
                ("styling", Field::Word("rich")),
                ("width", Field::Count(80)),
                ("guidance", Field::Flag(true)),
                ("height", Field::Absent),
            ],
        );
        assert_eq!(
            line,
            "{\"event\":\"presentation.profile_selected\",\"pid\":7,\"styling\":\"rich\",\
             \"width\":80,\"guidance\":true,\"height\":null}\n",
            "one object per line, fields in the order given"
        );
    }

    #[test]
    fn should_escape_quotes_and_control_characters_so_a_word_cannot_end_the_line() {
        let line = encode("e", 1, &[("word", Field::Word("a\"b\\c\nd\u{1b}e"))]);
        assert_eq!(
            line, "{\"event\":\"e\",\"pid\":1,\"word\":\"a\\\"b\\\\c\\nd\\u001be\"}\n",
            "a quote, a backslash, a newline and an escape are written escaped"
        );
        assert_eq!(line.matches('\n').count(), 1, "exactly one line per event");
    }
}
