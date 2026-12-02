# ADR-1276: v0.7's anti-requirements are held by scans over the tree, each proven to bite

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariants 1, 4, 17, 22 and 24, §4.1, §5.2, §36.6, §37.1, §46.1, §49 items 2,
  9 and 10, §50
- Issues: #239
- Canonical earlier contracts: ADR-1127 (the crosswalk that names one owner per concept), ADR-1128
  (the capability record and the profile in `ono-render`), ADR-1132 (`HistoryEntry` and
  `ResultRef` in `ono-history`), ADR-1269 (the grammar digest, the pattern this follows)
- Decided by: agent (autonomous)

## Context

§50 lists nineteen designs v0.7 MUST reject, and §49 items 2, 9 and 10 ask that no parallel
history, reference, mode or view ontology was introduced, that a Deck can compose the tranche's
contracts, and that the tranche is worth having without one. Each is a statement about what the
tree does *not* contain. Read once, by a reviewer, such a statement is true on the day it is read;
the checklist (`docs/ACCEPTANCE.md` §4.13) only ticks a box on an automated proof that keeps
running. And a scan that finds nothing looks exactly like a scan that cannot find anything.

## Decision

1. **Every absence is a scan, and every scan is run twice**: clean against the repository, and
   reporting a copy of real files of the tree with the forbidden thing written into it — the
   pattern `xtask/tests/presentation_evidence.rs` already uses for the sanitiser.
2. **Synonyms, modes and wrappers** (`should_find_no_type_named_after_a_forbidden_synonym`): the
   shipped sources (`crates/*/src`) and the contracts (`docs/contracts/`) carry none of §46.1's and
   §50's names (`SessionEntry`, `ResultReference`, `ConsoleMode`, `Console`, `Observable`), ADR-1127's
   refused names (`CompletionCandidate`, `ContextSummary`), §4.1's enum spellings in both cases
   (`PLAIN_INTERACTIVE`, `ConsoleInteractive`, …), §5.2's translation layers (`RenderModel`,
   `NewSemanticValue`, `UiProcessRow`) or the usual UI wrappers of `Value` (`DisplayValue`,
   `RichValue`, …) as a whole identifier; no `Live<…>` or `Observable<…>`; no `console.*` setting
   and no `--console` flag. A crate's `tests/` is not scanned: it names these to assert their
   absence. A presentation crate (`ono-render`, `ono-editor`, the three domain render crates)
   declares no type whose name ends in `Value`: a renderer takes `Value`.
3. **The Deck's words** (`should_find_no_deck_concept_in_v07_types`): no struct, enum, trait, type,
   union or module of the shipped sources, no setting key, no flag, and no verb or target names a
   pane, focus, workspace, Deck, dashboard, window manager, terminal lease or region/terminal owner
   (§2 invariant 22, §37.1). A word is matched as a CamelCase or snake_case word, so `Panel` or
   `Refocused` is not one. Child-terminal handoff is v0.7's own (§19.4, §41.3) and not on the list.
   The v0.2 browser's "pane" and the v0.4 map's focus are prose and functions, not types, and stay.
4. **No mouse** (`should_spell_no_mouse_capture_in_the_shipped_sources` and the PTY test
   `should_enable_no_mouse_capture`): no source spells a mouse-reporting mode after a control
   sequence introducer, and a rich session driven through guidance, a table browser, a live view,
   Ctrl-C and a resize never writes one.
5. **The v0.5 contracts** (`should_find_the_temporal_contracts_unchanged_by_v07`): the registries
   of `docs/contracts/temporal/` are held to the SHA-256 of the files v0.6.6 released, and each
   v0.5 schema (`temporal-*`, `causal-*`, `recorder-status`) to the SHA-256 of its *semantic part*
   as v0.6.6 released it — the document without `default_view`, `summary` and each field's
   `annotation` and `doc`, which are presentation and v0.7's to add to (§6.5, ADR-1131). The digests
   were computed from `git archive v0.6.6` and from this tree, and agree. CI checks out without
   tags, so the comparison is pinned rather than a `git diff`; a deliberate redefinition moves a
   digest in the commit of the ADR that justifies it, as ADR-1269 does for the grammar.
6. **The terminal record stays where values are drawn**
   (`should_name_the_terminal_record_only_where_values_are_drawn`): only `ono-render` (its owner),
   `ono-editor` (the prompt) and `ono-cli` (the host) name `TerminalProfile`,
   `TerminalCapabilities`, `TerminalFacts`, `ColorDepth`, `UnicodeLevel`, `Styling`,
   `TtyPreference` or `ColorPreference`. Inside `ono-cli`, where native commands live beside the
   sink, the proof is behavioural: `should_give_a_command_the_same_output_type_under_every_profile`
   runs real commands under every profile and compares their values, schemas and field types.
7. **What a Deck composes** (`xtask/tests/architecture.rs::should_keep_the_presentation_types_below_the_cli`):
   the profile, the capability record, the host view tree (`Node`), the descriptor,
   `HistoryEntry` and `ResultRef` are public types of the library crates ADR-1127 names as their
   owners; neither front end (`ono-cli`, `ono-editor`) declares one of its own; and the runtime
   dependency closure of their crates reaches neither front end.

## Consequences

- Adding one of these names, words or modes turns the gate red with the file and line, which is
  the point: §50 says such a design "belongs in another release, is already covered by an earlier
  contract, or requires an explicit scope-changing ADR". That ADR edits the list in the same
  commit.
- Each list is the specification's own words plus the obvious spellings of them; a synonym nobody
  thought of passes. The scans make the known failures impossible to reintroduce silently; the
  §51 review remains the check for new ones.
- The temporal digests make an innocent re-wording of a v0.5 registry fail. That is intended: the
  registries are the contract, and v0.7 has no reason to touch them.

## Alternatives considered

- **`git diff v0.6.6 -- docs/contracts/temporal`** in the test. Rejected: CI's checkout is shallow
  and carries no tags, so the test would have to skip exactly where it matters.
- **Scanning every identifier, comments included, for the Deck's words.** Rejected: the v0.2
  browser has a pane and the v0.4 map a focus; their prose is not a v0.7 contract. Declarations,
  settings, flags, verbs and targets are where a contract would be frozen.
- **A dependency rule "no provider crate depends on `ono-render`"** for §50's output types.
  Rejected: `ono-command`, `ono-graph`, `ono-remote` and `ono-spatial-core` use the renderer's
  sanitiser and width helper, which is v0.7's design (ADR-1150). What must not cross is the
  terminal record, so that is what the scan names.
