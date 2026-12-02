# ADR-1292: A width tier applies only where the full field set does not fit

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §9.4, §15.1, §15.2, §38.2, §28.2
- Issues: dogfood finding DF-2 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Amends: ADR-1171 decision 2(b) (the width tier's field set)
- Builds on: ADR-1171, ADR-1175 (`render.density`), ADR-1246, ADR-1254

## Context

ADR-1171 2(b) applied §9.4's recommended tiers by width alone: 60–79 columns keep four fields,
under 60 three, whatever the values need. The v0.7 dogfooding session saw `get process | sort
memory desc | take 4` at 60 columns hide `user` from a five-column table 52 cells wide
(`dropped_for_tier [user]`, `dropped_for_width []`), and `cpu` and `user` go from a 47-column table
at 50 columns; v0.6.6 showed all five. A column dropped from a table that fits is information
lost for nothing, which §15.1 forbids ("Narrowness is a presentation problem, not permission to
lose semantic honesty") and which §9.4 does not ask for: its thresholds are a "recommended
implementation policy" that "MAY change after testing".

## Decision

1. **The tier answers a width that does not hold the full set.** Before the tier's field set is
   applied, the rich table measures every shown column at its natural width — its header and its
   widest value — with the gaps between them. Where that fits the terminal, every column is kept
   and nothing is dropped for the tier; otherwise ADR-1171 2(b)–(e) apply unchanged.
2. **The compact density is a request, not a width.** `render.density = compact` (ADR-1175) still
   applies its tier's field set at any width, as the user asked for fewer fields.
3. `WidthTier` and `inspect presentation`'s `width_tier` still report the tier the width falls in;
   `dropped_for_tier` is empty where the full set fits.

## Consequences

- §38.2's sketch — CPU removed at 58 columns — is what a terminal too narrow for the full set
  shows: the goldens draw it at 40 columns, where §38.2's three rows need 42 cells, and keep CPU at
  45, 58, 60 and 79 (`rich_golden.rs::should_keep_every_column_when_the_full_set_fits_whatever_the_tier`,
  `budget.rs::should_say_the_width_tier_left_a_column_out`).
- Tests that need the narrow field set of live processes no longer rely on a host's process names
  being wide: they run at 28 columns, where five process columns need at least 29 cells
  (`presentation.rs`, `presentation_pty.rs`, acceptance cases 520–523, 555), or ask for the compact
  density where the point is which fields the tier keeps (`presentation.rs::should_keep_the_sort_key_when_a_narrow_terminal_drops_columns`).
- Whether a column is shown at a given width now depends on the values, as ADR-1253's alarm rule
  already does; it is deterministic for the same values.

## Alternatives considered

- **Lower the thresholds.** Rejected: any fixed threshold still drops a column from a table that
  happens to be narrow, and keeps one in a table that does not fit.
- **Drop only for width (no tiers).** Rejected: §9.4 recommends tiers and a narrow terminal reads
  better with the descriptor's best-ranked fields than with every column cut to its floor.
