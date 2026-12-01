# ADR-1167: A renderer that fails falls back to plain and keeps the command's status

- Status: superseded by ADR-1173 (in part: decision 4, that only a debug build reads the stand-in for a renderer failure)
- Date: 2026-11-30
- Spec refs: v0.7 §5.6, §43.2, §45.2, §46.1
- Issues: #227
- Decided by: agent (autonomous)

## Context

v0.7 §5.6: "A renderer panic or recoverable presentation error MUST NOT invalidate an otherwise
successful command if a simpler safe projection can be produced", with the fallback chain rich →
plain → safe diagnostic, and "The semantic command exit/result state remains authoritative."
§45.2: "Attempt plain rendering; emit a presentation diagnostic; preserve command result/exit
semantics." The checklist box "Presentation never changes an exit status" claimed a command whose
rendering "degrades or fails" keeps its status, but nothing isolated the renderer: the release
profile unwinds on panic, and a panic in `ono-render` or the sink ended `ono -c` with status 101
and the interactive session with it (F1-ARC S9).

## Decision

1. **The sink renders inside `catch_unwind`.** `Sink::render` — the one path ordinary results,
   redirected files and `fg` output take to text — runs the rendering isolated. A panic there is
   the renderer's failure, never the command's.
2. **The fallback chain is §5.6's.** A styled rendering that fails is drawn again plain
   (`Presentation::Terminal` becomes `Plain`; any other destination already is the simplest), with
   one notice on standard error: `presentation: the styled rendering failed, so the result is
   shown plain`. If that fails too, nothing is drawn and the notice says the result could not be
   rendered, is unchanged, and that `to json` writes it. The command's status and its retained
   result are what execution produced.
3. **The crash report stays out of the way.** While a rendering runs, the process's panic hook is
   silent on that thread (a thread-local flag, the previous hook chained for everything else), so a
   person reads one presentation line, not a backtrace.
4. **A debug-only stand-in for a renderer bug.** `ONO_TEST_RENDER_FAILURE=styled|always` makes a
   debug build's rendering fail on purpose, so the chain can be proven from outside the binary. A
   release build does not contain the check (`cfg(debug_assertions)`), so it is no behaviour of
   the shipped shell.

## Consequences

- Proof: `crates/ono-cli/tests/presentation.rs::should_keep_the_exit_status_when_rendering_fails`
  (a success and a failure, with the styled renderer failing and with every renderer failing). The
  checklist box "Presentation never changes an exit status" names it beside the degradation proof.
- Views that paint frames themselves — the live table, the full-screen map and timeline, a
  package's view — are not behind this guard; their isolation belongs to #230's rich renderer, and
  the box says which path it covers.

## Alternatives considered

- **`panic = "abort"` and nothing else.** Turns a renderer bug into a lost session.
- **An environment variable in release builds too.** A test hook in the product is a behaviour
  nobody asked for.
