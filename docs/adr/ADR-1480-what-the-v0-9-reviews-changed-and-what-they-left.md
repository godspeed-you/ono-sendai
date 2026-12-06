# ADR-1480: What the v0.9 reviews changed, and what they left as it is

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §14.9, §16.8, §22.6, §28.4, §29.2, §37.1; ADR-1469, ADR-1471, ADR-1473,
  ADR-1476, ADR-1479
- Decided by: agent (autonomous)

## Context

Four independent reviews of the tranche at `3141d16e` — architecture and parity, lifecycle and
security, performance and failure, and the people who use it (an agent at a real terminal) —
reported eight major and about twenty minor findings. The defects among them are fixed, each by
its own commit with a test that failed first. This record holds the decisions the fixes did not
make by themselves: what a finding left unchanged, and why.

## Decision

1. **A live view's display follows the history policy's redaction, not its exclusion.** What a
   live view keeps for scrolling back and what it hands to a row's details pass
   `ono_history::Policy` as a result's retained copy does (ADR-1473). `history.exclude_sensitive_results`
   decides what the history keeps and recalls; it does not apply to a live view, which shows what
   the screen shows as it arrives. Its display buffer is the screen's scrollback: in memory,
   bounded, never written anywhere, and gone when the view is.
2. **A remote subscription that ends after a per-item failure ends with that failure.** ADR-1476
   decision 2 says so: a failure frame concerns one item and the subscription goes on, and a
   subscription that then ends without being cancelled did not finish. The architecture review read
   it as inconsistent; it is the rule as written, and it stays.
3. **§37.1's evidence is the harness in the gate and the dated full-size run.** The gate runs every
   live scenario on a short plan and asserts that each produced its figures and that the state
   burst converged; the full-size run — 100,000 objects, the burst at 10,000 updates a second, the
   same table with rows leaving and joining while keys are typed — is recorded in the run ledger
   with its percentiles. §29.2's targets are reported, not gated, as v0.8's deck rows are; the
   relative gate on the reference host is the one that gates.
4. **Erratum.** ADR-1469 calls the binding's decision ADR-1470; it is ADR-1471 (ADR-1470 is the
   workspace version). ADR-1469 is not edited.
5. **Left as follow-ups**, recorded in `docs/STATE.md` with their severity: redaction of an appended
   record while the display buffer's lock is held; the slow-terminal back-off reset by small
   keystroke frames; the 16 ms input poll's idle cost; events parsed twice on their way to a view;
   a value shown in a view before the job's capture ceiling refuses it; `EventSink::fail` on a
   cloned sink and an agent that does not forward a subscription's failure over a second hop;
   the `+N updates` count of a polled table; the gone-row note's raw identity; the browse keys'
   discoverability at narrow widths; reopening a job while a foreground live command runs.

## Consequences

- The fixes: `d6f1ff88`, `125d523e`, `97219cb0`, `1e398385`, `96082705`, `e3303106` (ADR-1479),
  `5cbc8402`, `70e230d6`, `f0e20e73`, `53f0b228`, `c28dabb7`, `6c162d78`, `ec1ddc5d`, and
  `3fc13555`, which repaired the seam rules two of them had broken.
- The reviews' reports and the dispositions of every finding are in the run ledger.

## Alternatives considered

- Exclude sensitive results from live views as the history does. Rejected: a live view shows
  values as they arrive, and the screen would show what the buffer then could not; redaction
  applies to both alike.
