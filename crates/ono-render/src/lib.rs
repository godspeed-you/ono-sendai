//! Presentation of Ono values.
//!
//! Spec §5 is emphatic that "the shell language MUST not depend on any specific renderer" and
//! that "providers MUST not format human tables themselves". This crate is where all terminal
//! formatting lives, and it consumes already-rendered cell text: the mapping from a value to
//! the text of a cell belongs to the value model, and the mapping from text to a laid-out
//! terminal belongs here.
//!
//! Spec §10.7 is the other half of the same rule — a table is a rendering strategy, never a
//! value. Laying a [`Table`] out never changes it, so column width, ordering and truncation
//! cannot leak into pipeline semantics.
//!
//! [`Renderer`] is the bridge from the value model to that text: it decides what a byte size,
//! a duration and a timestamp look like (spec §13.4), which columns a stream of records gets
//! (spec §27.3), and how a nested value becomes a tree (spec §22.4). [`Theme`] then decides
//! what each of those is painted with, and [`Presentation`] decides whether it is painted at
//! all.
//!
//! ```
//! use ono_render::{Cell, Column, Layout, Table};
//! let table = Table::new(vec![Column::new("NAME")]).with_row(vec![Cell::new("nginx")]);
//! let lines = Layout::new(40).render(&table);
//! assert_eq!(lines[0].trim(), "NAME");
//! assert_eq!(lines[1].trim(), "nginx");
//! ```

#![forbid(unsafe_code)]

mod descriptor;
mod family;
mod presentation;
mod provenance;
mod sanitise;
mod table;
mod terminal;
mod theme;
mod tree;
mod value;
mod view_tree;
mod width;

/// How a null value reads wherever data is drawn: never `0`, `""` or `false` (v0.7 §14.3,
/// ADR-1160).
pub const NULL_TEXT: &str = "null";

/// The one documented marker of a semantic unknown — a state a view could not establish — distinct
/// from a null value (v0.7 §14.3, ADR-1160). v0.6's classes spell the same state the same way.
pub const UNKNOWN_TEXT: &str = "unknown";

pub use descriptor::{
    FieldPresentation, Importance, PresentationDescriptor, Request, Shape, Tier, Truncation,
    WidthPolicy, annotation_token,
};
pub use family::ViewFamily;
pub use presentation::Presentation;
pub use provenance::provenance_note;
pub use sanitise::sanitise;
pub use table::{Align, Arrangement, Cell, Column, Layout, Table, WidthBudget};
pub use terminal::{
    ASSUMED_HEIGHT, ASSUMED_WIDTH, ColorDepth, ColorPreference, Density, NARROWEST_USABLE_WIDTH,
    Preferences, Progress, ProgressPreference, Styling, TerminalCapabilities, TerminalFacts,
    TerminalProfile, TtyPreference, UnicodeLevel, UnicodePreference, WidthTier,
};
pub use theme::{Color, Style, Theme, Token};
pub use tree::{Confidence, TreeNode, natural_width};
pub use value::{Clock, Renderer, View, wall_clock};
pub use view_tree::{CONTRACT_COMPONENTS, HOST_ONLY_FORMS, Node, Severity, TableNode};
pub use width::{
    TRUNCATION_MARKER, display_width, fit, grapheme_width, graphemes, pad, truncate,
    truncate_middle, truncate_start,
};
