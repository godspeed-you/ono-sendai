# ADR-1389: A file table of 100,000 values holds a fifth more than v0.6.6, and its fix waits for the core budget

- Status: discharged — the fix landed once ADR-1390 made room in the core binary (see
  *Discharged*, below)
- Date: 2026-12-03
- Spec refs: v0.7 §30.4, §46.7, §15.2, §15.3; v0.4.1 §35.3 (binary size); ADR-0863, ADR-0912
- Issues: #227, #230, #239
- Decided by: agent (autonomous)
- Follows: ADR-1387 (the measurements beside the gate), ADR-1237 (a cell's roles), ADR-1299 (a
  cell's items), ADR-1246 and ADR-1300 (two objects never read as one row), ADR-1159 (a file gets
  every row)

## Context

ADR-1387 reported the 100,000-value result's peak resident memory: lower in v0.7 at a terminal,
higher redirected to a file. The orchestrator read the terminal pair the other way round and asked
for the cause of a 22 MB difference. Measured again, interleaved, eleven runs a side
(`cat big.csv | from csv`, 100,000 rows of `id,name,value`, `VmHWM` sampled every millisecond,
load 6.2–6.5; `.ono-v070-run/logs/perf-rss-100k-file-066-v07-patched.log`):

| | v0.6.6 | v0.7 (`5eb21386`) |
|---|---|---|
| at a 40×120 terminal (a preview of 1,000 rows) | 90.2 MiB | 69.4 MiB |
| to a file, every row (`ONO_RENDER_TABLE_MAX_ROWS=0` for v0.6.6), 2,289,025 identical bytes | 97.0 MiB, 392 ms | **117.9 MiB, 438 ms** |
| `\| count` (the values alone) | 65.3 MiB | 65.5 MiB |

At a terminal v0.7 holds 21 MiB less: the preview builds cells only for the rows it shows
(ADR-1241). To a file — where v0.6.6, by default, wrote 1,000 rows and v0.7 writes all of them
(ADR-1159), so like for like means v0.6.6 told to write every row — v0.7 holds 20.9 MiB more
(+21.6 %) and takes 46 ms longer. Result retention is not it: with
`limits.history_items_per_result=1` both builds drop by the same 4.4 MiB, and `--plain` and
`--no-config` change nothing.

## The cause

A peak-tracking allocator around `Layout::render_described_styled(…, Presentation::Redirect)` for
the same 100,000 rows (`crates/ono-render/tests/file_render_memory.rs`) measured 42.3 MB at the
peak, 141 bytes a cell, for 2.3 MB written. Two things in v0.7's table make it:

1. **A cell is 80 bytes, where v0.6.6's was 32.** `ono_render::Cell` gained `roles: Vec<…>`
   (ADR-1237) and `items: Vec<String>` (ADR-1299) — two vectors, 48 bytes, empty in all but a
   handful of cells of a domain view. 300,000 cells × 48 bytes = 14.4 MB.
2. **The check that two objects never read as one row copies every row.** `reads_two_objects_alike`
   (ADR-1246, ADR-1300) hands `two_lines_alike` each row's cell texts as a fresh `Vec<String>`,
   which the map keeps as its key: a second copy of the whole table's text, while the table itself
   is alive — about 5 MB here, more for wider rows.

Neither is a feature's necessary cost: the roles and items are needed by few cells, and the check
needs to know whether a line repeats, not to keep it.

## Decision

1. **The fix is known and measured, and is not applied.** Boxing the rarely used parts
   (`extra: Option<Box<{roles, items}>>`, a 40-byte cell) and keeping a hash and an index per
   distinct line instead of the line (a line drawn again only to confirm a hash it shares) brings
   the in-process peak to 25.2 MB, 83 bytes a cell, and the shell's to **100.9 MiB, 403 ms** —
   3.9 MiB above v0.6.6, 17.0 MiB below v0.7 — with every `ono-render` test passing. But the
   static core binary (`x86_64-unknown-linux-musl`, budget 7,999,999 bytes, at 7,998,016) has 826
   bytes of slack in its executable segment and 212 in the read-only one before the next segment
   moves a page: the fix adds 1,200 bytes of code and 340 of unwind tables and the binary to
   **8,006,208 bytes, 6,209 over**. Each half alone is 8,002,112, 2,113 over; the cell half, rewritten
   to add no function of its own, still grew the unwind tables by 340 bytes. The budget is
   ADR-0863's and the run's brief keeps it; raising it is the owner's decision, so the fix waits.
2. **The red test is committed, ignored.**
   `crates/ono-render/tests/file_render_memory.rs::should_hold_a_file_table_in_proportion_to_the_text_it_writes`
   allows 96 bytes a cell (v0.6.6's shape measures about 77 this way; a quarter above it). It reads
   141 at this commit and 83 with the fix; it is `#[ignore]`d with its reason, and
   `docs/STATE.md` → *Deferred* names it. The diff is kept at
   `.ono-v070-run/scratch/perf/compact-file-table.patch` (`ono-render`'s `table.rs` and
   `value.rs` only).
3. **What the release says.** The release note and the run report state both rows of the table
   above and this cause. No box changes: §46.7 *Large results* is about a preview, which v0.7
   holds below v0.6.6, and §30.4's "unnecessarily huge terminal strings … solely for alignment"
   is about a terminal; a file table must be built whole for its widths, in both versions.

## Consequences

- A user who redirects a 100,000-row table to a file pays about 21 MiB and 46 ms more than under
  v0.6.6, for output v0.6.6 did not write by default.
- The fix lands with a decision on the core budget — raised by an ADR that supersedes ADR-0863's
  figure, or room found elsewhere in the core binary — and its test is then un-ignored.

## Alternatives considered

- **Apply the fix and raise the core budget here.** Rejected: the budget is the owner's figure
  and this run was told to keep it.
- **Call the cost intended.** Rejected: nothing a v0.7 feature does needs two empty vectors in
  every cell or a copy of every row.
- **Apply half the fix.** Either half alone crosses the same page.

## Discharged

The orchestrator kept the budget and asked for the room to be found. ADR-1390's shared stable
sort took the core binary from 7,998,016 to 7,969,344 bytes (`512ae0e4`), and the fix of decision 1
landed as it was measured here, in the next commit: the core binary stays at 7,969,344 bytes —
30,655 under budget, with 2,090 bytes of room left in its executable segment and 1,256 in its
read-only one — and the test of decision 2 runs un-ignored, 83 bytes a cell against the 96
allowed. The shell, same conditions as the table above (11 runs a side, load 6.2–6.7):

| | v0.6.6 | v0.7 before | v0.7 after |
|---|---|---|---|
| at a terminal | 90.0 MiB | 69.1 MiB | 68.7 MiB |
| to a file, every row | 96.8 MiB, 402 ms | 117.6 MiB, 436 ms | 100.8 MiB, 410 ms |

What remains above v0.6.6 on the file path, 4.0 MiB, is the cell's 40 bytes against 32 — the
pointer to its rare parts — and the hash map of the alike-rows check.

