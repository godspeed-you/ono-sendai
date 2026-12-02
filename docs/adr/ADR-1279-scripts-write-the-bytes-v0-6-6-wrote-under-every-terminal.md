# ADR-1279: scripts, redirects and external programs are held to the bytes v0.6.6 wrote

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §2 invariants 9 and 10, §4.3, §43.1, §43.2, §49 item 5, §50
- Issues: #239
- Canonical earlier contracts: ADR-0010 (scripts and `-c`), ADR-1141 (the capability record),
  ADR-1144 (redirected output is plain), ADR-1166 (no repaint off a terminal)
- Decided by: agent (autonomous)

## Context

§49 item 5 counts v0.7 done only when "plain, scripted, redirected and external-command behavior
remain excellent", and §50 rejects "sacrificing redirected/script output quality for interactive
cosmetics". `docs/ACCEPTANCE.md` §4.13.17 owes case 558 for both. "Excellent" is not checkable;
"what it was" is. The tranche did change earlier acceptance cases — most only to state the `TERM`
they assume, a few where an ADR changed a terminal's drawing — so "every earlier case passes
unchanged" cannot be read literally, and a full gate and acceptance run proves the earlier suites
pass, not that the scripted surface did not move.

## Decision

1. **A fixture fixed before the tranche.** `docker/acceptance/fixtures/scripts-v066/` holds a
   script (a function, a table, a filter, `sort`, every serializer, `format list` and `tree`,
   `each`, `count`, an external program between two lines), a driver that runs it and six `-c`
   scenarios — `false`, a missing file, a missing command, an external program writing escape
   sequences and a C0 control, JSON piped in and filtered, output piped out — and `expected/`, the
   stdout, stderr and exit status of each as `ono` 0.6.6 wrote them. The expected bytes were
   written by a release build of 0.6.6 on the reference host, with `TERM=xterm-256color`.
2. **The same bytes under every terminal.** Case `558-v07-scripts-unchanged` runs the driver with
   the image's `ono` under a 256-colour `TERM` with a truecolor `COLORTERM`, a dumb `TERM`,
   `NO_COLOR`, no `TERM` at all and a narrow `COLUMNS`, and compares every file with `diff -r`; ono's
   own output carries no escape sequence, and the external program's bytes are passed through
   untouched.
3. **A legitimate change moves the fixture in its own commit, with its ADR** — the same rule the
   grammar digest follows (ADR-1269).

## Consequences

- A v0.7 change to anything a script or a redirect sees — a table's spacing in a file, an error's
  wording, an exit status, a serializer's bytes — turns case 558 red.
- The fixture is narrower than the product: it holds the behaviours a script most depends on, and
  the earlier suites remain the proof of the rest.

## Alternatives considered

- **Re-running v0.6.6 in the container.** Rejected: the image would carry a second, older binary
  for one case, and the comparison would depend on building it.
- **Snapshots written by the v0.7 build.** Rejected: they would prove determinism, not that the
  tranche left the scripted surface alone.
