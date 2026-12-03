# ADR-1206: Tab completes before it steps, and the candidates come before the facts

- Status: accepted — amended by ADR-1341 (one fact row whenever there are facts)
- Date: 2026-12-01
- Spec refs: v0.7 §12.6, §13.3, §21.1, §21.2, §44.1, §44.5, §47 ("Height")
- Issues: #232
- Decided by: agent (autonomous)
- Amends: ADR-1202 decisions 3 and 4

## Context

Two acceptance cases older than the Guidance Surface failed against it, and both were right:

- `341-a-tab-listing-shows-each-candidates-doc` types `where <Tab><Tab>`, then `pi`, then Tab,
  and expects `where pid` — the completion every shell user's fingers know. ADR-1202 made Tab step
  through the candidates whenever the region was shown, so the third Tab highlighted instead of
  completing, and the line ran as `where pi`. v0.7 §21.1 keeps the existing completion behaviour
  authoritative, and §44.5 forbids punishing a user who knows what to type.
- `340-tab-after-an-operator-offers-typed-values` lists the eleven byte units after
  `size > 5<Tab><Tab>`. ADR-1202 bounded the region to a third of the screen with up to five facts
  above the candidates, so at 30 rows four units were shown and seven paged away — the facts about
  `where` took the room the answer needed.

## Decision

1. **Tab completes before it steps.** While no candidate is highlighted, Tab with guidance shown
   inserts the one candidate the typed word still matches (when the set is whole), or extends the
   word to the longest prefix the matching candidates share; only when it can do neither does it
   highlight the next candidate. Once a candidate is highlighted, Tab steps.
2. **The region takes up to half the terminal's height** (at least 3, at most 16 rows) — still
   never the screen (§12.6), and the prompt row and what was above it stay.
3. **Candidates first.** The facts take the rows the candidates leave, and never less than a
   quarter of the region, so a large set still shows the synopsis; a set that fits is shown whole
   with no footer, and the `first-last of total` footer appears only when it is paged or partial.

## Consequences

- `crates/ono-editor/tests/guidance.rs`
  `::should_complete_a_narrowed_word_with_tab_before_stepping_through_it` and
  `::should_show_every_candidate_that_fits_before_the_facts` hold decisions 1 and 3; the two
  bounded-region tests (the editor's and `guidance_pty.rs`'s) assert half the height instead of a
  third.
- Cases 340 and 341 pass unchanged.
