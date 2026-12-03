# ADR-1392: The relative gate adjudicates only a previous release that answered

- Status: accepted — amended by ADR-1393 (the gate builds offline)
- Date: 2026-12-03
- Spec refs: v0.7 §30.5, §46.7; v0.4.1 §32.4, §37.1
- Issues: RE-REV S2 (the bounded re-review of `b5ea5b01..788f66d8`)
- Decided by: agent (autonomous)
- Amends: ADR-1386 (the v0.7 performance gate is relative to v0.6.6, sampled alternately)

## Context

ADR-1386's gate holds a candidate to the previous release sampled alternately on one host. The
re-review found two ways it could pass while comparing nothing:

- **A silent reference.** `compare_pair` returned `Incomplete` only when the candidate answered
  fewer values than the reference. When both answered nothing — no pseudo-terminal could be
  opened, so neither terminal session started, or both binaries failed a script — the medians of
  two empty samples were 0 and the row was `Held`.
- **A reference that is the candidate.** `scripts/perf-gate.sh` took the newest `v*` tag
  reachable from HEAD; on a tagged HEAD (the release check run again after tagging v0.7.0) that
  is HEAD itself, an A/A run in which every row holds. An inherited `ONO_PERF_REFERENCE` naming
  this build did the same, and a cached `target/perf-reference/<tag>/…/ono` was reused because it
  was executable, whatever version it was.

## Decision

1. **A row whose reference answered no value is not adjudicated** (`Comparison::Unanswered`,
   counted as not adjudicated: exit 4 under ADR-0909), whatever the candidate did — except a row
   whose answer *is* no value. Only `spatial.selector_miss` is one (`ANSWERS_NOTHING`): a selector
   that misses prints nothing, which is what it is measured doing. A reference that answers
   nothing to every row still fails the gate through every other row.
2. **`perf --against` refuses a reference that is the candidate** before it measures anything, and
   exits 1 (the run could not be made): one with the candidate's bytes, one reporting the
   candidate's version, one whose version names no release tag of the repository, and one whose
   release tag is the commit under test (`relative::reference_refusal`).
3. **`scripts/perf-gate.sh` takes the newest `v*` tag reachable from HEAD that does not point at
   HEAD** (`git describe --exclude` for each tag at HEAD) and refuses the run if the tag it found is
   HEAD's commit anyway. A cached reference build that does not report `ono <tag without v>` is
   built again, and a fresh build that does not report it fails the gate.

## Consequences

- `perf_relative.rs::should_not_adjudicate_a_row_the_reference_answered_nothing_to` (two silent
  stand-ins, at a pipe and at a terminal, and the records with no values; a selector miss still
  compared), `perf_gate.rs::should_refuse_a_reference_that_is_the_candidate`,
  `::should_measure_a_tagged_head_against_the_release_before_it` and
  `::should_build_a_cached_reference_again_when_it_reports_another_version` (the script in a
  scratch repository with a stand-in `cargo`) hold it.
- A host without pseudo-terminals cannot pass the gate; it could not pass ADR-1386's keystroke rows
  either. That is the loud failure §37.1 asks for rather than a held row nobody measured.
- A new row whose answer is legitimately empty must be added to `ANSWERS_NOTHING`, or the gate
  fails on it — the safe direction.

## Alternatives considered

- Treating every row of no values as not adjudicated — rejected: `spatial.selector_miss` answers
  no value on both sides by design, and the gate could never pass.
- Describing `HEAD^` instead of excluding HEAD's tags — rejected: on a merge commit `HEAD^` is
  one parent only, and on an untagged HEAD it is the same answer with one more rule to read.
- Labelling the reference "unknown" when its version names no tag, as before — rejected: a
  reference that is not a release is not the comparison ADR-1386 records.
