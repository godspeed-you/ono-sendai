# ADR-1450: Every concept v0.8 touches has one owner — the crosswalk and the terminal-owner inventory

- Status: accepted
- Date: 2026-12-05
- Spec refs: v0.8 §0.2, §0.3, §0.6, §3, §4.4, §14.6, §42, §43, §46.2, §47; ADR-1127, ADR-1130
- Decided by: agent (autonomous)

## Context

v0.8 exists to replace several private full-screen implementations with one shared host and to
compose views Ono already has, without a workspace vocabulary of its own (§0.2, §0.3, §4.4).
Issue #240 asks, before any host code, for a list of every current terminal owner, the issue that
migrates it, and a map from every Deck concept to the owner an earlier release already defined.
ADR-1127 is the same map for v0.7; this record extends it and names only what v0.8 adds or moves.

## Decision

The crosswalk and the inventory below are the map of the tranche. A v0.8 change that needs a
concept uses the owner named here; a concept that is absent names the issue and ADR that create
it. None of `DeckValue`, `WorkspaceResult`, `WorkspaceHistory`, `SessionEntry`,
`WorkspaceSelection`, `PresentationSelection`, `DeckSelection`, `DeckContext`, `WorkspaceContext`,
`DeckStream`, `Live<T>`, `DeckObservation`, `DeckGap`, `DeckResult` or `DeckWidgetTree` is a
concept of this tree (§0.2, §46.2); `xtask/tests/deck_evidence.rs` refuses them in the sources.

### The crosswalk

| Concept (v0.8) | Canonical earlier contract | Owner in the tree | Status | Closes the gap |
|---|---|---|---|---|
| Deck (§3.1) | none — a presentation, not a mode (§1.2) | the `deck` tier of `ono-cli` (`crates/ono-cli/src/deck/`) | absent | #244 (ADR-1453, ADR-1454) |
| Deck host (§3.2, §43.1) | none | the Deck's host thread over `ono-view-host` (ADR-1452, ADR-1455) | absent | #244 |
| generic full-screen host (§4.4, §42) | none; four private loops today (inventory) | the crate `ono-view-host` (ADR-1452) | absent | #242 |
| terminal lease (§3.8, §14, §43.3) | v0.2 job control; ADR-0013, ADR-0956, ADR-1189 | `ono_editor::lease` (ADR-1451) for the presentation modes; `ono_process::Terminal` keeps the foreground group (§17.1) | absent | #241 |
| terminal capability record (§13.1) | v0.7 §20.1; ADR-1128 | `ono_render::TerminalCapabilities` (`crates/ono-render/src/terminal.rs`), `ono_cli::terminal` | complete | — (the Deck reads it; §13.1 forbids a second probe) |
| sanitiser (§18.6, §30.1) | v0.7 §32.1; ADR-1149, ADR-1150, ADR-1155 | `ono_render::sanitise` (`crates/ono-render/src/sanitise.rs`) | complete | — (every host cell passes it, #242) |
| display width (§19.5) | v0.7 §20.3 | `ono_render::width` (`crates/ono-render/src/width.rs`) | complete | — (the host cell buffer uses it, #242) |
| constrained view tree (§4.2) | v0.2 §31.27; v0.7 §7; ADR-1130 | `ono_render::Node` (`crates/ono-render/src/view_tree.rs`) | complete | — (the host mounts it, #242) |
| view lifecycle (§4.3) | v0.2 view lifecycle; KUANG `MountedView` open/submit/close | absent on the host side; the KUANG/11 side is `ono_kuang_supervisor::view::{ViewHost, MountedView}` | absent | #242 delivers `created → mounted → focused ↔ background → closed` in `ono-view-host` |
| primary view (§3.3, §43.2) | — a host slot, not a type (§3.3) | a slot of the Deck host holding a view handle and a `ResultRef` | absent | #244 |
| auxiliary view (§3.4, §8) | — one slot | a slot of the Deck host holding one of five projections | absent | #246 |
| transient view (§25) | v0.2 `CommandPalette`, `ObjectPicker` nodes | `Option<ViewHandle>` of the Deck host | absent | #247 |
| command surface (§3.5, §9) | v0.2 §4; ADR-0564 | `ono_editor::Editor` (`crates/ono-editor/src/editor.rs`), embedded unchanged | complete | — (#244 embeds it) |
| status line (§3.6, §26) | v0.2 `StatusLine` node; v0.7 §7.2 | `ono_render::Node::StatusLine` | complete | — (#244 composes it) |
| focus (§3.7, §10) | none — ephemeral presentation state | a field of the Deck host | absent | #245 (ADR-1456) |
| keymap (§10.3, §35.3) | v0.7 §21.3; ADR-1129 | `ono_editor::Keymap` (`crates/ono-editor/src/keymap.rs`); host actions are a table beside it (ADR-1456) | partial — no function keys | #245 |
| selection (§3.9, §7.4) | v0.2 §13.5; ADR-0033 | `TableNode::selected` (view-private) and `Session.selection` (set only by an explicit pick) | complete | — (#247 keeps it) |
| `HistoryEntry` (§12.1) | v0.7 §16; ADR-1132 | `ono_history::HistoryEntry` (`crates/ono-history/src/entry.rs`), `History::entries` (`store.rs`) | complete | — (#246 reads it) |
| `ResultRef` (§7.1, §12.2) | v0.7 §17; ADR-1132 | `ono_history::ResultRef`, `ResultHistory::resolve` (`crates/ono-history/src/results.rs`) | complete | — (#244, #246) |
| context stack (§8.2, §11) | v0.2 §14.1; ADR-0023 | `Session::frames()` (`crates/ono-cli/src/session.rs`), `ono_command::FrameKind` | complete | — (#246 projects it) |
| prompt context (§8.2) | v0.7 §10; ADR-1136 | `ono_cli::repl::prompt_of` / `prompt_segments` | complete | — (the Deck's command surface uses it unchanged) |
| job control (§8.5, §17) | v0.2 §18; ADR-0956, ADR-0958 | `ono_process::Executor` (`jobs`, `foreground`, `background`), `Session::native_jobs` | complete | — (#246 projects, #248 hands off) |
| child terminal handoff (§16) | v0.7 §41.3; ADR-1189 | `ono_process::Terminal::{give_to, reclaim}` and `take_handover`; the lease transitions of ADR-1451 around them | partial — post-hoc restoration only | #248 |
| live stream (§20) | v0.2 §11.1, §18; ADR-0024 | `ono_pipeline::ValueStream`; the live region `ono_cli::live::Region` | complete (semantics) | — (#249 mounts its frames) |
| spatial map (§21) | v0.4 §29; ADR-0175 | `ono_cli::spatial::interactive::run_map_view` over `ono_spatial_render` | complete (semantics) | #243 moves its terminal handling onto the host |
| timeline (§22) | v0.5; ADR-0623 | `ono_cli::temporal::timeline_view` | complete (semantics) | #243 |
| change plan, risk, protection, recovery (§23) | v0.6 §8, §10, §19 | `ono-change-core`, rendered by `ono-change-render` | complete | — (#249 mounts, never reinterprets) |
| KUANG/11 view contribution (§24) | v0.2 §31.27; ADR-0572, ADR-1130 | `ono_cli::kuang_views::ShellViews` over `ViewHost`/`MountedView` | complete (semantics) | #243 (terminal), #250 (primary slot) |
| debug trace and host dump (§36) | v0.7 §34; ADR-1266, ADR-1268 (introspection, tracing) | the existing presentation tracing; the host dump is a field set of the Deck host | partial | #251 |
| configuration (§35) | v0.2 §30; `ono_cli::settings::CATALOGUE` | new `deck.*` keys in the same catalogue | absent | #244 (ADR-1454) |

### The terminal-owner inventory (at `93794fb7`)

| # | Component | Acquires | Releases | Duplicates | Migrated by |
|---|---|---|---|---|---|
| T1 | line editor, `ono_cli::repl::read_line` (`crates/ono-cli/src/repl.rs`) | `RawMode`, `BracketedPaste` (`ono-editor/src/terminal.rs`) | on submit or end of input | — | #241 (through the lease, inline) |
| T2 | `view` browser, `ono_cli::view::browse` (`crates/ono-cli/src/view.rs`) | `RawMode` (inline, no alternate screen) | on pick, Esc or Ctrl-C | inline redraw of its own | #241 (lease); #247 (in the Deck) |
| T3 | spatial picker, `spatial::interactive::pick` | `RawMode` (inline) | on pick | inline redraw of its own | #241, #243 |
| T4 | spatial map, `spatial::interactive::run_map_view` | `RawMode` + `AlternateScreen` | on close | full-screen loop: paint, `read_event_timeout`, resize | #243 |
| T5 | timeline, `temporal::timeline_view::{open, drive}` | `RawMode` + `AlternateScreen` (or the map's, through `drive`) | on close | the same full-screen loop | #243 |
| T6 | KUANG/11 views, `kuang_views::serve` (thread `kuang-view`) | `RawMode` + `AlternateScreen` | on close | the same full-screen loop | #243, #250 |
| T7 | live region, `ono_cli::live::Region`; `watch`, `fg` of a native job | cooked mode; cursor-up and erase only | — | inline repaint (three copies, ADR-1127 A1–A3, consolidated by #236) | #249 (frames into the Deck) |
| T8 | progress line, `ono_cli::progress` | stderr `\r…\e[K` | `suspend_for_child` | — | #248 (status in the Deck) |
| T9 | foreground external programs, `ono_process::Executor::{start_foreground, foreground}` | `tcsetpgrp` (`Terminal::give_to`) | `Terminal::reclaim` + post-hoc `restore_after_child` | termios saved here, in crossterm's static, in `shutdown::STARTUP_ATTRIBUTES` and in the pty relay | #248 (lease transition around it) |
| T10 | pty relay, `ono_process::pty::relay` | private `RawMode` (`cfmakeraw`) | Drop | a fourth termios save | legitimate: test-only (`Executor::run_pty` has no production caller); stays outside the lease, recorded here |
| T11 | signal exit and `set terminal sane`, `ono_cli::shutdown` | — | writes `modes_to_release()` on SIGHUP/SIGTERM | the release bytes | #241 (the lease's release is the one path) |

Suspension: the shell ignores `SIGTSTP` (`ono_process::install_shell_signals`), and no view
handles `SIGCONT`. Panics: `panic = "unwind"` lets the guards restore on unwind; no panic hook
restores the terminal. Both are #241's (skeleton) and #248's (Deck) to close.

## Consequences

- #241–#251 cite a row here instead of re-deriving the owner. A box of `docs/ACCEPTANCE.md` §4.14
  that names a concept spells it as this table does.
- The inventory is the measure of #243's gate: after it, only the lease acquires raw mode, the
  alternate screen, the cursor and bracketed paste (T10 excepted, as stated), which
  `xtask/tests/deck_evidence.rs` checks in the sources.

## Alternatives considered

- Amend ADR-1127. Rejected: accepted ADRs are not edited (AGENTS.md §8); v0.8 adds rows rather
  than changing v0.7's.
