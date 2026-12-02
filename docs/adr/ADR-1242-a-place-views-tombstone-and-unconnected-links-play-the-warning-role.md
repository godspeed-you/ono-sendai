# ADR-1242: A place view's tombstone and unconnected links play the warning role

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §7.4, §24.4, §44.2, §2 invariant 12; v0.4 §10.3, §19.1, §35.2
- Issues: #235 (the domain views' semantic words, routed by the #230 review)
- Decided by: agent (autonomous)
- Builds on: ADR-1157 (`roles`), ADR-1237 (roles in a text line)

## Context

v0.7 §44.2 reserves strong emphasis for, among others, "broken/degraded links". The place view of
`ono-spatial-render` draws the root's link map — `home/nas01  disconnected  last seen 3h ago` — and a
tombstone line, both in the ordinary foreground. The place heading already names the host and the
link (`SYSTEM / web01   local`), which is §24.4's host/link scope for a place.

## Decision

1. `ono.link-place/1`'s `state` declares `roles: {disconnected: ui.warning, stale: ui.warning}`;
   `connected` plays none. The place view reads the role through the record's contract, so a link
   whose record carries no state draws no word and no role.
2. A tombstone line plays `ui.warning` — the words `tombstone — …` already say it.
3. The sink draws the place view with these roles (`place_view_cells`); the map and the spatial
   header are unchanged (the header marker belongs to #231's follow-up).

## Consequences

- Tests: `crates/ono-spatial-render/tests/presentation.rs`.

## Alternatives considered

- **`ui.danger` for a disconnected link.** Rejected: danger is a destructive action or a critical
  error (ADR-1133); a link that is down is degraded, not dangerous.
