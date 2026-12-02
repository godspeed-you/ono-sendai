# ADR-1171: The rich projection spends the width by rank, and never drops identity or safety state

- Status: accepted — decision 2(d) superseded by ADR-1246 (secondary columns give way before identity, which is cut in the middle; two different rows never draw alike); amended by ADR-1253 (a column holding a failure, risk or unknown is safety state) and ADR-1254 (the table names what it left out; a record is labelled by field name); decision 2(b) amended by ADR-1292 (a width tier applies only where the full field set does not fit)
- Date: 2026-12-01
- Spec refs: v0.7 §1.3, §2 invariants 7, 12, 13, §6.1, §6.3, §9.1–§9.4, §14.1, §14.2, §15.2–§15.4,
  §29.4, §38.1, §38.2, §43.5, §44.2, §44.5; v0.2 §13.2, §22.4
- Issues: #230
- Decided by: agent (autonomous)
- Builds on: ADR-0073 (readable column width), ADR-1131, ADR-1141 decision 6 (`WidthTier`),
  ADR-1143 (`...`), ADR-1156 (the descriptor), ADR-1157 (presentation keys), ADR-1158 (one host
  view tree), ADR-1165 (plain is conservative formatting)

## Context

v0.7 §9 asks for a rich projection of the same values on the same path: "deterministic width
budgeting" from "field importance, minimum width, preferred width, truncation policy, identity
preservation" (§15.2), visible truncation (§15.3), a vertical record layout rather than horizontal
scrolling (§15.4), a single object as a compact record (§14.2), and §9.4's recommended tiers —
"≥ 80 full default field set", "60–79 compact field set", "< 60 aggressively compact". §2 invariant
13: "Narrow terminals remove secondary presentation before obscuring identity, uncertainty or
safety-critical state." §38.2 shows the effect: at 58 columns `get process | sort memory desc |
take 3` drops CPU "because it is less important than identity and memory in the selected
presentation descriptor".

The descriptor of ADR-1156 knows three importances — identity `Primary`, shown or annotated
`Secondary`, the rest `Detail` — which cannot say why memory outranks CPU. §6.3 allows display
importance to be *derived* from what exists ("identity", "default_view", "renderer hints") and
forbids a parallel registry; ADR-1157 allows no fifth contract key.

## Decision

1. **A rank, derived, never declared.** `FieldPresentation::rank()` orders the shown fields: the
   schema's identity fields; then annotated fields (safety and uncertainty state, ADR-1157); then
   the user's *focus* — `Request::focus`, the keys the user's own pipeline sorted by, §44.2's
   "user-requested focus"; then the fields the schema's `default_view.label` templates name (how a
   person recognises the object: `process/{pid} {name}` names `name`); then the rest in shown
   order. Identity and annotated fields are *protected* (`is_protected`), label fields *labelled*
   (`is_labelled`). Nothing is added to any contract.
2. **The rich table, in this order.** (a) One object with more than one field is a compact record
   (§14.2). (b) The width tier's field set (§9.4, `WidthTier::fields`): full — every shown field;
   compact (60–79, or `render.density = compact` at any width) — four; narrow (< 60) — three;
   protected fields always kept and counted. (c) While the kept columns' natural widths overflow,
   the lowest-ranked column that is neither protected nor labelled goes. What a column needs
   here: safety state its whole width; identity and labelled columns at most half the terminal;
   any other column half of that, but not below eight cells — it may be cut that far before a
   whole column is given up (so `findmnt`'s mount table keeps `SOURCE`, `FILESYSTEM` and
   `READ_ONLY` beside a long mount point at 120 columns). (d) What is left is fitted: first a column wider
   than half the terminal — a very wide value (§15.4), such as a mount point deep under
   `/var/lib/docker` or a long file name — is cut, marked, to half the terminal, identity
   included; then the widest *unprotected* column
   gives way, never below eight cells (ADR-0073); safety state is never cut, and identity no
   further, while there is more than one column. (e) If it still does not
   fit, every record is drawn as labelled lines — the vertical layout — and a value too wide to
   stand beside its label goes on the line below it, indented two cells, rather than being cut.
3. **Plain is unchanged.** `Layout::new(width)` is the plain projection of ADR-0073 and every plain
   golden; `Layout::rich(unicode, density)` and `Layout::for_profile(&TerminalProfile)` select the
   rich one. Only the profile chooses (`Styling::Rich`, ADR-1141), so there is no mode (§1.3).
4. **Glyphs follow the profile's Unicode answer.** In the rich projection a sparkline draws block
   glyphs (U+2581–U+2588), a gauge `█`/`░`, a picker's cursor `▶` and a timeline a `●` between
   the instant and the event — each only where `TerminalProfile::unicode()` allows, which is
   §45.5's "prefer ASCII-safe fallback when capability confidence is low" (ADR-0166's locale rule
   and a dumb terminal, ADR-1141). Otherwise the ASCII spellings of ADR-1158 (`_.-=+*#`, `#`/`-`,
   `>`, `*`). Trees stay ASCII everywhere (v0.2 §22.4). Tables draw no borders (§43.5); the gap
   between columns is the only frame.
5. **Quiet by default (§44.2, §44.5).** The rich projection adds no emphasis, banner or line of its
   own: a value cell is painted with the token the value and its contract role give it, so a
   routine table carries no bold, underline or warning colour, and `failed`, a null, an error and
   an unknown keep their roles. Painting annotated fields with their ADR-1133 token is #235's.
6. **The height is not read.** Committed output is the same at every height; only transient
   regions are bounded by it (§9.5).

## Consequences

- `get process` at 58 columns shows `PID NAME CPU`, and after `sort memory` `PID NAME MEMORY`
  (§38.2), once the sink passes the sort keys as focus (ADR-1172).
- Tests: `crates/ono-render/tests/rich_golden.rs` — §38.1 and §38.2 as goldens, the widths 40, 59,
  60, 79, 80, 120, 200 at heights 10, 24, 50, the colour depths, the no-colour and ASCII path,
  visible truncation in every node, and quiet emphasis. Every earlier `ono-render` test passes
  unchanged.

## Alternatives considered

- **A fifth contract key (`default_view.compact`).** Rejected: ADR-1157 allows four, §6.3 asks for
  derivation, and every package schema would have to learn it.
- **Rank secondary fields by type (a byte size over a percentage).** Rejected: a rule about units
  is not a rule about what the reader is looking at; the sort key is.
- **Drop columns from the right.** Rejected: it removes `memory` in §38.2, the one field the user
  asked about.
- **Cut every column equally, identity included (ADR-0073).** Kept for plain; rejected for rich,
  which §2 invariant 13 binds.
