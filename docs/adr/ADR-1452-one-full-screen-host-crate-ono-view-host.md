# ADR-1452: One full-screen host — the crate `ono-view-host`

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §4, §14.5, §18, §19, §24.5, §33.1, §33.3, §33.4, §34, §41.1–§41.3, §42, §44.2; ADR-1130, ADR-1149, ADR-1450, ADR-1451
- Decided by: agent (autonomous)

## Context

The map, the timeline and the KUANG/11 views each run the same loop — take the guards, paint a
frame, read an event with a timeout, remember the size on resize — with their own escape bytes
(ADR-1450 T4–T6). The Deck needs the same loop with more surfaces. §4.4 asks for one host used by
both, §18 for a logical cell buffer with a correct full redraw first, §34 for one writer.

## Decision

1. **A crate `ono-view-host`** (ADR-0001: created by the increment that needs it), depending on
   `ono-render` (the view tree, sanitiser, width, theme) and `ono-editor` (the lease and input).
   `ono-cli` depends on it through the tiers that host a full-screen view — `spatial`, `kuang` and
   `deck` — so the core profile never links it.
2. **What it holds.** A `Screen`: a cell grid of the current geometry, a previous frame, and the
   diff that writes only changed rows (§18.3), with `invalidate()` for the full-redraw action
   (§33.3). Rectangles (`Rect`) and the drawing of a `Node` or of lines into a rectangle, where
   every string becomes cells through `ono_render::sanitise` and `ono_render::width` — no other
   width function (§19.5) and no other way into a cell (§18.6). A `Host` that owns the lease
   (`FullScreen` mode), mounts one root view and delivers the v0.2 lifecycle
   `created → mounted → focused ↔ background → closed` with resize and cancellation (§4.3), and
   one event loop through which every screen write goes (§4.6, §34.1).
3. **The view contract** is a trait an interactive view implements: draw into a rectangle, take a
   key, take a resize, take a lifecycle event, report whether it wants to close. A view never
   writes to the terminal (§14.5, §18.4); the host places the physical cursor.
4. **Generation guards.** Every mount gets a generation number; a draw or an asynchronous result
   carrying an older generation is dropped (§34.3).
5. **A failing view** — a panic caught at the view boundary or an error from `draw` — is replaced
   by a structured placeholder (`Node::Notice`, warning) and the host keeps the terminal (§33.1);
   a view whose tree cannot fit is degraded the same way (§24.5).
6. **Input decoding** stays crossterm's, through `ono_editor`; an event the decoder cannot name is
   dropped, never a panic (§33.4), and the host's decoding is fuzzed (§41.5).
7. **Resize** is coalesced to the last geometry before the next frame (§19.4, §34.4).

## Consequences

- #243 moves T4–T6 onto `Host`; #244's Deck is a composition drawn by the same `Screen`.
- The sanitisation register of ADR-1155 gains one terminal writer, the `Screen` flush, whose
  boundary is the cell constructor.

## Alternatives considered

- Putting the host in `ono-editor`. Rejected: the core profile would compile it and its budget
  has 10 KB of headroom (#343); a crate behind the full-screen tiers keeps it out structurally.
- A TUI library (ratatui). Rejected: a second view tree and a second width policy (§4.2, §19.5)
  and binary size against a 327 KB margin.
