# ADR-1188: In-place updates are one region drawn where the profile allows, and `fg` appends elsewhere

- Status: accepted — amended by ADR-1313 (decision 1 holds for output a command repaints on standard output; the terminal has six writers, one per phase); amended by ADR-1337 (the region owns the height rule: a frame fits the screen less one row)
- Date: 2026-12-01
- Spec refs: v0.7 §2 (invariants 3, 4, 9, 17), §4.8, §5.6, §18.1, §18.4, §18.5, §43.2, §46.3, §47
  ("Live regression")
- Issues: #236
- Canonical earlier contracts: ADR-0024 (in-place rendering is a presentation over the values),
  ADR-0034 (`watch` is a polling diff), ADR-0958 (foregrounding changes the attachment, not the
  result), ADR-1127 (crosswalk row "live in-place updates": three copies of one repaint),
  ADR-1165 (`cursor_movement`), ADR-1166 (a live stream at a terminal that is not driven is
  appended)
- Decided by: agent (autonomous)

## Context

v0.7 §18.4: "Where the baseline requires in-place TTY updates, those updates SHOULD use the
host-owned view/render path and terminal capability service rather than bespoke ANSI code".
ADR-1127 found three copies of the same repaint — `live::repaint`, `context_jobs::repaint` and
`view::browse` — each writing `ESC [ n A ESC [ 0 J` itself. All three render their rows through the
host view tree already; what was copied is the region: how many rows the last frame took, moving
up over them, erasing, writing the new frame.

ADR-1166 made a live stream at a terminal whose output may not be repainted (`--plain`, `TERM=dumb`,
an unnamed terminal) append its frames. `fg` of a live native job was left out: it repainted where
the cursor may move and showed nothing at all elsewhere until the job ended (docs/STATE.md, F1
remediation).

## Decision

1. **One region.** `live::Region` is the only code that draws a frame over the previous one. It is
   obtained from the session's profile (`Region::at(&profile)`), which answers `None` where
   `cursor_movement()` does not hold — so no caller can repaint at a terminal the profile says may
   not be driven, and none writes a cursor sequence of its own. The live table of a stream, the
   live table of a foregrounded job and the `view` browser draw through it; the bytes they write
   are those they wrote before.
2. **`fg` appends where it cannot repaint.** Where the region is refused and standard output is
   still a terminal, `fg` of a live job writes the job's frames below one another with ADR-1166's
   frame rule: at most one per interval, none when nothing changed, the rows added or changed as a
   plain table with its header and a line `removed <identity>` per row that left. The last state is
   on the screen when the job ends, so it is not printed again, and it is the job's result exactly
   as in the repainting path (ADR-0958). Where standard output is not a terminal nothing changes:
   the job is waited for and its values shown once.
3. **No semantic change.** The values, the status `fg` returns, Ctrl-C and retention are those of
   ADR-0958; only the drawing differs (§18.1, §43.2).

## Consequences

- The refactor changes no test; the existing `watch`, live-table and `fg` suites pass unchanged
  (`crates/ono-cli/tests/watch_live.rs`, `watch_host.rs`, `jobs_attach.rs`, `view.rs`).
- New proof: `crates/ono-cli/tests/live_render.rs::should_show_a_live_jobs_frames_on_fg_where_the_terminal_cannot_be_repainted`
  (`TERM=dumb` and `--plain`). The redirected-`watch` regression proof joins it in
  `live_render.rs` with its own increment.
- The three callers keep locking standard output and rendering through the host view tree, so
  `xtask/tests/presentation_evidence.rs`'s register of terminal writers is unchanged; the region
  draws what they rendered.

## Alternatives considered

- **A region in `ono-render`.** The renderer produces lines and writes nothing; the region is the
  session's use of a terminal, as `sink.rs` is.
- **Repaint the job's whole table, appended, each frame.** ADR-1166 rejected it for streams for the
  same reason: only what changed carries information.
