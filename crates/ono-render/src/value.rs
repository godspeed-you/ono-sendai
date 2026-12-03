//! The bridge from a value to the text a terminal shows (spec §13.1, §13.4).
//!
//! Spec §5 splits the work in two and this module is the seam: a provider produces values and
//! never formats them, the renderer decides what they look like, and turning a value into text
//! never changes the value. Everything here is therefore a read: a [`Renderer`] borrows a
//! [`Value`] and returns new presentation objects beside it.
//!
//! Two text forms exist on purpose. The *human* form of spec §13.4 lives here — `1.20 GiB`,
//! `4d 03h`, a timestamp in the reader's own day. The *canonical* form lives in `ono-value` as
//! [`ono_value::canonical_text`] and is what [`View::Raw`] and every serializer use, because
//! spec §33.5 wants canonical values unless a human rendering was explicitly asked for.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use ono_value::{FieldDef, FieldType, RecordValue, Unit, Value, canonical_text};

use crate::descriptor::{PresentationDescriptor, Request, Shape, Tier};
use crate::sanitise;
use crate::table::{Cell, Column, Table};
use crate::theme::Token;
use crate::tree::TreeNode;
use crate::view_tree::{Node, TableNode};

/// How many levels of a hierarchy draw their own guide. A row deeper than this is drawn under
/// the guides of this level with `... ` marking the levels left out (review R13, ADR-0948).
const HIERARCHY_DRAWN_DEPTH: usize = 32;

/// A built-in view of spec §13.6.
///
/// `json` and `yaml` are absent because they are serializations rather than layouts: they belong
/// to `to json` and `to yaml` in `ono-value`, and duplicating them here would give the shell two
/// JSON encoders that could drift. `graph` is absent because spec §13.6 requires it never to
/// "fabricate relationships from visual grouping", which needs the relationship providers of
/// phase G rather than a layout decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum View {
    /// A column per field, a row per value (spec §13.2).
    Table,
    /// A stacked block per value, one field per line.
    List,
    /// The ASCII tree of spec §22.4, for values with a shape.
    Tree,
    /// One canonical value per line, never shortened.
    Raw,
    /// A hexadecimal dump of the value's raw bytes.
    Hex,
}

/// What a value needs in order to become text: the reader's time zone, and optionally the
/// instant the reader calls "now".
///
/// Spec §13.4 asks a timestamp to render as "context-sensitive local time". The context is the
/// reader's clock, and it is passed in rather than read from the environment so that the same
/// values always produce the same output for the same context — which is what
/// `docs/ACCEPTANCE.md` §4.2 means by a deterministic rendering, and what makes these renderings
/// testable at all.
///
/// ```
/// use ono_render::Renderer;
/// use ono_value::{ByteSize, Value};
/// let renderer = Renderer::new();
/// assert_eq!(
///     renderer.cell(&Value::ByteSize(ByteSize::from_bytes(1_288_490_188))).text(),
///     "1.20 GiB"
/// );
/// ```
#[derive(Debug, Clone)]
pub struct Renderer {
    zone: TimeZone,
    now: Option<Timestamp>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// A renderer for the system's time zone, showing every timestamp in full.
    #[must_use]
    pub fn new() -> Self {
        Self {
            zone: TimeZone::system(),
            now: None,
        }
    }

    /// A renderer for a chosen time zone.
    #[must_use]
    pub fn in_zone(zone: TimeZone) -> Self {
        Self { zone, now: None }
    }

    /// Tells the renderer which instant is "now", enabling the shortened timestamps of §13.4.
    #[must_use]
    pub fn at(mut self, now: Timestamp) -> Self {
        self.now = Some(now);
        self
    }

    /// The cell one value occupies: its human text and the token that paints it.
    ///
    /// Control characters are neutralised here, once, for every path that leads to a terminal
    /// (spec §49, ADR-0015 T1). The value itself keeps them.
    ///
    /// ```
    /// use ono_render::{Renderer, Token};
    /// use ono_value::Value;
    /// let cell = Renderer::new().cell(&Value::Null);
    /// assert_eq!(cell.text(), "null");
    /// assert_eq!(cell.token(), Token::ValueNull);
    /// ```
    #[must_use]
    pub fn cell(&self, value: &Value) -> Cell {
        let cell = Cell::new(sanitise(&self.text(value))).with_token(token_of(value));
        // A list of records or maps, and a map, read one item a line where a record view has the
        // room below the label (v0.7 §14.2; ADR-1299). The cell's text is unchanged.
        match value {
            Value::List(items)
                if !items.is_empty()
                    && items
                        .iter()
                        .all(|item| matches!(item, Value::Map(_) | Value::Record(_))) =>
            {
                cell.with_items(self.item_texts(value))
            }
            Value::Map(map) if !map.is_empty() => cell.with_items(self.item_texts(value)),
            _ => cell,
        }
    }

    /// What each item of a list, or each entry of a map (`key: value`), reads as; nothing for
    /// any other value.
    fn item_texts(&self, value: &Value) -> Vec<String> {
        match value {
            Value::List(items) => items.iter().map(|item| self.text(item)).collect(),
            Value::Map(map) => map
                .iter()
                .map(|(key, value)| format!("{key}: {}", self.text(value)))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A table over `values` (spec §13.2).
    ///
    /// Records of one schema take their columns from the schema's `default_view` when it has one
    /// and from its field order otherwise (spec §27.3). Maps that all share a key list take their
    /// columns from those keys. A stream of plain values gets a single `VALUE` column.
    ///
    /// Anything else is heterogeneous, and spec §11.4 wants that to be explicit: the table
    /// becomes `TYPE` and `VALUE`. It deliberately does not union the columns of the different
    /// shapes, because a row that lacks a column would then look exactly like a row whose value
    /// is unknown — the conflation spec §10.5 exists to prevent.
    #[must_use]
    pub fn table(&self, values: &[Value]) -> Table {
        self.table_for(
            values,
            &PresentationDescriptor::compile(values, &Request::new()),
        )
    }

    /// A table over `values`, with the columns, headers, alignment and roles `descriptor`
    /// compiled for them (v0.7 §6; ADR-1156).
    #[must_use]
    pub fn table_for(&self, values: &[Value], descriptor: &PresentationDescriptor) -> Table {
        match descriptor.shape() {
            Shape::Records => self.record_table(descriptor, values),
            // Columns the user named over values that are not records: each cell is the field
            // read from the value, or the failure of reading it (spec §10.5).
            _ if descriptor.columns_tier() == Tier::UserProjection => {
                let mut table = Table::new(columns(descriptor));
                for value in values {
                    table.push_row(
                        descriptor
                            .summary_fields()
                            .iter()
                            .map(|name| self.read_cell(value, name))
                            .collect(),
                    );
                }
                table
            }
            Shape::Maps => self.map_table(descriptor, values),
            Shape::Scalars => {
                let mut table = Table::new(columns(descriptor));
                for value in values {
                    table.push_row(vec![self.cell(value)]);
                }
                table
            }
            Shape::Mixed => {
                let mut table = Table::new(columns(descriptor));
                for value in values {
                    table.push_row(vec![
                        Cell::new(sanitise(&type_label(value))).with_token(Token::Dim),
                        self.cell(value),
                    ]);
                }
                table
            }
            // `Shape::Empty`, and any shape a later version adds: nothing to lay out.
            _ => Table::new(Vec::new()),
        }
    }

    /// The host view tree `descriptor` draws `values` as (v0.7 §7, ADR-1130, ADR-1158): a table
    /// whose rows keep the values they were drawn from, a record per value, a tree per value.
    ///
    /// A domain family is drawn by the renderer that knows it, outside this crate; asked for one,
    /// this draws the table every value can be drawn as.
    #[must_use]
    pub fn nodes(&self, values: &[Value], descriptor: &PresentationDescriptor) -> Vec<Node> {
        self.view_nodes(values, descriptor, false, None, true)
    }

    /// The nodes `descriptor` draws `values` as, in its built-in view family (a table where the
    /// family is not a built-in one); `person` draws a hierarchy as one (ADR-0948).
    ///
    /// `preview` is the display preview the nodes are drawn under (ADR-1159): a flat table builds
    /// cells for the values it will show and counts the rest, so a huge result costs what its
    /// preview costs (v0.7 §30.4, §46.7; ADR-1241).
    pub(crate) fn view_nodes(
        &self,
        values: &[Value],
        descriptor: &PresentationDescriptor,
        person: bool,
        preview: Option<usize>,
        keep_values: bool,
    ) -> Vec<Node> {
        let view = descriptor.view().builtin().unwrap_or(View::Table);
        match view {
            View::Table => {
                let (table, rows) = person
                    .then(|| self.hierarchy_rows(values, descriptor))
                    .flatten()
                    .unwrap_or_else(|| {
                        let shown = preview.map_or(values.len(), |rows| rows.min(values.len()));
                        (
                            self.table_for(&values[..shown], descriptor)
                                .with_withheld(values.len() - shown),
                            // A caller that only draws the nodes never asks which value a row
                            // came from; a copy of every value beside a file's table is memory
                            // nobody reads (v0.7 §30.4).
                            if keep_values {
                                values[..shown].to_vec()
                            } else {
                                Vec::new()
                            },
                        )
                    });
                vec![Node::Table(TableNode::new(table, rows))]
            }
            View::List => {
                let table = self.table_for(values, descriptor);
                if table.columns().is_empty() || table.is_empty() {
                    return vec![Node::status("(no results)", Token::Dim)];
                }
                let labels: Vec<String> = table
                    .columns()
                    .iter()
                    .map(|column| column.header().to_lowercase())
                    .collect();
                vec![Node::List(
                    table
                        .rows()
                        .iter()
                        .map(|row| {
                            Node::KeyValue(
                                labels.iter().cloned().zip(row.iter().cloned()).collect(),
                            )
                        })
                        .collect(),
                )]
            }
            View::Tree => {
                let mut nodes = Vec::new();
                for value in values {
                    if !nodes.is_empty() {
                        nodes.push(Node::text([""]));
                    }
                    nodes.push(Node::Tree(self.tree(value)));
                }
                nodes
            }
            // Raw is the escape hatch from a shortened view, so it is text, never shortened.
            View::Raw => vec![Node::Text(
                values
                    .iter()
                    .map(|value| {
                        let text = canonical_text(value).unwrap_or_else(|_| value.to_string());
                        Cell::new(sanitise(&text))
                    })
                    .collect(),
            )],
            View::Hex => {
                let mut lines = Vec::new();
                for value in values {
                    match ono_value::to_bytes(value) {
                        Ok(bytes) => {
                            lines.extend(crate::table::hex_dump(&bytes).into_iter().map(Cell::new));
                        }
                        Err(error) => lines.push(
                            Cell::new(format!("{}: {}", error.code().name(), error.message()))
                                .with_token(Token::ErrorCode),
                        ),
                    }
                }
                vec![Node::LogStream(lines)]
            }
        }
    }

    /// The tree one value draws (spec §22.4).
    ///
    /// A record becomes its schema id with a child per field, a map becomes `map` with a child
    /// per key, and a list becomes `list (n)` with a child per element. A scalar is a leaf, so a
    /// tree of a scalar is one line.
    #[must_use]
    pub fn tree(&self, value: &Value) -> TreeNode {
        self.node(None, value)
    }

    fn node(&self, key: Option<&str>, value: &Value) -> TreeNode {
        let mut node = match value {
            Value::Record(record) => {
                let mut node = TreeNode::new(sanitise(&record.schema_id().to_string()))
                    .with_token(Token::Accent);
                for field in record.schema().fields() {
                    let child = record.get(field.name()).cloned().unwrap_or(Value::Null);
                    node.push_child(self.node(Some(field.name()), &child));
                }
                for (name, child) in record.extra() {
                    node.push_child(self.node(Some(name), child));
                }
                node
            }
            Value::Map(map) => {
                let mut node = TreeNode::new("map").with_token(Token::Dim);
                for (name, child) in map.iter() {
                    node.push_child(self.node(Some(name), child));
                }
                node
            }
            Value::List(items) => {
                let mut node =
                    TreeNode::new(format!("list ({})", items.len())).with_token(Token::Dim);
                for item in items.iter() {
                    node.push_child(self.node(None, item));
                }
                node
            }
            scalar => TreeNode::new(sanitise(&self.text(scalar))).with_token(token_of(scalar)),
        };
        if let Some(key) = key {
            node = node.with_key(sanitise(key));
        }
        node
    }

    /// The rows of a hierarchy, where `values` are records that nest records of their own schema
    /// under the extension `children` — `get process --tree` (spec §10.4, ADR-0091 §3).
    ///
    /// Each descendant is a row under its parent, depth first, its first non-numeric column
    /// indented with the guides of spec §22.4's tree (`+-- `, `|   `). The columns are the
    /// table's: the schema's default view. `None` when no record nests anything, which is
    /// every stream but a hierarchy; the caller then draws the ordinary table (ADR-0948).
    #[must_use]
    pub fn hierarchy(&self, values: &[Value]) -> Option<Table> {
        self.hierarchy_rows(
            values,
            &PresentationDescriptor::compile(values, &Request::new()),
        )
        .map(|(table, _)| table)
    }

    /// The hierarchy's table and, for each row, the value it was drawn from.
    fn hierarchy_rows(
        &self,
        values: &[Value],
        descriptor: &PresentationDescriptor,
    ) -> Option<(Table, Vec<Value>)> {
        if descriptor.shape() != Shape::Records {
            return None;
        }
        let schema = std::sync::Arc::clone(values.first()?.as_record().ok()?.schema());
        let children_of = |value: &Value| -> Vec<Value> {
            value
                .as_record()
                .ok()
                .and_then(|record| record.extra().get("children"))
                .and_then(|children| children.as_list().ok())
                .map(|children| {
                    children
                        .iter()
                        .filter(|child| {
                            child
                                .as_record()
                                .is_ok_and(|record| record.schema_id() == schema.id())
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        if values.iter().all(|value| children_of(value).is_empty()) {
            return None;
        }

        let mut table = self.record_table(descriptor, &[]);
        let columns = descriptor.summary_fields().to_vec();
        let mut drawn: Vec<Value> = Vec::new();
        let guided = columns
            .iter()
            .position(|name| {
                schema
                    .field(name)
                    .is_none_or(|field| !crate::descriptor::numeric(field.ty()))
            })
            .unwrap_or(0);
        // Depth first with a stack rather than recursion, so a parent chain as long as the
        // process table cannot overflow it — the provider builds the nesting the same way.
        let mut pending: Vec<(Value, String, String, usize)> = values
            .iter()
            .rev()
            .map(|value| (value.clone(), String::new(), String::new(), 0))
            .collect();
        while let Some((value, guide, beneath, depth)) = pending.pop() {
            let Ok(record) = value.as_record() else {
                continue;
            };
            let mut row: Vec<Cell> = columns
                .iter()
                .map(|name| self.field_cell(descriptor, record, name))
                .collect();
            if let Some(cell) = row.get_mut(guided) {
                *cell = Cell::new(format!("{guide}{}", cell.text())).with_token(cell.token());
            }
            table.push_row(row);
            let children = children_of(&value);
            drawn.push(value.clone());
            let last = children.len().saturating_sub(1);
            for (index, child) in children.into_iter().enumerate().rev() {
                // Past the drawn depth the guides stop growing: a row says levels were elided
                // instead of drawing one per ancestor, so a chain as deep as the process table
                // costs a bounded cell per row rather than a quadratic column (review R13).
                if depth >= HIERARCHY_DRAWN_DEPTH {
                    pending.push((
                        child,
                        format!("{beneath}... +-- "),
                        beneath.clone(),
                        depth + 1,
                    ));
                    continue;
                }
                let continues = if index == last { "    " } else { "|   " };
                pending.push((
                    child,
                    format!("{beneath}+-- "),
                    format!("{beneath}{continues}"),
                    depth + 1,
                ));
            }
        }
        Some((table, drawn))
    }

    fn record_table(&self, descriptor: &PresentationDescriptor, values: &[Value]) -> Table {
        let table = self.record_rows(descriptor, values, None);
        // Two different objects must never read as the same row (v0.7 §15.2, ADR-1246): where the
        // default view shows neither their identity nor anything else that differs, the field the
        // schema's label names joins the table in front — a file's path (ADR-1300). A projection
        // the user wrote is theirs and is left as it is.
        if descriptor.columns_tier() == Tier::UserProjection
            || !reads_two_objects_alike(&table, values)
        {
            return table;
        }
        let Some(label) = values
            .iter()
            .find_map(|value| value.as_record().ok())
            .and_then(|record| distinguishing_label(record.schema(), descriptor.summary_fields()))
        else {
            return table;
        };
        self.record_rows(descriptor, values, Some(&label))
    }

    /// The rows of `values` in `descriptor`'s columns, with `label` before them where given.
    fn record_rows(
        &self,
        descriptor: &PresentationDescriptor,
        values: &[Value],
        label: Option<&str>,
    ) -> Table {
        let names = descriptor.summary_fields();
        let mut columns = columns(descriptor);
        if let Some(label) = label {
            columns.insert(0, Column::new(label.to_uppercase()).named(label).labelled());
        }
        let mut table = Table::new(columns);
        for value in values {
            let Ok(record) = value.as_record() else {
                continue;
            };
            table.push_row(
                label
                    .iter()
                    .map(|label| self.cell(record.get(label).unwrap_or(&Value::Null)))
                    .chain(
                        names
                            .iter()
                            .map(|name| self.field_cell(descriptor, record, name)),
                    )
                    .collect(),
            );
        }
        table
    }

    fn field_cell(
        &self,
        descriptor: &PresentationDescriptor,
        record: &RecordValue,
        name: &str,
    ) -> Cell {
        // A column the user named that the record does not have is the failure of reading it,
        // not a blank and not a null (spec §10.5).
        if descriptor.columns_tier() == Tier::UserProjection
            && record.get(name).is_none()
            && record.schema().field(name).is_none()
        {
            return self.read_cell(&Value::Record(std::sync::Arc::new(record.clone())), name);
        }
        // A field the schema does not declare renders as unknown rather than as a blank: the
        // default view is a rendering hint and a stale one must not silently produce empty cells.
        let value = record.get(name).unwrap_or(&Value::Null);
        // The role a value plays is the contract's (ADR-1133, ADR-1157): `failed` on an
        // `ono.action-result/1` is `ui.danger` because its schema says so, never because this
        // renderer knows the schema.
        let played = value
            .as_str()
            .ok()
            .and_then(|text| descriptor.field(name)?.token_of(text));
        // A risk class and a protection level read as the plan view spells them — `HIGH`,
        // `PARTIALLY_PROTECTED` — wherever they are drawn; the value keeps the contract's
        // spelling (v0.7 §14.6; ADR-1306).
        if let Ok(text) = value.as_str()
            && descriptor.field(name).is_some_and(|field| {
                matches!(
                    field.annotation(),
                    Some(ono_value::Annotation::Risk | ono_value::Annotation::Protection)
                )
            })
        {
            let cell = Cell::new(sanitise(&text.to_uppercase().replace('-', "_")));
            return cell.with_token(played.unwrap_or_else(|| token_of(value)));
        }
        if let Some(token) = played {
            return self.cell(value).with_token(token);
        }
        match record.schema().field(name) {
            Some(field) => self.declared_cell(field, value),
            None => self.cell(value),
        }
    }

    /// The cell of field `name` read from `value`, or of the failure of reading it.
    fn read_cell(&self, value: &Value, name: &str) -> Cell {
        match value.follow(&[ono_value::FieldStep::required(name)]) {
            Ok(field) => self.cell(&field),
            Err(error) => Cell::new(error.code().name()),
        }
    }

    /// The cell of a value read through the field that declares it (spec §13.1 point 1).
    ///
    /// Two things a value cannot say about itself live on its declaration, and spec §13.2 prints
    /// both: `cpu` is a bare `float` whose *meaning* is a percentage, and `user` is a reference to
    /// an account rather than a copy of it. A field with neither renders exactly as it would
    /// anywhere else, so a cell never depends on the declaration for anything the value knows.
    fn declared_cell(&self, field: &FieldDef, value: &Value) -> Cell {
        // Only `percent`. `bytes` and `seconds` have a value type of their own — `rx_bytes` is a
        // `bytesize` and renders as `1.20 GiB` without help — and where a field carries the unit
        // over a plain integer it is because the number is the point: an MTU reads as `1500`,
        // never as `1.46 KiB`. `percent` is the one unit with no other spelling.
        if field.unit() == Some(Unit::Percent)
            && let Some(number) = percent_number(value)
        {
            return Cell::new(sanitise(&percentage(number))).with_token(Token::ValueUnit);
        }
        if matches!(field.ty(), FieldType::Ref(_))
            && let Ok(target) = value.as_record()
        {
            return Cell::new(sanitise(&reference_text(target))).with_token(Token::ValueString);
        }
        self.cell(value)
    }

    /// A record as one line: the fields of its default view, spelled the way a record literal is.
    ///
    /// A nested record is data a reader asked for. Showing its schema id instead would be the
    /// conflation spec §10.5 exists to prevent — `ono.endpoint/1 {}` and an endpoint that really
    /// is empty would read identically. Which fields is the same question the table already
    /// answers for columns, so it is the same answer: the default view, or every field when the
    /// schema declares none.
    fn record_text(&self, record: &RecordValue) -> String {
        // A record with no identity is a value made of parts — an endpoint — and reads as the
        // first of its labels every field of which is known: `127.0.0.1:631` (ADR-1305).
        if record.schema().identity().is_empty()
            && let Some(label) = self.label_text(record)
        {
            return label;
        }
        let fields = crate::descriptor::default_fields(record.schema())
            .into_iter()
            .map(|name| {
                let value = record.get(&name).unwrap_or(&Value::Null);
                format!("{name}: {}", self.text(value))
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("{{{fields}}}")
    }

    /// The first of `record`'s schema labels whose every named field is known, filled in.
    fn label_text(&self, record: &RecordValue) -> Option<String> {
        let contract = ono_value::presentation_of(record.schema());
        contract.labels().iter().find_map(|template| {
            let mut text = String::new();
            let mut rest: &str = template;
            while let Some(open) = rest.find('{') {
                let close = rest[open..].find('}')? + open;
                text.push_str(&rest[..open]);
                let value = record.get(&rest[open + 1..close])?;
                if value.is_null() {
                    return None;
                }
                text.push_str(&self.text(value));
                rest = &rest[close + 1..];
            }
            text.push_str(rest);
            Some(text)
        })
    }

    fn map_table(&self, descriptor: &PresentationDescriptor, values: &[Value]) -> Table {
        let keys = descriptor.summary_fields();
        let mut table = Table::new(columns(descriptor));
        for value in values {
            let Ok(map) = value.as_map() else {
                continue;
            };
            table.push_row(
                keys.iter()
                    .map(|key| self.cell(map.get(key).unwrap_or(&Value::Null)))
                    .collect(),
            );
        }
        table
    }

    /// The human text of spec §13.4, before sanitising.
    ///
    /// A semantic scalar renders in the unit a reader thinks in — `1.20 GiB`, `4d 03h`, `843ms`,
    /// `24.8%` — which is what `Display` on those types already means. Everything else falls back
    /// to its canonical text, because for a port or an IP address the canonical form *is* the
    /// human form and having two spellings of it would only invite them to drift.
    fn text(&self, value: &Value) -> String {
        match value {
            Value::ByteSize(size) => size.to_string(),
            Value::Duration(span) => span.to_string(),
            Value::Percent(percent) => percentage(percent.value()),
            Value::Timestamp(instant) => self.timestamp(*instant),
            Value::Error(error) => format!("{}: {}", error.code().name(), error.message()),
            Value::Path(path) => path.display().to_string(),
            Value::Record(record) => self.record_text(record),
            // A list and a map read their items as a person reads each of them, so an instant
            // inside one is the same wall clock it is everywhere else (v0.7 §14.7; ADR-1245,
            // ADR-1307).
            Value::Map(_) => format!("{{{}}}", self.item_texts(value).join(", ")),
            Value::List(_) => format!("[{}]", self.item_texts(value).join(", ")),
            Value::Null => crate::NULL_TEXT.to_owned(),
            other => canonical_text(other).unwrap_or_else(|_| other.to_string()),
        }
    }

    /// A timestamp as spec §13.4 asks for it: the closer it is, the less of it a reader needs.
    fn timestamp(&self, instant: Timestamp) -> String {
        let Some(now) = self.now else {
            return wall_clock(instant, &self.zone, Clock::Full);
        };
        let today = now.to_zoned(self.zone.clone()).date();
        let date = instant.to_zoned(self.zone.clone()).date();
        if date == today {
            wall_clock(instant, &self.zone, Clock::Second)
        } else if date.year() == today.year() {
            wall_clock(instant, &self.zone, Clock::DayMinute)
        } else {
            wall_clock(instant, &self.zone, Clock::Date)
        }
    }
}

/// How much of a wall clock a reader is shown (spec §13.4, v0.5 §25.3, v0.7 §14.7; ADR-1245).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// `12:17`.
    Minute,
    /// `12:17:51`.
    Second,
    /// `12:17:51.203`, the milliseconds cut rather than rounded.
    Milli,
    /// `Aug 31 12:17`.
    DayMinute,
    /// `2026-08-31`.
    Date,
    /// `2026-08-31 12:17:00`.
    DateSecond,
    /// `2026-08-31 12:17:00 +02:00`.
    Full,
}

/// `instant` as a wall clock in `zone` — the one formatter every rendered instant goes through
/// (ADR-1245).
///
/// The offset is the zone's at `instant`, never one computed for another moment: two instants on
/// either side of a daylight saving change read in the offsets they fall in.
///
/// ```
/// use jiff::{Timestamp, tz::TimeZone};
/// use ono_render::{Clock, wall_clock};
/// let instant: Timestamp = "2026-08-31T12:17:51.203Z".parse().expect("an instant");
/// assert_eq!(wall_clock(instant, &TimeZone::UTC, Clock::Milli), "12:17:51.203");
/// ```
#[must_use]
pub fn wall_clock(instant: Timestamp, zone: &TimeZone, clock: Clock) -> String {
    let pattern = match clock {
        Clock::Minute => "%H:%M",
        Clock::Second => "%H:%M:%S",
        Clock::Milli => "%H:%M:%S%.3f",
        Clock::DayMinute => "%b %d %H:%M",
        Clock::Date => "%Y-%m-%d",
        Clock::DateSecond => "%Y-%m-%d %H:%M:%S",
        Clock::Full => "%Y-%m-%d %H:%M:%S %:z",
    };
    instant.to_zoned(zone.clone()).strftime(pattern).to_string()
}

/// Whether two rows of `table` read alike, cell for cell, though their values are different
/// objects (ADR-1300).
fn reads_two_objects_alike(table: &Table, values: &[Value]) -> bool {
    crate::table::two_lines_alike(
        values.len().min(table.len()),
        &|index| {
            table
                .row(index)
                .iter()
                .map(|cell| cell.text().to_owned())
                .collect()
        },
        &|earlier, later| values[earlier] != values[later],
    )
}

/// The first field `schema`'s labels name that `shown` does not show: what a person tells two of
/// its objects apart by when the default view cannot (ADR-1300).
fn distinguishing_label(
    schema: &std::sync::Arc<ono_value::Schema>,
    shown: &[String],
) -> Option<String> {
    ono_value::presentation_of(schema)
        .labels()
        .iter()
        .flat_map(|template| {
            ono_value::label_fields(template)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .find(|field| !shown.contains(field) && schema.field(field).is_some())
}

/// The columns `descriptor` shows, headed and aligned as it says.
fn columns(descriptor: &PresentationDescriptor) -> Vec<Column> {
    descriptor
        .summary_fields()
        .iter()
        .map(|name| match descriptor.field(name) {
            Some(field) => {
                let mut column = Column::new(field.header())
                    .named(name.as_str())
                    .align(field.align())
                    .rank(field.rank());
                if field.importance() == crate::Importance::Primary {
                    column = column.identity();
                } else if field.is_protected() {
                    column = column.protected();
                }
                if field.is_labelled() {
                    column = column.labelled();
                }
                column
            }
            None => Column::new(name.to_uppercase()).named(name.as_str()),
        })
        .collect()
}

/// A percentage as spec §13.2 prints it: `24.8%`, one decimal.
///
/// The digits a `f64` happens to carry are an artifact of the arithmetic that produced them, and
/// printing all seventeen of them says "this is exact" about a sampled quantity that is not.
/// Spec §33.5 keeps the exact number reachable — `to json` and `inspect` are unaffected, because
/// they use the canonical form and this is the human one.
fn percentage(value: f64) -> String {
    format!("{value:.1}%")
}

/// The number in a value a field declares as a percentage, if the value is one at all.
///
/// A null, a string or an error in a percent-typed field renders as itself: spec §10.5 makes
/// unknown and failed distinct from a value, and a unit must not turn either into `0.0%`.
fn percent_number(value: &Value) -> Option<f64> {
    match value {
        Value::Float(number) => Some(*number),
        Value::Percent(percent) => Some(percent.value()),
        #[expect(
            clippy::cast_precision_loss,
            reason = "a percentage past 2^53 is a broken measurement, not a rendering problem"
        )]
        Value::Int(number) => Some(*number as f64),
        _ => None,
    }
}

/// What a reference names: the object on the other end, as a person says it.
///
/// Spec §13.2 prints `postgres` in the `USER` column of the process table — a reference stands
/// for an object the reader already knows how to name, so spelling out its whole record would
/// bury the row it sits in. Where nothing resolved, spec §23.6 keeps the numeric identity, and
/// that identity is what shows: `{uid: 0}` says which account this is, and an empty cell would
/// not.
fn reference_text(record: &RecordValue) -> String {
    if let Some(Ok(name)) = record
        .get("name")
        .filter(|value| !value.is_null())
        .map(canonical_text)
        && !name.is_empty()
    {
        return name;
    }
    // Unresolved: the identity a person can still act on, each field by its name — `uid 1001`,
    // never a record literal in a cell (ADR-1305).
    let identity = record.schema().identity();
    if !identity.is_empty() {
        let parts: Vec<String> = identity
            .iter()
            .filter_map(|field| {
                let value = record.get(field)?;
                Some(format!(
                    "{field} {}",
                    canonical_text(value).unwrap_or_else(|_| value.to_string())
                ))
            })
            .collect();
        if !parts.is_empty() {
            return parts.join(" ");
        }
    }
    record.identity().to_string()
}

/// The label the `TYPE` column of a heterogeneous table shows.
fn type_label(value: &Value) -> String {
    match value {
        Value::Record(record) => record.schema_id().to_string(),
        other => other.type_name().to_owned(),
    }
}

/// The semantic token a value is painted with (spec §44).
#[must_use]
fn token_of(value: &Value) -> Token {
    match value {
        Value::Null => Token::ValueNull,
        Value::Int(_) | Value::Float(_) | Value::Decimal(_) | Value::Port(_) => Token::ValueNumber,
        Value::ByteSize(_) | Value::Duration(_) | Value::Percent(_) => Token::ValueUnit,
        Value::Path(_) => Token::Path,
        Value::Timestamp(_) => Token::Timestamp,
        Value::Error(_) => Token::ErrorCode,
        Value::Bool(_) | Value::List(_) | Value::Map(_) | Value::Record(_) => Token::Foreground,
        _ => Token::ValueString,
    }
}
