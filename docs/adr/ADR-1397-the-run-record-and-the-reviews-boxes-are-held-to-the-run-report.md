# ADR-1397: The run record and the reviews boxes are held to the run report

- Status: accepted
- Date: 2026-12-04
- Spec refs: v0.7 §49, §51; v0.4.1 §66.8
- Issues: #239
- Decided by: agent (autonomous)
- Follows: ADR-1316 (a box is ticked only on a proof that can fail), ADR-1396

## Context

Two boxes of `docs/ACCEPTANCE.md` §4.13.17 named a proof that could not fail on what they claim.
*The run is recorded* named `cargo run -p xtask -- baseline`, which writes the tranche's snapshot
and reads neither the run report nor the dogfood record. *Independent reviews found nothing
release-blocking* named `scripts/release-check.sh`, which runs the gate, the acceptance suite and
the checklist and reads no review. Ticked on those, each box would be a judgement (AGENTS.md §15).

## Decision

1. **Each box also names a test that reads what it claims**, in
   `xtask/tests/presentation_evidence.rs`; the commands it named stay:
   - `should_tick_the_run_recorded_only_on_its_report_dogfood_record_and_frozen_snapshot` — ticked,
     the box needs `docs/runs/v<version>-<date>.md`, `docs/dogfood/v<minor>-<date>.md` and the
     frozen snapshot `docs/baselines/v<version>.json` whose `tranche` is the version;
   - `should_tick_the_reviews_box_only_on_a_ledger_that_leaves_nothing_blocking_open` — ticked, the
     run report keeps a review ledger (`| Review | Read at | Blocking | Should-fix | Notes | Blocking
     open |`), every review names the commit it read, and no row leaves a blocking finding open.
2. **The ledger is the record of every review of the tranche**: F1-ARC, F1-SEC, T-REV, R-REV, the
   five final reviews, DELTA-REV and RE-REV, the bounded re-review of `b5ea5b01..788f66d8` (0
   blocking, 2 should-fix). Every blocking finding any of them raised is fixed; RE-REV's two
   should-fix findings are fixed on `implementation-v070-refix` (ADR-1391 … ADR-1395), merged
   before the release check. What a review found and how it was resolved is in the run report's
   *Reviews and what they changed*, beside the ledger.
3. **The demonstrations**, on `implementation-v070-final` (logs `boxes3-m6-*` in the run's
   `logs/` directory):

| Box | Shown to fail by |
|---|---|
| The run is recorded | the box ticked with the dogfood record moved away; scratch trees without the run report, without the dogfood record, without the snapshot, and with another tranche's snapshot |
| Independent reviews found nothing release-blocking | the box ticked before the run report kept a ledger; scratch ledgers with a row leaving one blocking finding open, with a row naming no commit, and a report with no ledger |

## Consequences

- §4.13 keeps two open boxes, both the release check's: *The release note is final* and
  *`scripts/release-check.sh` is green*.
- A later review is a new row of the ledger; a row with a blocking finding open turns the box's
  test red until it is fixed.

## Alternatives considered

- **Tick on the commands the boxes named.** Rejected: neither reads what its box claims, so
  neither can fail on it (ADR-1316).
- **Check the review reports themselves.** Rejected: they live outside the repository, in the run's
  directory; the run report is the record the box names.
