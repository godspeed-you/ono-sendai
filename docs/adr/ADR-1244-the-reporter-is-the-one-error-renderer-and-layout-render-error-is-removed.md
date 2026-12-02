# ADR-1244: The reporter is the one error renderer, and `Layout::render_error` is removed

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §26.2, §32.1, §48.1; spec §16.2, §49 (T9)
- Issues: #234 (routed leftover of the review remediation of #230, #236 and #237)
- Decided by: agent (autonomous)
- Amends: ADR-0245 (row T9 names the reporter's test instead of the removed layout's)
- Builds on: ADR-0938, ADR-1127 part f, ADR-1236, ADR-1243

## Context

ADR-1127's inventory counted four error renderers. ADR-1236 made `Reporter::error_lines` the one
every reported error goes through, and ADR-1243 closed the row "one for a terminal" with
`Layout::render_error` (`ono-render`, `Detail::Terse`/`Full`) left over: only its own tests called
it, and ADR-0938 had already said it is not the reporter's renderer. A renderer no command draws
through is a second answer to "how does an error look" that nothing keeps true: the reporter's
lines changed with ADR-1236 and this one did not. ADR-0245's threat-model row T9 named one of its
tests as a proof, so removing it must move that proof to the path errors really take.

## Decision

1. `Layout::render_error` and its `Detail` enum are removed from `ono-render`, with
   `crates/ono-render/tests/error_rendering.rs`, the tests of the removed function only. An error
   reaches a terminal through `ono_cli::report::Reporter::error_lines` (ADR-1236), and
   `inspect @error` keeps `ErrorValue::render_full` (ADR-0938 decision 5's "what `inspect @error`
   would use" is that form, not the layout).
2. ADR-0245's row T9 names `crates/ono-cli/tests/diagnostics_golden.rs::should_keep_value_text_in_a_diagnostic_inert`
   in place of the removed test: it puts OSC, CSI, a C1 CSI and BEL into an error's message,
   target, cause and help and asserts no control character reaches the terminal in the rich,
   no-colour and plain projections, which is what the removed test asserted of the dead layout.
   The row's other proof, `presentation.rs::should_carry_no_escape_sequences_from_a_value_into_the_terminal_when_painting`,
   stays.

## Consequences

- One error renderer for a terminal; ADR-1127 part f's "error renderer" row has no leftover.
- `xtask/tests/spatial_evidence.rs::should_find_every_test_the_threat_model_names` holds the
  amended row to a test that exists and runs.

## Alternatives considered

- **Give it a caller: draw `inspect @error` through it.** Rejected: `inspect` draws every value
  through the descriptor and the view tree; an error value would then be the one value with a
  layout of its own, and its lines would diverge from the reporter's again.
- **Keep it for tests.** Rejected: a public API whose only reader is its test proves nothing about
  the product.
