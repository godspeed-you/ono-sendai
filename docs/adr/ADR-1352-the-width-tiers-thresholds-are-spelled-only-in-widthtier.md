# ADR-1352: The width tiers' thresholds are spelled only in `WidthTier`

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §9.4 ("MUST be centralized and deterministic"; "no normative width at which Ono
  changes mode")
- Issues: #228 (FINAL-TST NOTE 12)
- Decided by: agent (autonomous)
- Follows: ADR-1129 decision 6 (tiers are density defaults over ADR-0073 and ADR-0979)

## Context

"The thresholds at which a rich feature compacts live in one place … and never switch a mode" had
a proof of the band edges only. "One place" is a claim about the source, and "never a mode" a claim
about the profile; neither was asserted.

## Decision

1. **One place** means: no shipped source outside `crates/ono-render/src/terminal.rs` compares a
   width (an identifier naming `width`, `column` or `cols`) against 59, 60, 79 or 80, or matches it
   against a range bounded by one. A feature that needs a tier asks `WidthTier::of`.
2. **Never a mode** means: at every width of §47's row and both densities the profile's styling,
   stream presentations, colour depth, Unicode, cursor movement, line editing, interactive views,
   guidance and paste are those of a wide terminal; only the width and the tier differ.
3. The tier is observable in the rich table: from 80 columns every field stays and the width only
   shortens them, from 60 the tier keeps four, below 60 three.

## Consequences

- `crates/ono-render/tests/capabilities.rs::should_compact_at_the_tier_thresholds_and_never_switch_a_mode`,
  `xtask/tests/presentation_evidence.rs::should_find_no_width_threshold_outside_the_tiers`,
  `::should_report_a_width_threshold_in_a_mutated_copy`.
- Moving a threshold is one edit in `WidthTier` and these tests' bands.

## Alternatives considered

- **Scan for every 60 and 80 in the tree.** Rejected: durations, limits and percentages use the
  same numbers; only a width compared against one is a tier.
