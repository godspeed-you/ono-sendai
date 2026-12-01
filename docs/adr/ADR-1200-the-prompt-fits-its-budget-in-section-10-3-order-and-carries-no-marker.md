# ADR-1200: The prompt fits its budget in §10.3's order, counts every job and carries no marker

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariants 12, 13), §3.6, §3.8, §10.2, §10.3, §11.1–§11.6, §18.6, §24.1,
  §24.3, §24.4, §25.1, §44.1; v0.5 §4.6, §8.6, §45.2; v0.2 §4.2, §30
- Issues: #231
- Decided by: agent (autonomous)
- Canonical earlier contracts: ADR-1136 (the prompt projects the context the earlier releases
  defined), ADR-0175 (the composition), ADR-0250 (the VCS segment), ADR-0558 (markers),
  ADR-1032 (the prompt reads published snapshots)
- Follows: ADR-1136 decisions 2, 5 and 6, which this record implements

## Context

ADR-1136 fixed what the prompt shows and left four things to #231's increment: the budget under
width pressure, the jobs count, the poisoned temporal lock, and `prompt.path`, which the catalogue
declared with "no prompt style reads it yet". Three defects surfaced on the way:

- The prompt had no budget at all. Only the working directory was shortened, to a fixed 32
  characters, so a linked, historical session in a deep checkout drew a prompt wider than a
  40-column terminal and wrapped the line being typed onto the next row.
- `+N` counted the process table (`Executor::jobs`) and missed every native background pipeline
  (`Session::native_jobs`), which `jobs` lists beside them.
- Since ADR-1141 a person reading without colour gets ADR-0558's markers. The prompt painted
  ` root` and the `[PAST]`/`[PAST?]` marker with `ui.prompt.root`, whose marker is `!`; the marker
  was printed and `Prompt::width` did not count it, so under `NO_COLOR` in historical context the
  editor placed the cursor two cells inside the prompt and the typed line overwrote it.

## Decision

1. **A budget, and §10.3's order.** The prompt may take two thirds of the editor's width (at least
   16 cells), so the line being typed keeps a third of the row. Until it fits, it is reduced in
   this order: the VCS branch (decoration, §10.3 item 5), the clock beside the historical marker
   (decoration of the marker), the `+N` jobs summary (item 4), the location shortened to its last
   component (`…/five`), the spatial place shortened to its last component, the location reduced to
   `…`, and the place dropped. **The link identity, ` root`, the historical marker and the
   terminator are never dropped** (invariant 13, §11.3, ADR-1136 decision 6): a prompt that cannot
   fit with them wraps rather than lose them.
2. **`+N` counts every job the shell holds** — the process table and the native background
   pipelines, as `jobs` lists them (§18.6, ADR-1136 decision 2).
3. **The prompt carries no theme marker.** Every prompt segment whose meaning matters is a word —
   the host's name, `root`, `[PAST]`, `[PAST?]` (v0.5 §45.2) — so a marker only repeats it, and the
   width the editor places the cursor by must be the width of what is printed. `Prompt::render`
   colours and sanitises each segment and never marks it. This amends ADR-0558 for the prompt row
   only; results, notes and diagnostics keep their markers.
4. **The historical marker is painted `ui.warning`**, the theme's role for a degraded or exceptional
   state (§11.2, §44.2), not `ui.prompt.root`, which is the privilege role. The word itself is
   `TemporalContext::prompt_marker()`'s, verbatim.
5. **A poisoned temporal lock** is recovered, never answered as the present: `coordinate()` returns
   the coordinate last committed (it is replaced whole, so no panic leaves half of one), `commit`
   publishes whatever became of the lock, and the prompt shows `[PAST?]` — with the clock where the
   recovered coordinate has one — because nothing vouches for the coordinate any more (ADR-1136
   decision 5). A poisoned lock never shows `[PAST]`.
6. **`prompt.path`** (v0.2 §30) is read: `smart` (the default, ADR-0175's shortening), `full` (the
   whole path) and `name` (the last component); home is `~` in all three, and any other word reads
   as `smart`, so a configuration that parsed before still starts the shell (v0.6.1 §32). Width
   pressure shortens whichever style was chosen.
7. Nothing here is a context record: the segments are read at each prompt from the context stack,
   the published spatial standing, the published temporal coordinate and the job tables (§3.8). The
   segment type is a private presentation detail of the prompt.

## Consequences

- `crates/ono-cli/tests/prompt_context.rs` proves the remote/local distinction, `[PAST?]` with the
  typed line beside it, the jobs count, the absent plan marker, the width budget at 40/60/80/120
  columns with and without colour, `prompt.path`, inspection independent of the prompt, and a
  wrapped or multiline command committed intact; `crates/ono-cli/src/repl.rs` holds the elevated
  identity and the reduction order as unit tests (the test host cannot become root);
  `crates/ono-cli/src/temporal/prompt.rs` holds `[PAST]` against `[PAST?]` and the poisoned lock;
  `crates/ono-editor/tests/frame.rs` holds the cursor after a prompt drawn without colour.
- A remote host literally named `local` would read like the local machine; `get context` and
  `get link` tell them apart. No such host was found in the wild, so nothing is spent on it.

## Alternatives considered

- **Count the marker in `Prompt::width`.** It would place the cursor correctly and still print
  `!  root` and `! [PAST?]` — a mark beside a word that already says it.
- **Drop the historical marker before the path, as §10.3's numbering read literally suggests**
  (exceptional state is item 3, the path item 2). Rejected: §11.3 requires the marker to stay
  visible for as long as the context is active, and invariant 13 puts uncertainty ahead of
  everything secondary.
- **A fixed budget per width tier (`WidthTier`).** The tiers are density defaults for results
  (ADR-1141); the prompt needs only "leave room to type", which a fraction says directly.
