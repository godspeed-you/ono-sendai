//! Table and stacked-record layout for a terminal of a known width.

use crate::display_width;

use crate::theme::{Theme, Token};
use ono_value::Value;

use crate::view_tree::{self, Node};
use crate::{
    Density, Presentation, PresentationDescriptor, Renderer, Request, Styling, TerminalProfile,
    View, ViewFamily, WidthTier,
};

/// Cells between two columns.
const COLUMN_GAP: usize = 2;

/// The narrowest a column may become before the table is abandoned for stacked records.
const MIN_COLUMN_WIDTH: usize = 4;

/// The narrowest a column that had to give up cells may become while the table is still a
/// table (ADR-0073). Eight cells show a pid, a percentage, a byte size or a short name whole;
/// a column cut below that shows mostly the truncation marker, and at that point stacked
/// records — one field per line, every value whole — are the honest rendering (spec §13.2).
const READABLE_COLUMN_WIDTH: usize = 8;

/// How a column's values sit within their width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Text reads from the left. The default for names, paths and prose.
    #[default]
    Left,
    /// Values end at the same column, so magnitudes can be compared by eye.
    Right,
}

/// A column of a table: a stable header and how its values are aligned.
#[derive(Debug, Clone)]
pub struct Column {
    header: String,
    align: Align,
    rank: usize,
    protected: bool,
    identity: bool,
    labelled: bool,
}

impl Column {
    /// A left-aligned column with the given header.
    ///
    /// The header is sanitised here, before anything measures it: a map key or a plugin's
    /// column name is data, and a column laid out to the width of a raw escape sequence would be
    /// laid out to the width of something that is never drawn (v0.7 §32.1, ADR-1149).
    #[must_use]
    pub fn new(header: impl Into<String>) -> Self {
        Self {
            header: crate::sanitise(&header.into()),
            align: Align::Left,
            rank: usize::MAX,
            protected: false,
            identity: false,
            labelled: false,
        }
    }

    /// Sets the column's alignment.
    #[must_use]
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Where the column stands when a rich layout chooses which columns to keep: `0` is kept
    /// longest (v0.7 §15.2, ADR-1171). Columns of equal rank go from the right.
    #[must_use]
    pub fn rank(mut self, rank: usize) -> Self {
        self.rank = rank;
        self
    }

    /// Marks the column as one a rich layout never drops: identity or safety state
    /// (v0.7 §2 invariant 13, ADR-1171).
    #[must_use]
    pub fn protected(mut self) -> Self {
        self.protected = true;
        self
    }

    /// Marks the column as one of the object's identity fields: never dropped, and cut only where
    /// one of its values is wider than half the terminal — a very wide value (v0.7 §15.4) — and
    /// then never below half the terminal (ADR-1171).
    #[must_use]
    pub fn identity(mut self) -> Self {
        self.protected = true;
        self.identity = true;
        self
    }

    /// Whether the column carries safety or uncertainty state, which is never cut.
    fn is_safety_state(&self) -> bool {
        self.protected && !self.identity
    }

    /// Marks the column as one the schema's labels name: a rich layout cuts it for width rather
    /// than dropping it (ADR-1171).
    #[must_use]
    pub fn labelled(mut self) -> Self {
        self.labelled = true;
        self
    }

    /// The column's header.
    #[must_use]
    pub fn header(&self) -> &str {
        &self.header
    }

    /// How the column's values are aligned.
    #[must_use]
    pub fn alignment(&self) -> Align {
        self.align
    }
}

/// One value's presentation text.
///
/// A cell holds the complete text. Shortening happens during layout and never here, so the full
/// value stays available for copy, export and serialization as spec §13.3 requires.
#[derive(Debug, Clone, Eq)]
pub struct Cell {
    text: String,
    token: Token,
}

/// Two cells are the same cell when they show the same text. The token is how it is painted,
/// which spec §44 makes a theme's business and never a value's.
impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Cell {
    /// A cell showing `text`, painted as an ordinary value.
    ///
    /// The text is sanitised here, before anything measures it (v0.7 §32.1, ADR-1149).
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: crate::sanitise(&text.into()),
            token: Token::Foreground,
        }
    }

    /// Paints the cell with a semantic token, so a number, a unit, a path and an unknown stay
    /// distinguishable (spec §44).
    #[must_use]
    pub fn with_token(mut self, token: Token) -> Self {
        self.token = token;
        self
    }

    /// The token the cell is painted with.
    #[must_use]
    pub fn token(&self) -> Token {
        self.token
    }

    /// The complete text, whatever a layout chose to show.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The cell's width in terminal cells.
    #[must_use]
    pub fn width(&self) -> usize {
        display_width(&self.text)
    }
}

/// A collection of records to be presented, as columns and rows of cell text.
#[derive(Debug, Clone, Default)]
pub struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<Cell>>,
}

impl Table {
    /// An empty table with the given columns.
    #[must_use]
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    /// Appends a row, in builder style.
    ///
    /// A row shorter than the column list is padded with empty cells; a longer one is truncated,
    /// so a malformed row can never make the layout panic in front of a user.
    #[must_use]
    pub fn with_row(mut self, cells: Vec<Cell>) -> Self {
        self.push_row(cells);
        self
    }

    /// Appends a row.
    pub fn push_row(&mut self, mut cells: Vec<Cell>) {
        cells.resize(self.columns.len(), Cell::new(""));
        self.rows.push(cells);
    }

    /// The table's columns.
    #[must_use]
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// The table's rows.
    #[must_use]
    pub fn rows(&self) -> &[Vec<Cell>] {
        &self.rows
    }

    /// The cells of row `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is out of range, like any slice index.
    #[must_use]
    pub fn row(&self, index: usize) -> &[Cell] {
        &self.rows[index]
    }

    /// How many rows the table holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the table holds no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// A terminal of a known width, and the choices a renderer may make within it.
#[derive(Debug, Clone)]
pub struct Layout {
    width: usize,
    max_rows: Option<usize>,
    max_depth: Option<usize>,
    rich: Option<Rich>,
}

/// Which columns one pass of the rich fitting may cut.
#[derive(Debug, Clone, Copy)]
enum Pass {
    /// A column wider than half the terminal that is not safety state, down to half.
    Wide,
    /// A column that is neither identity nor safety state, down to the readable width.
    Unprotected,
    /// Any column, down to the readable width: a single column.
    Any,
}

/// What the rich projection may use (v0.7 §9; ADR-1171).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rich {
    unicode: bool,
    density: Density,
}

impl Layout {
    /// A layout for a terminal `width` cells across, drawing the plain projection (v0.7 §8).
    #[must_use]
    pub fn new(width: usize) -> Self {
        Self {
            width: width.max(1),
            max_rows: None,
            max_depth: None,
            rich: None,
        }
    }

    /// The layout `profile` asks for: its width, and the rich projection where its styling is
    /// rich, the plain one where it is not (v0.7 §1.3, §9; ADR-1171). The height is not read:
    /// committed output is the same at every height, and only transient regions are bounded by
    /// it (v0.7 §9.5).
    #[must_use]
    pub fn for_profile(profile: &TerminalProfile) -> Self {
        let layout = Self::new(profile.width());
        match profile.styling() {
            Styling::Rich => layout.rich(profile.unicode(), profile.density()),
            Styling::Plain => layout,
        }
    }

    /// Draws the rich projection (v0.7 §9, §14, §15; ADR-1171): a table keeps the columns its
    /// width tier and the descriptor's ranks allow, never dropping identity or safety state; one
    /// object is a compact record; and `unicode` lets sparklines, gauges, pickers and timelines
    /// use block and arrow glyphs instead of their ASCII spellings.
    #[must_use]
    pub fn rich(mut self, unicode: bool, density: Density) -> Self {
        self.rich = Some(Rich { unicode, density });
        self
    }

    /// The same layout drawing the plain projection: the first step of the fallback chain
    /// (v0.7 §5.6, ADR-1167).
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.rich = None;
        self
    }

    /// Whether this layout draws the rich projection.
    #[must_use]
    pub fn is_rich(&self) -> bool {
        self.rich.is_some()
    }

    /// Whether glyphs beyond ASCII may be drawn.
    fn unicode(&self) -> bool {
        self.rich.is_some_and(|rich| rich.unicode)
    }

    /// Shows at most `max_rows` rows or records — a display preview — followed by a note saying
    /// how many values exist and that the rest were left out of the display only (ADR-1159).
    #[must_use]
    pub fn max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = Some(max_rows);
        self
    }

    /// Descends at most `max_depth` levels into a tree, then says how much it left out.
    #[must_use]
    pub fn max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = Some(max_depth);
        self
    }

    /// Lays a tree out as the lines a terminal would show (spec §22.4).
    #[must_use]
    pub fn render_tree(&self, root: &crate::TreeNode) -> Vec<String> {
        crate::tree::render(root, self.width, self.max_depth)
    }

    /// Lays a tree out and paints it, as far as `presentation` allows.
    ///
    /// The shape is decided first and painted afterwards, so colour can never move a connector:
    /// stripping the escape sequences from this output gives exactly [`render_tree`]'s.
    ///
    /// [`render_tree`]: Self::render_tree
    #[must_use]
    pub fn render_tree_styled(
        &self,
        root: &crate::TreeNode,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        crate::tree::lines(root, self.max_depth)
            .iter()
            .map(|line| {
                let plain = match &line.key {
                    Some(key) => format!("{}{key}: {}", line.indent, line.label),
                    None => format!("{}{}", line.indent, line.label),
                };
                let shown = shorten(&plain, self.width);
                let Some(rest) = shown.strip_prefix(line.indent.as_str()) else {
                    return theme.paint(&shown, Token::Border, presentation);
                };
                let mut painted = theme.paint(&line.indent, Token::Border, presentation);
                match &line.key {
                    Some(key) if rest.starts_with(key.as_str()) && rest.len() >= key.len() + 2 => {
                        painted.push_str(&theme.paint(
                            &rest[..key.len() + 2],
                            Token::TableKey,
                            presentation,
                        ));
                        painted.push_str(&theme.paint(
                            &rest[key.len() + 2..],
                            line.token,
                            presentation,
                        ));
                    }
                    Some(_) => painted.push_str(&theme.paint(rest, Token::TableKey, presentation)),
                    None => painted.push_str(&theme.paint(rest, line.token, presentation)),
                }
                painted
            })
            .collect()
    }

    /// Lays `values` out in one of the built-in views of spec §13.6.
    #[must_use]
    pub fn render_view(&self, renderer: &Renderer, values: &[Value], view: View) -> Vec<String> {
        self.view_lines(renderer, values, &Self::described(values, view), None)
    }

    /// Lays `values` out as `descriptor` — compiled once, by whoever knows the request — says,
    /// unpainted (v0.7 §5.5, ADR-1156).
    #[must_use]
    pub fn render_described(
        &self,
        renderer: &Renderer,
        values: &[Value],
        descriptor: &PresentationDescriptor,
    ) -> Vec<String> {
        self.view_lines(renderer, values, descriptor, None)
    }

    /// Lays `values` out as `descriptor` says and paints them: the sink's one resolution path,
    /// so the renderer never compiles a second descriptor of its own (v0.7 §46.1).
    #[must_use]
    pub fn render_described_styled(
        &self,
        renderer: &Renderer,
        values: &[Value],
        descriptor: &PresentationDescriptor,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        self.view_lines(
            renderer,
            values,
            descriptor,
            Some(Paint {
                theme,
                presentation,
            }),
        )
    }

    /// The descriptor of a request for nothing but `view`.
    fn described(values: &[Value], view: View) -> PresentationDescriptor {
        PresentationDescriptor::compile(values, &Request::new().view(ViewFamily::from(view)))
    }

    /// Lays `values` out in one of the built-in views and paints them.
    #[must_use]
    pub fn render_view_styled(
        &self,
        renderer: &Renderer,
        values: &[Value],
        view: View,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        self.view_lines(
            renderer,
            values,
            &Self::described(values, view),
            Some(Paint {
                theme,
                presentation,
            }),
        )
    }

    /// Renders a structured error for a human (spec §16.2).
    ///
    /// [`Detail::Terse`] is what a failing command prints: the message, what it was about and
    /// what to do. [`Detail::Full`] is what `inspect @error` shows: the stable code of spec §43,
    /// the metadata and the whole causal chain.
    #[must_use]
    pub fn render_error(
        &self,
        error: &ono_value::ErrorValue,
        detail: Detail,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        // The error's own lines, never its joined text split again: a newline a message, target
        // or help quoted from a value stays inside its line, shown as an escape (v0.7 §32.1,
        // ADR-1149 decision 3).
        let lines = match detail {
            Detail::Terse => error.terse_lines(),
            Detail::Full => error.full_lines(),
        };
        lines
            .iter()
            .map(|line| {
                let token = if line.starts_with(' ') || line.contains("caused by") {
                    Token::Dim
                } else if detail == Detail::Full && line.contains(error.code().code()) {
                    Token::ErrorCode
                } else if line == error.help().unwrap_or_default() {
                    Token::ErrorHint
                } else {
                    Token::ErrorCode
                };
                theme.paint(
                    &shorten(&crate::sanitise(line), self.width),
                    token,
                    presentation,
                )
            })
            .collect()
    }

    fn view_lines(
        &self,
        renderer: &Renderer,
        values: &[Value],
        descriptor: &PresentationDescriptor,
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        // A hierarchy is drawn as one for a person reading it; a pipe, a file and a script get
        // the table of what the stream holds, which is deterministic and what every reader of a
        // table expects (spec §4.6, ADR-0948).
        let person = paint.is_some_and(|paint| {
            matches!(
                paint.presentation,
                Presentation::Terminal | Presentation::Plain
            )
        });
        let nodes = renderer.view_nodes(values, descriptor, person);
        self.nodes_with(&nodes, paint)
    }

    /// Draws `nodes` of the host view tree as the lines a terminal would show, one after another
    /// (v0.7 §7, ADR-1130).
    #[must_use]
    pub fn render_nodes(&self, nodes: &[Node]) -> Vec<String> {
        self.nodes_with(nodes, None)
    }

    /// Draws `nodes` and paints them, as far as `presentation` allows.
    #[must_use]
    pub fn render_nodes_styled(
        &self,
        nodes: &[Node],
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        self.nodes_with(
            nodes,
            Some(Paint {
                theme,
                presentation,
            }),
        )
    }

    fn nodes_with(&self, nodes: &[Node], paint: Option<Paint<'_>>) -> Vec<String> {
        nodes
            .iter()
            .flat_map(|node| self.node_with(node, paint))
            .collect()
    }

    fn node_with(&self, node: &Node, paint: Option<Paint<'_>>) -> Vec<String> {
        match node {
            // Text is copyable as it stands, so it is never shortened (raw views, domain views
            // that laid their own lines out); it still passes the sanitiser, because it still
            // reaches a terminal (spec §49).
            Node::Text(lines) => lines
                .iter()
                .map(|line| self.paint_full(&crate::sanitise(line.text()), line.token(), paint))
                .collect(),
            Node::Table(table) => match table.selected() {
                None => self.render_with(table.table(), paint),
                Some(selected) => self.selected_table(table.table(), selected, paint),
            },
            Node::Tree(tree) => self.tree_with(tree, paint),
            Node::Graph(trees) => trees
                .iter()
                .flat_map(|tree| self.tree_with(tree, paint))
                .collect(),
            Node::KeyValue(pairs) => self.key_values(pairs, paint),
            Node::LogStream(lines) => lines
                .iter()
                .map(|line| self.paint_line(line.text(), line.token(), paint))
                .collect(),
            Node::Sparkline { label, points } => vec![self.paint_line(
                &format!("{label} {}", view_tree::sparkline(points, self.unicode())),
                Token::Foreground,
                paint,
            )],
            Node::Gauge { label, ratio } => vec![self.paint_line(
                &format!("{label} {}", view_tree::gauge(*ratio, self.unicode())),
                Token::Foreground,
                paint,
            )],
            Node::Tabs {
                titles,
                active,
                body,
            } => {
                let header = titles
                    .iter()
                    .enumerate()
                    .map(|(index, title)| {
                        if index == *active {
                            format!("[{title}]")
                        } else {
                            title.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("  ");
                let mut lines = vec![self.paint_line(&header, Token::TableHeader, paint)];
                lines.extend(self.node_with(body, paint));
                lines
            }
            Node::Split(panes) => {
                let mut lines = Vec::new();
                for pane in panes {
                    if !lines.is_empty() {
                        lines.push(String::new());
                    }
                    lines.extend(self.node_with(pane, paint));
                }
                lines
            }
            Node::CommandPalette {
                query,
                entries,
                selected,
            } => {
                let mut lines = Vec::new();
                if !query.is_empty() {
                    lines.push(self.paint_line(&format!("filter: {query}"), Token::Accent, paint));
                }
                match selected {
                    None => lines.extend(
                        entries
                            .iter()
                            .map(|entry| self.paint_line(entry, Token::Foreground, paint)),
                    ),
                    Some(_) => lines.extend(self.selectable(entries, *selected, paint)),
                }
                lines
            }
            Node::ObjectPicker { rows, selected } => self.selectable(rows, *selected, paint),
            Node::StatusLine(cell) => vec![self.paint_line(cell.text(), cell.token(), paint)],
            Node::Timeline(entries) => {
                let at = entries
                    .iter()
                    .map(|(instant, _)| display_width(instant))
                    .max()
                    .unwrap_or(0);
                // The rich projection puts a mark between an instant and what happened at it; the
                // mark is decoration, so the plain one does without (v0.7 §29.4).
                let mark = match self.rich {
                    Some(Rich { unicode: true, .. }) => " \u{25cf} ",
                    Some(_) => " * ",
                    None => "  ",
                };
                entries
                    .iter()
                    .map(|(instant, what)| {
                        let padding = " ".repeat(at.saturating_sub(display_width(instant)));
                        self.paint_line(
                            &format!("{instant}{padding}{mark}{what}"),
                            Token::Foreground,
                            paint,
                        )
                    })
                    .collect()
            }
            Node::List(items) => {
                let shown = self.max_rows.unwrap_or(items.len()).min(items.len());
                let mut lines = Vec::new();
                for item in &items[..shown] {
                    if !lines.is_empty() {
                        lines.push(String::new());
                    }
                    lines.extend(self.node_with(item, paint));
                }
                if shown < items.len() {
                    lines.push(self.preview_note(shown, items.len(), paint));
                }
                lines
            }
            Node::Notice { severity, text } => {
                let token = match severity {
                    view_tree::Severity::Notice => Token::Dim,
                    view_tree::Severity::Warning => Token::Warning,
                };
                vec![self.paint_line(&format!("{}: {text}", severity.prefix()), token, paint)]
            }
            Node::Progress {
                label,
                done,
                total,
                elapsed,
            } => vec![self.paint_line(
                &format!("{label}  {}", view_tree::progress(*done, *total, *elapsed)),
                Token::Foreground,
                paint,
            )],
        }
    }

    /// Rows with a cursor before the selected one: `>` (`▶` where Unicode may be drawn), so the
    /// selection reads without colour (v0.7 §29.4).
    fn selectable(
        &self,
        rows: &[String],
        selected: Option<usize>,
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        rows.iter()
            .enumerate()
            .map(|(index, row)| {
                if Some(index) == selected {
                    let cursor = if self.unicode() { '\u{25b6}' } else { '>' };
                    self.paint_line(&format!("{cursor} {row}"), Token::Selection, paint)
                } else {
                    self.paint_line(&format!("  {row}"), Token::Foreground, paint)
                }
            })
            .collect()
    }

    /// A table whose row `selected` carries the cursor, every row indented two cells for it.
    fn selected_table(
        &self,
        table: &Table,
        selected: usize,
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        const GUTTER: usize = 2;
        let inner = Layout {
            width: self.width.saturating_sub(GUTTER).max(1),
            // A cursor needs rows to stand on: one object stays a table row.
            rich: None,
            ..self.clone()
        };
        let lines = inner.render_with(table, paint);
        let shown = self.max_rows.unwrap_or(table.len()).min(table.len());
        // Only a laid-out table has a line per row below its header; stacked records keep no
        // cursor rather than a wrong one.
        let tabular = lines.len() == shown + 1 || lines.len() == shown + 2;
        lines
            .into_iter()
            .enumerate()
            .map(|(at, line)| {
                if tabular && at == selected + 1 {
                    let cursor = if self.unicode() { "\u{25b6} " } else { "> " };
                    format!(
                        "{}{line}",
                        self.colour_full(cursor, Token::Selection, paint)
                    )
                } else {
                    format!("{}{line}", " ".repeat(GUTTER))
                }
            })
            .collect()
    }

    /// Lays `node` out as one full screen `height` rows high — the frame a view host paints on the
    /// alternate screen (v0.2 §31.27; ADR-1174): every line fitted to the width, a paragraph
    /// wrapped rather than cut, a log showing its newest lines, a list scrolled to its selection,
    /// a trailing status line pinned to the last row, and never more rows than the screen has.
    #[must_use]
    pub fn frame(
        &self,
        node: &Node,
        height: usize,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        let paint = Some(Paint {
            theme,
            presentation,
        });
        let mut lines = self.frame_with(node, height.max(1), paint);
        lines.truncate(height.max(1));
        lines
    }

    fn frame_with(&self, node: &Node, height: usize, paint: Option<Paint<'_>>) -> Vec<String> {
        match node {
            Node::Text(lines) => lines
                .iter()
                .flat_map(|line| wrap(&crate::sanitise(line.text()), self.width))
                .map(|line| self.paint_line(&line, Token::Foreground, paint))
                .take(height)
                .collect(),
            Node::LogStream(lines) => {
                let skip = lines.len().saturating_sub(height);
                self.node_with(&Node::LogStream(lines[skip..].to_vec()), paint)
            }
            Node::Sparkline { label, points } => {
                let room = self
                    .width
                    .saturating_sub(display_width(&crate::sanitise(label)) + 1)
                    .max(1);
                let skip = points.len().saturating_sub(room);
                self.node_with(
                    &Node::Sparkline {
                        label: label.clone(),
                        points: points[skip..].to_vec(),
                    },
                    paint,
                )
            }
            // A gauge's bar takes the room its label leaves, as a screen has no more.
            Node::Gauge { label, ratio } => {
                let room = self
                    .width
                    .saturating_sub(display_width(&crate::sanitise(label)) + 8)
                    .max(4);
                vec![self.paint_line(
                    &format!(
                        "{label} {}",
                        view_tree::gauge_of(*ratio, self.unicode(), room.min(40))
                    ),
                    Token::Foreground,
                    paint,
                )]
            }
            Node::Split(panes) => {
                let status_last = matches!(panes.last(), Some(Node::StatusLine(_)));
                let body = if status_last {
                    &panes[..panes.len() - 1]
                } else {
                    &panes[..]
                };
                let body_height = if status_last {
                    height.saturating_sub(1)
                } else {
                    height
                };
                let mut lines = Vec::new();
                for pane in body {
                    let room = body_height.saturating_sub(lines.len());
                    if room == 0 {
                        break;
                    }
                    let mut drawn = self.frame_with(pane, room, paint);
                    drawn.truncate(room);
                    lines.extend(drawn);
                }
                if status_last {
                    while lines.len() < body_height {
                        lines.push(String::new());
                    }
                    if let Some(status) = panes.last() {
                        lines.extend(self.node_with(status, paint));
                    }
                }
                lines
            }
            Node::Tabs {
                titles,
                active,
                body,
            } => {
                let mut lines = self.node_with(
                    &Node::Tabs {
                        titles: titles.clone(),
                        active: *active,
                        body: Box::new(Node::Text(Vec::new())),
                    },
                    paint,
                );
                lines.extend(self.frame_with(body, height.saturating_sub(1), paint));
                lines
            }
            // A table with a cursor scrolls to keep it on screen, below its header.
            Node::Table(node) if node.selected().is_some() => {
                let table = node.table();
                let room = height.saturating_sub(1).max(1);
                let (first, shown) = window(table.len(), node.selected(), room);
                let mut visible = Table::new(table.columns().to_vec());
                for row in &table.rows()[first..first + shown] {
                    visible.push_row(row.clone());
                }
                self.node_with(
                    &Node::Table(
                        crate::TableNode::new(visible, Vec::new())
                            .with_selected(node.selected().map(|at| at - first)),
                    ),
                    paint,
                )
            }
            Node::ObjectPicker { rows, selected } => {
                let (first, shown) = window(rows.len(), *selected, height);
                self.node_with(
                    &Node::ObjectPicker {
                        rows: rows[first..first + shown].to_vec(),
                        selected: selected.map(|at| at - first),
                    },
                    paint,
                )
            }
            Node::CommandPalette {
                query,
                entries,
                selected,
            } => {
                let room = if query.is_empty() {
                    height
                } else {
                    height.saturating_sub(1)
                };
                let (first, shown) = window(entries.len(), *selected, room);
                self.node_with(
                    &Node::CommandPalette {
                        query: query.clone(),
                        entries: entries[first..first + shown].to_vec(),
                        selected: selected.map(|at| at - first),
                    },
                    paint,
                )
            }
            other => self.node_with(other, paint),
        }
    }

    fn tree_with(&self, tree: &crate::TreeNode, paint: Option<Paint<'_>>) -> Vec<String> {
        match paint {
            Some(paint) => self.render_tree_styled(tree, paint.theme, paint.presentation),
            None => self.render_tree(tree),
        }
    }

    /// One record as labelled lines, the labels padded to the widest (spec §13.2's stacked
    /// record, v0.7 §7.6).
    fn key_values(&self, pairs: &[(String, Cell)], paint: Option<Paint<'_>>) -> Vec<String> {
        // A label is a key from the data — a map's, a package's — so it is made inert before it
        // is measured, or its escapes would be laid out at the width of nothing (ADR-1149).
        let labels: Vec<String> = pairs
            .iter()
            .map(|(label, _)| crate::sanitise(label))
            .collect();
        let label_width = labels
            .iter()
            .map(|label| display_width(label))
            .max()
            .unwrap_or(0)
            .min(self.width.saturating_sub(2));
        labels
            .iter()
            .zip(pairs)
            .map(|(label, (_, cell))| {
                let label = shorten(label, label_width);
                let padding = label_width.saturating_sub(display_width(&label));
                let available = self.width.saturating_sub(label_width + 1);
                let value = shorten(cell.text(), available);
                let label = self.colour_full(&label, Token::TableKey, paint);
                let value = self.colour_full(&value, cell.token(), paint);
                format!("{label}{} {value}", " ".repeat(padding))
            })
            .collect()
    }

    /// One line of a node's own text: made inert and marked first, measured second and coloured
    /// last, so neither an escape a control character grows into nor a marker ADR-0558 adds
    /// pushes the line past the width it is cut to (v0.7 §32.1, ADR-1149).
    fn paint_line(&self, text: &str, token: Token, paint: Option<Paint<'_>>) -> String {
        match paint {
            Some(paint) => {
                let marked = paint.theme.mark(text, token, paint.presentation);
                paint
                    .theme
                    .colour(&shorten(&marked, self.width), token, paint.presentation)
            }
            None => shorten(&crate::sanitise(text), self.width),
        }
    }

    /// Colours text that has already been marked, or that is part of the frame rather than a
    /// value: a header, a key, a connector. The frame carries no meaning a marker could add.
    fn colour_full(&self, text: &str, token: Token, paint: Option<Paint<'_>>) -> String {
        match paint {
            Some(paint) => paint.theme.colour(text, token, paint.presentation),
            // Unpainted is not unchecked: `format table` and a plugin's table draw through here,
            // and their headers and cells are data like any other (v0.7 §32.1, ADR-1149).
            None => crate::sanitise(text),
        }
    }

    fn paint_full(&self, text: &str, token: Token, paint: Option<Paint<'_>>) -> String {
        match paint {
            Some(paint) => paint.theme.paint(text, token, paint.presentation),
            None => crate::sanitise(text),
        }
    }

    /// Lays `table` out as the lines a terminal would show.
    ///
    /// The choice between a table and stacked records is made here, from the width alone
    /// (spec §13.2). Both forms show every field: the underlying result is identical.
    #[must_use]
    pub fn render(&self, table: &Table) -> Vec<String> {
        self.render_with(table, None)
    }

    /// Lays `table` out and paints it, as far as `presentation` allows.
    ///
    /// Widths are computed from the unpainted text and the escape sequences are added last, so
    /// colour can never change the alignment: stripping them gives exactly [`render`]'s output.
    ///
    /// [`render`]: Self::render
    #[must_use]
    pub fn render_styled(
        &self,
        table: &Table,
        theme: &Theme,
        presentation: Presentation,
    ) -> Vec<String> {
        self.render_with(
            table,
            Some(Paint {
                theme,
                presentation,
            }),
        )
    }

    fn render_with(&self, table: &Table, paint: Option<Paint<'_>>) -> Vec<String> {
        if table.columns.is_empty() || table.rows.is_empty() {
            return vec![self.paint_line("(no results)", Token::Dim, paint)];
        }

        let shown = self
            .max_rows
            .unwrap_or(table.rows.len())
            .min(table.rows.len());
        let omitted = table.rows.len() - shown;
        // A marker is part of what the cell says, so it is added before the widths are measured
        // and the colour is added after (ADR-0558). Doing it the other way round would let a
        // theme move a column, which is exactly what the escapes-added-last rule prevents.
        let marked = marked_rows(&table.rows[..shown], paint);
        let rows = marked.as_deref().unwrap_or(&table.rows[..shown]);

        let mut lines = match self.rich {
            Some(rich) => self.render_rich(table, rows, omitted, rich, paint),
            None => match self.column_widths(table, rows) {
                Some(widths) => self.render_table(table, rows, &widths, paint),
                None => self.render_stacked(table, rows, paint),
            },
        };

        if omitted > 0 {
            lines.push(self.preview_note(shown, table.rows.len(), paint));
        }
        lines
    }

    /// The line that ends a bounded display preview (v0.7 §15.5, §15.6; ADR-1159).
    ///
    /// It says how many values were shown, how many exist and that the rest were left out of the
    /// display only, so it cannot be read as `take`: a `take` changes the result and prints
    /// nothing at all.
    fn preview_note(&self, shown: usize, total: usize, paint: Option<Paint<'_>>) -> String {
        self.paint_line(
            &format!(
                "showing {shown} of {total} values ({} more hidden from display only)",
                total - shown
            ),
            Token::Dim,
            paint,
        )
    }

    /// The rich projection of a table (v0.7 §14.1, §14.2, §15.2, §15.4; ADR-1171).
    ///
    /// One object is a compact record: a label per field, every value on its own line. Otherwise
    /// the columns are chosen before a single cell is cut: the width tier's field set first
    /// (§9.4), then, while the natural widths overflow, the lowest-ranked column that is neither
    /// identity nor safety state goes. What is left is fitted with identity cut last; where even
    /// that does not fit, the records stack — a vertical layout, never horizontal scrolling.
    fn render_rich(
        &self,
        table: &Table,
        rows: &[Vec<Cell>],
        omitted: usize,
        rich: Rich,
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        if rows.len() == 1 && omitted == 0 && table.columns.len() > 1 {
            let pairs: Vec<(String, Cell)> = table
                .columns
                .iter()
                .map(|column| column.header.to_lowercase())
                .zip(rows[0].iter().cloned())
                .collect();
            return self.rich_record(&pairs, paint);
        }
        let kept = self.kept_columns(table, rows, rich);
        let projected = Table {
            columns: kept
                .iter()
                .map(|index| table.columns[*index].clone())
                .collect(),
            rows: Vec::new(),
        };
        let projected_rows: Vec<Vec<Cell>> = rows
            .iter()
            .map(|row| {
                kept.iter()
                    .map(|index| row.get(*index).cloned().unwrap_or_else(|| Cell::new("")))
                    .collect()
            })
            .collect();
        match self.rich_widths(&projected, &projected_rows) {
            Some(widths) => self.render_table(&projected, &projected_rows, &widths, paint),
            None => {
                let mut lines = Vec::new();
                for row in &projected_rows {
                    if !lines.is_empty() {
                        lines.push(String::new());
                    }
                    let pairs: Vec<(String, Cell)> = projected
                        .columns
                        .iter()
                        .map(|column| column.header.to_lowercase())
                        .zip(row.iter().cloned())
                        .collect();
                    lines.extend(self.rich_record(&pairs, paint));
                }
                lines
            }
        }
    }

    /// One record as labelled lines (v0.7 §14.2, §15.4): a value too wide to stand beside its
    /// label goes on the line below it, indented, rather than being cut beside it.
    fn rich_record(&self, pairs: &[(String, Cell)], paint: Option<Paint<'_>>) -> Vec<String> {
        const INDENT: usize = 2;
        let label_width = pairs
            .iter()
            .map(|(label, _)| display_width(label))
            .max()
            .unwrap_or(0)
            .min(self.width.saturating_sub(2));
        let mut lines = Vec::new();
        for (label, cell) in pairs {
            let label = shorten(label, label_width);
            let padding = label_width.saturating_sub(display_width(&label));
            let beside = self.width.saturating_sub(label_width + 1);
            if cell.width() <= beside || beside >= self.width.saturating_sub(INDENT) {
                let value = shorten(cell.text(), beside);
                lines.push(format!(
                    "{}{} {}",
                    self.colour_full(&label, Token::TableKey, paint),
                    " ".repeat(padding),
                    self.colour_full(&value, cell.token(), paint)
                ));
            } else {
                lines.push(self.colour_full(&label, Token::TableKey, paint));
                let value = shorten(cell.text(), self.width.saturating_sub(INDENT));
                lines.push(format!(
                    "{}{}",
                    " ".repeat(INDENT),
                    self.colour_full(&value, cell.token(), paint)
                ));
            }
        }
        lines
    }

    /// The indices of the columns a rich table keeps, in their own order.
    fn kept_columns(&self, table: &Table, rows: &[Vec<Cell>], rich: Rich) -> Vec<usize> {
        self.column_budget(table, rows, rich).kept
    }

    /// The columns a rich table keeps, in their own order, and why each of the others went: the
    /// width tier's field set, or the width (ADR-1171, ADR-1267).
    fn column_budget(&self, table: &Table, rows: &[Vec<Cell>], rich: Rich) -> ColumnBudget {
        let mut by_importance: Vec<usize> = (0..table.columns.len()).collect();
        by_importance.sort_by_key(|index| (table.columns[*index].rank, *index));
        let protected = |index: usize| table.columns[index].protected;
        // The width tier's field set (§9.4): identity and safety state always, then the best
        // ranked of the rest while the set has room.
        let room = WidthTier::of(self.width, rich.density).fields();
        let held = by_importance
            .iter()
            .filter(|index| protected(**index))
            .count();
        let mut free = room.map_or(usize::MAX, |room| room.saturating_sub(held));
        let mut kept: Vec<usize> = Vec::new();
        let mut for_tier: Vec<usize> = Vec::new();
        for index in by_importance {
            if protected(index) {
                kept.push(index);
            } else if free > 0 {
                free -= 1;
                kept.push(index);
            } else {
                for_tier.push(index);
            }
        }
        // Then the width itself: the lowest-ranked droppable column goes while what the kept
        // columns need overflows (§2 invariant 13).
        let half = self.wide_floor();
        let natural = |index: usize| {
            let widest = rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(Cell::width)
                .max()
                .unwrap_or(0);
            let natural = display_width(&table.columns[index].header).max(widest);
            let column = &table.columns[index];
            // Safety state is never cut. A very wide value is cut at half the terminal rather
            // than taking every other column with it (§15.4), and a column that is neither
            // identity, safety state nor named by the labels may give up half of what it would
            // take, down to the readable width, before a whole column goes.
            if column.is_safety_state() {
                natural
            } else if column.protected || column.labelled {
                natural.min(half)
            } else {
                natural
                    .min(half)
                    .div_ceil(2)
                    .max(READABLE_COLUMN_WIDTH)
                    .min(natural)
            }
        };
        let mut for_width: Vec<usize> = Vec::new();
        loop {
            let needed: usize = kept.iter().map(|index| natural(*index)).sum::<usize>()
                + COLUMN_GAP * kept.len().saturating_sub(1);
            if needed <= self.width || kept.len() <= 1 {
                break;
            }
            // A field the schema's labels name is how the row is recognised: it is cut, never
            // dropped, for width — only the width tier's field set may leave it out.
            let Some(at) = kept
                .iter()
                .rposition(|index| !protected(*index) && !table.columns[*index].labelled)
            else {
                break;
            };
            for_width.push(kept.remove(at));
        }
        kept.sort_unstable();
        for_tier.sort_unstable();
        for_width.sort_unstable();
        ColumnBudget {
            kept,
            for_tier,
            for_width,
        }
    }

    /// The width of each kept column, cutting the other columns before identity and safety state;
    /// `None` when even that does not fit and the records stack instead.
    fn rich_widths(&self, table: &Table, rows: &[Vec<Cell>]) -> Option<Vec<usize>> {
        let count = table.columns.len();
        let mut widths: Vec<usize> = table
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let widest_value = rows
                    .iter()
                    .filter_map(|row| row.get(index))
                    .map(Cell::width)
                    .max()
                    .unwrap_or(0);
                display_width(&column.header).max(widest_value)
            })
            .collect();
        let gaps = COLUMN_GAP * count.saturating_sub(1);
        if gaps + MIN_COLUMN_WIDTH * count > self.width {
            return None;
        }
        let budget = self.width - gaps;
        let floor = if count > 1 {
            READABLE_COLUMN_WIDTH
        } else {
            MIN_COLUMN_WIDTH
        };
        // Identity and safety state are never cut while another column can give way, and a table
        // whose protected columns do not fit stacks instead (§2 invariant 13).
        let half = self.wide_floor();
        // First a very wide value gives up what lies beyond half the terminal (§15.4), then
        // the unprotected columns give way down to the readable width; a single column has
        // nothing to stack against, so it is cut further.
        let passes: &[Pass] = if count == 1 {
            &[Pass::Wide, Pass::Unprotected, Pass::Any]
        } else {
            &[Pass::Wide, Pass::Unprotected]
        };
        for pass in passes {
            while widths.iter().sum::<usize>() > budget {
                let Some((widest, _)) = widths
                    .iter()
                    .enumerate()
                    .filter(|(index, width)| {
                        let column = &table.columns[*index];
                        match pass {
                            Pass::Wide => !column.is_safety_state() && **width > half,
                            Pass::Unprotected => !column.protected && **width > floor,
                            Pass::Any => **width > floor,
                        }
                    })
                    .max_by_key(|(index, width)| (**width, std::cmp::Reverse(*index)))
                else {
                    break;
                };
                widths[widest] -= 1;
            }
        }
        (widths.iter().sum::<usize>() <= budget).then_some(widths)
    }

    /// The narrowest a very wide value's column is cut to: half the terminal.
    fn wide_floor(&self) -> usize {
        (self.width / 2).max(READABLE_COLUMN_WIDTH)
    }

    /// The width to give each column, or `None` when even the minimum does not fit.
    ///
    /// Columns start at their natural width — the widest of the header and every value. When
    /// that overflows, the widest columns give up cells first, so a table of short identifiers
    /// beside one long path shortens the path rather than everything equally. A column is cut
    /// no further than [`READABLE_COLUMN_WIDTH`]: past that the width does not permit a table
    /// (spec §13.2) and the records stack instead (ADR-0073). A single column is the exception —
    /// stacking it shows nothing a table does not — so it shortens down to the marker.
    fn column_widths(&self, table: &Table, rows: &[Vec<Cell>]) -> Option<Vec<usize>> {
        let count = table.columns.len();
        let mut widths: Vec<usize> = table
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let widest_value = rows
                    .iter()
                    .filter_map(|row| row.get(index))
                    .map(Cell::width)
                    .max()
                    .unwrap_or(0);
                display_width(&column.header).max(widest_value)
            })
            .collect();

        let gaps = COLUMN_GAP * count.saturating_sub(1);
        if gaps + MIN_COLUMN_WIDTH * count > self.width {
            return None;
        }

        let budget = self.width - gaps;
        let floor = if count > 1 {
            READABLE_COLUMN_WIDTH
        } else {
            MIN_COLUMN_WIDTH
        };
        while widths.iter().sum::<usize>() > budget {
            let (widest, _) = widths
                .iter()
                .enumerate()
                .max_by_key(|(index, width)| (**width, std::cmp::Reverse(*index)))?;
            if widths[widest] <= floor {
                return None;
            }
            widths[widest] -= 1;
        }
        Some(widths)
    }

    fn render_table(
        &self,
        table: &Table,
        rows: &[Vec<Cell>],
        widths: &[usize],
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        let mut lines = Vec::with_capacity(rows.len() + 1);

        let headers: Vec<Cell> = table
            .columns
            .iter()
            .map(|column| Cell::new(column.header.clone()).with_token(Token::TableHeader))
            .collect();
        lines.push(self.render_row(table, &headers, widths, paint));

        for row in rows {
            lines.push(self.render_row(table, row, widths, paint));
        }
        lines
    }

    fn render_row(
        &self,
        table: &Table,
        row: &[Cell],
        widths: &[usize],
        paint: Option<Paint<'_>>,
    ) -> String {
        let mut line = String::new();
        for (index, width) in widths.iter().enumerate() {
            if index > 0 {
                line.push_str(&" ".repeat(COLUMN_GAP));
            }
            let cell = row.get(index);
            let text = cell.map_or("", Cell::text);
            let shortened = shorten(text, *width);
            let padding = width.saturating_sub(display_width(&shortened));
            let token = cell.map_or(Token::Foreground, Cell::token);
            let shortened = self.colour_full(&shortened, token, paint);
            let align = table
                .columns
                .get(index)
                .map_or(Align::Left, Column::alignment);
            let last = index + 1 == widths.len();
            match align {
                Align::Left if last => line.push_str(&shortened),
                Align::Left => {
                    line.push_str(&shortened);
                    line.push_str(&" ".repeat(padding));
                }
                Align::Right => {
                    line.push_str(&" ".repeat(padding));
                    line.push_str(&shortened);
                }
            }
        }
        line
    }

    /// One line per field, for a terminal too narrow to hold a table (spec §13.2).
    fn render_stacked(
        &self,
        table: &Table,
        rows: &[Vec<Cell>],
        paint: Option<Paint<'_>>,
    ) -> Vec<String> {
        let label_width = table
            .columns
            .iter()
            .map(|column| display_width(&column.header))
            .max()
            .unwrap_or(0)
            .min(self.width.saturating_sub(2));

        let mut lines = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                lines.push(String::new());
            }
            for (column, cell) in table.columns.iter().zip(row) {
                let label = shorten(&column.header.to_lowercase(), label_width);
                let padding = label_width.saturating_sub(display_width(&label));
                let available = self.width.saturating_sub(label_width + 1);
                let value = shorten(cell.text(), available);
                let label = self.colour_full(&label, Token::TableKey, paint);
                let value = self.colour_full(&value, cell.token(), paint);
                lines.push(format!("{label}{} {value}", " ".repeat(padding)));
            }
        }
        lines
    }
}

/// How much of a level of detail an error is rendered at (spec §16.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Detail {
    /// The message, its target and its help line — what a failing command prints.
    Terse,
    /// Code, kind, metadata and the whole causal chain — what `inspect @error` shows.
    Full,
}

/// The theme and destination a layout paints with, when it paints at all.
#[derive(Debug, Clone, Copy)]
struct Paint<'a> {
    theme: &'a Theme,
    presentation: Presentation,
}

/// The rows with every value cell carrying its token's marker, where the destination has no
/// colour to carry the meaning instead (spec §44, ADR-0558).
///
/// `None` where nothing would change, so the ordinary run neither copies the rows nor allocates.
fn marked_rows(rows: &[Vec<Cell>], paint: Option<Paint<'_>>) -> Option<Vec<Vec<Cell>>> {
    let paint = paint.filter(|paint| paint.presentation.marks())?;
    Some(
        rows.iter()
            .map(|row| {
                row.iter()
                    .map(|cell| {
                        let marked =
                            paint
                                .theme
                                .mark(cell.text(), cell.token(), paint.presentation);
                        Cell::new(marked).with_token(cell.token())
                    })
                    .collect()
            })
            .collect(),
    )
}

/// A `hexdump -C`-shaped view of `bytes`: offset, sixteen bytes, and their printable form.
pub(crate) fn hex_dump(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() {
        return vec![format!("{:08x}", 0)];
    }
    bytes
        .chunks(16)
        .enumerate()
        .map(|(row, chunk)| {
            let mut hex = String::with_capacity(47);
            for (index, byte) in chunk.iter().enumerate() {
                if index > 0 {
                    hex.push(' ');
                }
                let _ = std::fmt::Write::write_fmt(&mut hex, format_args!("{byte:02x}"));
            }
            let text: String = chunk
                .iter()
                .map(|byte| {
                    if byte.is_ascii_graphic() || *byte == b' ' {
                        char::from(*byte)
                    } else {
                        '.'
                    }
                })
                .collect();
            format!("{:08x}  {hex:<47}  |{text}|", row * 16)
        })
        .collect()
}

/// The first row and the number of rows of a list `len` long shown in `room` rows, scrolled so
/// that `selected` is among them.
fn window(len: usize, selected: Option<usize>, room: usize) -> (usize, usize) {
    let room = room.max(1);
    let first = selected
        .filter(|at| *at < len)
        .map_or(0, |at| at.saturating_sub(room - 1));
    (first, room.min(len - first.min(len)))
}

/// `text` broken at spaces into lines of at most `width` cells; a word wider than the width is
/// cut with the marker.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if display_width(&next) > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = next;
        }
    }
    lines.push(shorten(&line, width));
    lines
}

/// The columns a rich table keeps and why the others went, by column index.
struct ColumnBudget {
    kept: Vec<usize>,
    for_tier: Vec<usize>,
    for_width: Vec<usize>,
}

impl Layout {
    /// What this layout decides when it draws `values` as `descriptor` says at `presentation`
    /// (v0.7 §5.8, §9.4, §14.2, §15.2–§15.4; ADR-1267): the arrangement, the columns kept, those
    /// the width tier's field set or the width dropped, and those cut.
    ///
    /// It runs the drawing's own steps — the same view nodes, display preview, markers and column
    /// choices — so it reports what [`render_described_styled`](Self::render_described_styled)
    /// does, never a prediction of it. Columns are named by the descriptor's field names.
    #[must_use]
    pub fn budget(
        &self,
        renderer: &Renderer,
        values: &[Value],
        descriptor: &PresentationDescriptor,
        theme: &Theme,
        presentation: Presentation,
    ) -> WidthBudget {
        let paint = Some(Paint {
            theme,
            presentation,
        });
        let person = matches!(presentation, Presentation::Terminal | Presentation::Plain);
        let nodes = renderer.view_nodes(values, descriptor, person);
        let table = match nodes.as_slice() {
            [Node::Table(node)] => node.table(),
            _ => return WidthBudget::of(Arrangement::Lines, Vec::new()),
        };
        if table.columns.is_empty() || table.rows.is_empty() {
            return WidthBudget::of(Arrangement::Lines, Vec::new());
        }
        let name = |index: usize| {
            let header = &table.columns[index].header;
            descriptor
                .field_order()
                .iter()
                .find(|field| {
                    descriptor
                        .field(field)
                        .is_some_and(|f| f.header() == header)
                })
                .cloned()
                .unwrap_or_else(|| header.to_lowercase())
        };
        let names = |indices: &[usize]| indices.iter().map(|index| name(*index)).collect();
        let shown = self
            .max_rows
            .unwrap_or(table.rows.len())
            .min(table.rows.len());
        let omitted = table.rows.len() - shown;
        let marked = marked_rows(&table.rows[..shown], paint);
        let rows = marked.as_deref().unwrap_or(&table.rows[..shown]);
        let natural = |columns: &[usize], index: usize| {
            let column = columns[index];
            let widest = rows
                .iter()
                .filter_map(|row| row.get(column))
                .map(Cell::width)
                .max()
                .unwrap_or(0);
            display_width(&table.columns[column].header).max(widest)
        };
        let every: Vec<usize> = (0..table.columns.len()).collect();
        let Some(rich) = self.rich else {
            return match self.column_widths(table, rows) {
                Some(widths) => {
                    let cut: Vec<usize> = (0..widths.len())
                        .filter(|index| widths[*index] < natural(&every, *index))
                        .collect();
                    let mut budget = WidthBudget::of(Arrangement::Table, names(&every));
                    budget.cut = names(&cut);
                    budget
                }
                None => WidthBudget::of(Arrangement::Stacked, names(&every)),
            };
        };
        if rows.len() == 1 && omitted == 0 && table.columns.len() > 1 {
            return WidthBudget::of(Arrangement::Record, names(&every));
        }
        let decided = self.column_budget(table, rows, rich);
        let projected = Table::new(
            decided
                .kept
                .iter()
                .map(|index| table.columns[*index].clone())
                .collect(),
        );
        let projected_rows: Vec<Vec<Cell>> = rows
            .iter()
            .map(|row| {
                decided
                    .kept
                    .iter()
                    .map(|index| row.get(*index).cloned().unwrap_or_else(|| Cell::new("")))
                    .collect()
            })
            .collect();
        let mut budget = match self.rich_widths(&projected, &projected_rows) {
            Some(widths) => {
                let cut: Vec<usize> = (0..widths.len())
                    .filter(|index| widths[*index] < natural(&decided.kept, *index))
                    .map(|index| decided.kept[index])
                    .collect();
                let mut budget = WidthBudget::of(Arrangement::Table, names(&decided.kept));
                budget.cut = names(&cut);
                budget
            }
            None => WidthBudget::of(Arrangement::Stacked, names(&decided.kept)),
        };
        budget.dropped_for_tier = names(&decided.for_tier);
        budget.dropped_for_width = names(&decided.for_width);
        budget
    }
}

/// How a layout arranges values at its width (v0.7 §14.2, §15.4; ADR-1267).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrangement {
    /// A column per field, a row per value.
    Table,
    /// One object as a compact record, a label per field (§14.2).
    Record,
    /// Records as labelled lines, because no table fits the width (§15.4, ADR-0073).
    Stacked,
    /// Lines a view draws without a table: a list, a tree, raw text, a domain view.
    Lines,
}

impl Arrangement {
    /// The arrangement's word.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Arrangement::Table => "table",
            Arrangement::Record => "record",
            Arrangement::Stacked => "stacked",
            Arrangement::Lines => "lines",
        }
    }
}

/// What a layout decided about the width: the arrangement, the columns it kept, those the width
/// tier's field set or the width dropped, and those it cut with the marker (v0.7 §5.8; ADR-1267).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidthBudget {
    arrangement: Arrangement,
    kept: Vec<String>,
    dropped_for_tier: Vec<String>,
    dropped_for_width: Vec<String>,
    cut: Vec<String>,
}

impl WidthBudget {
    fn of(arrangement: Arrangement, kept: Vec<String>) -> Self {
        Self {
            arrangement,
            kept,
            dropped_for_tier: Vec::new(),
            dropped_for_width: Vec::new(),
            cut: Vec::new(),
        }
    }

    /// How the values are arranged.
    #[must_use]
    pub const fn arrangement(&self) -> Arrangement {
        self.arrangement
    }

    /// The columns kept, in their order.
    #[must_use]
    pub fn kept(&self) -> &[String] {
        &self.kept
    }

    /// The columns the width tier's field set left out (§9.4).
    #[must_use]
    pub fn dropped_for_tier(&self) -> &[String] {
        &self.dropped_for_tier
    }

    /// The columns given up because the kept columns overflowed the width (§15.2).
    #[must_use]
    pub fn dropped_for_width(&self) -> &[String] {
        &self.dropped_for_width
    }

    /// The kept columns shortened, with the marker, to fit (§15.3).
    #[must_use]
    pub fn cut(&self) -> &[String] {
        &self.cut
    }
}

/// Shortens `text` to at most `width` terminal cells, marking that it was cut.
///
/// Never splits a character, and never returns something wider than asked for — a line that
/// escapes the terminal wraps and destroys the alignment of everything below it.
pub(crate) fn shorten(text: &str, width: usize) -> String {
    crate::truncate(text, width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_return_the_text_unchanged_when_it_already_fits() {
        assert_eq!(shorten("nginx", 10), "nginx");
        assert_eq!(shorten("nginx", 5), "nginx");
    }

    #[test]
    fn should_never_exceed_the_requested_width_when_shortening_wide_characters() {
        for width in 0..12 {
            assert!(
                display_width(&shorten("日本語のプロセス", width)) <= width,
                "width {width}"
            );
        }
    }

    #[test]
    fn should_drop_a_character_that_would_straddle_the_limit_when_shortening() {
        // A wide character in a one-cell budget cannot be half-printed; the marker stays.
        assert_eq!(shorten("日本語", 4), "...");
        assert_eq!(shorten("日本語", 5), "日...");
    }
}
