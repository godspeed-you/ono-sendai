# ADR-1202: The Guidance Surface is the second Tab's region, bounded, navigable and transient

- Status: superseded by ADR-1206 (in part: decision 3's region of a third, at most 12 rows, and "up to four facts" — five since), ADR-1209 (in part: decision 2's `mutation` fact read from `verbs.yaml`) and ADR-1228 (in part: decision 5's narrowing of the set in hand after Backspace and over a partial set)
- Date: 2026-11-30
- Spec refs: v0.7 §3.7, §10.1, §10.5, §12.4–§12.6, §13.1–§13.5, §21.1–§21.3, §22.2, §23.2–§23.4,
  §30.2, §40.4, §40.5, §41.2, §44.1–§44.5
- Issues: #232
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-1137 / ADR-1201 (the candidate), ADR-0944 (the partial-set
  marker), ADR-0564 (the editor's history keys), ADR-1129 / ADR-1142 (`completion.guidance`),
  ADR-0945 (one completion pipeline behind Tab and `ono --complete`)

## Context

v0.7 §3.7 and §13 ask for a transient, bounded region while a command is edited, showing
candidates with their kind and type, the synopsis and missing required arguments, input and output
types and the mutation facts metadata establishes — without a second keymap (§21.3), without
ceremony for a user who knows the command (§44.5), without a modal state (§44.3), and without
per-keystroke cost that breaks §30.2. The only transient region was v0.6's completion listing:
unbounded (a set taller than the screen broke the editor's relative repaint), not navigable, and
dismissed only by an edit, since Escape was bound to nothing.

## Decision

1. **The region appears where the listing did** — on the second Tab (or at once for a v0.4 §9.4
   discovery listing) — and never while merely typing: §10.1 and §44.2 keep a routine line quiet,
   and asking is what Tab already means. With `completion.guidance` off (or a terminal the profile
   gives no guidance) the v0.6 listing is drawn instead; the candidates are the same (ADR-1137).
2. **What it shows**: up to four facts above the candidates, each a labelled word so colour is
   never the only signal — `usage` (the synopsis `help` prints), `types` (`input → output` as the
   contract declares them), `mutation` (`yes`/`no` from `verbs.yaml`, with the command's
   confirmation policy and a package's own declared risk), `missing` (only what the contract
   requires: an input that cannot be null at a pipeline head, `--confirm` under an every-run
   policy) and `more` (`help <command> · explain <line> · inspect <value>`, §13.5); then one row per
   candidate: its display, kind, declared type and doc. A program nothing describes gets one fact,
   that it is opaque, and no synopsis or type (§13.4). Nothing is inferred from a verb's name.
   A mutation and a missing requirement are painted with the theme's warning role; no fact asks a
   question, and no command gains a confirmation (§23.4).
3. **Bounded and paged**: the region takes a third of the terminal's height, at least 3 and at most
   12 rows, facts at most half of it; a larger set is paged inside it with a `first-last of total`
   footer, and a partial set ends with ADR-0944's `…` (§12.6, §47 "Height").
4. **Keys, all in the one keymap** (§21.3): Tab highlights the next candidate and Shift-Tab the
   previous, Page Down and Page Up turn the page, **Enter on a highlighted candidate inserts it and
   runs nothing** (explicit accept), Escape (`EditAction::Dismiss`) hides the region and edits
   nothing, Ctrl-C keeps its cancel-input meaning. Every key is a binding a configuration can move.
   With no candidate highlighted, Enter commits the line as always — no ceremony (§44.5).
5. **Typing stays primary** (§21.2): a character that keeps the word narrows the candidates already
   in hand, without asking the completer again — so no pipeline is planned and no provider asked
   per keystroke (§30.2) — and a key that leaves the word, or a line that changed before it, makes
   the guidance stale and hides it (§40.5, §41.2). A stale candidate is never shown for newer text.
6. **It holds no semantics** (§41.2): the candidates and facts are the completer's; the editor
   keeps only the highlight and the page.
7. **The commit boundary** (§10.5): on Enter the committed line is drawn once more, whole, with
   nothing transient below it, before the output starts — so neither the region nor v0.6's listing
   is left in scrollback, and the rows of a wrapped or multiline command after the cursor are kept
   (ADR-1200's `prompt_context.rs` test, `guidance_pty.rs`).

## Consequences

- `crates/ono-editor/tests/guidance.rs` and `keymap.rs` hold the editor's half;
  `crates/ono-cli/tests/guidance_pty.rs` and `guidance.rs` hold the terminal's.
- `EditAction` gains `Dismiss`, `CompletePrevious`, `GuidancePageUp`, `GuidancePageDown`; Page Up
  and Page Down do nothing while no guidance is shown, as before.

## Alternatives considered

- **Guidance on every keystroke.** Rejected: it fills the screen for a user who did not ask
  (§44.2, §44.5) and makes every keystroke a completion — the latency §30.2 warns about.
- **Up and Down to navigate.** Rejected: they are history keys (ADR-0564), and §21.1 keeps them.
- **A confirmation for mutating commands while guidance is on.** Forbidden by §23.4.
