# ADR-1130: One host view tree, whose variants are the KUANG/11 components plus host-only forms

- Status: accepted — amended by ADR-1312 (the host-only `Notice` form has no producer in v0.7; notes are the reporter's)
- Date: 2026-11-30
- Spec refs: v0.7 §3.3, §5.1, §6.7, §7.1–§7.10, §35.1–§35.3, §36.2, §36.8; v0.2 §31.27, §31.28
- Issues: #225 (Phase A decision D3, collision C3); implemented by #227, used by #230, #234, #236,
  #237
- Decided by: agent (autonomous)

## Context

v0.7 §7.3: "The project MUST NOT maintain two public conceptual trees where plugins/providers emit
one tree and the core renderer requires translation into an unrelated second tree." The tree has
exactly that. The contract tree is `docs/contracts/kuang/contributions.v1.yaml` `view.components` —
v0.2 §31.27's thirteen plus `Timeline` (ADR-0722) — and the host interprets it as JSON by string
match in `crates/ono-cli/src/kuang_views.rs:244-272`, with its own layout; core output goes through
`ono_render`'s `Table`, `TreeNode` and `Layout`, a separate representation. `Timeline` is accepted by
validation and renders nothing (`kuang_views.rs:271`).

§7.2 needs ordinary output to express `List`, `Diagnostic / Notice` and a progress summary, which
are not in the contract enum. Adding them to it would grow the public plugin ABI, which §6.7, §35.3
and §36.8 forbid.

## Decision

1. **`ono-render` gets one typed host node enum.** Its variants are the fourteen contract component
   names — `Text`, `Table`, `Tree`, `Graph`, `KeyValue`, `LogStream`, `Sparkline`, `Gauge`, `Tabs`,
   `Split`, `CommandPalette`, `ObjectPicker`, `StatusLine`, `Timeline` — spelled as the contract
   spells them, plus **host-only** utility forms that a package can never submit: `List`, `Notice`
   (with a host-only `severity`, ADR-1135) and `Progress`. The core renderer renders this enum, in
   plain and rich profiles alike.
2. **The KUANG/11 JSON is parsed *into* this enum.** `kuang_views.rs` stops interpreting component
   strings itself; a component the host enum does not accept from a package is refused as today.
3. **The public KUANG/11 contract and protocol do not change.** No component is added to
   `view.components`, no protocol message changes, and descriptor or node serialisation, if any is
   needed for caches or fixtures, is versioned and never a plugin ABI (§6.7, §35.3).
4. Internal layout structs (`Table`, `Layout`, column widths) remain as implementation details of
   this one tree (§7.3 allows exactly that).

## Consequences

- One tree: the plain and rich renderers, the KUANG/11 lens host and every ordinary result render
  the same nodes, so sanitisation (#229), terminal capability (#228) and semantic roles (ADR-1133)
  apply to plugin views by construction (#237).
- `Timeline` gains a rendering, because the host enum must render every variant it accepts.
- A future Deck (v0.8) composes the same nodes.

## Alternatives considered

- **Extend the contract enum with `List`, `Notice`, `Progress`**, as ADR-0722 did for `Timeline`.
  Rejected: that is a plugin ABI change v0.7 may not make (§35.3).
- **Express everything with the existing components** (a list as a one-column `Table`, a notice as
  `Text`). Rejected for the host: it would lose a notice's severity and a list's linearity in plain
  output (§7.8, §29.5); it remains how a *package* expresses them.
- **A `RenderModel` translated into the view tree.** Forbidden by §5.2's third example.
