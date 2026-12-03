# ADR-1343: Every line of the plan view about one of several targets names it

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §2 invariant 13, §15.3, §23.1; v0.6 §10.3, §13.4, §20.2, §20.3, §23.1;
  v0.2 §13.3
- Issues: DELTA-REV SF6 (the delta review of the final-review remediation at `9523170d`)
- Decided by: agent (autonomous)
- Amends: ADR-1328 (the middle cut reaches the verification lines, and a coverage row and an
  exclusion carry the target they are about)

## Context

ADR-1328 cut the identity in a line of the plan view in the middle. Three blocks were left. At 80
columns, a plan removing five files in one long directory drew:

- **`verification`**: `file /home/…/a-rather...` five times — the contract's subject cut from the
  right;
- **`by domain`**: five `filesystem-persistent  preserve-exact  PROTECTED` rows that named no
  file;
- **`not covered`**: five `metadata coverage - Appendix C.7: … does not pu...` lines that named no
  file either.

The last two were not a cut: the records carried no target. A coverage row is one per mutation
domain, which is a domain *and* the object that changes, and the object was dropped when the row
was built; a candidate's exclusion (`metadata coverage`) is about the file the candidate protects,
and said only what it left out.

## Decision

1. **A verification line cuts its subject in the middle** (`identity_in`), keeping the
   expression and the class after it.
2. **`ono.protection-coverage/1` carries `target`**, the object whose change the row is about
   (nullable: a plan stored before it reads null), and **every coverage exclusion a row holds
   carries `target`** in its map, set to the row's object where the exclusion did not name one.
   The plan digest does not change: the targets are sealed already.
3. **The plan view names the target.** The `by domain` rows of a plan over more than one target
   stand under a line naming each target, cut in the middle; a plan over one target names it in
   its `targets` block, and its rows stand as before. An exclusion whose subject does not name its
   target reads `<subject> of <target>`, cut in the middle, and its reason keeps at most a third
   of the line — the reason is cut first.

## Consequences

- `should_name_the_target_of_every_verification_coverage_and_exclusion_line`
  (`crates/ono-change-render/tests/plan.rs`) finds each of five files named on exactly one line of
  each block at 60, 80 and 100 columns; `should_name_on_each_row_and_each_exclusion_the_target_it_is_about`
  (`crates/ono-change-protection/tests/coverage.rs`) holds the data.
- `plan --protection`'s matrix groups its rows the same way.

## Alternatives considered

- Appending the target as a last column of the row — rejected: the row already fills 61 cells,
  and at 60 or 80 columns the target would be the part the cut takes.
- Naming the target inside the exclusion's subject text — rejected: the subject is what is left
  out, and a consumer of the record should not have to parse the target back out of a sentence.
