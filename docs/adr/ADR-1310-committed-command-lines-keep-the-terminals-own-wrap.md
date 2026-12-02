# ADR-1310: Committed command lines keep the terminal's own wrap; hard breaks are not removed in v0.7

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §43.5, §9.6, §10.5, §46.2
- Issues: dogfood finding DF-24 (`docs/dogfood/v0.7-2026-12-02.md`)
- Decided by: agent (autonomous)
- Builds on: ADR-1233, ADR-1290, ADR-1281 (#239)

## Context

At 40 columns a committed command line was written `… sort mem\r\nory desc …`: the editor wraps a
long line itself, so copying it from scrollback yields two lines. v0.6.6 breaks at a word boundary,
also hard. §43.5 asks that copied output not carry decoration; it does not say an edited line must
be one logical line in scrollback.

## Decision

DF-24 is **declined for v0.7**. Writing the line unbroken and letting the terminal wrap it would
change how the editor positions its cursor over a wrapped frame — the redraw ADR-1233 and ADR-1290
settled, and the frame erase the #239 branch changes for tmux (ADR-1281) — at a point where every
PTY and scrollback proof of v0.7 rests on the current behaviour. The risk of regressing scrollback
and redraw is larger than the cosmetic gain. Recorded on `docs/STATE.md` as found, for the
editor's own increment.

## Consequences

- No code changes. Copying a wrapped command from scrollback still yields its rows.

## Alternatives considered

- **Write the committed line with no break and rely on autowrap.** Deferred, not rejected: it needs
  the editor to track the terminal's pending-wrap state at every width, with its own PTY proofs.
