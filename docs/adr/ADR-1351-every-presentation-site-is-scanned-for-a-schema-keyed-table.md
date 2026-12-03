# ADR-1351: Every presentation site is scanned for a schema-keyed table

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §5.4, §46.1, §50 ("duplicated schema/command registries for presentation")
- Issues: #226 (FINAL-TST NOTE 14)
- Decided by: agent (autonomous)
- Follows: ADR-1131 (the schema contract is the one presentation registry), ADR-1127 (the map)

## Context

The proof of "No second presentation registry" read three files — `sink.rs`, `label.rs` and
`ono-render/src` — so a table mapping schema ids to a renderer, a label or a token written into a
domain renderer, the editor or the shell's live view would not have been seen. A scan cannot read
intent, so the decision is which files are presentation sites, and what a schema id named in one
of them means.

## Decision

1. **A presentation site** is a file that decides how a value is drawn, labelled or painted: the
   four render crates (`ono-render`, `ono-change-render`, `ono-spatial-render`,
   `ono-temporal-render`), `ono-editor`, `ono-provider-api/src/label.rs`, and the shell's render
   paths of ADR-1127's map (`sink`, `view`, `live`, `report`, `presentation`, `terminal`, `theme`,
   `kuang_views`, `repl`, `guidance`, `progress`, `context_jobs`, `change/render`,
   `spatial/{interactive,prompt,live}`, `temporal/{timeline_view,prompt}`).
2. **A schema id named in a site's shipped code is a row of a presentation table**, unless the
   site's entry lists it with its reason (a type check on the records a family draws; `select`'s
   projection schema). Test modules are not shipped code.
3. **Commands that build records of a schema are not sites**: `explain`, `inspect presentation`,
   the map and the neighbourhood as values name the schema they produce, which is no choice of
   how it is drawn.
4. A site that disappears is reported, not skipped, so renaming a file cannot shrink the scan.

## Consequences

- `xtask/tests/presentation_evidence.rs::should_find_no_presentation_table_outside_the_schema_contract`
  and `::should_report_a_presentation_table_in_a_mutated_copy` (a table written into four sites
  is reported in each).
- A new render path joins the list when it is written; the list is the place to argue about it.

## Alternatives considered

- **Scan every crate for any schema id literal.** Rejected: producers and providers name the
  schemas they build hundreds of times, and a rule that fires on all of them proves nothing.
