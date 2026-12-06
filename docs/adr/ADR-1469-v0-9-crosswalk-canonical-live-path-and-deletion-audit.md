# ADR-1469: v0.9's one live path — the crosswalk, the live-path inventory and the deletion audit

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §0.2, §0.3, §0.6, §0.7, §3, §4, §5, §36.1, §40 (Phase L1), §42, §43, §45; v0.2 §11, §18, §31.14, §31.15, §31.28; v0.5 §7.5, §18; v0.8 §20; ADR-0024, ADR-0958, ADR-1166, ADR-1188, ADR-1450, ADR-1455
- Decided by: agent (autonomous)

## Context

v0.9 makes existing live behaviour usable inside the Deck for hours without a second live-data
model (§0.3, §48). Issue #254 asks, before any binding code, for one written canonical path from
provider to `Stream<T>` to view to Deck, an inventory of every live path v0.2–v0.8 left, a list of
prototype or duplicate live machinery to delete or migrate, and a map of §3's ownership matrix onto
the tree. ADR-1450 is that map for v0.8; this record extends it and names only what v0.9 touches.

The inventory was taken on `4bd87e61` (the v0.8.0 release plus an evidence-only record).

## Decision

### The canonical live path

```text
provider            Provider::subscribe (ono-provider-api) — or, where it refuses, the
                    snapshot the watch runtime polls (ono_command::impls::watch::polled)
   |
watch runtime       ono_command::impls::watch::watch_stream: one ValueStream, Boundedness::Unbounded,
                    events `ono.<target>-event/1` {kind snapshot|added|changed|removed, at, the
                    object, changed, source subscription|poll}; `tail file`, `tail journal` follow
                    through ProviderProducer::following the same way
   |
pipeline            ono_pipeline::{ValueStream, StreamSink}: bounded channels (64), CancelToken,
                    blocking backpressure; `where`/`select`/`take` stream through unchanged
   |
end of the line     one of three consumers, chosen by the evaluator as before:
                    (a) foreground at a terminal — live::show (repainted region) or live::append;
                    (b) a background job — JobFold folds events into NativeJob.model by identity
                        and keeps other values in the job's capture (ADR-0958);
                    (c) redirected or piped — a serializer (ADR-0954)
   |
presentation        Rich TTY: live::Region. Deck: the v0.9 live-view binding (ADR-1470) over the
                    same model, drawn by the Deck host (ADR-1455) — never a second consumer, never
                    a second subscription
```

`map --live` at a terminal is the specialized v0.4/v0.5 view of `spatial::interactive` with its
own temporal cursor (`spatial::cursor`), hosted in the Deck's primary slot through the
`ono-view-host` provider since v0.8 (#243, ADR-1452); piped `map --live` is
`spatial::live::stream` over `watch_events`. KUANG/11 streams reach the same pipeline through the
supervisor's credit-bounded out-streams (queue depth 16) and the host's `object.subscribe` /
`object.watch` pumps; KUANG/11 views mount through `kuang_views::ShellViews`. A remote watch is the
same path with `RemoteProvider::subscribe` over the link's credit window (32).

No step of this path knows whether the Deck exists; v0.9 adds nothing above "presentation".

### The crosswalk

| Concept (v0.9) | Canonical earlier contract | Owner in the tree | Status | Closes the gap |
|---|---|---|---|---|
| typed values (§3) | v0.2 `Value` | `ono_value::Value` | complete | — (displayed only) |
| live pipeline (§3) | v0.2 §11.1 `Stream<T>` | `ono_pipeline::ValueStream`, `StreamSink` (`crates/ono-pipeline/src/stream.rs`) | complete | — (hosted, never replaced) |
| stream boundedness (§3) | v0.2 §11.1; v0.4.1 Appendix E | `ono_pipeline::Boundedness`; `ExecutionClass` (`crates/ono-command/src/contract.rs`) | complete | — |
| backpressure (§3, §13.1) | v0.2 §11.2; v0.2 §31.15 | bounded pipeline channels (`DEFAULT_CAPACITY`); KUANG/11 credit (`queue_depth`); link credit (`DEFAULT_CREDIT`) | complete | — (never replaced; the Deck adds no queue, #259) |
| cancellation (§3) | v0.2 §18.5 | `ono_pipeline::CancelToken`; `JobRun::stop` (`crates/ono-cli/src/session.rs`); the Deck's Ctrl-C as `SIGINT` (ADR-1455 decision 6) | complete | — (routed, #255) |
| foreground/background (§3, §11) | v0.2 §18; ADR-0956, ADR-0958 | `ono_process::Executor`; `Session` native jobs (`NativeJob`, `JobRun`) | complete | — (presented, #255) |
| provider subscribe/poll (§3) | v0.2 §18.2, §31.14 | `Provider::subscribe`; the watch runtime's poll fallback; the event's `source` field | complete | — (#260 shows the fact) |
| stable object identity (§3, §7.2) | v0.2 schemas; v0.4 identity | `RecordValue::identity` (`crates/ono-value/src/record.rs`); `ono.process/1` identity `[pid, started]` | complete | — (#258 keys rows by it) |
| live spatial topology (§3, §9.2) | v0.4 §29 | `spatial::interactive::run_map_view`; `spatial::live::stream` | complete | — (hosted, #260) |
| temporal event (§3) | v0.5 §6 | `ono_temporal_core` `TemporalEvent`, `ono.temporal-event/1` | complete | — |
| temporal coverage/gap (§3, §15) | v0.5 §7.5, §8 | `ono_temporal_core::{TemporalCoverage, TemporalGap}`; `ono.temporal-gap/1`; `ono_temporal_render` | complete | — (rendered, #260) |
| temporal pause/rewind (§3, §9.2) | v0.5 §18 | `spatial::cursor` (pause, step, gap, return to now) | complete | — (#260 proves it in the Deck) |
| rich TTY profile (§3) | v0.7 §20 | `ono_render::TerminalProfile`; `ono_cli::terminal` | complete | — |
| Deck composition (§3) | v0.8 §3 | the `deck` tier of `ono-cli` (ADR-1450, ADR-1453) | complete | — |
| terminal ownership (§3, §18) | v0.8 §14; ADR-1451 | `ono_editor::lease`; the Deck's handover hook (`deck/port.rs`) | complete | — (#261 hardens it under load) |
| view lifecycle (§3, §5.8) | v0.2 §31.28 | `ono-view-host`; KUANG/11 `MountedView` | complete | — |
| plugin views (§3, §26) | v0.2 §31.27 | `kuang_views::ShellViews` over `ViewHost`/`MountedView` | complete | — (#262 bounds them) |
| live view (§4.1) | — a description of a view/execution relationship, not a type | — | complete | — (no type is created) |
| live-view binding (§4.2) | none | absent; the Deck shows only a foreground command's painted frames (`ToHost::Live`, `Primary::Live`) | absent | #255 (ADR-1470) |
| follow state (§4.3) | none | absent | absent | #256 |
| view cursor (§4.4) | none | absent; the Deck's result table selects by row index | absent | #256, #258 |
| latest position (§4.5) | none | absent | absent | #256 |
| unseen update count (§4.6) | none | absent | absent | #256 |
| display retention (§4.7, §22) | none; v0.4.1 §23 bounds captures, not displays | partial: the Rich TTY live table keeps a screen-high tail (`live::absorb`), the Deck keeps 5,000 captured lines (`MAX_TEXT_LINES`) | partial | #257 |
| view truncation (§4.8) | none | absent | absent | #257 |
| render coalescing (§4.9, §12) | v0.2 §18.3; ADR-0024 | partial: `live::FRAME` (250 ms) coalesces a stream's frames; the Deck host draws on a dirty flag at a 16 ms tick | partial | #259 |
| currentness indicator (§4.10, §14) | none — derived from existing facts | partial: the Deck's `Live view · updated HH:MM:SS` and `Live view stopped` (#249) | partial | #260 |
| specialized live view (§4.11) | v0.5 §18; v0.2 §31.27 | `spatial::interactive` with `spatial::cursor`; KUANG/11 views | complete | — |
| remote link continuity (§14.9, §20) | v0.2 links; `ono.link/1` states `defined`, `connected`, `closed` | `ono_protocol::Link`, `ono_remote::RemoteProvider`; no reconnect exists | partial — a link that fails ends a remote stream as if it had ended cleanly | #260 |
| secret redaction before display retention (§16.8, §28.4) | v0.7 §17.4; ADR-0262, ADR-1235 | `ono_history::Policy` through `ResultHistory::retain_with` for retained results | partial — live frames and job state are drawn unredacted, retained only as painted text | #257 |
| jobs in the Deck (§11.7, §21.4) | v0.2 §18.4; ADR-0958 | the Deck's jobs view (`deck/mod.rs` `jobs_of`) | partial — it lists external jobs only, so `watch … &` is invisible there | #255 |
| KUANG/11 overflow (§13.6) | v0.2 §31.15; `docs/contracts/kuang/protocol.v1.yaml` | `ono_kuang_supervisor` emit/credit; `record_overflow` | complete | — (never overridden) |
| KUANG/11 view memory (§26.4, §28.6) | v0.2 §31.28 (SHOULD) | `ono_kuang_supervisor::view::validate_tree` (depth only); the Deck's oversized-view degradation (#250) | partial | #262 |

### The live-path inventory (at `4bd87e61`)

| # | Path | Owner | Deck today | Routed to |
|---|---|---|---|---|
| P1 | foreground `watch` at a terminal | `live::show` → `live::Region::draw` | painted frames through `deck::output::live` → `Primary::Live` (no browse, a frame every 250 ms) | #255, #256, #258, #259 |
| P2 | foreground live stream at a non-repaintable terminal | `live::append` | — (the Deck needs cursor addressing) | unchanged |
| P3 | a background job's live stream | `JobFold` → `NativeJob.model`; other values into the job's capture | not shown; `jobs_of` omits native jobs | #255, #257 |
| P4 | `fg` of a native job | `context_jobs::attach` → `live::Region::draw` | painted frames as P1 | #255 |
| P5 | `map --live` at a terminal | `spatial::interactive::run_map_view`, re-projected every second in its own loop | mounted in the primary slot (#243) | #260 (hosting proven), finding F1 |
| P6 | piped `map --live` | `spatial::live::stream` over `watch_events` | serialised; never a Deck view | unchanged |
| P7 | KUANG/11 stream into a pipeline | supervisor out-stream, credit-bounded | as P1/P3 | #262 |
| P8 | KUANG/11 view | `kuang_views::ShellViews` | mounted in the primary slot (#250) | #262 |
| P9 | remote watch | `RemoteProvider::subscribe` | as P1/P3; a link failure reads as a clean end | #260 |
| P10 | `tail file`, `tail journal` | `ProviderProducer::following` | as P1/P3 (records without identity: a growing tail) | #257 |

### Deletion and migration list

1. **No `Live<T>`, `StateObservation<T>`, `EventObservation<T>`, `StreamGeneration`, `Watermark` or
   `LiveExecution` exists** in `crates/`, `xtask/src/` or `docs/contracts/`; the only hits are the
   names in forbidden lists of ADRs, `docs/ACCEPTANCE.md` and the evidence tests. Nothing to
   delete; `xtask/tests/live_evidence.rs` keeps it so (§36.1).
2. **The Deck's painted-frame path for live streams** (`ToHost::Live`, `Primary::Live`, the Deck
   branch of `live::Region::draw` for P1 and P4) is replaced by the binding (#255) and deleted in
   the same tranche: one presentation path per live stream in the Deck, not two.
3. **Kept, recorded as finding F1:** the interactive map re-projects its scene every second in its
   own key loop (P5) while piped `map --live` uses `watch_events` (P6). Both are v0.4/v0.5
   semantics, which §9.2 leaves authoritative; moving the interactive map onto the watch runtime
   would change its cadence and its event stepping, a semantic change outside a presentation
   release. The Deck hosts it unchanged.
4. **Kept:** `ExecutionClass::LiveView` (`crates/ono-command/src/contract.rs`) is v0.4.1 Appendix
   E's execution class of a stage, not a live data type.

### Findings the inventory makes, each routed

- **F2 — the Deck does not list native jobs** (`jobs_of` reads `Executor::jobs()` only): a
  `watch … &` started in the Deck is invisible in its jobs view. Fixed by #255.
- **F3 — a job's per-item failures are kept without a bound** (`drive.rs`, the job's `failures`):
  a polled watch whose items fail on every cycle grows them for as long as it runs. A §29.6 soak
  dimension ("job registry artifacts"); measured and fixed under #263 if the soak shows growth.
- **F4 — a remote stream whose link fails ends as a clean end**: `RemoteProvider::subscribe`
  drops the failure the link sends. §14.9 and §44.4 forbid a continuity the evidence does not
  support. Fixed by #260.
- **F5 — live display is not redacted**: the Deck's display of live values never passed the
  history policy; with a retained display buffer (#257) it must. Fixed by #257.
- **F6 — KUANG/11 `object.subscribe` ignores the overflow a plugin asks for** (`_overflow` in
  `kuang_services.rs`) and `object.watch` takes whole seconds only. Host policy has final
  authority (v0.2 §31.15), so neither breaks a v0.9 guarantee; recorded on the board.

### New state the tranche may add (§0.7)

Every field v0.9 adds falls into one of §0.7's five classes, and the review of each subsystem
checks it (§43):

| Class (§0.7) | Fields |
|---|---|
| view cursor / follow state | follow or browse; the anchor (a row identity or a record sequence); the selected identity |
| bounded display buffer metadata | retained append records with their sequence and estimated bytes; counts received, evicted; the oldest retained sequence and time |
| render scheduling metadata | a pending flag, the next allowed frame time, counters of frames requested, painted and coalesced, bytes written |
| existing job/stream/view reference | a job number or a command generation; shared handles on the job's model, status and failures; the binding's id |
| existing semantic continuity/coverage reference | `ono.temporal-gap/1` records as the stream delivered them; the link a stream was started on |

No domain cache, event ledger, subscription graph, semantic clock or action engine.

## Consequences

- #255–#262 build on the owners above; a concept marked absent is created by the issue named, and
  nowhere else. `xtask/tests/live_evidence.rs` checks that every §3 and §4 concept has one row.
- The Deck loses a path (item 2) and gains one binding: the subtraction test of §0.7 is answered by
  item 1 (nothing to delete) and item 2 (one path instead of two).
- F1 and F6 stay as they are and are listed on `docs/STATE.md`; F2, F4 and F5 are fixed in this
  tranche; F3 depends on measurement.

## Alternatives considered

- Move the interactive map onto `watch_events` now. Rejected for v0.9: a semantic change to a
  specialized view §9.2 says v0.9 must not redefine.
- Give the Deck its own consumer of the stream beside the job's. Rejected: two consumers of one
  execution is the hidden fan-out of §5.7; the binding reads the job's own model.
