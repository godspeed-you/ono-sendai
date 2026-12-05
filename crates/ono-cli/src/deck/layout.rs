//! Where each surface of the Deck stands for a geometry (v0.8 §6, §9.2, §9.4, §19.3; ADR-1457).
//!
//! A pure function of the terminal's size and a few facts of the host's state, so it is tested as
//! properties: no negative size, the command surface never overlapped, the auxiliary collapsed
//! before the primary or the editor (§41.2).

use ono_view_host::Rect;

/// The smallest terminal the Deck composes into (ADR-1454): below it the too-small screen.
pub const MIN_COLUMNS: u16 = 60;
/// See [`MIN_COLUMNS`].
pub const MIN_ROWS: u16 = 16;

/// From this width on the auxiliary stands beside the primary view (ADR-1457).
pub const SIDE_BY_SIDE: u16 = 110;

/// The facts of the host's state the layout depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    /// Whether an auxiliary view is chosen (not hidden).
    pub auxiliary: bool,
    /// Whether, on a terminal too narrow for both, the auxiliary is shown in place of the primary.
    pub auxiliary_in_front: bool,
    /// How many lines the draft has.
    pub draft_lines: u16,
    /// How many diagnostic lines stand.
    pub diagnostics: u16,
}

/// Where the surfaces stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The composition.
    Composed(Areas),
    /// The terminal is below the floor.
    TooSmall,
}

/// The areas of a composed Deck. An area that is not shown is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    /// The primary view, header included.
    pub primary: Rect,
    /// The auxiliary view, beside the primary or in its place.
    pub auxiliary: Rect,
    /// The column between primary and auxiliary, when both stand side by side.
    pub divider: Rect,
    /// The diagnostics strip.
    pub diagnostics: Rect,
    /// The rule above the command surface.
    pub rule: Rect,
    /// The command surface.
    pub editor: Rect,
    /// The status line.
    pub status: Rect,
    /// Whether the auxiliary is collapsed for want of width (its name stays in the status line).
    pub collapsed: bool,
}

/// The layout for a terminal of `columns` × `rows` and the host's wants.
#[must_use]
pub fn layout(columns: u16, rows: u16, want: Want) -> Layout {
    if columns < MIN_COLUMNS || rows < MIN_ROWS {
        return Layout::TooSmall;
    }
    let editor_max = (rows / 4).max(3);
    let editor_height = want.draft_lines.clamp(1, editor_max);
    let diagnostics = want.diagnostics.min(3);
    let status = Rect::new(0, rows - 1, columns, 1);
    let editor = Rect::new(0, rows - 1 - editor_height, columns, editor_height);
    let rule = Rect::new(0, editor.y - 1, columns, 1);
    let diagnostics = Rect::new(0, rule.y - diagnostics, columns, diagnostics);
    let body_height = diagnostics.y;
    let body = Rect::new(0, 0, columns, body_height);

    let side_by_side = columns >= SIDE_BY_SIDE;
    let (primary, auxiliary, divider, collapsed) = if !want.auxiliary {
        (body, Rect::default(), Rect::default(), false)
    } else if side_by_side {
        let width = (u32::from(columns) * 3 / 10).clamp(28, 44) as u16;
        let primary_width = columns - width - 1;
        (
            Rect::new(0, 0, primary_width, body_height),
            Rect::new(primary_width + 1, 0, width, body_height),
            Rect::new(primary_width, 0, 1, body_height),
            false,
        )
    } else if want.auxiliary_in_front {
        (Rect::default(), body, Rect::default(), false)
    } else {
        (body, Rect::default(), Rect::default(), true)
    };
    Layout::Composed(Areas {
        primary,
        auxiliary,
        divider,
        diagnostics,
        rule,
        editor,
        status,
        collapsed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(a: Rect, b: Rect) -> bool {
        !a.is_empty()
            && !b.is_empty()
            && a.x < b.x + b.width
            && b.x < a.x + a.width
            && a.y < b.y + b.height
            && b.y < a.y + a.height
    }

    fn every_want() -> Vec<Want> {
        let mut wants = Vec::new();
        for auxiliary in [false, true] {
            for auxiliary_in_front in [false, true] {
                for draft_lines in [0, 1, 2, 5, 40] {
                    for diagnostics in [0, 1, 3, 9] {
                        wants.push(Want {
                            auxiliary,
                            auxiliary_in_front,
                            draft_lines,
                            diagnostics,
                        });
                    }
                }
            }
        }
        wants
    }

    #[test]
    fn should_never_overlap_the_command_surface_nor_leave_the_screen() {
        // §41.2: "layout never overlaps command surface", "layout never produces negative
        // dimensions" — for every geometry from the floor to a large terminal.
        for columns in (MIN_COLUMNS..=260).step_by(7) {
            for rows in (MIN_ROWS..=90).step_by(5) {
                for want in every_want() {
                    let Layout::Composed(areas) = layout(columns, rows, want) else {
                        panic!("{columns}×{rows} is above the floor");
                    };
                    let all = [
                        areas.primary,
                        areas.auxiliary,
                        areas.divider,
                        areas.diagnostics,
                        areas.rule,
                        areas.editor,
                        areas.status,
                    ];
                    for area in all {
                        assert!(
                            area.x + area.width <= columns && area.y + area.height <= rows,
                            "{area:?} leaves {columns}×{rows} ({want:?})"
                        );
                    }
                    assert!(areas.editor.height >= 1, "the editor always has a line");
                    for (index, area) in all.iter().enumerate() {
                        if index != 5 {
                            assert!(
                                !overlaps(*area, areas.editor),
                                "{area:?} overlaps the editor at {columns}×{rows} ({want:?})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn should_collapse_the_auxiliary_before_the_primary_or_the_editor() {
        // §19.3: "When width shrinks, the auxiliary view SHOULD collapse before the command editor
        // or primary content becomes unusable."
        let want = Want {
            auxiliary: true,
            auxiliary_in_front: false,
            draft_lines: 1,
            diagnostics: 0,
        };
        for columns in MIN_COLUMNS..=200 {
            let Layout::Composed(areas) = layout(columns, 40, want) else {
                panic!("above the floor");
            };
            assert_eq!(
                areas.editor.width, columns,
                "the editor keeps the full width"
            );
            assert!(
                areas.primary.width >= columns.min(SIDE_BY_SIDE) * 6 / 10,
                "at {columns} columns the primary keeps most of the width: {areas:?}"
            );
            assert_eq!(areas.collapsed, columns < SIDE_BY_SIDE);
        }
    }

    #[test]
    fn should_refuse_below_the_floor() {
        // §6.5: deterministic refusal below the documented minimum.
        assert_eq!(layout(59, 40, every_want()[0]), Layout::TooSmall);
        assert_eq!(layout(120, 15, every_want()[0]), Layout::TooSmall);
        assert!(matches!(
            layout(60, 16, every_want()[0]),
            Layout::Composed(_)
        ));
    }

    #[test]
    fn should_give_the_same_layout_however_the_geometry_was_reached() {
        // §41.2: a resize sequence ending at G gives the frame of G — the layout keeps no memory.
        let want = every_want()[17];
        let direct = layout(120, 40, want);
        for (columns, rows) in [(200, 60), (60, 16), (80, 24), (119, 41)] {
            let _ = layout(columns, rows, want);
        }
        assert_eq!(layout(120, 40, want), direct);
    }
}
