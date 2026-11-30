//! §13.4's boundary report, as a value.
//!
//! §13.4's block carries an argument: it names the target, the dataset that actually holds it, the
//! snapshot that protects it — and the snapshots an operator might otherwise have assumed covered
//! it. Which dataset is the boundary is ZFS semantics, so the report is built here; drawing it is
//! the renderer's, which draws the same facts from the plan's coverage rows (`ono-change-render`,
//! `NOT PROTECTED BY`). A provider formats no human text (v0.2 §5, v0.7 §48.2, ADR-1161).

use std::sync::Arc;

use crate::layout::Layout;

/// §13.4's worked example, as a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryReport {
    target: Arc<str>,
    dataset: Arc<str>,
    snapshot: Arc<str>,
    not_protected_by: Vec<Arc<str>>,
}

impl BoundaryReport {
    /// Builds the report for `target` from a reading of the pool.
    ///
    /// `not_protected_by` is evidence rather than illustration: it names the snapshots that
    /// really exist, under the same name, on datasets that are not the one holding the target. In
    /// §13.4's own example that is the root dataset's snapshot beside `tank/data`'s.
    #[must_use]
    pub fn of(layout: &Layout, target: &str, snapshot_part: &str) -> Option<Self> {
        let dataset = layout.dataset_of_path(target)?;
        let snapshot: Arc<str> = Arc::from(format!("{}@{snapshot_part}", dataset.name));
        let not_protected_by = layout
            .snapshots()
            .iter()
            .filter(|other| other.dataset != dataset.name && other.short.as_ref() == snapshot_part)
            .map(|other| Arc::clone(&other.name))
            .collect();
        Some(Self {
            target: Arc::from(target),
            dataset: Arc::clone(&dataset.name),
            snapshot,
            not_protected_by,
        })
    }

    /// The path the plan targets.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The dataset that actually holds it (Appendix B.8).
    #[must_use]
    pub fn dataset(&self) -> &str {
        &self.dataset
    }

    /// The snapshot that protects it.
    #[must_use]
    pub fn snapshot(&self) -> &str {
        &self.snapshot
    }

    /// The snapshots that do not, whatever their names suggest (§13.4).
    #[must_use]
    pub fn not_protected_by(&self) -> &[Arc<str>] {
        &self.not_protected_by
    }
}
