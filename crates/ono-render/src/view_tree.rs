//! The one host view tree (v0.7 §3.3, §7; ADR-1130, ADR-1158).
//!
//! Its variants are the fourteen components of the KUANG/11 view contract
//! (`docs/contracts/kuang/contributions.v1.yaml` `view.components`), spelled as the contract spells
//! them, plus three host-only forms a package can never submit: `List`, `Notice` and `Progress`.
//! Ordinary output is built as these nodes and drawn by one renderer; the `Table`, `Layout` and
//! column widths underneath are implementation details of this one tree (§7.3), never a second one.
//!
//! A node carries no executable callback (§7.10): it is text, cells, values and numbers.

use ono_value::Value;

use crate::table::{Cell, Table};
use crate::theme::Token;
use crate::tree::TreeNode;

/// How much a host notice matters (ADR-1135): a notice or a warning, never an error, which is a
/// value of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Something worth knowing.
    Notice,
    /// Something that may need attention.
    Warning,
}

impl Severity {
    /// The fixed textual prefix that keeps the severity readable without colour (ADR-1135).
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Severity::Notice => "note",
            Severity::Warning => "warning",
        }
    }
}

/// A table and the values its rows stand for (v0.7 §7.5).
///
/// The table is a projection: its cells are text, and the values they were made from stay beside
/// them, so a selection or a drill-down acts on the value rather than on the cells.
#[derive(Debug, Clone)]
pub struct TableNode {
    table: Table,
    rows: Vec<Value>,
    selected: Option<usize>,
}

impl TableNode {
    /// A table whose row `i` was drawn from `rows[i]`.
    #[must_use]
    pub fn new(table: Table, rows: Vec<Value>) -> Self {
        Self {
            table,
            rows,
            selected: None,
        }
    }

    /// The same table with row `selected` marked as the one a view's cursor stands on (a
    /// KUANG/11 `Table`'s `selected`, ADR-1174). The mark is presentation: no value changes.
    #[must_use]
    pub fn with_selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    /// The row a view's cursor stands on, if any.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The laid-out cells.
    #[must_use]
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// The value row `index` was drawn from.
    #[must_use]
    pub fn value_of_row(&self, index: usize) -> Option<&Value> {
        self.rows.get(index)
    }
}

/// One node of the host view tree.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Node {
    /// Lines of text, each painted with its token, never shortened: copyable as they are.
    Text(Vec<Cell>),
    /// A table over homogeneous values (v0.7 §7.5).
    Table(TableNode),
    /// A tree whose indentation is the value's own hierarchy (v0.7 §7.7).
    Tree(TreeNode),
    /// A graph, drawn as the trees it holds (spec §13.6).
    Graph(Vec<TreeNode>),
    /// One object as labelled fields (v0.7 §7.6).
    KeyValue(Vec<(String, Cell)>),
    /// Lines that arrive one after another, each shortened to the width.
    LogStream(Vec<Cell>),
    /// A run of numbers drawn in one line.
    Sparkline {
        /// What the numbers measure.
        label: String,
        /// The numbers, oldest first.
        points: Vec<f64>,
    },
    /// One proportion of a whole.
    Gauge {
        /// What is measured.
        label: String,
        /// The proportion, from 0 to 1.
        ratio: f64,
    },
    /// Several bodies under titles, one of them shown.
    Tabs {
        /// Every title, in order.
        titles: Vec<String>,
        /// Which title is shown.
        active: usize,
        /// The body of the shown tab.
        body: Box<Node>,
    },
    /// Panes shown together; linear output draws them one after another.
    Split(Vec<Node>),
    /// Commands on offer, filtered by what was typed, one of them perhaps selected.
    CommandPalette {
        /// What was typed to filter the entries.
        query: String,
        /// The entries on offer.
        entries: Vec<String>,
        /// The selected entry.
        selected: Option<usize>,
    },
    /// Objects to pick from, one of them perhaps selected.
    ObjectPicker {
        /// The rows on offer.
        rows: Vec<String>,
        /// The selected row.
        selected: Option<usize>,
    },
    /// One compact line of status (v0.7 §7.2).
    StatusLine(Cell),
    /// Instants and what happened at each.
    Timeline(Vec<(String, String)>),
    /// Host-only: items drawn one after another, a blank line between (v0.7 §7.2).
    List(Vec<Node>),
    /// Host-only: a notice or warning with its textual severity (v0.7 §7.8; ADR-1135).
    Notice {
        /// Notice or warning.
        severity: Severity,
        /// What the reader is told.
        text: String,
    },
    /// Host-only: the progress an operation already exposes (v0.7 §7.9, §18.3), drawn as
    /// §38.7 spells it — `Preparing protection  2/3  00:01.8` — and never as a percentage
    /// (ADR-1186).
    Progress {
        /// What is progressing.
        label: String,
        /// How much is done.
        done: u64,
        /// How much there is, where it is known.
        total: Option<u64>,
        /// How long the operation has run, where it is shown.
        elapsed: Option<std::time::Duration>,
    },
}

/// The component names of the KUANG/11 view contract, as it spells them.
pub const CONTRACT_COMPONENTS: [&str; 14] = [
    "Text",
    "Table",
    "Tree",
    "Graph",
    "KeyValue",
    "LogStream",
    "Sparkline",
    "Gauge",
    "Tabs",
    "Split",
    "CommandPalette",
    "ObjectPicker",
    "StatusLine",
    "Timeline",
];

/// The forms only the host may build.
pub const HOST_ONLY_FORMS: [&str; 3] = ["List", "Notice", "Progress"];

impl Node {
    /// The component name this node is, as the contract or ADR-1130 spells it.
    #[must_use]
    pub const fn component(&self) -> &'static str {
        match self {
            Node::Text(_) => "Text",
            Node::Table(_) => "Table",
            Node::Tree(_) => "Tree",
            Node::Graph(_) => "Graph",
            Node::KeyValue(_) => "KeyValue",
            Node::LogStream(_) => "LogStream",
            Node::Sparkline { .. } => "Sparkline",
            Node::Gauge { .. } => "Gauge",
            Node::Tabs { .. } => "Tabs",
            Node::Split(_) => "Split",
            Node::CommandPalette { .. } => "CommandPalette",
            Node::ObjectPicker { .. } => "ObjectPicker",
            Node::StatusLine(_) => "StatusLine",
            Node::Timeline(_) => "Timeline",
            Node::List(_) => "List",
            Node::Notice { .. } => "Notice",
            Node::Progress { .. } => "Progress",
        }
    }

    /// Whether only the host may build this node — a package never submits one (ADR-1130).
    #[must_use]
    pub const fn is_host_only(&self) -> bool {
        matches!(
            self,
            Node::List(_) | Node::Notice { .. } | Node::Progress { .. }
        )
    }

    /// Lines of plain text, painted as ordinary values.
    #[must_use]
    pub fn text<I, S>(lines: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Node::Text(lines.into_iter().map(|line| Cell::new(line)).collect())
    }

    /// One status line in a token.
    #[must_use]
    pub fn status(text: impl Into<String>, token: Token) -> Self {
        Node::StatusLine(Cell::new(text).with_token(token))
    }
}

/// The ASCII levels a sparkline is drawn with, lowest first: plain output promises no glyph a
/// terminal might not have.
const SPARK_LEVELS: &[u8] = b"_.-=+*#";

/// The block levels a sparkline is drawn with where glyphs beyond ASCII may be drawn.
const SPARK_BLOCKS: [char; 8] = [
    '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}',
];

/// A run of numbers as one line of [`SPARK_LEVELS`], or of block glyphs where `unicode` allows.
pub(crate) fn sparkline(points: &[f64], unicode: bool) -> String {
    let finite: Vec<f64> = points
        .iter()
        .copied()
        .filter(|point| point.is_finite())
        .collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let top = if unicode {
        SPARK_BLOCKS.len() - 1
    } else {
        SPARK_LEVELS.len() - 1
    };
    points
        .iter()
        .map(|point| {
            if !point.is_finite() {
                return '?';
            }
            let level = if high > low {
                ((point - low) / (high - low) * top as f64).round()
            } else {
                0.0
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the level is rounded and clamped to the table's indices"
            )]
            let index = (level.max(0.0) as usize).min(top);
            if unicode {
                SPARK_BLOCKS[index]
            } else {
                char::from(SPARK_LEVELS[index])
            }
        })
        .collect()
}

/// A proportion as a bar of twenty cells and a percentage; block glyphs where `unicode` allows.
pub(crate) fn gauge(ratio: f64, unicode: bool) -> String {
    gauge_of(ratio, unicode, 20)
}

/// A proportion as a bar of `cells` cells and a percentage.
pub(crate) fn gauge_of(ratio: f64, unicode: bool, cells: usize) -> String {
    let cells = cells.max(1);
    let (full, empty) = if unicode {
        ("\u{2588}", "\u{2591}")
    } else {
        ("#", "-")
    };
    if !ratio.is_finite() {
        return format!("[{}] ?", empty.repeat(cells));
    }
    let clamped = ratio.clamp(0.0, 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the product is clamped to 0..=cells before the cast"
    )]
    let filled = ((clamped * cells as f64).round() as usize).min(cells);
    format!(
        "[{}{}] {:.0}%",
        full.repeat(filled),
        empty.repeat(cells - filled),
        clamped * 100.0
    )
}

/// A progress count as text: `3/10` where the total is known, `3 done` where it is not, then the
/// time the operation has run as `mm:ss.t` where it is shown. Never a percentage: §18.3 forbids
/// one without a total, and §38.7's line shows the count, which is the fact (ADR-1186).
pub(crate) fn progress(
    done: u64,
    total: Option<u64>,
    elapsed: Option<std::time::Duration>,
) -> String {
    let count = match total {
        Some(total) => format!("{done}/{total}"),
        None => format!("{done} done"),
    };
    match elapsed {
        Some(elapsed) => {
            let tenths = elapsed.as_millis() / 100;
            format!(
                "{count}  {:02}:{:02}.{}",
                tenths / 600,
                tenths / 10 % 60,
                tenths % 10
            )
        }
        None => count,
    }
}
