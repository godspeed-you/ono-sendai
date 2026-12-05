# ADR-1457: Deck layout and visual states

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §6, §7.2, §7.5, §9.2, §9.4, §9.5, §12.4, §19.3, §22.1, §23.5, §26, §27, §29, §38; ADR-1454, ADR-1456
- Decided by: agent (autonomous)

## Context

§6 fixes three surfaces and a thin status line with wide, medium and narrow arrangements and leaves
proportions open. §27 requires currentness to be explicit, and the owner's direction asks that a
first-time user can tell where commands run, what is shown, how current it is, where focus is and
how to get back.

## Decision

1. **Rows, top to bottom:** the primary view (and, wide, the auxiliary beside it); a diagnostics
   strip of at most three lines, present only while a diagnostic stands (§9.5); a one-line rule;
   the command surface, one line, growing with a multi-line draft up to `max(3, rows / 4)` lines
   and then scrolling inside (§9.4); the status line, one line (§26.2).
2. **Arrangements.** At least 110 columns: the auxiliary stands to the right, `clamp(columns × 0.3,
   28, 44)` wide, when it is not hidden. From 60 to 109 columns the auxiliary is collapsed: the
   status line names it, and F2 shows it *in place of* the primary view until F2 or Esc — the
   primary stays mounted (§6.3, §6.4, §19.3). Below 60 × 16 the too-small screen of ADR-1454 (5).
3. **The primary view's header** is two lines the view's facts fill, never the host: what it is and
   how much (`Processes · 3 results`), then where it comes from — `Result @17 · captured 12:41:08 ·
   local` for a result, `Historical result @12 · executed 11:18:04 · prod-db-03 · /srv/app` for a
   reopened one (§12.4, §27.4), `Live · updated 12:41:10` for a live frame (§27.3), `Proposed
   change · NOT APPLIED` for a plan (§23.5), and `Result expired. Run the command again for current
   data.` for an expired reference, with no rerun (§7.5).
4. **Visual states** and their copy, every one carrying its meaning in words, not only colour
   (§29.2): empty (`No result yet. Run a command to see its output here.`), running
   (`Running · Ctrl-C stops it`), result, historical, live, stale or partial (the existing
   freshness words of the value), proposed, expired, error (the error near the command surface; the
   previous result stays), program in the terminal (`vim ran in the terminal · exit 0 · 4.2 s ·
   F4 shows its screen`), too small, and a view that failed to draw (a notice in its place).
5. **Selection is not focus.** A selected row is marked `>` in the row's first column; the focused
   surface carries `[focus]` in its title (§29.6). With colour off both remain.
6. **ASCII.** With `render.unicode` off or an ASCII terminal, frames are `+ - |` and markers ASCII;
   no meaning is in a glyph alone (§29.3).
7. **The status line** holds, in order and truncated from the right: link or `local`, the context
   frame or cwd, a privilege marker when elevated, jobs, the auxiliary view's name, a degraded-
   render note, and key hints from ADR-1456's table. A notification (`job #4 completed (exit 0)`)
   replaces the hints for one command, never the command surface (§26.3).

## Consequences

- Layout is a pure function of geometry and state, tested as properties: no negative size, the
  command surface never overlapped, the auxiliary collapsed before the primary or the editor
  (§41.2).
- Exact thresholds may move after PTY and dogfood evidence; a change amends this record by a new ADR.

## Alternatives considered

- Auxiliary below the primary on medium terminals. Rejected: it takes height from both the result
  and the editor, the two surfaces §19.3 protects.
