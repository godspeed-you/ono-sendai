# ADR-1234: The keystroke figure types its script, asks where providers answer, and says what it excludes

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §30.2, §30.3, §46.7
- Issues: #232 (review finding T-REV S9)
- Decided by: agent (autonomous)
- Amends: ADR-1204 decision 1 (what is measured)

## Context

ADR-1204's harness typed three pipelines character by character and, at each word after the head,
asked for guidance, stepped and dismissed. The review found it did not measure what it claimed:

- a Tab that inserted a candidate stayed in the line, and the script's next characters were typed
  after it — `sort memoryemory`, `select nameame` — so later keystrokes edited lines nobody types;
- no word of the script stood where only a provider answers, so the guidance figure never
  included a provider-value completion;
- the report did not say that writing to a terminal is left out.

## Decision

1. After each ask, step and dismiss, the line is set back to what the script had typed, outside
   the timing; the measurement records each finished line, and they are the script's own text.
2. The script gains `get user root | select name uid`: `root` is completed from the users this
   machine's provider reports (ADR-0252), so guidance is asked where provider values answer, and
   the measurement counts those asks.
3. The report states, beside the two figures, what they exclude: writing the frame to a terminal
   and the terminal's echo, and a provider read slower than the soft budget — which answers
   pending and is the first-completion figure's (ADR-0498).
4. The figures stay reported and not gated (ADR-1204 decision 4): §30.2 calls them targets, and
   recording them in the baseline is #239's.

## Consequences

- `xtask/tests/perf.rs::should_type_the_script_it_measures_and_ask_where_providers_answer` holds
  all three; without decision 1 it fails on `sort memoryemory desc`.
