# ADR-1456: Deck focus, keys and host actions

- Status: accepted; decision 4's Left/Right superseded by ADR-1465
- Date: 2026-12-05
- Spec refs: v0.8 §2 invariants 4, 16, 18, §3.7, §7.4, §9.3, §10, §11, §12.3, §25.3, §29.1, §29.6, §35.3; v0.7 §21.3; ADR-1129, ADR-1455
- Decided by: agent (autonomous)

## Context

§10.3 leaves the default bindings open until PTY testing establishes a conflict-minimal set. The
editor's keymap (`ono_editor::Keymap::emacs`) already binds most Ctrl letters, Alt-B/F/D/Y/U/L/C,
Alt-Enter, the arrows, Home/End, PageUp/PageDown, Tab and Esc, and it cannot name a function key.
tmux claims Ctrl-B, GNU screen Ctrl-A; desktop terminals may claim F1, F10 and F11. Ctrl-C, Ctrl-D,
Ctrl-Z and Tab keep their shell meaning (§10.4).

## Decision

1. **Focus** is one of `command`, `primary`, `auxiliary` (when visible), `transient` (when open)
   — a field of the host, never semantic state (§3.7). The command surface has it at start and
   after every command (§10.2). The focused surface is marked by text, not only by colour: its title
   carries `[focus]` (ASCII and Unicode alike) and its frame is drawn bold where colour is on
   (§29.6).
2. **Every host action has a function key and an Alt-letter twin**, so a terminal or multiplexer
   that claims one leaves the other:

   | Action | Keys | Notes |
   |---|---|---|
   | Help for the command being typed or the focused view, in the auxiliary slot | F1, Alt-H | never runs a command |
   | Next auxiliary view (context → history → help → jobs → provenance → hidden) | F2, Alt-V | |
   | Show the terminal's normal screen until the next key | F4, Alt-S | what handed-off programs printed (ADR-1455) |
   | Next focus (command → primary → auxiliary) | F6, Alt-O | |
   | Leave the Deck, continue this session in the normal shell | F10, Alt-Q | never exits the shell |
   | Back to command | Esc in a view; Ctrl-G anywhere | the escape hatch (§10.5); Ctrl-G is reserved, Esc is first offered to an open transient view, which it closes |
   | Full redraw | Ctrl-L | discards the cell cache (§33.3) |

3. **Dispatch order** (§10.6): (1) recovery actions a view can never intercept — Ctrl-L, Ctrl-G, the
   focus keys and *leave*; (2) an open transient view; (3) the
   focused surface — the editor with its unchanged keymap, or the focused view; (4) the host actions
   of the table not consumed by the surface; (5) anything else is dropped. When the command surface
   has focus, every key the editor binds is the editor's, Tab and Esc included (§10.4).
4. **Keys in a primary or auxiliary view** move a view-private cursor or scroll: Up, Down,
   PageUp, PageDown, Home, End, and Left/Right for wide tables. They never execute, query, enter or
   reference anything (§7.4, §11.1). Explicit actions are named on the screen where they apply:
   Enter shows the selected row's fields (*Details*), from the value the view already holds, without
   a provider call; `i` *inserts* a reference to the selected row or the history entry's command
   text into the draft, which the user still has to run (§11.4, §12.3); Enter on a history entry
   reopens its retained result (§12.2). There is no implicit rerun.
5. **Pasted text** goes to the editor only when it has focus; into a view it is dropped with a
   notice (§10.7).
6. **Hints derive from this table.** The status line's key hints and the help view's key list are
   generated from the same table the dispatcher reads, so they cannot drift (owner direction §3.1);
   a hint never promises an action the current state does not offer (Ctrl-D is not shown as
   *exit* while the draft is not empty).
7. The table is a data table beside `ono_editor::Keymap`; v0.8 adds no key configuration format
   (§35.3). The editor gains the function keys F1–F12 in `ono_editor::KeyCode`, which it does not
   bind.

## Consequences

- PTY tests drive every binding in its F-key and Alt form, inside tmux where CI permits.
- Spatial navigation keeps its own words (`enter`, `back`, …) and the map's own keys; no Deck key
  has a spatial meaning (§11.3).

## Alternatives considered

- Tab to cycle panes. Rejected by §10.4.
- A prefix key (tmux style). Rejected: it collides with the multiplexers the Deck must run inside
  (§13.5) and hides the actions behind a mode.
