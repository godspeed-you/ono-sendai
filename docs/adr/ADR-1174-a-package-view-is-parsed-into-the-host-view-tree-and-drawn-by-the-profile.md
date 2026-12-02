# ADR-1174: A package's view is parsed into the host view tree and drawn as the profile says

- Status: accepted — amended by ADR-1254 (a package's table at a narrow terminal keeps its first column and names those it leaves out)
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariant 18, §7.1–§7.3, §7.10, §14.3, §29.4, §32.1, §35.1–§35.3, §36.8, §45.5,
  §47 "Plugin regression"; v0.2 §31.27, §31.28
- Issues: #237
- Decided by: agent (autonomous)
- Builds on: ADR-0572 (the package submits trees, the host draws), ADR-0722 (`Timeline`),
  ADR-1130 and ADR-1158 decision 5 (parsing into `Node` is #237's), ADR-1149 (one sanitiser),
  ADR-1160 (null), ADR-1165, ADR-1166 (appended frames), ADR-1171 (the rich projection)

## Context

Until now `crates/ono-cli/src/kuang_views.rs` interpreted each component string itself, laid it out
with its own `fit`, `pad` and `wrap`, drew Unicode-only glyphs, painted with
`Presentation::Terminal` whatever the profile said, fitted strings that were already painted,
spelled a null `""`, and drew nothing for `Timeline` (ADR-1127 part d A7, part e S6, part g).
v0.7 §35.2 lets the host route package views through the central capability, sanitisation and
styling policy, and §35.3 forbids any new plugin UI surface.

## Decision

1. **One parse, one renderer.** `kuang_views::node` parses a validated tree into
   `ono_render::Node`; `Layout::frame` lays a node out as one full screen — text wrapped, a log's
   newest lines, a list scrolled to its selection, a trailing `StatusLine` pinned to the last row,
   never more rows than the screen — and every leaf is drawn by the same code that draws ordinary
   output. The host no longer fits or pads a painted string.
2. **The fields the host reads are the ones it read before**, now in one place: `Text.text`;
   `Table.columns`, `.rows` (arrays or objects), `.selected`; `Tree.root` or `.children` of
   `{label|text, children}`; `Graph.nodes`, `.edges` of `{from, to, label}`; `KeyValue.title`,
   `.pairs` (pairs or `{key, value}`, or an object); `LogStream.lines`; `Sparkline.title`,
   `.values`; `Gauge.label`, `.value`, `.max`; `Tabs.tabs` of `{title, body}`, `.active`;
   `Split.panes`; `CommandPalette.query`, `.items`, `.selected`; `ObjectPicker.title`, `.items`,
   `.selected`; `StatusLine.text`; and for `Timeline`, which drew nothing, `events` (or `entries`)
   of `{at|time, label|text|what}`. These are the host's reading, not a contract: the contract
   still names the fourteen components and nothing more, and no component, message, capability or
   field is added (§35.3). `Node::CommandPalette` gains the query and the selection it needs, and
   `TableNode` a selection; both are host types.
3. **Layout is the host's** (ADR-0572: "a package asks for a component, never for a position"): the
   panes of a `Split` stack, whatever direction the package named, and a gauge is not coloured by
   thresholds the host invented. Trees and graphs draw with the ASCII connectors of v0.2 §22.4.
4. **Every string is value text.** Labels, cells, headers, keys, titles and timeline entries become
   cells, columns and node text, which pass the one sanitiser as they are measured (ADR-1149) — a
   table's header included (ADR-1127 S6). A null reads `null`, painted `ui.value.null` (ADR-1160).
5. **The profile draws it.** Where output may be repainted (`interactive_views`) the view takes the
   alternate screen in the profile's projection: rich with its glyphs where Unicode is allowed,
   ASCII where it is not (§45.5), coloured where colour is, markers where it is not. Where the
   line may be driven but output may not be repainted (`--plain`, `render.tty = plain`) the view
   still mounts and reads keys in raw mode, but takes no screen: each tree is appended below the
   last as plain lines, and an unchanged tree writes nothing (ADR-1166's frame rule). Where
   neither holds — a dumb terminal, a redirect — the view is not mounted and the package emits its
   declared fallback, as before. The lifecycle — mount, events, the two host exits, close — is
   unchanged.

## Consequences

- Tests: `crates/ono-cli/tests/kuang_views.rs` — the example lens under rich, no-colour and plain
  profiles at a pseudo-terminal, a hostile tree sanitised in every component and every profile,
  `Timeline` drawn, ASCII glyphs without Unicode, null spelled `null`; and
  `xtask/tests/presentation_evidence.rs::should_find_the_kuang_view_contract_unchanged`.
- Cases `553-plugin-lens-rich-plain-no-colour` and `554-hostile-plugin-lens`.
- A horizontal `Split` no longer draws its panes side by side. A package that wants panes beside
  each other was asking for a position, which the host never promised.

## Alternatives considered

- **Keep side-by-side panes.** Rejected for v0.7: it needs a painted-width measure outside the
  renderer, which is the defect this record removes, and a Deck (v0.8) composes panes anyway.
- **Mount nothing under `--plain`.** Rejected: §35.1 keeps the lens a host-rendered capability,
  and `--plain` is conservative formatting, not a terminal that cannot read keys (ADR-1165).
