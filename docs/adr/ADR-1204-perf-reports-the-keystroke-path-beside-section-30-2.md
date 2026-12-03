# ADR-1204: `perf` reports the keystroke path beside §30.2's budget, measured in-process

- Status: accepted — amended by ADR-1234 (decision 1: what the keystroke figure measures) and
  ADR-1386 (decision 4: the keystroke rows are recorded and gated against their recorded figure)
- Date: 2026-12-01
- Spec refs: v0.7 §30.1, §30.2, §46.7; v0.4.1 §32.4, §37.2–§37.4
- Issues: #232
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-0498 (the completion budget measured by calling the completer),
  ADR-0909 (perf's exit statuses), `docs/ACCEPTANCE.md` §4.13.15 (the §30.2 figures are reported,
  the hard gate is regression against the recorded baseline)

## Context

v0.7 §30.2 gives "a reference engineering budget": a median local edit or guidance update under
16 ms, a 95th percentile under 50 ms — "engineering targets, not protocol guarantees". Issue #232
asks for a reproducible harness that reports against it. `cargo run -p xtask -- perf` measured the
first provider completion (ADR-0498) and nothing of the editor itself.

## Decision

1. **What is measured** is a keystroke as the terminal loop handles it, minus the terminal: the
   key fed to the editor the shell installs (`ono_editor::Editor` with the shell's
   `ParserHighlighter` and `ShellCompleter`, guidance on, 24 rows), and the frame built for it.
   A fixed script types three realistic pipelines character by character and, at the start of
   every word after the head, asks for guidance, steps through it and dismisses it.
2. **Two figures**: `editor.edit_update` (keys that only edit) and `editor.guidance_update` (keys
   that ask for, narrow, step through or dismiss guidance — a completer call included), each as
   median and 95th percentile, printed beside 16 ms and 50 ms with "met" or "missed (reported, not
   gated)".
3. **Where**: every `perf` run prints them; `perf --keystrokes` prints only them, needing no
   release binary and no reference environment, so a developer can read them at any time.
4. **Not gated, not yet recorded.** §30.2 calls the figures targets, and §4.13.15 makes regression
   against the recorded baseline the gate. Recording these two rows in
   `docs/contracts/hardening/performance_baseline.json` needs a release run on the named reference
   environment, which #239's baseline increment owns; until then they are reported only.

## Consequences

- `xtask/tests/perf.rs::should_report_edit_and_guidance_latency` holds the report's shape.
- The guidance figure includes the completer, so a completion that plans a pipeline or waits on a
  provider shows up in it; ADR-1203's one-read rule keeps a slow provider to the first key.

## Alternatives considered

- **Time `ono --complete` (#176) in a subprocess.** It measures process start-up, not a keystroke.
- **Time keystrokes at a PTY.** It measures the terminal and the scheduler on a shared host; the
  frame is the shell's part, and it is what this measures.
