# ADR-1127: Every concept v0.7 touches has one owner — the crosswalk and its inventory

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §0.2, §0.3, §2 invariant 1, §3.1–§3.11, §5.4, §20.1, §32.1, §40.1, §48.1, §50,
  §51; v0.2 §4.6, §13.1, §20.1, §31.27, §44; v0.6.1 §17
- Issues: #225 (all acceptance criteria but the checklist, which `docs/ACCEPTANCE.md` §4.13 carries)
- Decided by: agent (autonomous)

## Context

v0.7 is a consolidation release. Its §0.2 forbids a new type, state machine, registry or mode
where an earlier specification already provides the concept, §2 invariant 1 forbids synonyms for
`Value`, `Stream<T>`, `HistoryEntry`, `ResultRef` and `ValueRef`, and §48.1 makes Phase A's exit
criterion "the team can name one canonical owner for every concept v0.7 touches". §3.1 adds that
where the repository spells a concept differently, the repository contract is authoritative.

Nothing in the tree answered that question in one place. Three read-only audits of
`implementation` at `9e754878` (the released v0.6.6 tree) — the value-to-terminal path, the
interaction surfaces, and the normative inheritance of specifications, contracts and ADRs — found
the owners, the places where a concept has two or more owners, and the places where presentation
policy is decided outside any owner. Every `path:line` below was re-read at `9e754878`; paths are
relative to `crates/` unless they start with `docs/`.

## Decision

**The table below is the canonical-owner crosswalk of v0.7.** Every concept of v0.7 §3.1, and every
further concept v0.7 introduces or relies on, has exactly one owner: a Rust type or function and,
where one exists, the contract file that defines it publicly — or the word *absent*, with the
issue that creates it. A v0.7 increment that needs one of these concepts extends the owner named
here; it does not add a type beside it. Where an owner is wrong or missing, the decision that
settles it is ADR-1128 … ADR-1137 (Phase A's decisions), each naming the earlier contract that
stays canonical.

**The inventory in the appendix is the checklist #226, #228 and #229 work from** — and #227,
#230–#237 for the rows routed to them. An inventory row is closed by the increment of the issue it
names: the site is migrated onto the owner, or the issue's ADR legitimises it. A row that turns out
to be wrong is corrected by that increment's ADR, not by editing this record.

### The crosswalk

Status: *complete* — the owner exists and v0.7 only projects it; *partial* — the owner exists and
v0.7 must extend it or remove a duplicate beside it; *absent* — no owner exists, and the named
issue creates one where this table puts it.

| Concept (v0.7) | Canonical earlier contract | Owner in the tree | Status | Closes the gap |
|---|---|---|---|---|
| `Value` / typed records (§3.1) | v0.2 §10.2, §25 | `ono_value::Value` (`ono-value/src/value.rs:39`); `docs/contracts/language.yaml` `types:` | complete | — |
| `Stream<T>` (§3.1) | v0.2 §11.1, §25; v0.4.1 Appendix E | `ono_pipeline::ValueStream` (`ono-pipeline/src/stream.rs:353`), an execution-layer stream, not a `Value` variant; `stream<…>` in every `docs/contracts/commands/*.yaml`, `docs/contracts/hardening/streaming*.yaml` | complete | — (#236 must not redefine it, §18.1) |
| renderer hints (§3.1, §5.4) | v0.2 §13.1, §27.3 | the schema contract: `identity`, `identity_fallback`, `default_view.columns`, field `unit` in `docs/contracts/schemas/*.v1.yaml`, read through `ono_value::SchemaRegistry` (`ono-value/src/schema.rs:682`) | partial — three presentation tables live in code beside it: the label table `ono_provider_api::label::declared_label` (`ono-provider-api/src/label.rs:41`), the schema-id switch in `ono-cli/src/sink.rs:123-314`, and the `ono.action-result/1` status → token map in `ono-render/src/value.rs:571-581` | #226 (ADR-1131) |
| presentation profiles (§3.1, §3.5) | v0.2 §13.1 (named, never defined), §4.6 | the TTY presentation profile of ADR-1128, derived in `ono-render`; today `ono_render::Presentation` (`ono-render/src/presentation.rs:17-28`) fuses sink, styling and colour, and `ono_render::View` (`ono-render/src/value.rs:34-45`) is the per-value family | partial | #228 (ADR-1128) |
| constrained view tree (§3.1, §3.3, §7) | v0.2 §31.27; ADR-0572, ADR-0722 | the contract `docs/contracts/kuang/contributions.v1.yaml` `view.components` (fourteen names); host side: **no typed tree** — the JSON is interpreted by string match in `ono-cli/src/kuang_views.rs:244-272`, while core output uses `ono_render::{Table, Layout, TreeNode}` (`ono-render/src/table.rs:201`, `ono-render/src/tree.rs:26`), a second, unrelated representation | partial | #227 (ADR-1130); the plugin path #237 |
| `ValueRef` (§3.1) | v0.2 §11.5, §14.1, §16.1; ADR-0006 | `ono_value::ValueRef` (`ono-value/src/error.rs:17`); `ObjectRef` is `ono_provider_api::ObjectRef` (`ono-provider-api/src/object.rs:214`). Neither is a result reference | complete | — |
| `HistoryEntry` (§3.1, §3.9, §16) | v0.2 §20.1; KUANG `history.query` record in `docs/contracts/kuang/protocol.v1.yaml` | `ono_history::Entry` (`ono-history/src/entry.rs:18`), to be named `HistoryEntry` (ADR-1132); no `ono.history-entry/1` schema; missing v0.2's context snapshot, result reference and mutation summary | partial | #233 (ADR-1132) |
| `ResultRef` (§3.1, §3.10, §17) | v0.2 §20.1, §20.2, §6.4; v0.4.1 §24; ADR-0009, ADR-0023, ADR-0033 | **absent as an identity**: a positional slot of `ono_history::ResultHistory` (`ono-history/src/results.rs:154`), addressed by `@-N` (`docs/contracts/grammar.ebnf` `current_value`) | absent | #233 (ADR-1132) |
| command and schema registries (§3.1, §12.2, §13.2) | v0.2 §27, §36 | `ono_command::CommandRegistry` (`ono-command/src/registry.rs:64`) over `docs/contracts/commands/*.yaml`; `ono_value::SchemaRegistry` (`ono-value/src/schema.rs:682`) over `docs/contracts/schemas/*.v1.yaml` | complete | — |
| context stack (§3.1, §3.8) | v0.2 §14.1; ADR-0023 | `ono_command::ContextFrame` / `FrameKind` (`ono-command/src/invoke.rs:27`, `:40`), held by `Session`; `docs/contracts/schemas/context.v1.yaml` | complete | — (projected by #231) |
| spatial place, trail, relationships (§3.1, §24) | v0.4 §20, §21; ADR-0175, ADR-1032 | the published `ono_cli::spatial::session::Standing` (`ono-cli/src/spatial/session.rs:945`) over the spatial session state; `docs/contracts/schemas/spatial-place.v1.yaml`, `navigation-step.v1.yaml`, `place-view.v1.yaml` | complete | — (projected by #231, #235) |
| observations, events, coverage, gaps (§3.1, §25) | v0.5 §4.6, §8.6; ADR-0623 | `ono_temporal_core::TemporalContext` (`ono-temporal-core/src/context.rs:22`) and its `prompt_marker()` (`:83-91`); `docs/contracts/schemas/temporal-context.v1.yaml` and the other `temporal-*.v1.yaml` | complete | — (projected by #231, #235) |
| change plan, risk, protection, recovery (§3.1, §23) | v0.6 §8, §10, §19; ADR-0806 | `ono-change-core` over `docs/contracts/change/*.yaml` and `docs/contracts/recovery/*.yaml`; rendered by `ono-change-render` | complete | — (projected by #235) |
| `PresentationDescriptor` (§3.2, §6) | none; its inputs are the renderer hints above | absent | absent | #226 (ADR-1131) |
| TTY presentation profile (§3.5, §4) | v0.2 §13.1 "presentation profiles" — ADR-1128 makes it their definition | absent as a value; `Presentation::choose` (`ono-render/src/presentation.rs:42-61`) decides at about twenty call sites | absent | #228 (ADR-1128) |
| terminal capability record (§20.1) | v0.4 §39; ADR-0166, ADR-0855, ADR-0861, ADR-0979 | absent: `TERM`, `NO_COLOR`, `COLUMNS`, the locale and `is_terminal()` are read where they are needed (appendix, part b) | absent | #228 (ADR-1128) |
| Prompt Surface (§3.6, §10, §11) | v0.2 §4.2; v0.4 §21; v0.5 §4.6; ADR-0175 | `ono_editor::Prompt` (`ono-editor/src/prompt.rs:21`) built by `ono_cli::repl::prompt_of` (`ono-cli/src/repl.rs:736`). A name for an existing owner, prose only, no new type | partial | #231 (ADR-1136) |
| Guidance Surface (§3.7, §13) | v0.6.1 §18 (completion documentation); v0.2 §15.2 | absent; the only transient region is the completion listing `ono_editor::Editor::frame` draws below the input (`ono-editor/src/editor.rs:307-319`, `ono-editor/src/frame.rs:91-160`), which the Guidance Surface replaces rather than joins | absent | #232 |
| theme tokens and semantic roles (§7.4, §9.3) | v0.2 §44; ADR-0332, ADR-0558 | `ono_render::Token` (`ono-render/src/theme.rs:41-66`) and `ono_render::Theme` (`:223`) | partial — no identity, risk, unknown or command/code token | #226 maps the roles, #230 draws them (ADR-1133) |
| completion candidate (§12.3) | v0.6.1 §17; ADR-0944, ADR-0945 | `ono_command::complete::Candidate` (`ono-command/src/complete.rs:65`) and `docs/contracts/schemas/completion.v1.yaml` (`ono.completion/1`) | partial — reshaped twice on the way to the editor, losing its kind: `ono_cli::repl::Offered` (`ono-cli/src/repl.rs:80`), `ono_editor::Completion` (`ono-editor/src/complete.rs:11`) | #232 (ADR-1137) |
| host view tree (§3.3, §7.3) | as "constrained view tree" | one typed host node enum in `ono-render` (ADR-1130) | absent | #227 |
| sanitiser (§32.1) | v0.2 §49; ADR-0015 → ADR-0245 T1, T2, T9 | `ono_render::sanitise` (`ono-render/src/theme.rs:345`) | partial — three other sanitisers beside it and sixteen render paths around it (appendix, parts c, d) | #229; the plugin path #237 |
| display-width and truncation helper (§15.3, §20.3, §10.6) | ADR-0073 | `ono_render`'s table module: `TRUNCATION_MARKER` and `shorten`/`take_cells` over `unicode-width` (`ono-render/src/table.rs:15`, `:727-754`) | partial — at least eight copies, three of them truncating invisibly, none grapheme-aware (appendix, part d) | #229 delivers the one helper; #228 owns the grapheme/width implementation and its §20.3 tests |
| null / unknown spelling (§14.3) | v0.2 §10.5 | `ono_render::Renderer::cell`: `Value::Null` → `null` with `ui.value.null` (`ono-render/src/value.rs:113-115`, `:587`) | partial — `unknown`, `""`, `—`, `-` and `<type>` elsewhere (appendix, part d) | #227 documents the unknown marker; #235 uses it |
| row / preview limit (§15.5, §15.6, §28.2) | v0.2 §30; ADR-0094 | the setting `render.table.max_rows` (`ono-cli/src/settings.rs:218`), applied as `Layout::max_rows` (`ono-render/src/table.rs:201-205`), noted as `... N more` (`:505`) | partial — the note does not say the omission is presentation-only, and it truncates redirected files too (`ono-cli/src/eval/native/result.rs:490-503`) | #227 (ADR-1129) |
| progress (§7.9, §18.3) | none (§7.9: only progress an operation already exposes) | absent as a live fact; v0.6 apply's post-hoc summary `ono_change_render::apply_progress` (`ono-change-render/src/progress.rs:93`) | absent | #236 |
| child terminal handoff (§19.4, §41.3) | v0.2 job control; ADR-0013, ADR-0956 | `ono_process::Terminal` (`ono-process/src/terminal.rs:61`; `remember_attributes`, `give_to`, `reclaim` at `:167-205`) and the editor's `RawMode`/`AlternateScreen` guards (`ono-editor/src/terminal.rs:207`, `:261`) | partial — only termios is restored; no recovery command | #236 |
| context inspection (§3.8) | v0.2 §14; v0.5 §4 | `get context` → `ono.context/1` (`docs/contracts/commands/meta.yaml`); `at`/`now`/`present` → `ono.temporal-context/1`; spatial `look`, `trail` | partial — no one surface spans spatial, temporal, plan and privilege; none is needed, but each stays independent of the prompt's formatting | #231 |
| diagnostics presentation (§26) | v0.2 §16; ADR-0006, ADR-0938 | `ono_cli::report::Reporter` (`ono-cli/src/report.rs:13`) over `ono_value::ErrorValue` (`ono-value/src/error.rs:93`) and `ono_parser::Diagnostic` (`ono-parser/src/diagnostic.rs:18`) | partial | #234 (severity: ADR-1135) |
| configuration domains and explicit controls (§4.6, §28, §39.1) | v0.2 §30; ADR-0010, ADR-0094, ADR-0456 | `ono_cli::settings::CATALOGUE` (`ono-cli/src/settings.rs:195`) and `docs/contracts/schemas/config-setting.v1.yaml`; flags in `ono-cli/src/invocation.rs` | partial — no `--plain`, `--no-color`, `--color=` and no `render.tty`/`render.color`/… keys | #228 (ADR-1129) |
| keymap (§21.3) | v0.2 §30 lists `keymap`; v0.4 `spatial.map.keys` | `ono_editor::Keymap` (`ono-editor/src/keymap.rs:99`), not configurable | partial | #232 (ADR-1129) |
| line editor (§10.4, §21.1) | v0.2 §4; ADR-0564 | `ono_editor::Editor` (`ono-editor/src/editor.rs:76`) | complete, with defects routed in part e | #230, #231, #232 |
| selection (§3.11) | v0.2 §13.5; ADR-0033, ADR-0050 | `Session.selection` (`ono-cli/src/session.rs:301`), set by `view` and the spatial picker | complete (semantics) | #230 keeps it unchanged |
| live in-place updates (§18.4) | v0.2 §18; ADR-0024, ADR-0034 | three copies of one repaint: `ono-cli/src/live.rs`, `ono-cli/src/context_jobs.rs`, `ono-cli/src/view.rs` | partial | #236 |
| presentation introspection and tracing (§5.8, §34, §39.2) | none | absent | absent | #238 |

Spellings that look like synonyms and are not: `ono_history::Entry` *is* `HistoryEntry` (ADR-1132
renames it in Rust); `Candidate` *is* the completion candidate (ADR-1137); the "TTY presentation
profile" *is* v0.2's "presentation profile" (ADR-1128); the "terminal capability" record is never
called a bare "capability", which already names provider and KUANG/11 capabilities (ADR-1128).

## Consequences

- #226, #228 and #229 start from the appendix, not from a fresh search; each closes its rows and
  says so in its ADR. A site the appendix missed is added by the increment that finds it, in its
  ADR, with the same `path:line` evidence.
- A v0.7 type whose name is not in the "Owner in the tree" column needs an ADR saying which row it
  belongs to; a type that answers to two rows is a synonym and §50 rejects it.
- Pre-existing defects outside every v0.7 issue are on `docs/STATE.md` → *Found during the v0.7
  Phase A audit*, not here.
- `xtask/tests/presentation_evidence.rs` holds `docs/ACCEPTANCE.md` §4.13, which cites this record
  in its first subsection.

## Alternatives considered

- **A crosswalk document outside `docs/adr/`.** Rejected: §0.3 makes an ADR the place an earlier
  contract is named canonical, and a second document would be a second place to look.
- **Letting each v0.7 issue find its own owners.** Rejected: that is how the tree came to have
  eight width functions and four sanitisers; Phase A exists to stop it (§48.1).

## Appendix — the inventory

Classes: **P** provider or library · **C** command implementation · **O** CLI orchestration ·
**D** domain renderer · **T** top-level CLI diagnostic. "Legitimate" means the site stays, for the
reason given, and the named issue only confirms it.

### a. ANSI, CSI or OSC emitted outside `ono-render` and `ono-editor`

| # | Site | Bytes | Class | Issue |
|---|---|---|---|---|
| A1 | `ono-cli/src/view.rs:153` | `ESC[nA ESC[0J`, with `Theme::default()` (`:84`) and a hard-coded `Presentation::Terminal` (`:107`, `:119`, `:126`, `:135`, `:141`, `:149`) | O | #236 (repaint through the host path); the theme and `NO_COLOR` half #228 |
| A2 | `ono-cli/src/live.rs:178`, `Presentation::Terminal` at `:171` | `ESC[nA ESC[0J` | O | #236 |
| A3 | `ono-cli/src/context_jobs.rs:163`, `Presentation::Terminal` at `:160` | `ESC[nA ESC[0J` | O | #236 |
| A4 | `ono-cli/src/spatial/interactive.rs:1090` | `\r ESC[J` (picker draw) | O | #236; its unsanitised rows are S3 (#229) |
| A5 | `ono-cli/src/spatial/interactive.rs:1099` | `ESC[nA \r` | O | #236 |
| A6 | `ono-cli/src/spatial/interactive.rs:1107` | `\r ESC[J` | O | #236 |
| A7 | `ono-cli/src/kuang_views.rs`: `theme.paint(…, Presentation::Terminal)` at `:269`, `:414`, `:501`, `:534`, `:631`, `:656`, `:659`, `:687`, `:740`, `:753`, `:780`; `fit`/`pad` over painted text at `:417`, `:692` | SGR, forced; fitting counts escape bytes | O | #237 |
| A8 | `ono-parser/src/parser/literals.rs:398` | the `\e` string escape → U+001B | language | legitimate: a user-authored literal; the value it makes is sanitised where it is rendered (#229 proves it) |
| — | full-screen frames written raw through `ono_editor::paint` (`ono-editor/src/terminal.rs:244-254`) by `ono-cli/src/kuang_views.rs`, `ono-cli/src/temporal/timeline_view.rs`, `ono-cli/src/spatial/interactive.rs` | frame text | O | #229 (S1, S2, S4), #237 |
| — | `ono-editor` (`crossterm` cursor, clear, alternate screen, `ESC[6n`) and `ono-render/src/theme.rs` (SGR) | — | owner | legitimate owners |

### b. Direct printing to stdout or stderr outside the output path

| Site | What | Class | Issue |
|---|---|---|---|
| `ono-remote/src/audit.rs:24-25` → `ono-protocol/src/audit.rs:222` | `AuditEvent::render()` to stderr, peer-influenced fields unescaped | P | #229 (S13); the audit-line forging half is already on the board as SEC-6 |
| `ono-remote/src/listener.rs` `diagnostic!` (TLS, handshake, serve errors) | error text | P | #229 (S12) |
| `ono-remote/src/agent.rs:277` | `error.render_full()` | P | #229 (S12) |
| `ono-recovery-zfs/src/render.rs` | a human text renderer inside a provider crate (dormant: nothing in the CLI calls it) | P | #226 — moved out of the provider or deleted (§40.2) |
| `ono-cli/src/builtin.rs:341`, `:367` | `println!` of `help here` and help pages, bypassing the sink | C | #227 (through the view tree); unsanitised plugin help is S14 (#229) |
| `ono-cli/src/builtin.rs:383-388` `print_safely` | sanitised per line, bypassing the sink | C | #227 |
| `ono-cli/src/context.rs:666` | `println!("linked …")` with the agent's target names | C | #229 (S10), #227 |
| `ono-cli/src/plugins.rs:283`, `:288`, `:376`, `:401` | load summaries with plugin-supplied ids | C | #229 (S9), #237 |
| `ono-cli/src/kuang_install.rs`, `ono-cli/src/kuang_permissions.rs` `diagnostic!` | install, consent and permission dialogue on stderr | C | legitimate as host-owned stderr dialogue (K11P); its render-time sanitising is S15 (#237) |
| `ono-cli/src/change/gates.rs:312-323` | `ask()`: plan id, risk, intent text, gate reasons | C | #229 (S11) |
| `ono-cli/src/change/lifecycle.rs:467-468`, `ono-cli/src/change/recovery.rs:485-492` | recovery blocks via `diagnostic!` at a fixed width 80 | C | #228 (the width), #227 |
| one-line notes: `ono-cli/src/spatial/movement.rs`, `spatial/find.rs`, `spatial/commands.rs`, `spatial/interactive.rs`, `session_provider.rs`, `session.rs`, `agent_links.rs`, `eval/native/mod.rs:503-510`, `eval/native/external.rs:208-226` | `diagnostic!` notes | C | legitimate: the stderr notice channel (ADR-1135); unsanitised ones close under #229 |
| `ono-cli/src/sink.rs`, `eval/native/result.rs`, `report.rs`, `repl.rs`, `live.rs`, `context_jobs.rs`, `view.rs`, `eval/native/drive.rs`, `eval/pipeline.rs` | the output path itself | O | legitimate owners, consolidated by #227 (sink), #234 (reporter), #231 (prompt, identity line), #236 (live, `fg`, `view`) |
| `ono-cli/src/main.rs` usage, `--version`, `--help`, `--complete`, agent startup summary | top-level diagnostics; `error.message()` printed unsanitised at `main.rs` (eight sites) | T | legitimate; the unsanitised messages are S12 (#229) |

### c. Ad hoc table or column layout for native values outside `ono-render`

| Site | Construct | Class | Issue |
|---|---|---|---|
| `ono-change-render/src/protection.rs` (coverage matrix), `plan.rs`, `verify.rs`, `symbols.rs`, `lib.rs` (own `fit`, own `display_width`), `collapsed.rs`, `impact.rs` | `{:<n$}` columns and display-width padding | D | #226 (layout from the descriptor); `fit` → the one helper of #229 |
| `ono-spatial-render/src/lib.rs`, `map.rs`, `view.rs` | `{:<N}` by char count; `fit`/`clip` with **no truncation marker** | D | #226; the invisible truncation #230 (§15.3) |
| `ono-temporal-render/src/hud.rs`, `lib.rs` (`fit` without marker, `pad` with `…`), `timeline.rs`, `changes.rs` | `{:<20}`, fixed field widths | D | #226; #230 |
| `ono-cli/src/spatial/interactive.rs:922`, `:978` | `{:<28} {:<12}`, `{:<16}` in the map overlay | O | #226 |
| `ono-spatial-query/src/resolve.rs:148-159` | `{:<28} {:<12}` picker row | P | #226 |
| `ono-cli/src/spatial/complete.rs:35` | `{insert:<24}` completion detail | O | #232 |
| `ono-cli/src/temporal/timeline_view.rs:320-356` | `{:<12}` event detail overlay | O | #226; unsanitised S4 (#229) |
| `ono-cli/src/kuang_views.rs` (own `fit`/`pad`/`wrap`, Unicode-only tree, graph, sparkline, gauge glyphs) | own layout, no ASCII fallback | O | #237 (onto the host tree of ADR-1130) |
| `ono-cli/src/change/render.rs:159-236` | own `fit` without marker, `fit_path` | O | #226; unsanitised S5 (#229) |
| `ono-command/src/help.rs`, `explain.rs` | `{:<24}` help and explain listings | C | #227 |
| `ono-recovery-zfs/src/render.rs:116-128` | `{:<14}` | P | #226 |
| `ono-value/src/provenance.rs:294` | `{key:<19}` provenance block | value model | #235 |
| `ono-value/src/error.rs` (`render_terse`/`render_full`) | causal chain indentation | value model | #234 |
| `ono-cli/src/report.rs:283-292` | caret under a parse error, by char count from a byte length | O | #234 (display width, §10.6) |

### d. Terminal-capability checks scattered through the tree — all #228

- **`is_terminal`:** `ono-cli/src/main.rs:244` (stdin → interactive; a fact the record takes as
  input), `main.rs` reporter construction (stderr), `repl.rs:471`, `:490`, `:500`, `:526-527`,
  `:720`, `sink.rs:32`, `view.rs:39`, `kuang_views.rs:78`, `context_jobs.rs:57`,
  `eval/native/foreground.rs:448`, `eval/native/segment.rs:55`, `eval/native/external.rs:257`,
  `explain.rs:229`, `session.rs:1323`, `spatial/prompt.rs:34-38` (`at_terminal`), and fourteen
  `Reporter::new(Presentation::choose(stderr, &[]))` sites (`context_jobs.rs:116`,
  `eval/native/drive.rs`, `eval/native/result.rs`, `eval/pipeline.rs`, `piped.rs`, `session.rs`,
  `change/plan.rs`, `change/lifecycle.rs` ×3, `spatial/live.rs`, `temporal/recorder.rs`,
  `temporal/views.rs`, `report.rs` `notice()`), which pass an **empty environment** and the default
  theme, so `NO_COLOR`, `TERM=dumb` and the user's theme are ignored for every note and failure
  reported from inside the evaluator. `eval/native/foreground.rs:89` (piped stdin bytes) and
  `ono-process/src/pty.rs`, `ono-process/src/terminal.rs` (job control) are not presentation and
  stay.
- **`NO_COLOR`:** `ono-render/src/presentation.rs:52-56`; `ono-cli/src/main.rs:271-296`, which
  passes `("NO_COLOR", "")` when the variable is absent, so the session reporter is **always**
  `Plain` on a terminal; `repl.rs:920`; `session.rs:2035-2045` (`presentation_environment`, no
  caller).
- **`TERM`:** `presentation.rs:57` (`dumb` or empty), `repl.rs:527` (`dumb` only), `sink.rs:360`
  (`dumb` only, process environment), `spatial/interactive.rs:192-194` (`terminal_is_dumb`, process
  environment) — four predicates, three rules, two environments.
- **`COLUMNS` and sizes:** `sink.rs:325-342` (`COLUMNS` wins, ADR-0979), `repl.rs:703-716`
  (terminal first, `COLUMNS` as fallback), `eval/native/result.rs:622` (`live_geometry`),
  `kuang_views.rs:83-86`, `temporal/timeline_view.rs:92`, `spatial/interactive.rs:216`
  (`unwrap_or((80, 24))` ×3), `ono-command/src/impls/convert.rs:24` (`REDIRECTED_WIDTH` 80), fixed
  80 in `change/lifecycle.rs:467` and `change/recovery.rs:489`.
- **Locale and charset:** `sink.rs:352-366` (`map_charset`), `change/render.rs:243-248`, Unicode-only
  `kuang_views.rs`, ASCII-only `ono-render` tree.
- **The cursor-position query:** `ono-editor/src/terminal.rs:154` (`cursor_column`, `ESC[6n`,
  crossterm's two-second wait), asked from `repl.rs:526-547` and `:604-610`; folded into the record
  (#228's comment of 2026-10-08).
- **Never read:** `LINES`, `COLORTERM`, `CLICOLOR`, `FORCE_COLOR`; colour is 256-indexed only
  (`ono-render/src/theme.rs:78-84`, `:199-201`).

### e. Render paths that bypass sanitisation — #229 unless marked

| # | Site | Untrusted text | Severity |
|---|---|---|---|
| S1 | `ono-cli/src/spatial/interactive.rs:939-985` `detail()` → `ono-spatial-render/src/view.rs` overlay → `ono_editor::paint` | object display names, scope, provider | high |
| S2 | `ono-cli/src/spatial/interactive.rs:918-937` `beyond()` | place names and paths | high |
| S3 | `ono-cli/src/spatial/interactive.rs:1086-1101` `draw_picker` | candidate rows and the typed selector | high |
| S4 | `ono-cli/src/temporal/timeline_view.rs:320-356` event detail overlay | event subject, kind, source, scope | high |
| S5 | `ono-cli/src/change/render.rs:159-205` → `sink.rs:219-221` | path, mount point, source, object | high |
| S6 | `ono-cli/src/kuang_views.rs:374-378` table headers from plugin JSON keys → unpainted `Layout::render` | plugin-supplied keys | high — **#237** |
| S7 | `ono-render/src/value.rs:372-377` map headers on the unpainted path used by `format table` (`ono-command/src/impls/convert.rs:338`) | map keys from `from json/yaml/csv` | medium |
| S8 | `ono-render/src/tree.rs:149-154` unstyled `render()` | caller-supplied labels | low |
| S9 | `ono-cli/src/plugins.rs:283-411` | plugin ids, command ids, target names | medium (#237 confirms the plugin side) |
| S10 | `ono-cli/src/context.rs:666-675` | the remote agent's target names | medium |
| S11 | `ono-cli/src/change/gates.rs:312-323` | plan intent text, gate reasons | medium |
| S12 | `ono-cli/src/main.rs` `error.message()` ×8; `ono-remote/src/listener.rs`; `ono-remote/src/agent.rs:277` | error messages quoting peer, protocol or path text | medium |
| S13 | `ono-remote/src/audit.rs:24-25` / `ono-protocol/src/audit.rs:222` | peer label, requested capability, source address | medium (SEC-6 on the board) |
| S14 | `ono-cli/src/builtin.rs:341`, `:367` | help text, including contributed help | low |
| S15 | `ono-cli/src/kuang_install.rs`, `ono-cli/src/kuang_permissions.rs` | manifest name, version, reference | low — **#237** |
| S16 | serialised output (`ono-cli/src/eval/native/result.rs:160-176`, `:504-509`), `format` strings, the adapter's raw fallback (`ono-cli/src/eval/native/mod.rs:600-608`) | any `String` or `Bytes` value | by design an explicit byte boundary (v0.7 §19.1, §27); #229 decides whether a terminal sink checks it or records it as an accepted risk |

Beside the paths: `ono_render::sanitise` does not cover Unicode format characters (bidi overrides
U+202A–U+202E, U+2066–U+2069, zero-width U+200B–U+200D, U+FEFF) or U+2028/U+2029 (#229); and three
sanitisers duplicate it — `ono_kuang_protocol::sanitize` (`ono-kuang-protocol/src/permission.rs`,
strips CSI and leaves an OSC payload visible), `kuang_views::clean` (`ono-cli/src/kuang_views.rs:277`,
controls to spaces), `ono_editor::frame::display_char` (`ono-editor/src/frame.rs:68-82`) — #229, with
the protocol's stored-text stripping allowed to stay (#237).

### f. Duplicates and near-duplicates

| Concept | Copies | Issue |
|---|---|---|
| table layouter | `ono_render::Layout`; `kuang_views` key-value and split; the change coverage matrix; spatial and temporal label columns; `ono-recovery-zfs` render; `ono-command` help | #226 |
| tree drawer | `ono-render/src/tree.rs` (`+--`); `ono-render/src/value.rs` `hierarchy` (`:208-285`); `kuang_views` (`├─`); `ono-spatial-render/src/map.rs` (charset-switched) | #227 (one tree node, ADR-1130) |
| width / fit / truncation | `ono_render` `shorten`; `ono-change-render` `fit`; `ono-spatial-render` `fit`, `view::clip`; `ono-temporal-render` `fit`, `pad`; `kuang_views::fit`; `change/render.rs::fit`; `timeline_view::clip`; `report::window` — three markers (`...`, `…`, none) | #229 (one helper, one marker); #230 (visible marking) |
| display-width measure | `unicode-width` separately in `ono-render`, `ono-change-render`, `ono-editor`; `chars().count()` elsewhere; no grapheme segmentation anywhere | #228 |
| sanitiser | four (part e) | #229 |
| colour/plain decision | `Presentation::choose` at about twenty sites with three input conventions; hard-coded `Presentation::Terminal` at more than twenty | #228 |
| "is it a terminal / is it dumb" | `Presentation::choose`, `spatial::at_terminal`, `terminal_is_dumb`, `map_charset`, the cursor-query rule, per-site `is_terminal()` | #228 |
| width source | `sink::terminal_width`, `repl::terminal_width`, `live_geometry`, three `unwrap_or((80, 24))`, `REDIRECTED_WIDTH`, two fixed 80s | #228 |
| charset enum | `ono_spatial_render::Charset`, `ono_change_render::Charset` | #228 (the record's Unicode level) |
| null / unknown spelling | `null` (`ono-render`); `unknown` (`ono-temporal-render/src/lib.rs`, `ono-change-render/src/assets.rs`, `change/render.rs`); `""` (`kuang_views.rs:362`); `—` (`ono-spatial-render/src/view.rs`); `-` (`ono-protocol/src/audit.rs`); `<type>` (`report.rs`) | #227 (one documented spelling per meaning); #235, #237 adopt it |
| error renderer | `Layout::render_error` (`ono-render/src/table.rs:317-342`, no production caller); `Reporter::error`; `ErrorValue::render_terse`/`render_full`; `diagnostic!` with `message()` | #234 |
| environment projection | `repl::environment_pairs`, `Session::presentation_environment` (no caller), `main.rs::start` inline, five "collect the session environment" copies | #228 |
| timestamp formatting | `Renderer::timestamp` (system zone); `ono-temporal-render` at a fixed offset computed at "now" (`sink.rs`) | #235 |
| in-place repaint | `view.rs`, `live.rs`, `context_jobs.rs`, the spatial picker, the editor's `Renderer` | #236 |
| completion candidate | `Candidate` → `Offered` → `Completion` | #232 (ADR-1137) |
| history recall and reverse search | the editor over a `Vec<String>` (`ono-editor/src/editor.rs:543-617`) and `ono_history::Cursor` / `History::search_before`, which only tests call | #233 |
| reporter construction | sixteen `Reporter::new(…)` copies (part d) | #228 (the presentation), #234 (one session reporter) |

### g. Defects inside a v0.7 issue's scope, found by the audit

These are not on `docs/STATE.md`: the issue named owns them.

| Defect | Evidence | Issue |
|---|---|---|
| The prompt and editor frames go to stdout whenever stdin is a terminal, so `ono > file` and `TERM=dumb` receive cursor-movement CSI from `Renderer::draw` | `ono-cli/src/repl.rs:523`; `ono-editor/src/terminal.rs:341-365`; `ono-cli/src/main.rs:244` | #228 |
| The session reporter is always `Plain` on a terminal | `ono-cli/src/main.rs:271-296` | #228 |
| No `--plain`, `--no-color`, `--color=`; no `render.tty`, `render.color`, `render.unicode`, `render.density`, `render.progress`, `completion.guidance` | `ono-cli/src/invocation.rs`; `ono-cli/src/settings.rs:195-742` | #228 |
| No bracketed paste: a pasted newline is Enter | `ono-editor/src/terminal.rs:24-73` | #228 |
| Unused `Presentation::Script`, `allows_interaction`, `must_be_deterministic` | `ono-render/src/presentation.rs:27`, `:92-101` | #228 (ADR-1128) |
| `Renderer::at` (relative timestamps) has no production caller | `ono-render/src/value.rs` | #230 decides |
| A completion listing has no row cap; one taller than the screen breaks relative repainting (suspected) | `ono-editor/src/frame.rs:91-125`; `ono-editor/src/terminal.rs:341-365` | #232 |
| Escape is unbound, so nothing dismisses a listing | `ono-editor/src/keymap.rs` | #232 |
| On Enter the frame passed to `finish` is built after the buffer and listing are cleared, so a visible listing or the rows below the cursor of a multiline command can be overwritten (suspected) | `ono-cli/src/repl.rs:618-621` | #232 (clean clear on commit), #230 |
| The line editor discards resize events; repainting after a shrink uses the old wrapping (suspected) | `ono-editor/src/terminal.rs:65-73` | #230 |
| Every Tab plans the upstream pipeline; provider completion has no cancellation | `ono-cli/src/repl.rs:134-179`; `ono-cli/src/complete.rs:176-196` | #232 |
| `@-N` past retention: a pipeline source fails `resolve.target_not_found` with "nothing has produced any yet"; inside a stage it answers `null` | `ono-cli/src/eval/expression.rs:146-160`; `ono-command/src/expr.rs:233` | #233 (ADR-1132) |
| History open and flush failures are silent, against the crate's own contract | `ono-cli/src/repl.rs:929-935`, `:573`; `ono-history/src/store.rs:15-17` | #233 (§45.6) |
| History lines carry no format version; the history policy is not configurable | `ono-history/src/entry.rs:24-41`; `ono-cli/src/repl.rs:935` | #233 |
| A poisoned temporal lock makes the prompt claim the present | `ono-cli/src/temporal/session.rs:400-409` | #231 (ADR-1136) |
| `[PAST]` is painted with the privilege token; the HUD has two producers that can say `[PAST]` without the coverage rule | `ono-cli/src/repl.rs:798`; `ono-temporal-render/src/hud.rs:32`, `:79-84` | #231; #235 for the HUD |
| Native background jobs are not counted in the prompt's `+N` | `ono-cli/src/repl.rs:801-804`; `ono-cli/src/session.rs:1549` | #231 |
| The caret under a parse error is placed by char count from a byte length; the cause chain and target of an error are not printed | `ono-cli/src/report.rs:283-292`, `:54-96`; `ono-core/src/span.rs:98-109` | #234 |
| `view` cannot be left with Ctrl-C, writes `\n` in raw mode (staircase suspected) and ignores the theme and `NO_COLOR` | `ono-cli/src/view.rs:176`, `:90`, `:84` | #236 (the repaint), #228 (the colour) |
| Only termios is restored after a child; no terminal recovery command exists | `ono-process/src/terminal.rs:191-205`; `ono-cli/src/resolve.rs:60-62` | #236 |
| The row-limit note truncates redirected files and does not say it is presentation-only | `ono-cli/src/eval/native/result.rs:490-503`; `ono-render/src/table.rs:505` | #227 |
| Domain views never receive the theme or the presentation, so they are uncoloured and unmarked on every terminal | `ono-cli/src/sink.rs:171-314` | #226, #230 |
| A KUANG/11 `Timeline` component is accepted and renders nothing | `ono-cli/src/kuang_views.rs:271` | #237 (onto ADR-1130's node) |
