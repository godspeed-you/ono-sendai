# ADR-1313: The writers of cursor and erase sequences are six, each owning the terminal in its own phase

- Status: accepted
- Date: 2026-12-02
- Spec refs: v0.7 §2 (invariants 3, 4, 9, 17), §10.4, §18.3, §18.4, §19.4, §41.3; v0.8 §4.6
- Issues: #236, #232, #239 (FINAL-ARC S3)
- Decided by: agent (autonomous)
- Amends: ADR-1188 (decision 1, "`live::Region` is the only code that draws a frame over the previous
  one … none writes a cursor sequence of its own"), ADR-1216 (its "in-place repaint" row, "two
  owners"), ADR-1186 (the progress line as an in-place writer the other two did not name)

## Context

Three records of the tranche describe who moves the cursor and erases the screen, and they
contradict each other and the code. ADR-1188 decision 1 says `live::Region` is the only code that
draws over a previous frame and that no caller writes a cursor sequence of its own. ADR-1216's
"in-place repaint" row says there are two owners, the region and the editor's `Renderer`, "the
picker as above". ADR-1186 specifies a third in-place writer, the progress line, which neither
names. The final architecture review (FINAL-ARC S3) counted at least five. This record states the
set as it is at the tranche's head, read from the sources, and how they are kept from writing over
one another, so the next reader starts from the truth rather than from three partial claims.

## Decision

1. **The writers.** These, and only these, write cursor-movement or erase sequences in a shipped
   crate:

   | Writer | Where | What it writes | Stream |
   |---|---|---|---|
   | the editor's `Renderer` | `crates/ono-editor/src/terminal.rs` | the prompt frame redrawn in place: `ESC[nF`, `ESC[2K`, `ESC[2G`, `ESC[J`, the cursor's column; `ESC[2J ESC[H` for Ctrl-L (ADR-1281) | stdout |
   | the full-screen frame painter `ono_editor::paint` | `crates/ono-editor/src/terminal.rs` | whole frames on the alternate screen, row by row, then erase below; used by the map, the timeline and a package's view or lens | stdout |
   | `live::Region` | `crates/ono-cli/src/live.rs` | a frame over the previous one: `ESC[nA ESC[0J`; used by a live stream's table, `fg` of a live job, the `view` browser | stdout |
   | the progress line | `crates/ono-cli/src/progress.rs` | `\r<line> ESC[K` from its ticker thread, `\r ESC[K` to take it down | stderr |
   | the inline spatial picker | `crates/ono-cli/src/spatial/interactive.rs` (`ERASE_FROM_HERE`) | `\r ESC[2K ESC[2G ESC[J \r` before each frame, ADR-1281's rule copied | stdout |
   | `terminal::start_stderr_on_a_fresh_line` | `crates/ono-cli/src/terminal.rs` | a row of blanks and `\r` after a program's unterminated output | stderr |

   Mode switches — raw mode, the alternate screen's `?1049h/l`, bracketed paste, the restore list
   of `set terminal sane` and the signal handler — are not in this table: they set modes, they do
   not draw.
2. **Coordination is by phase, not by lock.** At any moment one phase of the session owns the
   terminal, and only that phase's writer runs:
   - *reading a statement*: the `Renderer` (and, inside it, the guidance region);
   - *running a statement in the foreground*: the region of the command that asked for one, or
     the inline picker, or — on standard error — the progress line of the one foreground
     operation (ADR-1248); a program handed the terminal suspends the progress line first
     (ADR-1186 decision 5) and gets the screen to itself;
   - *a full-screen view*: `paint`, on the alternate screen, inside its guard;
   - *between a program and the next prompt*: `start_stderr_on_a_fresh_line`.
   The phases follow one another on the shell's one thread; a background job draws nothing at the
   terminal (ADR-1248). The progress line's ticker is the one writer on a second thread. It writes
   standard error under the stream's lock, one whole line per write, and is taken down before the
   operation's result is written. A diagnostic written to standard error *while* an apply runs
   would interleave with it at line granularity; at the tranche's head no `diagnostic!` is
   written inside the apply loop, which is why this is latent and not a defect.
3. **"Never erase from the screen's home" (ADR-1281) holds in each writer separately.** The
   `Renderer` and the picker erase from column two of their own first row; `live::Region` erases
   only the rows it painted, so it never reaches above its frame; `paint` owns the alternate
   screen. There is no shared primitive that enforces it.
4. **v0.8 consolidates.** v0.8 §4.6 asks for one event authority over the terminal. That increment
   puts the progress line, the picker and the region on one primitive that carries the
   no-erase-from-home and height rules as its methods, and serialises standard error. Until then a
   new writer of a cursor or erase sequence is added to this table by the record that adds it.

## Consequences

- ADR-1188 decision 1 holds for *output repainted in place on standard output* by a command — the
  live table, `fg`, `view` — and not for the terminal as a whole. ADR-1216's "two owners" row reads
  "six writers, one per phase, as ADR-1313 lists them".
- The table is checked against the sources by the sanitisation scan's register of terminal writers
  (`xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`), which
  fails on a function that writes a standard stream and is not registered; it does not by itself
  tell a cursor sequence from text, so the table is maintained by the records that change it.
- Tests that hold the rules each writer keeps: `crates/ono-cli/tests/multiplexer_pty.rs`
  (no frame erased from home, the editor and the picker), `crates/ono-cli/tests/live_render.rs`
  (the region), `crates/ono-cli/tests/progress_pty.rs` (the progress line taken down, suspended for
  a program), `crates/ono-cli/tests/handoff_pty.rs` (the fresh line after a program).

## Alternatives considered

- **Move the progress line onto a one-row region now.** Rejected for this remediation: it is a
  refactor of `live.rs`, which the product-fix branch of the same remediation is changing, and it
  fixes no defect a user sees; it is what v0.8 §4.6 builds.
- **Correct ADR-1188 and ADR-1216 in place.** Rejected: AGENTS.md §8 keeps accepted records'
  history; a later record that states the set and amends them is the form.
