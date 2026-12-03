# ADR-1316: A v0.7 box is ticked only on a proof that can fail — the final test review applied

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §46, §47, §48.9, §49, §50; v0.4.1 §66.8, §66.9
- Issues: #225–#239 (FINAL-TST S1–S21 and NOTE 1–21)
- Decided by: agent (autonomous)
- Follows: AGENTS.md §15 ("Tick a box only when an automated case or test that runs in the gate
  proves it — never on judgement"), ADR-1138 (the release note names every open box)

## Context

The final test review of the v0.7 tranche (FINAL-TST, at 9025ffe7) audited 193 ticked boxes of
`docs/ACCEPTANCE.md` §4.13 and found 44 whose named proof does not prove the box as written: a
test that cannot fail (a const fn, `profile(x) == profile(x)`, a probe nobody runs), a proof of
one property for a box of five, a terminal claim proved without a terminal, a hostile-input test
that v0.6.6 passes too, a timing proof whose bound is a watchdog. Each needs either a proof that
does prove it or an open box; nothing else is honest about the tranche.

## Decision

1. **A box keeps its tick only on a proof that can fail on the defect the box rules out.** Where
   the proof could be made to — by a stronger assertion, a real terminal, a hostile input v0.6.6
   leaked, a relative bound instead of an absolute one — it was, and the box names it:
   - serialisation under every profile: colour and rich terminals at two sizes, `--color=always`,
     `--plain`, `--rich`, unit-bearing fields, compared byte for byte (S3);
   - case 558 under a capable and a dumb pseudo-terminal, with a table among the scenarios, its
     golden written by the 0.6.6 binary (S4);
   - case 507: rich initialisation against the redirected start on the same host, at most half
     as long again plus timer slack (S2, §46.7 Startup);
   - NO_COLOR: the coloured layout with only the colour taken out, and the guidance region that
     `--plain` would replace (S7);
   - hostile values: undecoded bytes, BEL/BS/CR/VT/FF/DEL and C1 as characters, plain, NO_COLOR and
     forced colour at a terminal (S12) — v0.6.6 already drew filenames inert, so this is the
     regression guard; the paths v0.6.6 leaked (an agent's diagnostic, a package's summary) are
     case 512's now, which fails on v0.6.6 (S13);
   - the background apply proves it ran across the edit (S14); `set terminal sane` is held to
     its whole list and to the `reset(1)` note (S15); the child's terminal at a capable terminal
     (NOTE 4); the count line apart from the columns at a terminal (NOTE 9); `TERM=dumb` with
     `watch` and `view` (NOTE 3);
   - boxes whose opposite-state, per-input or no-OSC proofs existed unnamed now name them (S17,
     S18, NOTE 1, NOTE 2), and the referee holds `::name` shorthand (ADR-1315).
2. **Every other overclaimed box is open**, with the reason in the commit that opens it. An open
   box is a recorded exclusion the release note lists (v0.4.1 §66.9), not a failure hidden by a
   tick. `§49 item 1` opens with them, because a test refuses it while a §4.13.2 box is open.
3. **A defect a stronger proof exposes is a defect, not a reason to keep the weak proof.** The
   full-screen map wrote a hostile process name raw in its first frame; the new proof failed,
   and the frame now passes the boundary. Defects the evidence branch may not fix are staged for
   the product branch (the reporter's file, the renderer's table, the editor's terminal, the
   prompt) and their boxes stay open until they are.

## Consequences

- `scripts/release-check.sh` fails on the boxes this record opens until each has a proof; the
  release note's "What is still open" block lists exactly the open boxes.
- Tests: the proofs named in decision 1, and the evidence suites that hold the checklist —
  `xtask/tests/presentation_evidence.rs`.

## Alternatives considered

- **Reword the boxes to what the proofs show.** Rejected: it weakens the claim the specification
  makes to fit the evidence, which AGENTS.md §7 forbids for tests and the same reasoning forbids
  for the checklist.
