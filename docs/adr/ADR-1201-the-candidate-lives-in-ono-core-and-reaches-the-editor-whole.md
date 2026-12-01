# ADR-1201: The completion candidate lives in `ono-core` and reaches the editor whole

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §12.1–§12.3, §13.2, §13.4, §38.4; v0.6.1 §17, §18
- Issues: #232
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-1137 (the candidate is v0.6.1's `Candidate`, extended and
  carried unchanged), ADR-0945 (`ono.completion/1`), ADR-0005 (the editor never depends on the
  parser)
- Follows: ADR-1137, which this record implements

## Context

ADR-1137 decided that `ono_command::complete::Candidate` is the candidate and that it reaches the
editor unchanged. It did not say how: `ono-editor` depends on `ono-core` and `ono-render` only, and
ADR-0005 keeps it off the parser — `ono-command` depends on the parser. On the way the shell
reshaped the candidate into `repl::Offered` (kind as a string) and the editor's `Completion` into
two string lists, which dropped the kind. The shell also offered kinds `ono_command` never named —
`builtin`, `program`, `path`, `place`, `relation` — as bare strings.

## Decision

1. **The type moves to `ono_core::complete`** — the one crate both sides depend on — and
   `ono_command` re-exports it as `Candidate` and `CandidateKind`, the names v0.6.1 gave it. Nothing
   else changes owner: generation and ranking stay in `ono-command` and the shell (§12.1).
2. **Extended additively** (v0.7 §12.3's fields, ADR-1137 decision 1): a display text (a place's
   line with its state, v0.4 §9.4), a source naming the registry entry (`verb:…`, `command:…`,
   `schema:…`), an expected type and a result type. `CandidateKind` gains `Builtin`, `Program`,
   `Path`, `Place` and `Relation`, the words `ono.completion/1` already used.
3. **What the registry declares, and nothing else**: a target carries the input and output of the
   command `verb target` names and its id; an option and a closed-set value carry their declared
   type; a field carries its schema type, `?` where it may be unknown (§38.4's `cwd  Path?`), and
   its schema; a verb its id. A program on `PATH`, a path, a builtin, a function, an alias and a
   provider value carry no type and no source, because no registry declares one (§13.4).
4. **No reshape**: `repl::Offered` is gone; `repl::Answer` and `ono_editor::Completion` carry
   `Vec<Candidate>`. The discovery listing is the candidates' display texts.
5. **`ono.completion/1` grows additively** (ADR-1137 decision 3): each candidate map gains
   `display`, `source`, `expected_type` and `result_type`, each present only where it is known —
   a map nothing more is known about is byte for byte what v0.6.1 wrote; no version bump.

## Consequences

- `crates/ono-cli/tests/guidance.rs` proves the types reach `ono --complete`, the opaque program
  gets none, and the set is identical with `completion.guidance` on and off.
- `ono_editor::Completion::new(span, Vec<String>)` still takes bare words (each a value) for a
  completer that knows nothing more; `Completion::of` takes candidates.

## Alternatives considered

- **`ono-editor` depends on `ono-command`.** Rejected: it would pull the parser under the editor,
  which ADR-0005 forbids, for one data type.
- **A trait the editor defines and `Candidate` implements.** Rejected: two shapes for one concept,
  which is what ADR-1137 removes.
