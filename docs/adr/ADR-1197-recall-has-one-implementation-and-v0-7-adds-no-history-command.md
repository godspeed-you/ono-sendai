# ADR-1197: Recall has one implementation, and v0.7 adds no `history` command

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariants 15, 23, §16.4, §16.6, §46.5; v0.2 §20.2; v0.8 §12.1
- Issues: #233
- Decided by: agent (autonomous)
- Builds on: ADR-1132 (Consequences: `Cursor` and `search_before` "are either the editor's recall or
  are removed — one implementation"), ADR-1127 (appendix part f), ADR-0564

## Context

Previous/next recall and reverse search live in `ono-editor` (`Editor::set_history`, Up/Down,
Ctrl-Up/Ctrl-Down, Ctrl-R), fed from `History::entries()` at startup and `push_history` after each
line. `ono_history::Cursor`, `Direction` and `History::search_before` implement the same walks a
second time and are called only by `ono-history`'s own tests. §16.4 requires conventional recall to
keep working without a TUI; §2 invariant 15's logic — one owner per concept — applies to the walk
as much as to the record.

v0.2 §20.2 sketches `history --results` as a "potential interaction", and v0.8 §12.1 expects a
`history` auxiliary view. No verb, target or command contract for history exists.

## Decision

1. **The editor's recall is the one implementation.** `Cursor`, `Direction` and `search_before`
   are removed from `ono-history`: first their unit tests, which assert a walk no product path
   takes (a `test` commit naming the editor and PTY tests that cover the behaviour), then the code
   (a `refactor` with no test change).
2. **A PTY regression test proves recall and reverse search at a plain terminal**:
   `crates/ono-cli/tests/history_pty.rs::should_recall_and_search_history_at_a_plain_terminal`,
   with case `540-history-recall-and-search` in the container — Up recalls, Ctrl-R finds, and the
   entries survive a restart through the history file.
3. **v0.7 adds no `history` command.** None of #233's criteria needs one: a reference is reached by
   `@-N`, its state is reported by the errors of ADR-1192 and the footer of ADR-1196, and §2
   invariant 23 forbids adding surface because a future release might use it. v0.8 decides the
   spelling of its history view against `docs/contracts/verbs.yaml` when it builds it.
4. **Re-execution stays explicit** (§16.6): recall puts text on the line and the user submits it;
   nothing in this tranche re-runs a command or replays a mutation.

## Consequences

- `ono-history` owns the record and the result references; `ono-editor` owns the walk.
- v0.8 starts from a `HistoryEntry` it can list and a `ResultRef` it can name, and adds its view.

## Alternatives considered

- **Wire the editor to `ono_history::Cursor`.** Rejected: the editor's walk carries the anchored
  prefix, the unanchored Ctrl-Up walk and the incremental search state the cursor lacks; moving
  them is churn with no behaviour gained.
- **`get history` now.** Rejected for v0.7 as above; nothing about it is blocked by deferring it.
