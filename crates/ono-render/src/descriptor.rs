//! The `PresentationDescriptor` of v0.7 §3.2 and §6, compiled at render time (ADR-1131, ADR-1156).
//!
//! It is not a new source of metadata. Everything it says was already said by someone with the
//! authority to say it — the user's projection, a command's hint, the schema contract's
//! `default_view`, `identity`, field `unit`, `roles` and `annotation` keys (ADR-1157), the shape of
//! the values — and the compiler only decides, deterministically, whose word wins (§5.5):
//!
//! ```text
//! explicit user request > command/result hint > schema metadata > the values' shape
//! ```
//!
//! It answers presentation questions and nothing else (§6.1): which fields identify a row, which
//! are shown, in which order, how important each is, how it is aligned and shortened, which unit
//! it reads in and which theme token its values and annotations play. It never changes a value and
//! never replaces an object's identity (§6.4), and it is never serialised, so it has no format to
//! version (§6.7).

use crate::Density;
use std::sync::Arc;

use ono_value::{Annotation, FieldType, Schema, SchemaId, Unit, Value};

use crate::family::ViewFamily;
use crate::table::Align;
use crate::theme::Token;

/// The schema `select` projects into (`ono-pipeline`): a value of it *is* a user projection.
const SELECTION: &str = "ono.selection";

/// Whose word decided a presentation question (v0.7 §5.5, §5.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tier {
    /// The user asked: `select`, `format <view> --columns`, `view <family>`.
    UserProjection,
    /// The command that produced the values said how they are drawn.
    CommandHint,
    /// The schema contract's presentation keys.
    Schema,
    /// Nothing above said anything; the shape of the values decided.
    Shape,
}

/// What the values have in common — the question a table's columns answer first (v0.7 §5.5's
/// shape tier). The descriptor decides it once; every renderer reads it here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Shape {
    /// No values.
    Empty,
    /// Records of one schema.
    Records,
    /// Maps that all share one key list.
    Maps,
    /// Values that are neither records nor maps.
    Scalars,
    /// Anything else: shown as a type and a value, never as the union of the shapes.
    Mixed,
}

/// How much a field matters when space is short (v0.7 §6.2, §15.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Importance {
    /// Identifies the object; the last thing a narrow layout gives up (§2 invariant 13).
    Primary,
    /// Shown by default.
    Secondary,
    /// Available, but not shown unless asked for.
    Detail,
}

/// How wide a field may grow (v0.7 §6.2 `WidthPolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidthPolicy {
    /// As wide as its widest value, until the layout has to take cells back (ADR-0073).
    Natural,
}

/// What a field does when it does not fit (v0.7 §6.2 `TruncationPolicy`, §15.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Truncation {
    /// Shortened with the visible marker; never silently.
    Marked,
}

/// What a renderer needs to know about one field (v0.7 §6.2 `FieldPresentation`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldPresentation {
    name: String,
    header: String,
    importance: Importance,
    align: Align,
    width: WidthPolicy,
    truncation: Truncation,
    unit: Option<Unit>,
    roles: Vec<(String, Token)>,
    annotation: Option<Annotation>,
    rank: usize,
    labelled: bool,
}

impl FieldPresentation {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            header: name.to_uppercase(),
            importance: Importance::Detail,
            rank: usize::MAX,
            labelled: false,
            align: Align::Left,
            width: WidthPolicy::Natural,
            truncation: Truncation::Marked,
            unit: None,
            roles: Vec::new(),
            annotation: None,
        }
    }

    /// The field's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The column header a table shows for it.
    #[must_use]
    pub fn header(&self) -> &str {
        &self.header
    }

    /// How much it matters when space is short.
    #[must_use]
    pub fn importance(&self) -> Importance {
        self.importance
    }

    /// Where it stands when a narrow layout chooses which shown fields to keep: `0` is kept
    /// longest (v0.7 §15.2, ADR-1171). Identity first, then safety and uncertainty state, then the
    /// user's focus, then what the schema's labels name, then the rest in their shown order; a
    /// field that is not shown ranks after every shown one.
    #[must_use]
    pub fn rank(&self) -> usize {
        self.rank
    }

    /// Whether the schema's labels name it (`default_view.label`): it is how a person recognises
    /// the object, so a layout cuts it for width rather than dropping it (ADR-1171).
    #[must_use]
    pub fn is_labelled(&self) -> bool {
        self.labelled
    }

    /// Whether a narrow layout may never drop it: it identifies the object, carries safety or
    /// uncertainty state (v0.7 §2 invariant 13, ADR-1171), or is an outcome — a field the contract
    /// lets report a failure, a degraded state, a risk or an unknown, whatever this value says
    /// (ADR-1291).
    #[must_use]
    pub fn is_protected(&self) -> bool {
        self.importance == Importance::Primary || self.annotation.is_some() || self.is_outcome()
    }

    /// Whether a value of it can play an alarm role: `status: failed` as `ui.danger`. Whether an
    /// action succeeded is the safety state of its result even when every action did (ADR-1291).
    fn is_outcome(&self) -> bool {
        self.roles.iter().any(|(_, token)| {
            matches!(
                token,
                Token::Danger | Token::Warning | Token::Risk | Token::Unknown
            )
        })
    }

    /// How its values sit in a column: magnitudes end at the same column.
    #[must_use]
    pub fn align(&self) -> Align {
        self.align
    }

    /// How wide it may grow.
    #[must_use]
    pub fn width(&self) -> WidthPolicy {
        self.width
    }

    /// What it does when it does not fit.
    #[must_use]
    pub fn truncation(&self) -> Truncation {
        self.truncation
    }

    /// The unit its numbers read in, where its declaration carries one.
    #[must_use]
    pub fn unit(&self) -> Option<Unit> {
        self.unit
    }

    /// The token a value spelled `value` plays, where the contract gives it a role (ADR-1133).
    #[must_use]
    pub fn token_of(&self, value: &str) -> Option<Token> {
        self.roles
            .iter()
            .find(|(declared, _)| declared == value)
            .map(|(_, token)| *token)
    }

    /// The safety or uncertainty state the field carries, where it carries one.
    #[must_use]
    pub fn annotation(&self) -> Option<Annotation> {
        self.annotation
    }
}

/// What the caller knows beyond the values: the user's explicit request and the command's hint.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    view: Option<ViewFamily>,
    columns: Option<Vec<String>>,
    hint: Option<ViewFamily>,
    hint_columns: Option<Vec<String>>,
    density: Density,
    focus: Vec<String>,
}

impl Request {
    /// Nothing asked, nothing hinted.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The user asked for this view family (`format list`, `view tree`).
    #[must_use]
    pub fn view(mut self, family: ViewFamily) -> Self {
        self.view = Some(family);
        self
    }

    /// The user asked for exactly these fields (`format table --columns`).
    #[must_use]
    pub fn columns<'a>(mut self, columns: impl IntoIterator<Item = &'a str>) -> Self {
        self.columns = Some(columns.into_iter().map(str::to_owned).collect());
        self
    }

    /// The command that produced the values says they are drawn as this family.
    #[must_use]
    pub fn hint(mut self, family: ViewFamily) -> Self {
        self.hint = Some(family);
        self
    }

    /// The command that produced the values says these of their fields are the answer: what it
    /// left null because it was not asked is not drawn (the command-hint tier of §5.5 for the
    /// fields; ADR-1156). The user's own columns still win.
    #[must_use]
    pub fn hint_columns<'a>(mut self, columns: impl IntoIterator<Item = &'a str>) -> Self {
        self.hint_columns = Some(columns.into_iter().map(str::to_owned).collect());
        self
    }

    /// The fields the user's own pipeline put in focus — the keys the values were last sorted
    /// by (v0.7 §44.2 "user-requested focus", §38.2; ADR-1171). A narrow layout keeps them
    /// after identity and safety state.
    #[must_use]
    pub fn focus<'a>(mut self, fields: impl IntoIterator<Item = &'a str>) -> Self {
        self.focus = fields.into_iter().map(str::to_owned).collect();
        self
    }

    /// How dense the presentation is to be (`render.density`, v0.7 §6.2 `density_hint`).
    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The view family the user asked for, if any.
    #[must_use]
    pub fn requested_view(&self) -> Option<ViewFamily> {
        self.view
    }

    /// The view family the producing command hinted, if any (v0.7 §5.5's second tier).
    #[must_use]
    pub fn hinted_view(&self) -> Option<ViewFamily> {
        self.hint
    }
}

/// The compiled answer to every presentation question about a run of values (v0.7 §6.2).
#[derive(Debug, Clone, PartialEq)]
pub struct PresentationDescriptor {
    source: Option<SchemaId>,
    shape: Shape,
    view: ViewFamily,
    view_tier: Tier,
    identity_fields: Vec<String>,
    summary_fields: Vec<String>,
    columns_tier: Tier,
    field_order: Vec<String>,
    fields: Vec<FieldPresentation>,
    annotations: Vec<(String, Annotation, Token)>,
    density: Density,
}

impl PresentationDescriptor {
    /// Compiles the descriptor for `values` as `request` asks.
    ///
    /// The same values and request always compile the same descriptor (§5.7): nothing here reads
    /// a clock, an environment or a terminal.
    #[must_use]
    pub fn compile(values: &[Value], request: &Request) -> Self {
        let schema = common_schema(values);
        let mut descriptor = match &schema {
            Some(schema) => Self::of_schema(schema, request),
            None => Self::of_shape(values),
        };
        descriptor.density = request.density;

        // The view family: the user's request, the command's hint, the contract's choice, the
        // table every shape can be drawn as.
        let (view, view_tier) = if let Some(family) = request.view {
            (family, Tier::UserProjection)
        } else if let Some(family) = request.hint {
            (family, Tier::CommandHint)
        } else if let Some(family) = schema
            .as_ref()
            .map(ono_value::presentation_of)
            .and_then(|contract| contract.preferred_view().and_then(ViewFamily::from_name))
        {
            (family, Tier::Schema)
        } else {
            (ViewFamily::Table, Tier::Shape)
        };
        descriptor.view = view;
        descriptor.view_tier = view_tier;

        // Explicit columns win over everything the values or the contract say (§6.6).
        if let Some(columns) = &request.columns {
            descriptor.summary_fields.clone_from(columns);
            descriptor.columns_tier = Tier::UserProjection;
            for column in columns {
                if descriptor.field(column).is_none() {
                    descriptor.fields.push(FieldPresentation::new(column));
                    descriptor.field_order.push(column.clone());
                }
            }
        } else if let Some(columns) = &request.hint_columns {
            // The command's hint names fields of its own schema; one it does not have is not
            // invented (§5.5).
            let hinted: Vec<String> = columns
                .iter()
                .filter(|column| descriptor.field(column).is_some())
                .cloned()
                .collect();
            if !hinted.is_empty() {
                descriptor.summary_fields = hinted;
                descriptor.columns_tier = Tier::CommandHint;
            }
        }
        descriptor.rank(&request.focus, schema.as_ref());
        descriptor
    }

    fn of_schema(schema: &Arc<Schema>, request: &Request) -> Self {
        // The presentation keys are the contract's, even for a schema a provider transcribed in
        // code (ADR-1157).
        let contract = ono_value::presentation_of(schema);
        let identity: Vec<String> = schema
            .identity()
            .iter()
            .map(|name| name.to_string())
            .collect();
        let fields: Vec<FieldPresentation> = schema
            .fields()
            .iter()
            .map(|field| {
                let mut presented = FieldPresentation::new(field.name());
                if numeric(field.ty()) {
                    presented.align = Align::Right;
                }
                presented.unit = field.unit();
                let declared = contract.field(field.name()).unwrap_or(field);
                presented.annotation = declared.annotation();
                presented.roles = declared
                    .roles()
                    .iter()
                    .filter_map(|(value, token)| {
                        Token::from_name(token).map(|token| (value.to_string(), token))
                    })
                    .collect();
                presented
            })
            .collect();
        let field_order: Vec<String> = fields.iter().map(|field| field.name.clone()).collect();
        let annotations: Vec<(String, Annotation, Token)> = fields
            .iter()
            .filter_map(|field| {
                field
                    .annotation
                    .map(|kind| (field.name.clone(), kind, annotation_token(kind)))
            })
            .collect();

        let projected = schema.id().name() == SELECTION;
        let (mut summary_fields, columns_tier) = if projected {
            (strings(schema.default_view()), Tier::UserProjection)
        } else if schema.default_view().is_empty() {
            (default_fields(schema), Tier::Shape)
        } else {
            (default_fields(schema), Tier::Schema)
        };
        // v0.4–v0.6 safety and uncertainty state survives every family (§5.5) — unless the user
        // projected it away, which is theirs to do (§6.6; §6.5 makes presentation no safety
        // boundary).
        if !projected && request.columns.is_none() {
            for (name, _, _) in &annotations {
                if !summary_fields.contains(name) {
                    summary_fields.push(name.clone());
                }
            }
        }
        Self {
            source: Some(schema.id().clone()),
            shape: Shape::Records,
            view: ViewFamily::Table,
            view_tier: Tier::Shape,
            identity_fields: identity,
            summary_fields,
            columns_tier,
            field_order,
            fields,
            annotations,
            density: Density::Normal,
        }
    }

    fn of_shape(values: &[Value]) -> Self {
        let (shape, names): (Shape, Vec<String>) = match shape_keys(values) {
            Some(keys) => (Shape::Maps, keys),
            None if values.is_empty() => (Shape::Empty, Vec::new()),
            None if values
                .iter()
                .all(|value| !matches!(value, Value::Record(_) | Value::Map(_))) =>
            {
                (Shape::Scalars, vec!["value".to_owned()])
            }
            None => (Shape::Mixed, vec!["type".to_owned(), "value".to_owned()]),
        };
        Self {
            source: None,
            shape,
            view: ViewFamily::Table,
            view_tier: Tier::Shape,
            identity_fields: Vec::new(),
            summary_fields: names.clone(),
            columns_tier: Tier::Shape,
            fields: names
                .iter()
                .map(|name| FieldPresentation::new(name))
                .collect(),
            field_order: names,
            annotations: Vec::new(),
            density: Density::Normal,
        }
    }

    /// Identity first, then what is shown, then the rest (§6.2 importance); and within the shown
    /// fields the order a narrow layout keeps them in (§15.2, ADR-1171).
    fn rank(&mut self, focus: &[String], schema: Option<&Arc<Schema>>) {
        for field in &mut self.fields {
            field.importance = if self.identity_fields.contains(&field.name) {
                Importance::Primary
            } else if self.summary_fields.contains(&field.name) || field.annotation.is_some() {
                Importance::Secondary
            } else {
                Importance::Detail
            };
        }
        // What the schema's own labels name is what a person recognises the object by
        // (`default_view.label`, ADR-1157): `process/{pid} {name}` puts `name` beside the pid.
        let labelled: Vec<String> = schema
            .map(ono_value::presentation_of)
            .map(|contract| {
                contract
                    .labels()
                    .iter()
                    .flat_map(|template| {
                        ono_value::label_fields(template)
                            .into_iter()
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let shown = &self.summary_fields;
        let mut order: Vec<String> = Vec::new();
        let candidates = shown
            .iter()
            .filter(|name| self.identity_fields.contains(name))
            .chain(shown.iter().filter(|name| {
                self.field(name)
                    .is_some_and(FieldPresentation::is_protected)
            }))
            .chain(
                focus
                    .iter()
                    .chain(labelled.iter())
                    .filter(|name| shown.contains(name)),
            )
            .chain(shown.iter());
        for name in candidates {
            if !order.contains(name) {
                order.push(name.clone());
            }
        }
        for field in &mut self.fields {
            field.labelled = labelled.contains(&field.name);
            field.rank = order
                .iter()
                .position(|name| *name == field.name)
                .unwrap_or(usize::MAX);
        }
    }

    /// The schema the values share, where they share one.
    #[must_use]
    pub fn source(&self) -> Option<&SchemaId> {
        self.source.as_ref()
    }

    /// What the values have in common.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// The view family that draws the values.
    #[must_use]
    pub fn view(&self) -> ViewFamily {
        self.view
    }

    /// Whose word chose the view family.
    #[must_use]
    pub fn view_tier(&self) -> Tier {
        self.view_tier
    }

    /// The fields that make a compact row recognisable — the schema's identity, never a
    /// replacement for an `ObjectRef` or `ValueRef` (§6.4).
    #[must_use]
    pub fn identity_fields(&self) -> &[String] {
        &self.identity_fields
    }

    /// The fields shown by default, in order: a table's columns, a record's lines.
    #[must_use]
    pub fn summary_fields(&self) -> &[String] {
        &self.summary_fields
    }

    /// Whose word chose the shown fields.
    #[must_use]
    pub fn columns_tier(&self) -> Tier {
        self.columns_tier
    }

    /// Every field, in declaration order.
    #[must_use]
    pub fn field_order(&self) -> &[String] {
        &self.field_order
    }

    /// What a renderer needs to know about `name`.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FieldPresentation> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Every annotated field, with its kind and the token that kind plays (ADR-1133).
    #[must_use]
    pub fn annotations(&self) -> &[(String, Annotation, Token)] {
        &self.annotations
    }

    /// How dense the presentation is.
    #[must_use]
    pub fn density(&self) -> Density {
        self.density
    }
}

/// The token each annotation kind plays (ADR-1133's role table).
#[must_use]
pub fn annotation_token(kind: Annotation) -> Token {
    match kind {
        Annotation::Risk => Token::Risk,
        Annotation::Protection => Token::Warning,
        Annotation::Proposed => Token::Accent,
        Annotation::Historical => Token::Dim,
        Annotation::Uncertain => Token::Unknown,
    }
}

/// The schema every value is a record of, where there is one.
fn common_schema(values: &[Value]) -> Option<Arc<Schema>> {
    let first = values.first()?.as_record().ok()?;
    values
        .iter()
        .all(|value| {
            value
                .as_record()
                .is_ok_and(|other| other.schema_id() == first.schema_id())
        })
        .then(|| Arc::clone(first.schema()))
}

/// The keys every map shares, in order, where every value is a map with the same keys.
fn shape_keys(values: &[Value]) -> Option<Vec<String>> {
    let first = values.first()?.as_map().ok()?;
    let keys: Vec<String> = first.keys().map(str::to_owned).collect();
    values
        .iter()
        .all(|value| {
            value.as_map().is_ok_and(|other| {
                other.len() == keys.len() && other.keys().zip(keys.iter()).all(|(a, b)| a == b)
            })
        })
        .then_some(keys)
}

/// The fields a schema puts on show: its default view, or every field when it declares none.
///
/// A table's columns and a nested record's inline fields are the same question asked twice, so
/// they get the same answer from here.
pub(crate) fn default_fields(schema: &Schema) -> Vec<String> {
    if schema.default_view().is_empty() {
        schema
            .fields()
            .iter()
            .map(|field| field.name().to_owned())
            .collect()
    } else {
        strings(schema.default_view())
    }
}

fn strings(names: &[Arc<str>]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Whether a field's values should end at the same column, so magnitudes compare by eye.
pub(crate) fn numeric(ty: &FieldType) -> bool {
    matches!(
        ty,
        FieldType::Int
            | FieldType::Float
            | FieldType::Decimal
            | FieldType::ByteSize
            | FieldType::Duration
            | FieldType::Percent
            | FieldType::Port
    )
}
