# ADR-1137: The completion candidate is v0.6.1's `Candidate`, extended and carried unchanged

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §12.1–§12.6, §13.1, §13.2, §22.2; v0.6.1 §17, §18; v0.8 §9.3
- Issues: #225 (Phase A decision D10, collision C9); implemented by #232
- Decided by: agent (autonomous)

## Context

v0.7 §12.3 sketches a `CompletionCandidate { insert_text, display_text, kind, description,
expected_type, result_type, source }` as "an implementation data-transfer shape, not a new public
semantic type". v0.6.1 §17 already owns the concept: "a common internal representation" with
insertion text, display text, documentation, category or type, and source or provider, and
"Existing structures SHOULD be extended rather than replaced unnecessarily". The tree has
`ono_command::complete::Candidate { text, kind, doc }` (`crates/ono-command/src/complete.rs:65`) and
the public `ono.completion/1` (`docs/contracts/schemas/completion.v1.yaml`, ADR-0945). On its way to
the editor the candidate is reshaped twice — into `ono_cli::repl::Offered`
(`crates/ono-cli/src/repl.rs:80`) and into `ono_editor::Completion`
(`crates/ono-editor/src/complete.rs:11`), whose string lists lose the kind.

## Decision

1. **v0.6.1 §17 owns the shape, as `ono_command::complete::Candidate`.** v0.7 §12.3 is satisfied by
   extending it additively — a display text, a source (registry or provider reference), and the
   expected and result type where the registry knows them — not by a type named
   `CompletionCandidate`.
2. **The candidate reaches the editor unchanged.** No lossy reshape between the completion pipeline
   and the Guidance Surface: `Offered` and `Completion` either carry `Candidate` or go.
3. **`ono.completion/1` grows additively**: new optional keys in each `candidates` map, no version
   bump unless a key changes meaning.
4. Candidate generation and ranking do not change with guidance on or off (§12.1, v0.8 §9.3); a test
   holds the set identical.

## Consequences

- #232 renders kind, documentation and types in the Guidance Surface from one shape; the Deck of
  v0.8 renders the same candidates in another slot.

## Alternatives considered

- **A new `CompletionCandidate` type.** Rejected: a synonym for a concept v0.6.1 already named
  (§0.2, §50).
