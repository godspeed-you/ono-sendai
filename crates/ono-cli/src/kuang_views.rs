//! The terminal side of a package's view (spec §31.27, §31.28; ADR-0572; v0.7 §35; ADR-1174).
//!
//! The package submits trees of the fourteen components; this host parses each into the one host
//! view tree (`ono_render::Node`, ADR-1130), which the one renderer lays out for the terminal's
//! size and the session's presentation profile — colour, Unicode, rich or plain — passing every
//! string through the sanitisation boundary. It forwards every key, resize and cancellation to
//! the package, and owns every byte on the terminal and the two exits — `Esc` and `Ctrl-C` —
//! whatever the package does. Where output may be repainted the view draws on a full-screen
//! surface of the one host (`ono_view_host`, v0.8 ADR-1452); where it may not (`--plain`) each
//! tree is appended below the last as plain lines under an inline terminal lease and no screen is
//! switched (ADR-1451); where standard output is not a terminal it takes nothing, so the package
//! emits its fallback.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ono_editor::lease::{Lease, Mode};
use ono_editor::{KeyCode, KeyPress, TerminalEvent};
use ono_kuang_protocol::{ViewContribution, ViewEvent, ViewSize};
use ono_kuang_supervisor::{MountedView, ViewHost};
use ono_render::{
    Cell, Column, Density, Layout, Node, Presentation, TableNode, Theme, Token, TreeNode,
};
use ono_view_host::{HostEvent, Surface};
use serde_json::Value as Json;
use tokio::sync::mpsc;

/// What draws a package's view: the shell's own terminal.
pub struct ShellViews {
    theme: Arc<Theme>,
}

impl std::fmt::Debug for ShellViews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellViews").finish_non_exhaustive()
    }
}

impl ShellViews {
    /// A view host painting with `theme`.
    #[must_use]
    pub fn new(theme: Arc<Theme>) -> Self {
        Self { theme }
    }
}

/// What the actor asks the terminal thread to do.
enum Command {
    Draw(Json),
    Close,
}

/// A view on the terminal: the thread that owns the screen, and the channel to it.
struct TerminalView {
    commands: std::sync::mpsc::Sender<Command>,
    size: ViewSize,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl MountedView for TerminalView {
    fn size(&self) -> ViewSize {
        self.size
    }

    fn submit(&self, tree: &Json) -> Result<(), String> {
        self.commands
            .send(Command::Draw(tree.clone()))
            .map_err(|_| "the terminal view has ended".to_owned())
    }

    fn close(&self) {
        let _ = self.commands.send(Command::Close);
        if let Some(thread) = lock(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

impl ViewHost for ShellViews {
    fn open(
        &self,
        _package: &str,
        _view: &ViewContribution,
        events: mpsc::Sender<ViewEvent>,
    ) -> Result<Option<Box<dyn MountedView>>, String> {
        // A view reads keys at a terminal whose line can be driven; where output may also be
        // repainted it takes the screen, and where it may not its frames are appended (v0.7
        // §4.4, §4.8; ADR-1165, ADR-1166, ADR-1174). The capability layer says which.
        let profile = crate::terminal::profile();
        let appended = if profile.interactive_views() {
            false
        } else if profile.line_editing() {
            true
        } else {
            return Ok(None);
        };
        let painter = Painter {
            rich: (profile.styling() == ono_render::Styling::Rich)
                .then(|| (profile.unicode(), profile.density())),
            theme: Theme::clone(&self.theme).with_depth(profile.color_depth()),
            presentation: profile.stdout(),
            appended,
        };
        let (commands, inbox) = std::sync::mpsc::channel();
        let (ready, taken) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("kuang-view".to_owned())
            .spawn(move || serve(&inbox, &events, &ready, &painter))
            .map_err(|error| format!("no thread for the view: {error}"))?;
        match taken.recv() {
            Ok(Ok(size)) => Ok(Some(Box::new(TerminalView {
                commands,
                size,
                thread: Mutex::new(Some(thread)),
            }))),
            Ok(Err(why)) => {
                let _ = thread.join();
                Err(why)
            }
            Err(_) => {
                let _ = thread.join();
                Err("the terminal thread ended before it took the screen".to_owned())
            }
        }
    }
}

/// How the session's profile draws a view: the projection, the theme at the terminal's colour
/// depth, the destination's presentation, and whether frames are appended rather than painted.
struct Painter {
    rich: Option<(bool, Density)>,
    theme: Theme,
    presentation: Presentation,
    appended: bool,
}

impl Painter {
    /// The layout for a terminal `columns` wide.
    fn layout(&self, columns: usize) -> Layout {
        let layout = Layout::new(columns.max(4));
        match self.rich {
            Some((unicode, density)) => layout.rich(unicode, density),
            None => layout,
        }
    }

    /// Draws `tree`: a full-screen frame presented over the last, or — where output may not be
    /// repainted — the tree's lines appended below the last frame, unless they are the same.
    fn draw(
        &self,
        seat: &mut Seat,
        tree: &Json,
        (columns, rows): (usize, usize),
        last: &mut Vec<String>,
    ) {
        match seat {
            Seat::Appended { .. } => append_frame(tree, &self.layout(columns), self, last),
            Seat::Screen(surface) => {
                // Each tree is written whole, as it always was: the package's frame, never a
                // patch of the rows that changed.
                surface.redraw();
                let _ = surface.present(&render_with(
                    tree,
                    &self.layout(columns),
                    rows,
                    &self.theme,
                    self.presentation,
                ));
            }
        }
    }
}

/// What the view's thread holds the terminal with: a full-screen surface, or — where frames are
/// appended — an inline lease for the keys and no screen at all.
enum Seat {
    Screen(Box<dyn Surface>),
    /// The lease is held for its release when the view ends.
    Appended {
        _lease: Lease,
    },
}

impl Seat {
    /// Takes the terminal the way the painter draws.
    fn take(painter: &Painter) -> Result<Self, String> {
        if painter.appended {
            Lease::acquire(Mode::inline())
                .map(|lease| Seat::Appended { _lease: lease })
                .map_err(|error| format!("raw mode was refused: {error}"))
        } else {
            ono_view_host::open()
                .map(Seat::Screen)
                .map_err(|error| format!("the full-screen surface was refused: {error}"))
        }
    }

    /// The size the view is drawn at.
    fn size(&self) -> (usize, usize) {
        match self {
            Seat::Screen(surface) => crate::terminal::usable_view_size(surface.size()),
            Seat::Appended { .. } => crate::terminal::view_size(),
        }
    }

    /// The next event, waiting at most `patience`.
    fn next_event(&mut self, patience: Duration) -> std::io::Result<Option<HostEvent>> {
        match self {
            Seat::Screen(surface) => surface.next_event(patience),
            Seat::Appended { .. } => Ok(match ono_editor::read_event_timeout(patience)? {
                Some(TerminalEvent::Key(key)) => Some(HostEvent::Key(key)),
                Some(TerminalEvent::Resize(columns, rows)) => {
                    // Answered here, as the full-screen surface answers it: the next tree is
                    // drawn at the new width (issue #6).
                    ono_editor::remember_terminal_size(columns, rows);
                    Some(HostEvent::Resize(cells(columns), cells(rows)))
                }
                None => None,
            }),
        }
    }
}

fn cells(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

/// Writes a tree's lines below what the terminal already shows, as plain committed output: no
/// cursor movement, no region cleared, nothing when the lines are those of the frame before
/// (ADR-1166's frame rule, ADR-1174). Raw mode is on for the keys, so each line ends `\r\n`.
fn append_frame(tree: &Json, layout: &Layout, painter: &Painter, last: &mut Vec<String>) {
    use std::io::Write as _;
    let lines = layout.render_nodes_styled(&[node(tree)], &painter.theme, painter.presentation);
    if lines == *last {
        return;
    }
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(b"\r\n");
    for line in &lines {
        let _ = out.write_all(line.as_bytes());
        let _ = out.write_all(b"\r\n");
    }
    let _ = out.flush();
    *last = lines;
}

/// The terminal thread: the seat, which gives the screen back before the line discipline so a
/// terminal that dies mid-view is left cooked either way, then the package's trees and the keys.
/// Appended frames take an inline lease for the keys and no screen at all.
fn serve(
    inbox: &std::sync::mpsc::Receiver<Command>,
    events: &mpsc::Sender<ViewEvent>,
    ready: &std::sync::mpsc::Sender<Result<ViewSize, String>>,
    painter: &Painter,
) {
    let mut seat = match Seat::take(painter) {
        Ok(seat) => seat,
        Err(why) => {
            let _ = ready.send(Err(why));
            return;
        }
    };
    let (mut columns, mut rows) = seat.size();
    let _ = ready.send(Ok(ViewSize {
        rows: cells(rows),
        columns: cells(columns),
    }));
    if let Seat::Screen(surface) = &mut seat {
        let _ = surface.present(&[]);
    }
    let mut tree: Option<Json> = None;
    let mut last: Vec<String> = Vec::new();
    loop {
        loop {
            match inbox.try_recv() {
                Ok(Command::Draw(next)) => {
                    painter.draw(&mut seat, &next, (columns, rows), &mut last);
                    tree = Some(next);
                }
                Ok(Command::Close) | Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        match seat.next_event(Duration::from_millis(25)) {
            Ok(Some(HostEvent::Key(key))) => {
                let event = if is_cancel(key) {
                    ViewEvent {
                        kind: "cancel".to_owned(),
                        key: None,
                        size: None,
                    }
                } else if let Some(name) = key_name(key) {
                    ViewEvent {
                        kind: "key".to_owned(),
                        key: Some(name),
                        size: None,
                    }
                } else {
                    continue;
                };
                let _ = events.blocking_send(event);
            }
            Ok(Some(HostEvent::Resize(next_columns, next_rows))) => {
                if next_columns < 4 || next_rows < 2 {
                    continue;
                }
                columns = usize::from(next_columns);
                rows = usize::from(next_rows);
                // A resize repaints a screen; appended frames already committed stay as they are
                // (v0.7 §9.6), and the package's next tree is drawn at the new width.
                if let Seat::Screen(_) = seat
                    && let Some(tree) = &tree
                {
                    painter.draw(&mut seat, tree, (columns, rows), &mut last);
                }
                let _ = events.blocking_send(ViewEvent {
                    kind: "resize".to_owned(),
                    key: None,
                    size: Some(ViewSize {
                        rows: next_rows,
                        columns: next_columns,
                    }),
                });
            }
            // A host closing the view is the host's exit, as Esc is: the package hears `cancel`.
            Ok(Some(HostEvent::Close)) => {
                let _ = events.blocking_send(ViewEvent {
                    kind: "cancel".to_owned(),
                    key: None,
                    size: None,
                });
            }
            // The Deck moves the focus to and from the view (v0.8 §24.4): the package hears
            // `focus` and `blur`, the contract's own events (protocol `view.event`).
            Ok(Some(HostEvent::Focus(focused))) => {
                let _ = events.blocking_send(ViewEvent {
                    kind: if focused { "focus" } else { "blur" }.to_owned(),
                    key: None,
                    size: None,
                });
            }
            Ok(None) => {}
            Err(_) => {
                let _ = events.blocking_send(ViewEvent {
                    kind: "cancel".to_owned(),
                    key: None,
                    size: None,
                });
            }
        }
    }
}

/// The host's exits (spec §31.27): the package hears `cancel`, never the key.
fn is_cancel(key: KeyPress) -> bool {
    matches!(key.code(), KeyCode::Esc)
        || (key.modifiers().has_ctrl() && matches!(key.code(), KeyCode::Char('c')))
}

/// The key as `view.event` names it.
fn key_name(key: KeyPress) -> Option<String> {
    let base = match key.code() {
        KeyCode::Char(character) => character.to_string(),
        KeyCode::Enter => "enter".to_owned(),
        KeyCode::Tab => "tab".to_owned(),
        KeyCode::BackTab => "backtab".to_owned(),
        KeyCode::Backspace => "backspace".to_owned(),
        KeyCode::Delete => "delete".to_owned(),
        KeyCode::Insert => "insert".to_owned(),
        KeyCode::Left => "left".to_owned(),
        KeyCode::Right => "right".to_owned(),
        KeyCode::Up => "up".to_owned(),
        KeyCode::Down => "down".to_owned(),
        KeyCode::Home => "home".to_owned(),
        KeyCode::End => "end".to_owned(),
        KeyCode::PageUp => "pageup".to_owned(),
        KeyCode::PageDown => "pagedown".to_owned(),
        // A function key belongs to the host that binds it (ADR-1456), never to a plugin view.
        KeyCode::Esc | KeyCode::Function(_) => return None,
    };
    let modifiers = key.modifiers();
    Some(if modifiers.has_ctrl() {
        format!("ctrl-{base}")
    } else if modifiers.has_alt() {
        format!("alt-{base}")
    } else {
        base
    })
}

// --- layout ------------------------------------------------------------------------------------

/// Lays a validated tree out for a terminal `columns` wide and `rows` high, in the rich projection
/// with colour and Unicode — the full-screen frame a capable terminal is given.
#[must_use]
pub fn render(tree: &Json, columns: usize, rows: usize, theme: &Theme) -> Vec<String> {
    render_with(
        tree,
        &Layout::new(columns.max(4)).rich(true, Density::Normal),
        rows,
        theme,
        Presentation::Terminal,
    )
}

/// Lays a validated tree out as one frame `rows` high with `layout`, painted for `presentation`:
/// the package's tree parsed into the host view tree and drawn by the one renderer (v0.7 §35.2;
/// ADR-1130, ADR-1158, ADR-1174).
#[must_use]
pub fn render_with(
    tree: &Json,
    layout: &Layout,
    rows: usize,
    theme: &Theme,
    presentation: Presentation,
) -> Vec<String> {
    layout.frame(&node(tree), rows.max(1), theme, presentation)
}

/// A package's tree as a node of the host view tree (ADR-1130, ADR-1174).
///
/// Every string the package sent is value text: it becomes a cell, a label or a header of the
/// node, and the renderer passes each through the one sanitisation boundary as it measures it
/// (v0.7 §32.1, ADR-1149). A null reads `null` (ADR-1160). The tree was validated against the
/// fourteen components before it got here; a component the host does not know draws nothing.
#[must_use]
pub fn node(tree: &Json) -> Node {
    match tree.get("component").and_then(Json::as_str).unwrap_or("") {
        "Text" => Node::text(text(tree, "text").split('\n')),
        "Table" => table(tree),
        "Tree" => tree_node(tree),
        "Graph" => graph(tree),
        "KeyValue" => key_value(tree),
        "LogStream" => Node::LogStream(strings(tree, "lines").into_iter().map(Cell::new).collect()),
        "Sparkline" => Node::Sparkline {
            label: text(tree, "title"),
            points: tree
                .get("values")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .filter_map(Json::as_f64)
                .collect(),
        },
        "Gauge" => {
            let value = tree.get("value").and_then(Json::as_f64).unwrap_or(0.0);
            let max = tree
                .get("max")
                .and_then(Json::as_f64)
                .filter(|max| *max > 0.0)
                .unwrap_or(100.0);
            Node::Gauge {
                label: text(tree, "label"),
                ratio: (value / max).clamp(0.0, 1.0),
            }
        }
        "Tabs" => {
            let tabs: Vec<&Json> = tree
                .get("tabs")
                .and_then(Json::as_array)
                .map(|tabs| tabs.iter().collect())
                .unwrap_or_default();
            // `active`, as the host read it before (ADR-1174 decision 2); `selected` is not a
            // field of Tabs (R-REV item 11).
            let active = index(tree, "active")
                .unwrap_or(0)
                .min(tabs.len().saturating_sub(1));
            Node::Tabs {
                titles: tabs.iter().map(|tab| text(tab, "title")).collect(),
                active,
                body: Box::new(
                    tabs.get(active)
                        .and_then(|tab| tab.get("body"))
                        .map_or_else(|| Node::Text(Vec::new()), node),
                ),
            }
        }
        // The host decides where a pane goes (ADR-0572: "a package asks for a component, never
        // for a position"): panes stack, and a trailing status line keeps the last row.
        "Split" => Node::Split(
            tree.get("panes")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .map(node)
                .collect(),
        ),
        "CommandPalette" => Node::CommandPalette {
            query: text(tree, "query"),
            entries: strings(tree, "items"),
            selected: index(tree, "selected"),
        },
        "ObjectPicker" => titled(
            &text(tree, "title"),
            Node::ObjectPicker {
                rows: strings(tree, "items"),
                selected: index(tree, "selected"),
            },
        ),
        "StatusLine" => Node::status(text(tree, "text"), Token::Dim),
        "Timeline" => Node::Timeline(
            tree.get("events")
                .or_else(|| tree.get("entries"))
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .map(|event| {
                    let at = ["at", "time"]
                        .iter()
                        .find_map(|field| event.get(*field))
                        .map_or_else(String::new, scalar);
                    let what = ["label", "text", "what"]
                        .iter()
                        .find_map(|field| event.get(*field))
                        .map_or_else(String::new, scalar);
                    (at, what)
                })
                .collect(),
        ),
        _ => Node::Text(Vec::new()),
    }
}

/// `inner` under a title line, where the package gave one.
fn titled(title: &str, inner: Node) -> Node {
    if title.is_empty() {
        inner
    } else {
        Node::Split(vec![Node::status(title, Token::TableHeader), inner])
    }
}

/// A field as text: a string as it is, a null as `null` (ADR-1160), anything else in its JSON
/// spelling. An absent field is no text.
fn text(node: &Json, field: &str) -> String {
    node.get(field).map_or_else(String::new, scalar)
}

/// A JSON value as the text a cell shows.
fn scalar(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Null => ono_render::NULL_TEXT.to_owned(),
        other => other.to_string(),
    }
}

/// A JSON value as a cell: a null painted as one (ADR-1160).
fn cell(value: &Json) -> Cell {
    match value {
        Json::Null => Cell::new(ono_render::NULL_TEXT).with_token(Token::ValueNull),
        other => Cell::new(scalar(other)),
    }
}

/// A non-negative index field.
fn index(node: &Json, field: &str) -> Option<usize> {
    node.get(field)
        .and_then(Json::as_u64)
        .and_then(|at| usize::try_from(at).ok())
}

/// A list of strings, or of objects labelled by `label`, `text` or `id`.
fn strings(node: &Json, field: &str) -> Vec<String> {
    node.get(field)
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .map(|item| match item {
            Json::Object(object) => object
                .get("label")
                .or_else(|| object.get("text"))
                .or_else(|| object.get("id"))
                .map_or_else(String::new, scalar),
            other => scalar(other),
        })
        .collect()
}

fn table(tree: &Json) -> Node {
    let rows: Vec<&Json> = tree
        .get("rows")
        .and_then(Json::as_array)
        .map(|rows| rows.iter().collect())
        .unwrap_or_default();
    let mut headers = strings(tree, "columns");
    if headers.is_empty()
        && let Some(Json::Object(first)) = rows.first()
    {
        headers = first.keys().cloned().collect();
    }
    if headers.is_empty() {
        return Node::status("(no columns)", Token::Dim);
    }
    // A header is the package's text like any cell: `Column::new` passes it through the boundary
    // before it is measured (ADR-1149, ADR-1127 S6).
    let mut laid = ono_render::Table::new(headers.iter().map(Column::new).collect());
    for row in &rows {
        let cells: Vec<Cell> = match row {
            Json::Array(values) => (0..headers.len())
                .map(|at| values.get(at).map_or_else(|| Cell::new(""), cell))
                .collect(),
            Json::Object(object) => headers
                .iter()
                .map(|header| object.get(header).map_or_else(|| Cell::new(""), cell))
                .collect(),
            other => std::iter::once(cell(other))
                .chain(headers.iter().skip(1).map(|_| Cell::new("")))
                .collect(),
        };
        laid.push_row(cells);
    }
    Node::Table(TableNode::new(laid, Vec::new()).with_selected(index(tree, "selected")))
}

/// A tree node and its children, labelled by `label` or `text`.
fn branch(node: &Json) -> TreeNode {
    let label = node
        .get("label")
        .or_else(|| node.get("text"))
        .map_or_else(String::new, scalar);
    node.get("children")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .fold(TreeNode::new(label), |parent, child| {
            parent.with_child(branch(child))
        })
}

fn tree_node(tree: &Json) -> Node {
    match tree.get("root") {
        Some(root) => Node::Tree(branch(root)),
        None => Node::Graph(
            tree.get("children")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .map(branch)
                .collect(),
        ),
    }
}

/// A graph as the trees its edges make: each node with its outgoing edges as children, the
/// relation named where the package named it (spec §13.6). No edge is invented.
fn graph(tree: &Json) -> Node {
    let edges: Vec<(String, String, String)> = tree
        .get("edges")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .map(|edge| (text(edge, "from"), text(edge, "to"), text(edge, "label")))
        .collect();
    // One pass over the names and one over the edges: the frame is parsed on the thread that
    // reads Esc and Ctrl-C (ADR-0572), so its cost is linear in its size (R-REV item 10).
    let mut names = strings(tree, "nodes");
    let mut known: std::collections::HashSet<String> = names.iter().cloned().collect();
    let mut outgoing: std::collections::HashMap<&str, Vec<(&str, &str)>> =
        std::collections::HashMap::new();
    for (from, to, label) in &edges {
        if known.insert(from.clone()) {
            names.push(from.clone());
        }
        outgoing
            .entry(from.as_str())
            .or_default()
            .push((to.as_str(), label.as_str()));
    }
    Node::Graph(
        names
            .iter()
            .map(|name| {
                outgoing.get(name.as_str()).into_iter().flatten().fold(
                    TreeNode::new(name.clone()),
                    |parent, (to, label)| {
                        let child = TreeNode::new(*to);
                        parent.with_child(if label.is_empty() {
                            child
                        } else {
                            child.relation(*label)
                        })
                    },
                )
            })
            .collect(),
    )
}

fn key_value(tree: &Json) -> Node {
    let pairs: Vec<(String, Cell)> = match tree.get("pairs") {
        Some(Json::Array(pairs)) => pairs
            .iter()
            .map(|pair| match pair {
                Json::Array(both) => (
                    both.first().map_or_else(String::new, scalar),
                    both.get(1).map_or_else(|| Cell::new(""), cell),
                ),
                Json::Object(object) => (
                    object.get("key").map_or_else(String::new, scalar),
                    object.get("value").map_or_else(|| Cell::new(""), cell),
                ),
                other => (scalar(other), Cell::new("")),
            })
            .collect(),
        Some(Json::Object(object)) => object
            .iter()
            .map(|(key, value)| (key.clone(), cell(value)))
            .collect(),
        _ => Vec::new(),
    };
    titled(&text(tree, "title"), Node::KeyValue(pairs))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plain() -> Theme {
        Theme::default()
    }

    #[test]
    fn should_show_every_control_character_a_package_sends_inert() {
        let lines = render(
            &json!({"component": "Text", "text": "safe\x1b[31m text\x07"}),
            40,
            5,
            &plain(),
        );
        // ADR-1149: shown as the visible escape every renderer uses, never passed through and
        // never silently blanked.
        assert_eq!(lines, ["safe\\u{1b}[31m text\\u{7}"]);
    }

    #[test]
    fn should_pin_a_trailing_status_line_to_the_last_row() {
        let lines = render(
            &json!({"component": "Split", "direction": "vertical", "panes": [
                {"component": "Text", "text": "body"},
                {"component": "StatusLine", "text": "status"},
            ]}),
            20,
            5,
            &plain(),
        );
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "body");
        assert!(lines[4].contains("status"));
    }

    /// `line` without its SGR sequences: what the terminal draws.
    fn strip_sgr(line: &str) -> String {
        let mut drawn = String::new();
        let mut characters = line.chars();
        while let Some(character) = characters.next() {
            if character == '\u{1b}' {
                for next in characters.by_ref() {
                    if next == 'm' {
                        break;
                    }
                }
            } else {
                drawn.push(character);
            }
        }
        drawn
    }

    #[test]
    fn should_measure_wide_text_in_display_cells() {
        // v0.7 §20.3 (ADR-1143): a package's CJK text and combining marks are measured in the
        // cells the terminal draws, so a wide title or label never pushes a line past the edge,
        // a paragraph wraps before it, and keys line up by what the eye sees.
        let width = 30;
        for tree in [
            json!({"component": "Text", "text": "東京 大阪 名古屋 札幌 福岡 京都 神戸 横浜 仙台"}),
            json!({"component": "Sparkline", "title": "東京サーバーの負荷", "values": (0..40).collect::<Vec<_>>()}),
            json!({"component": "Gauge", "value": 42, "label": "東京の負荷"}),
        ] {
            let lines = render(&tree, width, 10, &plain());
            for line in &lines {
                let drawn = strip_sgr(line);
                assert!(
                    ono_render::display_width(&drawn) <= width,
                    "{tree}: {line:?} is {} cells, past {width}",
                    ono_render::display_width(&drawn)
                );
                assert!(!line.contains("..."), "{tree}: wrapped, not cut: {line:?}");
            }
        }
        let lines = render(
            &json!({"component": "KeyValue", "pairs": [["名前", "a"], ["cafe\u{301}", "b"], ["id", "c"]]}),
            width,
            10,
            &plain(),
        );
        // Where each one-letter value starts, in cells: the line's width less the value's.
        let columns: Vec<usize> = lines
            .iter()
            .map(|line| ono_render::display_width(&strip_sgr(line)) - 1)
            .collect();
        assert!(
            columns.windows(2).all(|pair| pair[0] == pair[1]),
            "the values start in one column: {lines:?}"
        );
    }

    #[test]
    fn should_never_exceed_the_terminal() {
        let lines = render(
            &json!({"component": "LogStream", "lines": (0..50).map(|at| format!("line {at} {}", "界x".repeat(50))).collect::<Vec<_>>()}),
            30,
            10,
            &plain(),
        );
        assert_eq!(lines.len(), 10);
        // Measured in the cells the terminal draws: a wide character is two (v0.7 §20.3).
        assert!(
            lines
                .iter()
                .all(|line| ono_render::display_width(line) <= 30),
            "{lines:#?}"
        );
        assert!(
            lines[9].starts_with("line 49"),
            "the newest lines are shown"
        );
    }

    #[test]
    fn should_lay_out_every_component() {
        for tree in [
            json!({"component": "Table", "columns": ["a"], "rows": [["1"]], "selected": 0}),
            json!({"component": "Tree", "root": {"label": "r", "children": [{"label": "c"}]}}),
            json!({"component": "Graph", "nodes": ["a", "b"], "edges": [{"from": "a", "to": "b"}]}),
            json!({"component": "KeyValue", "pairs": [["k", "v"]]}),
            json!({"component": "Sparkline", "values": [1, 5, 3]}),
            json!({"component": "Gauge", "value": 42, "label": "cpu"}),
            json!({"component": "Tabs", "tabs": [{"title": "one", "body": {"component": "Text", "text": "1"}}]}),
            json!({"component": "Split", "direction": "horizontal", "panes": [{"component": "Text", "text": "l"}, {"component": "Text", "text": "r"}]}),
            json!({"component": "CommandPalette", "query": "q", "items": ["one"], "selected": 0}),
            json!({"component": "ObjectPicker", "items": [{"label": "x"}], "selected": 0}),
        ] {
            let lines = render(&tree, 40, 10, &plain());
            assert!(!lines.is_empty(), "{tree}");
        }
    }
}
