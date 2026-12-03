# ADR-1135: An error value is severity `error`; a notice is the stderr channel; no second taxonomy

- Status: accepted — amended by ADR-1312 (the reporter, not the `Notice` node, is where a warning is told from a notice)
- Date: 2026-11-30
- Spec refs: v0.7 §7.8, §26.1, §26.2, §26.5; v0.2 §16.1; ADR-0006
- Issues: #225 (Phase A decision D8, collision C14); implemented by #234, #227
- Decided by: agent (autonomous)

## Context

v0.7 §7.8 and §26.2 ask that diagnostic presentation retain "text-level severity"; §26.1 forbids "a
second error taxonomy". Nothing in the tree carries a severity: not `docs/contracts/errors.yaml`
(ADR-0006's closed, additive taxonomy), not `ono.error/1`, not `ono_parser::Diagnostic`. Notices are
untyped `ono: …` lines on stderr (`crates/ono-cli/src/report.rs`).

## Decision

1. **An `ono.error/1` value, and a parse diagnostic, is severity `error` by type.** No `severity`
   field is added to `errors.yaml`, `ono.error/1` or `ono_parser::Diagnostic`.
2. **Notices and warnings are the existing stderr notice channel**, with a fixed textual prefix the
   renderer writes, so the severity is readable without colour.
3. **The host-only `Notice` node of ADR-1130 may carry `severity: notice | warning`** as a host
   presentation attribute — never in `errors.yaml`, never accepted from a KUANG/11 package.
4. The order of several diagnostics is the order the producer emitted them (§26.5); a missing field
   stays missing (§26.2).

## Consequences

- #234 renders severity, code, message, span, causes and hints from these sources; #227's `Notice`
  node is the one place a warning is told from a notice.

## Alternatives considered

- **A `severity` field on `ono.error/1`.** Rejected: every error would carry the same value, and the
  field would be the seed of the second taxonomy §26.1 forbids.
