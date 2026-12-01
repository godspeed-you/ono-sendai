# ADR-1270: The row of ADR-1127's crosswalk that #238 closes

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §48.1; v0.7 §5.8, §34, §39.2
- Issues: #238
- Decided by: agent (autonomous)
- Builds on: ADR-1127 ("an inventory row is closed by the increment of the issue it names … and
  says so in its ADR"), ADR-1266, ADR-1267, ADR-1268, ADR-1269, ADR-1271

## Context

ADR-1127 routes one crosswalk row to #238 — "presentation introspection and tracing (§5.8, §34,
§39.2)", recorded with no earlier owner, absent, and with no inventory row. ADR-1162, ADR-1198 and
ADR-1216 closed the rows of #226, #227, #233 and #236 the same way.

## Decision

| ADR-1127 row | Was | Now | Proof |
|---|---|---|---|
| crosswalk presentation introspection and tracing (§5.8, §34, §39.2) | none; absent | **delivered**: `inspect presentation` (`ono.presentation.inspect`, `ono.presentation/1`, ADR-1266) answers the profile and, for piped values, the descriptor's inputs and winning sources, the family that draws, the width budget (`ono_render::Layout::budget`, ADR-1267, with the user's focus, ADR-1271) and the fallback; `ono_core::trace` writes §34.2's events to the file `ONO_PRESENTATION_TRACE` names, without payload (ADR-1268); no syntax is added (ADR-1269) | `crates/ono-cli/tests/presentation_introspection.rs`, `crates/ono-render/tests/budget.rs`, `crates/ono-cli/tests/presentation_pty.rs::should_trace_completion_guidance_and_resize_at_a_terminal`, cases 555 and 556 |

The owners in the tree: the profile and capability record stay `ono_render::TerminalProfile` and
`TerminalCapabilities` (ADR-1141), the descriptor `ono_render::PresentationDescriptor`
(ADR-1156); `inspect presentation` reads them and owns nothing of its own but the words.

## Consequences

- ADR-1127's table is not edited (accepted ADRs are history); this record is where a reader finds
  the row's state after #238.

## Alternatives considered

- **Closing the row in ADR-1266.** Each issue's closing record has been an ADR of its own, so a
  reader finds every row's state by one search.
