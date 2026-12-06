# ADR-1478: KUANG/11 live views are bounded by the host, through the contracts they already have

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §6.5, §9.4, §13.2, §13.6, §26, §28, §31.5, §42.14, §45.17; v0.2 §31.15, §31.27, §31.28; v0.8 ADR-1452; ADR-1469 (F6), ADR-1475
- Decided by: agent (autonomous)

## Context

A KUANG/11 package reaches the Deck two ways: a stream through the existing stream contract (into
a pipeline, then a live view like any other, ADR-1471), and a constrained view through the existing
view contract, mounted in the primary slot (v0.8, ADR-1452). §26.3 says the host may coalesce a
view's frames and the package must not demand one repaint per update; §26.4 asks that view-private
state be bounded; §26.6 forbids a manifest field without proven need. ADR-1469's inventory found the
Deck queued every frame a mounted view submitted (`ToHost::Frame(Vec<String>)` on an unbounded
channel): a package that redrew faster than the host painted grew that queue.

## Decision

1. **A mounted view's frames go through one slot** (`deck::surface::FrameSlot`): the view's newest
   frame waits there and one message tells the host; frames the host had no time for are coalesced
   into it. Presentation only: the package's state and its stream are untouched (§12.6, §26.3).
2. **What the host keeps of a package's view is bounded** by what it already bounded: a tree's
   size by the protocol's frame limits and `validate_tree`, a drawn frame by the primary view's
   size (v0.8), and now the waiting frames by one. Nothing a package asks for raises a bound
   (§28.6).
3. **A package's stream is a live view by the same rule as any other** — when it reaches a live
   drain, as a target declared unbounded does (ADR-0588) — and it is cancelled by job control
   through the existing stream cancellation (§26.1). Its overflow policy stays the host's and the
   package's (§13.6); finding F6 (`object.subscribe` ignores the overflow a package asks for)
   stays recorded, outside v0.9's guarantees.
4. **Content stays content.** Every update passes the sanitiser before it is drawn, whatever the
   rate, and every content line is inset below the view's own two lines, so text that imitates the
   header, the source line or a link cannot stand in their place (§28.1–§28.3, §28.5).
5. No manifest field, no new view or widget API, no terminal access for a package (§26.6, §42.14).

## Consequences

- Proofs: `deck::surface`'s unit test (10,000 frames: one message, the newest frame; RED with ten
  thousand queued), `crates/ono-cli/tests/live_security.rs` (a package view submitting 20,000
  trees shows the newest with the shell's memory flat and the command line answering; 5,000
  hostile records at once reach the terminal without a control and without displacing the chrome;
  a package's endless stream cancelled by `kill %N` and its view closed by the host; a package
  killed with its view open closes the view and the Deck goes on).
- The SDK's example package gains a fixture option, `browse --flood N`.

## Alternatives considered

- A per-package frame-rate quota. Rejected: coalescing already bounds the cost whatever the
  package's rate, without a new policy or manifest field.
