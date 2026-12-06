# ADR-1474: Live state tables order and select by identity, and a lifetime that ends takes its selection with it

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §7, §10.4, §10.6, §17.1, §17.3, §22.3, §24, §29.8, §36.4, §36.5, §42.18, §44.6; v0.2 §13.5; ADR-0024, ADR-0033, ADR-0553, ADR-0969
- Decided by: agent (autonomous)

## Context

A job's rows are keyed by the text of their identity (`live::apply`, ADR-0024), so a table drawn in
key order puts process 10 before process 9. §7.6 asks for a readable, stable order that may sort
by a field without rows jumping on every update; §7.7 and §24 forbid a selection that follows a
screen position or a PID into another lifetime; §7.10 and §29.8 forbid formatting every row.

## Decision

1. **Order.** The view keeps a display order of identities (presentation metadata proportional to
   the rows, §22.3), by the value of the object's first identity field — `pid` for a process — or,
   once the person presses `s`, by each field of the row's schema in turn; numbers, sizes and
   durations descend, text ascends, unknown values go last, and ties are broken by identity, so the
   same rows always give the same order. The order is rebuilt when the rows' membership changes and,
   sorted by a field, at most once a second (§7.6); otherwise rows change their values in place.
2. **Selection is an identity**, never a row number (§42.18). Up and Down move it through the
   order; when its object leaves the execution's rows — removed, or the identity reported removed
   since the last frame even if it came back, or more removals than the feed can remember — the
   selection is cleared and the view says "The selected row is gone: … ended. Nothing is
   selected." It never moves to whatever stands in its place (§7.7, §24.3). A process's identity
   is `[pid, started]` (`ono.process/1`), so a reused PID is another object (§24.4); where a
   provider cannot say when a process started, the identity degrades to the PID (ADR-0553) and the
   removal the watch reports still clears the selection.
3. **Only the rows shown are formatted**: the visible slice of the order is read from the rows
   under their lock, cloned out, and drawn after it (§7.10, §13.7).
4. **Enter shows the selected object's fields** from the execution's own row; nothing is asked
   again. A live row has no result reference, so `i` puts nothing into the command line for it.
5. **No history of a row is kept** — no earlier versions, no samples for a sparkline (§17.1–§17.3).

## Consequences

- Proven by the unit tests of `deck::binding` (identity through reorders, the PID-reuse lifetime,
  100,000 rows with only the shown ones formatted, no earlier versions, the deterministic order).

## Alternatives considered

- Sort by a field continuously. Rejected: rows would jump on every update (§7.6).
- Keep the selection on the neighbouring row when its object leaves. Rejected: §7.7 permits moving
  the visual cursor, but an explicit action would then resolve to an object the person never chose.
