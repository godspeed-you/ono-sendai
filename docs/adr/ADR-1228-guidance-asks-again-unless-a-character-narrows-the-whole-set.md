# ADR-1228: Guidance asks again unless a character narrows the whole set

- Status: accepted
- Date: 2026-12-01
- Spec refs: v0.7 §12.1, §12.6, §21.1, §30.2, §40.5, §41.2; v0.4.1 §36.2
- Issues: #232 (review finding T-REV S3)
- Decided by: agent (autonomous)
- Amends: ADR-1202 decision 5 ("a character that keeps the word narrows the candidates already in
  hand, without asking the completer again")

## Context

ADR-1202 decision 5 narrowed the candidates in hand on every keystroke that kept the word, so
that no completer runs per keystroke (§30.2). The review showed where that set is not the answer
for the word on the line:

- **after Backspace** the word is shorter than the one the set answered: `where cp` → Backspace
  showed only the `cp…` fields for `c`, hiding `cwd` and `command`, with no partial marker;
- **over a partial set** (a provider's answer cut at its cap, v0.4.1 §36.2) narrowing can leave
  one visible candidate while another beyond the cap matches — and Tab then inserted it whole,
  bypassing the editor's own rule that a lone candidate of a partial set is never taken. On a
  `stop process` line that is the wrong PID;
- **a word already equal to its lone candidate** (`src/`) made Tab highlight it instead of going
  into it.

## Decision

1. **A character typed over the whole set narrows it**, as before: that set is a superset of the
   answer for the longer word, so narrowing is exact and costs no completer call (§30.2).
2. **Backspace, or a character typed over a partial set, asks the completer again** for the word
   now on the line, and the region shows that answer (or hides when there is none). A slow source
   answers "pending" and never a stale candidate, as ADR-1203 already holds for every ask.
3. **Tab inserts nothing from a partial set** while guidance is up: neither a lone visible
   candidate nor the prefix the visible ones share, since a candidate beyond the cap may differ.
   It steps through them instead; typing more asks again (decision 2).
4. **Tab on a word that is already the one candidate of the whole set goes into it**: the
   completer is asked for that word, its one whole answer is inserted, or its candidates are
   shown with the word extended as far as they agree — `src/` lists what is inside `src/`.

## Consequences

- `crates/ono-editor/tests/guidance.rs::should_ask_again_when_backspace_widens_the_word`,
  `::should_descend_when_tab_meets_a_word_that_is_already_its_lone_candidate` and
  `::should_never_insert_a_lone_visible_candidate_of_a_partial_set` hold the three.
- Backspace while guidance is up costs one completion — the same one Tab would cost — and only
  while the region is shown.

## Alternatives considered

- **Hide the region on Backspace.** Rejected: it drops what the user asked to see on the most
  common correction, and Tab twice would bring it back anyway.
- **Ask again on every keystroke.** Rejected by §30.2 and ADR-1202: narrowing the whole set is
  exact and free.
