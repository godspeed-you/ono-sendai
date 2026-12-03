//! Text rendering for the spatial interface (spec v0.4 §23, §24, §39, §45.4).
//!
//! §45.4 gives this crate the compact textual place view, and ends with the sentence that
//! constrains everything in it:
//!
//! > It MUST NOT invent semantic nodes/edges.
//!
//! So nothing here asks a provider anything, computes a relationship, or decides what is
//! navigable. It is handed the [`ono.place-view/1`] record `look` built and turns it into lines.
//! Every exit it prints is an exit the view declared; every group it marks as enterable is one
//! the view marked `navigable`, because §24.2 forbids a renderer from implying an exit that is
//! not one; and a group whose state says its contents could not be read shows that state instead
//! of a number, because §35.2 makes "files — permission denied for 14 process FDs" a different
//! fact from "files — 0".
//!
//! The headings are presentation and the object underneath stays structured (§6.1): `look --json`
//! writes the record itself, and this is one way of reading it aloud.
//!
//! [`ono.place-view/1`]: https://example.invalid

#![allow(
    clippy::missing_errors_doc,
    reason = "nothing here fails: a field the view did not carry is simply not printed"
)]

use ono_value::{RecordValue, Value};

pub mod map;
pub mod view;

pub use map::{Charset, MapLine, map_lines, spatial_map};
pub use view::{Action, Effect, Key, Keymap, MapView};

/// How wide a label column is before the counts start.
const LABEL_WIDTH: usize = 14;

/// How many lines a section of the place view shows before it counts the rest (v0.7 §44.1): a
/// busy host's processes place has a landmark per kernel thread, and every one of them is in the
/// value.
const SECTION_LINES: usize = 12;

/// The lines a `PlaceView` reads as, at a terminal `width` columns wide (§23.1, §39.3).
///
/// The width is honoured rather than assumed: §39.3 requires the rendering to remain usable at 80
/// and at 40 columns, so nothing here is laid out to a fixed page and every line is truncated to
/// what actually fits.
#[must_use]
pub fn place_view(view: &RecordValue, width: usize) -> Vec<String> {
    place_view_cells(view, width)
        .into_iter()
        .map(|cell| cell.text().to_owned())
        .collect()
}

/// [`place_view`], with the role each semantic word plays (v0.7 §7.4, §44.2; ADR-1242): a
/// tombstone and a link that is not connected play the warning role their words already state;
/// everything else is ordinary text.
#[must_use]
pub fn place_view_cells(view: &RecordValue, width: usize) -> Vec<ono_render::Cell> {
    place_view_cells_in(view, width, Charset::Unicode)
}

/// [`place_view_cells`] in `charset`: what the renderer writes itself — the dash between a word
/// and its detail — takes the ASCII spelling where the terminal draws no Unicode (v0.7 §29.4;
/// ADR-1303). A value's own text is the value's.
#[must_use]
pub fn place_view_cells_in(
    view: &RecordValue,
    width: usize,
    charset: Charset,
) -> Vec<ono_render::Cell> {
    let dash = charset.dash();
    let width = width.max(20);
    let mut cells: Vec<ono_render::Cell> = Vec::new();
    let mut lines = Vec::new();
    lines.push(fit(&heading(view), width));
    // §10.3: "A tombstone MUST be visually distinct." It is a line of its own, in words rather
    // than in colour, because §39.1 forbids colour from carrying meaning on its own.
    if let Some(state) = tombstone_state(view) {
        cells.extend(lines.drain(..).map(ono_render::Cell::new));
        cells.push(fit_cell(
            ono_render::Cell::styled([
                (" ".to_owned(), ono_render::Token::Foreground),
                (
                    format!("tombstone {dash} {state}"),
                    ono_render::Token::Warning,
                ),
            ]),
            width,
        ));
    }

    // §15.3 shows the boundary as its own block, directly under the heading, because it is what
    // tells a user which filesystem they are standing on before anything else about the place.
    if let Some(boundary) = record(view, "boundary") {
        lines.push(String::new());
        lines.push(" boundary".to_owned());
        for line in boundary_lines(&boundary) {
            lines.push(fit(&line, width));
        }
    }

    let groups = list(view, "groups");
    if !groups.is_empty() {
        lines.push(String::new());
        lines.push(" exits".to_owned());
        for group in &groups {
            lines.push(fit(&exit_line(group, dash), width));
        }
    }

    // §19.1: at the local root the links are part of the view — the name, the state, and the
    // round trip of a connected link or when a disconnected one was last seen.
    let links = list(view, "links");
    if !links.is_empty() {
        let at = match view.get("generated_at") {
            Some(Value::Timestamp(at)) => Some(at.as_nanosecond()),
            _ => None,
        };
        lines.push(String::new());
        lines.push(" links".to_owned());
        cells.extend(lines.drain(..).map(ono_render::Cell::new));
        for link in &links {
            cells.push(fit_cell(link_line(link, at), width));
        }
    }

    let landmarks = list(view, "landmarks");
    if !landmarks.is_empty() {
        lines.push(String::new());
        lines.push(" landmarks".to_owned());
        for landmark in landmarks.iter().take(SECTION_LINES) {
            lines.push(fit(&landmark_line(landmark, dash), width));
        }
        if let Some(rest) = landmarks
            .len()
            .checked_sub(SECTION_LINES)
            .filter(|rest| *rest > 0)
        {
            lines.push(fit(&format!("   {rest} more landmarks not shown"), width));
        }
    }

    if let Some(changed) = record(view, "changed") {
        lines.push(String::new());
        lines.push(" changed".to_owned());
        let changes = change_lines(&changed);
        for line in changes.iter().take(SECTION_LINES) {
            lines.push(fit(line, width));
        }
        if let Some(rest) = changes
            .len()
            .checked_sub(SECTION_LINES)
            .filter(|rest| *rest > 0)
        {
            lines.push(fit(&format!("   {rest} more changes not shown"), width));
        }
    }

    // §3.6's `hidden_count` counts the *neighbourhood* — the places behind the exits that the
    // view budget left out — and the line stands under the exits, where a reader takes it for
    // more of them. At the root that read as "this machine has 205 exits", which §24.2 forbids
    // the renderer from implying, so the line says what it counts (ADR-0212). Where the words
    // that say how to see them do not fit, the count still does (§39.3).
    let hidden = record(view, "neighborhood")
        .and_then(|neighborhood| integer(&neighborhood, "hidden_count"))
        .unwrap_or_default();
    if hidden > 0 {
        lines.push(String::new());
        let disclosure = format!(" {hidden} more neighbours not shown {dash} `near` lists them");
        let line = if ono_render::display_width(&disclosure) <= width {
            disclosure
        } else {
            format!(" {hidden} more neighbours not shown")
        };
        lines.push(fit(&line, width));
    }
    cells.extend(lines.into_iter().map(ono_render::Cell::new));
    cells
}

/// A line whose words play roles, cut to `width` as [`fit`] cuts a plain one (ADR-1237).
fn fit_cell(cell: ono_render::Cell, width: usize) -> ono_render::Cell {
    let fitted = fit(cell.text(), width);
    cell.shortened_to(fitted)
}

/// `SYSTEM / web01   local` — the place, the host it belongs to, and where that is (§6.1, §7.1).
///
/// The third column is the place path §21.2 writes into the prompt, so what the heading says and
/// what the prompt says are the same sentence. §5 requires the entry screen to carry "current
/// host/context identity", which is exactly this line: the link, the host and the place.
fn heading(view: &RecordValue) -> String {
    let label = text(view, "label").unwrap_or_default();
    let mut line = match text(view, "hostname") {
        Some(host) if !host.is_empty() => format!("{label} / {host}"),
        _ => label,
    };
    if let Some(path) = place_path(view) {
        line.push_str("   ");
        line.push_str(&path);
    }
    line
}

/// The place as §21.2 spells it: `local`, `local/compute`, `local/process/nginx`.
///
/// A canonical space is declared geography and carries no provider reference, and its
/// `place_path` already names the place itself; an observed object's `place_path` names the
/// parent chain it is filed under (§27.2), so the object is written under its link, its kind and
/// its name instead.
fn place_path(view: &RecordValue) -> Option<String> {
    let place = record(view, "place")?;
    let path = text(&place, "place_path").filter(|path| !path.is_empty())?;
    if place.get("canonical_ref").is_none_or(Value::is_null) {
        return Some(path);
    }
    let link = path.split('/').next().unwrap_or("local");
    let kind = text(&place, "spatial_type")?.to_ascii_lowercase();
    let name = text(&place, "display_name")?;
    Some(format!("{link}/{kind}/{name}"))
}

/// What a tombstoned place says about itself, where the view carries one (§10.3).
fn tombstone_state(view: &RecordValue) -> Option<String> {
    let place = record(view, "place")?;
    let Some(Value::Map(tombstone)) = place.get("tombstone") else {
        return None;
    };
    match tombstone.get("state") {
        Some(Value::String(state)) => Some(state.to_string()),
        _ => Some("gone".to_owned()),
    }
}

/// One exit: its label, and either how many places lie behind it or why nobody could say (§24.2).
fn exit_line(group: &RecordValue, dash: &str) -> String {
    let label = text(group, "label").unwrap_or_default();
    let state = text(group, "state").unwrap_or_default();
    // §35.2: a state that is not `available` or `empty` replaces the count. A number in its place
    // would be the false-empty rendering §42.4 forbids.
    let right = if state == "available" || state == "empty" {
        integer(group, "count").unwrap_or_default().to_string()
    } else {
        match text(group, "detail") {
            Some(detail) if !detail.is_empty() => {
                format!("{} {dash} {detail}", state.replace('_', " "))
            }
            _ => state.replace('_', " "),
        }
    };
    format!("   {label:<LABEL_WIDTH$} {right}")
}

/// One link of §19.1's link map: `prod/web01  connected  12ms`, `home/nas01  disconnected  last
/// seen 3h ago`.
///
/// `at` is when the view was made, in nanoseconds since the epoch, which is what "ago" is
/// measured from — this crate has no clock. A link that was never connected says so rather than showing an age (§35.3).
///
/// The state word plays the role `link-place.v1.yaml` gives it — a link that is not connected is
/// a degraded one (v0.7 §44.2) — read through the record's contract (ADR-1157).
fn link_line(link: &RecordValue, at: Option<i128>) -> ono_render::Cell {
    let name = text(link, "name").unwrap_or_default();
    let state = text(link, "state").unwrap_or_default();
    // A latency the link was probed for just now is the figure §19.1 shows; the handshake's
    // round trip is older and is labelled as what it is, never passed off as current (ADR-1095).
    let probed = text(link, "latency_status").unwrap_or_default();
    let detail = match (
        link.get("latency"),
        link.get("round_trip"),
        link.get("last_seen"),
    ) {
        (Some(Value::Duration(latency)), _, _) if state == "connected" => {
            brief(latency.nanoseconds())
        }
        (_, _, _) if state == "connected" && probed == "timed_out" => {
            "no answer to a probe".to_owned()
        }
        (_, Some(Value::Duration(taken)), _) if state == "connected" => {
            format!("{} at handshake", brief(taken.nanoseconds()))
        }
        (_, _, Some(Value::Timestamp(seen))) if state != "connected" => match at {
            Some(at) => format!(
                "last seen {} ago",
                brief(at.saturating_sub(seen.as_nanosecond()))
            ),
            None => format!("last seen {seen}"),
        },
        // A record with no state says nothing about the link's past (v0.2 §35.3).
        _ if state != "connected" && !state.is_empty() => "never connected".to_owned(),
        _ => String::new(),
    };
    let same = match link.get("same_host_as") {
        Some(Value::List(others)) if !others.is_empty() => format!(
            "  same host as {}",
            others
                .iter()
                .filter_map(|other| other.as_str().ok())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => String::new(),
    };
    let role = ono_value::presentation_of(link.schema())
        .field("state")
        .and_then(|field| field.role_of(&state))
        .and_then(ono_render::Token::from_name)
        .unwrap_or(ono_render::Token::Foreground);
    let gap = " ".repeat(13usize.saturating_sub(ono_render::display_width(&state)) + 1);
    ono_render::Cell::styled([
        (
            format!("   {name:<LABEL_WIDTH$} "),
            ono_render::Token::Foreground,
        ),
        (state, role),
        (
            format!("{gap}{detail}{same}"),
            ono_render::Token::Foreground,
        ),
    ])
}

/// A span of nanoseconds in the one unit a reader takes in at a glance: `12ms`, `3h`.
fn brief(nanoseconds: i128) -> String {
    const UNITS: [(i128, &str); 6] = [
        (86_400_000_000_000, "d"),
        (3_600_000_000_000, "h"),
        (60_000_000_000, "m"),
        (1_000_000_000, "s"),
        (1_000_000, "ms"),
        (1_000, "us"),
    ];
    let span = nanoseconds.max(0);
    UNITS.iter().find(|(size, _)| span >= *size).map_or_else(
        || format!("{span}ns"),
        |(size, unit)| format!("{}{unit}", span / size),
    )
}

/// The mount boundary, in the four lines §15.3 writes it in.
///
/// §15.3's own example is the contract:
///
/// ```text
/// boundary
///   local path     /mnt/backup
///   filesystem     nfs
///   source         nas01:/exports/backup
///   remote         yes
/// ```
fn boundary_lines(boundary: &RecordValue) -> Vec<String> {
    let mut lines = Vec::new();
    let mut row = |label: &str, value: String| {
        if !value.is_empty() {
            lines.push(format!("   {label:<LABEL_WIDTH$} {value}"));
        }
    };
    row(
        "local path",
        match boundary.get("local_path") {
            Some(Value::Path(path)) => path.display().to_string(),
            Some(Value::String(text)) => text.to_string(),
            _ => String::new(),
        },
    );
    row(
        "filesystem",
        text(boundary, "filesystem").unwrap_or_default(),
    );
    row("source", text(boundary, "source").unwrap_or_default());
    row(
        "remote",
        match boundary.get("remote") {
            Some(Value::Bool(true)) => "yes".to_owned(),
            Some(Value::Bool(false)) => "no".to_owned(),
            _ => String::new(),
        },
    );
    lines
}

/// One landmark, with the reason §3.7 makes mandatory.
fn landmark_line(landmark: &RecordValue, dash: &str) -> String {
    let name = text(landmark, "name").unwrap_or_default();
    let reason = text(landmark, "reason")
        .unwrap_or_default()
        .replace('_', " ");
    let evidence = text(landmark, "evidence").unwrap_or_default();
    if evidence.is_empty() {
        format!("   {name:<LABEL_WIDTH$} {reason}")
    } else {
        format!("   {name:<LABEL_WIDTH$} {reason} {dash} {evidence}")
    }
}

/// The change section, which never invents a change (§24.3).
fn change_lines(changed: &RecordValue) -> Vec<String> {
    let state = text(changed, "state").unwrap_or_default();
    let entries = list(changed, "entries");
    if entries.is_empty() {
        let reason = match text(changed, "source") {
            Some(source) if !source.is_empty() => format!("{state} ({source})"),
            _ => state.replace('_', " "),
        };
        return vec![format!("   {reason}")];
    }
    entries
        .iter()
        .map(|entry| {
            let name = text(entry, "object")
                .or_else(|| text(entry, "id"))
                .unwrap_or_default();
            let what = text(entry, "change").unwrap_or_default();
            format!("   {name:<LABEL_WIDTH$} {what}")
        })
        .collect()
}

/// A line cut to `width` cells with the one visible marker where it was cut (v0.7 §15.3,
/// ADR-1143), trailing padding dropped.
pub(crate) fn fit(line: &str, width: usize) -> String {
    ono_render::truncate(line.trim_end(), width)
}

/// A text field of a record, with its control characters neutralised.
///
/// A place's display name is a service's name, a container's label or a path — data the machine
/// was given rather than data Ono chose, and v0.2 §49 assumes it is hostile. An `ESC` here
/// retitles a terminal window; a newline forges a row of a place view or a node of a map. This
/// crate is handed a record and returns lines, and the sink writes those lines directly, so it is
/// the last place either can be stopped. `ono_render::sanitise` is the one implementation of the
/// rule in the tree (ADR-0015 T1).
pub(crate) fn text(record: &RecordValue, field: &str) -> Option<String> {
    match record.get(field) {
        Some(Value::String(text)) => Some(ono_render::sanitise(text)),
        _ => None,
    }
}

pub(crate) fn integer(record: &RecordValue, field: &str) -> Option<i128> {
    match record.get(field) {
        Some(Value::Int(number)) => Some(*number),
        _ => None,
    }
}

pub(crate) fn record(view: &RecordValue, field: &str) -> Option<RecordValue> {
    match view.get(field) {
        Some(Value::Record(record)) => Some(RecordValue::clone(record)),
        _ => None,
    }
}

pub(crate) fn list(view: &RecordValue, field: &str) -> Vec<RecordValue> {
    match view.get(field) {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::Record(record) => Some(RecordValue::clone(record)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}
