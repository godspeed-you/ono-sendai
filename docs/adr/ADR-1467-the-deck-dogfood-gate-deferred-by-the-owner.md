# ADR-1467: The Deck's sustained-use evidence is deferred by the owner to the rollout after v0.10

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.8 §5.3, §44.10, §45.25; v0.4.1 §66.8, §66.9; ADR-1458
- Decided by: owner, 2026-12-06 (proposed by the v0.8 run)

## Context

§45.25 makes dogfooding part of v0.8's definition of done: "Dogfooding confirms the Deck provides
real value beyond visual novelty." §44.10 says how: "Use the Deck for real development/system
administration for a sustained period", collecting evidence on whether persistent composition is
faster or more useful, terminal scrollback pain, external-program handoff friction, how often the
auxiliary views are used, whether users stay in the Deck or return to the rich prompt, and whether
layout complexity stays bounded.

The v0.8 run produced the agents' record (`docs/dogfood/v0.8-2026-12-05.md`), which answers those
questions only as far as AI agents' sessions can. On 2026-12-06 the owner, the first person to use
the Deck, ran a 10–15 minute evaluation of the release candidate (start and leave, command line,
result and side view, contextual help, views and focus, a proposed change and its risk, return from
`less`, `vim`, `top` and `ls`) and reported: "I tested and it's fine." Asked whether the Deck gives
recognizable value over the normal prompt, the owner answered "Unclear so far". A short evaluation
is not a sustained period, and it cannot say whether people stay in the Deck, how often they use
the side views, or how scrollback feels over weeks.

The owner deploys Ono across their infrastructure after v0.10.0 — a real Proxmox migration among
other work — and intends the extended dogfooding to happen there.

## Decision

1. v0.8.0 is released with §45.25 **partly met and partly deferred**, and the checklist says
   which part: the agents' record and the owner's evaluation are recorded; the sustained-use
   evidence of §44.10 is deferred by the owner to the infrastructure rollout after v0.10.0. The
   box is ticked with that wording, never as "confirmed".
2. Issue #253 (the v0.8 dogfood gate) stays open and leaves the `v0.8.0` milestone, with a comment
   naming this ADR, so the milestone closes without claiming it.
3. The Deck stays opt-in: plain `ono` is the normal shell, as §5.3 asks until sustained dogfooding
   shows the full-screen trade-offs are beneficial. No default changes on the strength of this
   evaluation.
4. §44.10's "No broader workspace roadmap should be approved before this evidence exists" is
   knowingly not waited for: the owner has already specified v0.9 (Live View Integration, the
   Deck's live views) and starts it before the sustained evidence exists.

## Spec deviation

- Section: v0.8 §45.25, §44.10
- Text: "Dogfooding confirms the Deck provides real value beyond visual novelty." / "Use the Deck
  for real development/system administration for a sustained period." / "No broader workspace
  roadmap should be approved before this evidence exists."
- Instead: v0.8.0 is released on the agents' record plus one short human evaluation, the
  sustained-use evidence is deferred to the rollout after v0.10.0, and v0.9 starts before it.
- Why: the owner's decision of 2026-12-06. A sustained period of real use cannot happen before
  the release that makes the Deck available, and the owner's rollout after v0.10.0 is where it
  will happen.

## Consequences

- `docs/ACCEPTANCE.md` §45.25 is ticked with the deferral in its text; `docs/STATE.md` → *Deferred*
  names this ADR; the release notes say that the Deck's value is not yet confirmed by sustained
  use.
- #253's exit is unchanged: a dated record of sustained real use that answers every §44.10
  question.

## Alternatives considered

- Keeping the box open: v0.8.0 would not be published until the rollout after v0.10.0, which needs
  v0.8.0 published first.
- Ticking the box on the short evaluation: it would claim evidence §44.10 asks for and nobody has.
