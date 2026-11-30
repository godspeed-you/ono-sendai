# ADR-1154: Capability detection asks the terminal nothing, and the cursor question is paid once

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §30.5, §4.8, §20.1, §46.7; v0.2 §34
- Issues: #228
- Canonical earlier contracts: ADR-1141 (the capability record and the profile), ADR-0861 (the
  first prompt asks nothing), issue #132 (the cursor-position question before a prompt)
- Decided by: agent (autonomous)

## Context

v0.7 §30.5: "Rich TTY initialization SHOULD not materially regress shell startup time. Capability
detection must be cheap and bounded." `docs/ACCEPTANCE.md` §4.13.3 owes a proof that building the
record "makes at most one terminal query with a bounded wait, never at a dumb terminal or a
redirected stdout, and the measured startup does not regress against the baseline". The
specification does not say what a terminal query is, nor what the startup is measured against in
a container that carries no earlier release to compare with.

## Decision

1. **Building the record asks the terminal nothing.** `TerminalCapabilities` is built from what
   the process already holds — which standard streams are terminals, the window size the kernel
   reports, and `TERM`, `COLORTERM`, `COLUMNS`, `LINES` and the locale — so its cost is a handful
   of `isatty` and `ioctl` calls and no round trip. No capability is probed with an escape
   sequence; one that cannot be read from those facts takes the safer value (ADR-1141).
2. **The one question is the cursor's column, and it is put at most once to a terminal that does
   not answer.** It is asked before a prompt that follows a command's output, only where the
   profile allows cursor movement (never at `TERM=dumb`, under `--plain` or with standard output
   redirected), never before the first prompt, and never again in a session once it went
   unanswered. crossterm bounds each wait at two seconds, so a terminal that never answers costs
   a session two seconds once.
3. **Startup is measured against §34's cold-start target, at a terminal and redirected.** The
   container has no earlier release to run beside the current one, so case 507 holds the median of
   21 runs of `ono --no-config -c true` — redirected and under a real pseudo-terminal that says it
   is capable — to the 50 ms target case 060 holds redirected. A record built from a terminal that
   cost a round trip would show there. The comparison with the previous release is made on the
   reference environment by `cargo run -p xtask -- perf` against
   `docs/contracts/hardening/performance_baseline.json`, which is #239's box, not this one.

## Consequences

- Tests: `crates/ono-cli/tests/presentation_pty.rs::should_ask_the_terminal_at_most_once_with_a_bounded_wait`
  (no question before the first prompt, at most one in a session at a silent terminal, each prompt
  inside a bound, none at a dumb terminal or with standard output redirected) and case
  `507-startup-is-not-slower`.
- A future capability that can only be learnt by asking the terminal (a DA1 or XTVERSION query,
  the background colour) must fit this rule: asked at most once, bounded, never at a terminal the
  profile does not drive, and measured by case 507.

## Alternatives considered

- Querying the terminal for its capabilities at startup (DA1, XTGETTCAP) — a round trip inside
  the startup budget, and two seconds at a terminal that never answers.
- Comparing the container's startup with an earlier release's binary — the image would have to
  build two shells, and the reference-environment comparison already exists.
