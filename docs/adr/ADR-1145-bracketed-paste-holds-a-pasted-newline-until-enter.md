# ADR-1145: Bracketed paste holds a pasted newline until Enter

- Status: accepted — amended by ADR-1333, then by ADR-1344 (what was waiting when a paste ended is the paste's)
- Date: 2026-11-30
- Spec refs: v0.7 §20.5, §43.4, §10.4, §10.5
- Issues: #228
- Canonical earlier contracts: the editor's commit rule (`Accept` submits a complete statement;
  `editor.rs`), ADR-0013, ADR-1141 (`TerminalProfile::bracketed_paste`)
- Decided by: agent (autonomous)

## Context

Without bracketed paste a pasted newline arrives as Enter, and every pasted line that parses as
complete runs at once (audit `interaction.md` §1). v0.7 §20.5: rich TTY presentation SHOULD use
bracketed paste when available, and "pasted multiline text MUST remain subject to normal parsing
and commit rules."

## Decision

1. The line editor switches bracketed paste on (`ESC [ ? 2004 h`) where the profile allows it —
   the cursor may be moved and a person types at stdin — for exactly as long as a line is read,
   and off (`ESC [ ? 2004 l`) before anything runs (ADR-1146).
2. A paste arrives as `Input::Paste(text)` and `Editor::paste` inserts it as text at the cursor,
   carriage returns normalised to newlines. A newline inside a paste is a line break of the
   statement being written, never a key; the statement is submitted by Enter under the normal
   rule (complete → submit, incomplete → continue), so a pasted script runs as one statement list
   when the user commits it, and Ctrl-C discards it.
3. A terminal that does not support bracketed paste ignores the request and sends keys as before.

## Consequences

- Tests: `crates/ono-editor/tests/graphemes_and_paste.rs` (a paste inserts text and does not
  submit; Enter submits it under the normal rule), `crates/ono-cli/tests/presentation_pty.rs`
  (PTY: a pasted newline runs nothing until Enter; paste mode is off before the command runs),
  acceptance case 506.

## Alternatives considered

- Running each pasted complete line as it arrives (today's behaviour) — the accidental-execution
  pattern §20.5 names.
- Asking for confirmation of a multi-line paste — a new modal interaction v0.7 does not need; the
  commit rule already gives the user the decision.
