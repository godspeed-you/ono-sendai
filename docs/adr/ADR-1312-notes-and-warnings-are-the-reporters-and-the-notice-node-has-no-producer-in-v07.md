# ADR-1312: Notes and warnings are the reporter's, and the `Notice` node has no producer in v0.7

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §0.2, §7.2, §7.8, §26.1, §26.2
- Issues: #227, #234 (FINAL-ARC S2)
- Decided by: agent (autonomous)
- Amends: ADR-1135 (its Consequences: "#227's `Notice` node is the one place a warning is told from
  a notice"), ADR-1130 and ADR-1158 (the `Notice` host-only form as a form ordinary output is
  built with)

## Context

ADR-1130 added three host-only forms to the host view tree — `List`, `Notice` and `Progress` — and
ADR-1158 made `ono_render::Node` that tree. ADR-1135 then said that #227's `Notice` node "is the
one place a warning is told from a notice". At the tranche's head that is false: nothing in a
shipped crate constructs `Node::Notice`. Notes, notices and warnings reach standard error through
`Reporter::note`, `Reporter::notice` and `Reporter::warning` (`crates/ono-cli/src/report.rs`),
which write the labelled line themselves and paint the label `note` or `warning` with
`Token::ErrorHint`. The node, were anything to build it, paints `note` with `Token::Dim` and
`warning` with `Token::Warning`. The final architecture review (FINAL-ARC S2) found the claim
false and §0.2's second condition — a new abstraction removes a duplicate — unmet for this form.

Two ways out: route the reporter through the node, or say what is true. The reporter is the file
the product-fix work of the same remediation is changing (its dialogue and prompt findings), and
routing it is a behaviour change of every note's colour; this record is the evidence branch's.

## Decision

1. **The reporter is the one producer of notes, notices and warnings in v0.7.** Every one of them
   is written by `Reporter::{note, notice, warning}`, with the fixed textual prefix ADR-1135
   decision 2 names and the label in `Token::ErrorHint`. A new producer of a note or a warning
   calls the reporter; it does not build a `Node::Notice`.
2. **`Node::Notice` stays a host-only form with no producer.** It remains in `HOST_ONLY_FORMS`, so
   a KUANG/11 package that submits a `Notice` is still refused as submitting a host-only form
   (ADR-1130). Its renderer arm draws what it is handed; no v0.7 path hands it anything.
3. **Unifying the two is v0.8's.** v0.8 §4.6 asks for one event authority over what reaches the
   terminal; that increment either routes the reporter through the node — and then the node's
   tokens become the reporter's, one styling — or deletes the variant. Until then no test may
   claim the node as the place a warning is told from a notice.

## Consequences

- ADR-1135's Consequences sentence is withdrawn; its decisions 1, 2 and 4 stand, and decision 3
  ("may carry `severity: notice | warning`") stays a permission nobody uses.
- The styling a person sees for a note is the reporter's, `Token::ErrorHint`, everywhere.
- The two-path styling is recorded, not hidden: a later producer of `Node::Notice` would draw notes
  differently, which is why decision 1 forbids one.
- Tests: the reporter's notes and warnings are held by
  `crates/ono-cli/tests/presentation_pty.rs::should_honour_no_color_in_a_note_reported_from_inside_a_pipeline`,
  `crates/ono-cli/tests/history.rs::should_warn_and_keep_running_when_history_cannot_be_written`,
  and the sanitisation scan's `TERMINAL_WRITERS` rows for `report.rs`
  (`xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`).

## Alternatives considered

- **Route `Reporter::note/warning` through `Node::Notice` now.** Rejected for this remediation: it
  changes the colour of every note, in a file another branch is changing, for no defect a user
  sees; v0.8's event authority is where the one path is designed.
- **Delete the variant.** Rejected for now: it touches the renderer's table drawing, which the
  same remediation is changing, and the variant's place in `HOST_ONLY_FORMS` is a guard against
  packages that costs nothing.
