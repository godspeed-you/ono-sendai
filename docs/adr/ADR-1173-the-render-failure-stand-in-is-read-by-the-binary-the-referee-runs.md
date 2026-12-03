# ADR-1173: The render-failure stand-in is read by the binary the referee runs

- Status: accepted — amended by ADR-1332 (only a run with `--no-config` reads the stand-in)
- Date: 2026-12-01
- Spec refs: v0.7 §5.6, §45.2, §43.2, §49 item 4
- Issues: #230
- Decided by: agent (autonomous)
- Supersedes: ADR-1167 decision 4 (only that decision; decisions 1–3 stand)

## Context

ADR-1167 decision 4 made `ONO_TEST_RENDER_FAILURE` a debug-build-only stand-in for a renderer
bug. `docs/ACCEPTANCE.md` §4.13.5 and §49 item 4 name an acceptance case for the fallback chain
(case 522), and the acceptance referee runs the release binary in a container (AGENTS.md §10). A
debug-only switch therefore cannot be proven where the product is proven. #230 extends the chain
to the rich projection: rich → plain → safe diagnostic.

## Decision

1. **Every build reads `ONO_TEST_RENDER_FAILURE`.** `styled` fails the first, richer attempt — a
   rendering that draws the rich projection or paints colour — and `always` fails every attempt.
   Any other value, or none, fails nothing.
2. **It can only take presentation away.** The switch reaches one function in the sink, which
   panics inside the isolation of ADR-1167; the result is drawn plain or not at all, a presentation
   diagnostic is written, and the command's values, retained result and status are untouched. It
   reads the process environment, never the session's, so a script cannot set it for itself.
3. **The chain is §5.6's.** The rich projection, then the plain projection without colour, then the
   diagnostic `presentation: the result could not be rendered; it is unchanged — \`to json\` writes
   it`.

## Consequences

- Proofs: `crates/ono-cli/tests/presentation.rs::should_fall_back_to_plain_when_the_rich_renderer_fails`
  (debug build, at a pseudo-terminal) and case `522-renderer-failure-falls-back-to-plain` (release
  build, in the container).
- One environment read per rendering in the release binary; nothing measurable beside a table's
  layout.

## Alternatives considered

- **Build a debug `ono` into the acceptance image.** Rejected: the referee would then prove a
  binary nobody ships.
- **Prove only §45.1 (a terminal that cannot do more) in the case.** Rejected: that is a different
  failure, and §49 item 4 is about the renderer's.
