# ADR-1366: Every terminal writer names the test that drives hostile text through it

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.7 §32.1, §32.2, §20.4, §46, §47; v0.4.1 §66.8
- Issues: #229, #239 (FINAL-TST; ADR-1356's open box "One sanitisation boundary on every path to a
  terminal"); review SEC-6
- Decided by: agent (autonomous)
- Follows: ADR-1150 and ADR-1155 (the one boundary and the scan that holds the source to it),
  ADR-1316 (a box is ticked only on a proof that can fail), ADR-1356

## Context

`docs/ACCEPTANCE.md` §4.13.4 "One sanitisation boundary on every path to a terminal" stayed open in
ADR-1356: the boundary scan of `xtask/tests/presentation_evidence.rs` holds every function that
writes to a standard stream to a registered call through which value text passes, but a
registration is a claim about the source. Eight writers that interpolate data had no test that put
hostile text through them at a terminal, and `ono_editor::terminal::paint` writes its lines as
given, so its callers carry the boundary and none of them was proved for it either. Nothing kept a
new writer from being registered the same way.

## Decision

1. **The register names the proof.** Each entry of `TERMINAL_WRITERS` carries, beside its
   boundary, the tests (`path::name`) that drive hostile text through the writer's real path; a
   writer that value text cannot reach says so in a sentence beginning `no value text: `. The scan
   reports a writer with a boundary — or one of `PASS_THROUGH_WRITERS`, the painter whose callers
   carry the boundary — that names no proof, and a proof that is not a test in that file or is
   ignored.
2. **A proof is a real path.** `crates/ono-cli/tests/terminal_writers.rs` puts an OSC 0 title, OSC
   52, OSC 8, a CSI, a C1 CSI, NEL, a bidi override, a zero-width space, a bare ESC, BEL, a carriage
   return and a newline before a line of its own into the data a writer is given — a directory, a
   file, a source line, a process, a package's manifest — runs the real `ono` the way a person meets
   the writer, into a pipe and at a pseudo-terminal, and asserts that none of it arrives raw, that
   no line is forged, and that it stays visible as escapes. Two writers no value text reaches
   through the shell are proved as directly as they can be: the result footer is called by the test
   binary run again under a terminal, and the install question's only data is a profile name the
   manifest holds to a kebab-case slug, so the proof is that a hostile one is refused, quoted inert,
   before any question.
3. **The listening agent's audit line is a terminal render too.** It goes to the agent's standard
   error, the operator's terminal when the agent runs in the foreground, and quotes the target a
   peer asked for; it passes the boundary whole (a `fix(remote)` commit, SEC-6 narrowed on the
   board). `--complete`'s document left C1 and format characters raw; it is written with `to json`'s
   escapes now (a `fix(cli)` commit).

Each proof passes on the tree and was seen to fail with the writer's boundary taken out — a
mutation guarded by a flag file, so one build served all of them, then reverted (the patches are
`boxes2-sanitise-mutations{,-2}.patch` in the run's logs):

| Writer | Proof | Shown to fail by |
|---|---|---|
| `Reporter::note` | `should_write_a_note_that_names_a_hostile_path_inert` | the note's `sanitise` removed |
| `Reporter::notice` | `should_write_a_scope_notice_that_names_a_hostile_declared_path_inert` | the notice written without `sanitise` and `paint` (paint sanitises too) |
| `Reporter::warning` | `should_write_a_warning_that_names_a_hostile_history_path_inert` | the warning's `sanitise` removed |
| `Reporter::diagnostic` | `should_write_a_parse_diagnostic_that_quotes_hostile_source_inert` | the message's and the echoed line's `sanitise` removed |
| `Reporter::error` | `should_write_an_error_that_quotes_a_hostile_path_inert` | the message's `sanitise` removed |
| `report_fallback` | `should_write_an_adapters_fallback_note_that_names_a_hostile_path_inert` | the error message's `sanitise` removed |
| `read_answer` | `should_refuse_a_hostile_profile_name_before_the_install_question_can_quote_it` | the slug rule removed (the question is asked) |
| `Sink::write_footer` | `should_write_the_result_footer_inert_whatever_it_is_given` | the text written instead of the status node |
| `sink::write_text` | `should_list_a_job_whose_command_line_is_hostile_inert` | the lines written instead of the text node |
| `live::repaint` | `should_draw_a_live_table_whose_rows_are_hostile_inert` | the rows written as JSON instead of the table (rich) |
| `live::Frame::write` | the same, and `should_draw_a_live_jobs_table_whose_rows_are_hostile_inert_on_fg` | the same, appended (`--plain`, both) |
| `context_jobs::repaint` | `should_draw_a_live_jobs_table_whose_rows_are_hostile_inert_on_fg` | the same, on `fg` (rich) |
| `view::browse` | `should_draw_the_view_browser_and_its_pane_inert_over_hostile_rows` | the rows written as JSON instead of the table |
| `spatial::interactive::pick` | `should_draw_the_picker_inert_when_the_places_a_selector_names_are_hostile` | the rows' `sanitise` removed |
| `pick_by_number` | `should_ask_by_number_inert_when_the_places_a_selector_names_are_hostile` | the rows' `sanitise` removed |
| the prompt (`repl::run`, `read_plain_line`) | `should_draw_a_prompt_whose_directory_is_hostile_inert_in_every_editor` | `Prompt::render` writing a segment without `sanitise` and `colour` |
| the editor's frames (`repl::run`) | `should_draw_pasted_hostile_text_inert_in_the_line_editor` | `RowDraft::finish` without `paint` |
| `ono_editor::paint` ← the map | `presentation_security.rs::should_draw_a_hostile_place_name_inert_in_the_full_screen_map` | the opening frame's, and separately the map view's place, `sanitise` removed |
| `ono_editor::paint` ← the timeline | `should_draw_the_full_screen_timeline_inert_over_a_hostile_place`, `should_draw_the_timelines_why_overlay_inert_over_a_hostile_subject` | `ono-temporal-render`'s `safe` returning its text; the `W` overlay built from the raw record |
| `ono_editor::paint` ← a package's view | `kuang_views.rs::should_render_a_hostile_plugin_tree_sanitised` | the tree's strings painted raw; `append_frame` likewise (plain) |
| `main::write_answer` (`--complete`) | `should_answer_complete_with_hostile_file_names_inert` | red before the fix |
| `StderrAudit::record` | `ono-remote/tests/audit.rs::should_write_one_inert_audit_line_for_a_hostile_target_a_peer_asked_for` | red before the fix |
| the register | `presentation_evidence.rs::should_report_a_terminal_writer_whose_hostile_text_proof_is_missing_in_a_mutated_register` | a writer with no proof, the painter with none, a renamed, an ignored and a missing test, an empty reason |

The removed-identity line of a live table (`removed <identity>`) quotes an object's identity, which
is a device and an inode for a file; it passes the same `sanitise` and no data path makes it
hostile. The progress line's label is a `&'static str` the shell wrote.

## Consequences

- §4.13.4 "One sanitisation boundary on every path to a terminal" is ticked on these proofs.
- A new terminal writer is registered with its proof or its reason, or the scan fails.
- Found on the way and recorded on the board: `jobs` lists a job whose command line holds a newline
  over two lines (`sink::write_text` keeps a builtin's line ends).
- Tests: `crates/ono-cli/tests/terminal_writers.rs`,
  `xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`,
  `::should_report_a_terminal_writer_whose_hostile_text_proof_is_missing_in_a_mutated_register`.

## Alternatives considered

- **Prove each writer with a unit test of its boundary function.** Rejected: the box is about the
  path to the terminal, and a writer that composes its line around the function it is registered
  with passes such a test.
- **Treat the audit line as a log record only.** Rejected: the record goes to standard error, and
  standard error is a terminal whenever the agent is run at one.
