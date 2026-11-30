//! The view families a value can be drawn in (v0.7 §6.1, §6.2 `preferred_view`; ADR-1157).
//!
//! A view family answers one presentation question — *how is this drawn?* — and nothing about
//! what the value means. The five built-in [`View`]s of spec §13.6 are families; so are the domain
//! views of the spatial, change and temporal tiers, which a schema contract names under
//! `default_view.view` and the host draws with the renderer that knows them. The vocabulary lives
//! here, once, so `spec-check` refuses a contract that names a family nothing draws.

use crate::View;

/// One way of drawing values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ViewFamily {
    /// A column per field, a row per value (spec §13.2).
    Table,
    /// A labelled record per value, one field per line (v0.7 §8.4's record-per-item form).
    List,
    /// One value as a labelled record (v0.7 §7.6, §14.2).
    Record,
    /// The tree of spec §22.4.
    Tree,
    /// One canonical value per line.
    Raw,
    /// A hexadecimal dump.
    Hex,
    /// The PIPELINE layout of an `ono.execution-plan/1` (spec §42.1).
    ExecutionPlan,
    /// The trees an `ono.graph/1` holds (spec §13.6).
    Graph,
    /// A place view (v0.4 §6.1, §23.1).
    Place,
    /// A textual spatial map (v0.4 §23.2).
    Map,
    /// A v0.6 change plan (v0.6 §20.2).
    ChangePlan,
    /// A v0.6 recovery plan.
    RecoveryPlan,
    /// A v0.6 impact graph.
    Impact,
    /// One v0.6 recovery asset, or the inventory of several (v0.6 §37.5).
    RecoveryAsset,
    /// A v0.5 comparison of changes (v0.5 §13.3).
    Changes,
    /// A v0.5 timeline (v0.5 §11.4).
    Timeline,
    /// A v0.5 causal explanation.
    CausalExplanation,
    /// The v0.5 recorder's status.
    RecorderStatus,
    /// The v0.5 temporal HUD.
    TemporalHud,
    /// A v0.5 coverage gap.
    Gap,
}

impl ViewFamily {
    /// Every family, in the order this list declares them.
    pub const ALL: &'static [ViewFamily] = &[
        ViewFamily::Table,
        ViewFamily::List,
        ViewFamily::Record,
        ViewFamily::Tree,
        ViewFamily::Raw,
        ViewFamily::Hex,
        ViewFamily::ExecutionPlan,
        ViewFamily::Graph,
        ViewFamily::Place,
        ViewFamily::Map,
        ViewFamily::ChangePlan,
        ViewFamily::RecoveryPlan,
        ViewFamily::Impact,
        ViewFamily::RecoveryAsset,
        ViewFamily::Changes,
        ViewFamily::Timeline,
        ViewFamily::CausalExplanation,
        ViewFamily::RecorderStatus,
        ViewFamily::TemporalHud,
        ViewFamily::Gap,
    ];

    /// The family's name, as a schema contract's `default_view.view` spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            ViewFamily::Table => "table",
            ViewFamily::List => "list",
            ViewFamily::Record => "record",
            ViewFamily::Tree => "tree",
            ViewFamily::Raw => "raw",
            ViewFamily::Hex => "hex",
            ViewFamily::ExecutionPlan => "execution-plan",
            ViewFamily::Graph => "graph",
            ViewFamily::Place => "place",
            ViewFamily::Map => "map",
            ViewFamily::ChangePlan => "change-plan",
            ViewFamily::RecoveryPlan => "recovery-plan",
            ViewFamily::Impact => "impact",
            ViewFamily::RecoveryAsset => "recovery-asset",
            ViewFamily::Changes => "changes",
            ViewFamily::Timeline => "timeline",
            ViewFamily::CausalExplanation => "causal-explanation",
            ViewFamily::RecorderStatus => "recorder-status",
            ViewFamily::TemporalHud => "temporal-hud",
            ViewFamily::Gap => "gap",
        }
    }

    /// The family a contract names, or `None` for a name nothing draws.
    ///
    /// ```
    /// use ono_render::ViewFamily;
    /// assert_eq!(ViewFamily::from_name("change-plan"), Some(ViewFamily::ChangePlan));
    /// assert_eq!(ViewFamily::from_name("hologram"), None);
    /// ```
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|family| family.name() == name)
    }

    /// The built-in view of spec §13.6 this family is, where it is one.
    ///
    /// [`ViewFamily::Record`] is drawn as the list form of its one value.
    #[must_use]
    pub const fn builtin(self) -> Option<View> {
        match self {
            ViewFamily::Table => Some(View::Table),
            ViewFamily::List | ViewFamily::Record => Some(View::List),
            ViewFamily::Tree => Some(View::Tree),
            ViewFamily::Raw => Some(View::Raw),
            ViewFamily::Hex => Some(View::Hex),
            _ => None,
        }
    }
}

impl From<View> for ViewFamily {
    fn from(view: View) -> Self {
        match view {
            View::Table => ViewFamily::Table,
            View::List => ViewFamily::List,
            View::Tree => ViewFamily::Tree,
            View::Raw => ViewFamily::Raw,
            View::Hex => ViewFamily::Hex,
        }
    }
}
