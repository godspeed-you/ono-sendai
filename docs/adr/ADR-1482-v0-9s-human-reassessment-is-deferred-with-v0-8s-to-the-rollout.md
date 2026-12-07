# ADR-1482: v0.9's human reassessment is deferred, with v0.8's, to the rollout after v0.10

- Status: accepted
- Date: 2026-12-07
- Spec refs: v0.9 §46.1, §46.2, §46.3, §46.4; v0.8 §44.10, §45.25; ADR-1467
- Decided by: owner, 2026-12-07 (proposed by the v0.9 run)

## Context

v0.9 §46 stops the Deck releases for a reassessment: §46.2 lists ten questions to answer "after
dogfooding", and "Before approving another Deck-oriented release, evaluate" them. The run's record
(`docs/dogfood/v0.9-2026-12-06.md`) answers each one as far as the evidence goes and marks it
*measured*, *observed by agents* (the four reviews and the re-review, the acceptance cases, the UX
frames) or *waits for people*. Eight of the ten wait for people in whole or in part — whether Rich
TTY is used more than the Deck; whether the Deck's value justifies its lifecycle complexity; whether
one primary and one side view suffice; whether people browse or glance; whether reopening a job
feels natural; whether follow/browse are intuitive without documentation; whether currentness
reduces mistakes; whether the lost scrollback costs. §46.3 and §46.4 are technical and answered.

Nobody has used the Deck's live views for a sustained period: v0.9 is not released, and the owner's
own sustained use is planned for the infrastructure rollout after v0.10.0, where v0.8's is deferred
already (ADR-1467, #253).

## Decision

1. The human part of v0.9 §46.2 — the questions the record marks *waits for people* — is deferred to
   the infrastructure rollout after v0.10.0. It is not claimed: the record keeps every answer's class,
   no answer is reworded as confirmed, and no smoke test or sustained use is reported where none
   happened.
2. #346 tracks it, separate from #253 (v0.8's §44.10 questions) so each version's criteria stay
   traceable. #265 (the reassessment) is done with the record and this decision; #346 stays open
   until a dated record of sustained use answers the questions.
3. No further Deck-oriented release is approved before that evidence exists, as §46.2 says. The Deck
   stays opt-in; no Deck development round is started.
4. A short owner smoke test is optional and is not a release gate.

This is not a specification deviation. §46.2 gates the approval of *another* Deck-oriented release,
not v0.9's own; v0.10 (native AI assistance) is not one, and none is approved. §46.1's "MUST NOT
assume that v0.10-v0.12 are still necessary in their previously imagined form" holds: v0.10 is the
separately specified AI release, not the target/action release §46.3 weighed.

## Consequences

- `docs/ACCEPTANCE.md` §4.15.12's box stays ticked on what it asks — a dated record that answers
  every §46.2 question and says which answers wait for people — with this decision named in it.
- The record, the release note and `docs/STATE.md` (*Deferred*) name this ADR and #346.

## Alternatives considered

- Holding v0.9 until the rollout: the rollout needs v0.9 and v0.10 released first.
- Broadening #253 to v0.9's questions: it would merge two versions' criteria into one exit test.
