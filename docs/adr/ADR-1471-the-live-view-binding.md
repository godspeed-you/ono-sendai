# ADR-1471: The live-view binding — a Deck view over an execution's own state, never a second consumer

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.9 §2 invariants 1–4, 8, 14–17, §4.1, §4.2, §5, §6.1, §6.2, §11, §21, §22.6, §23, §30.5, §30.6, §36.12–§36.14, §37.6, §43, §45.3, §45.11, §45.12; v0.2 §18.4, §31.28; v0.8 §20; ADR-0024, ADR-0958, ADR-1455, ADR-1469
- Decided by: agent (autonomous)

## Context

ADR-1469 found one presentation of a live stream in the Deck: the painted frames of a foreground
command (`ToHost::Live`), which cannot be browsed, and none at all for a live background job,
whose rows sit in its own model (`NativeJob.model`, ADR-0958) while the Deck's jobs view does not
even list it. §4.2 permits one internal object between an existing execution and an existing view,
holding references, bounded, not serialisable, and §5.5–§5.7 forbid a second subscription, a
view-owned domain cache and a hidden fan-out.

## Decision

1. **The execution's state is a `Feed`, owned by the execution.** A feed is the shared,
   presentation-facing face of one execution (`crates/ono-cli/src/deck/feed.rs`, `deck` tier): the
   execution's row model by identity, a count of the semantic updates it applied and the time of
   the last one, the identities removed since a view last looked, whether it reached a live drain,
   the link it was started on, and how it ended. It holds no stream and calls no provider.
   - A **background job** started in the Deck gets its feed when it is spawned
     (`run_evaluated_job`), sharing the job's existing model, status, failures and cancel handles.
     The job's existing drain (`JobFold`) reports each value it already folds or keeps: nothing is
     consumed twice and nothing changes in what the job keeps. The evaluator reports through a
     passive observer seam of the live presentation module (`crate::live::Watcher`,
     `live::job_spawned`) and never names the Deck (v0.8 §4.1, v0.9 §5.2, §5.3;
     `xtask/tests/deck_evidence.rs::should_keep_the_deck_out_of_the_evaluator_and_the_providers`).
     A job's feed is found by the job's own model in a small registry of the `deck` tier
     (`deck::feed::{register, of}`), which lets a feed go once its job is gone.
   - A **foreground command** in the Deck whose stream would have gone to the live region
     (`live::show`) is drained by the feed instead, on the same thread, in the same order, with the
     same failure collection: the region's fold (`live::apply`, ADR-0024) becomes the feed's fold.
     Outside the Deck, `live::show` is unchanged byte for byte.
   - `fg` of a native job in the Deck binds the job's feed instead of painting frames; what `fg`
     waits for, reports and returns is unchanged.
2. **A binding is the Deck host's view of one feed** (`deck/binding.rs`): the feed, a binding
   id, the follow state, the anchor, the selection, the bounded display buffer and the frame
   counters (ADR-1469's five classes). It lives on the host thread, is never serialised, and is
   dropped when its view is replaced or closed. Dropping it detaches the display buffer from the
   feed, so the memory goes with it (§22.6); the execution goes on.
3. **One execution, one feed, at most one bound view.** Reopening a job binds the feed the job
   already has; nothing reruns, nothing subscribes, and the job's number, command and model stay
   the same (§5.5, §11.7). A view reopened after its display buffer was released says that earlier
   display history is no longer available, when there was any (§11.7, §22.6).
4. **Liveness is an execution fact.** A view is live only when its execution reached a live drain:
   the job's fold or the foreground drain of an unbounded stream (§6.1). A backgrounded line that
   never reaches one — `sleep 10 &` — is never shown as live, and a static result is never
   refreshed (§6.2).
5. **A live line backgrounded in the Deck becomes the primary view** once its feed reports a live
   drain, unless another command's output replaced the primary view since (§11.4, §35.1, §44.1).
   The Deck never backgrounds a foreground command (§11.2).
6. **Replacement and closing never cancel.** A new primary result, a reopened history result or
   leaving the Deck drops the binding; the job runs on and stays in the jobs view (§11.5, §22.6).
   Cancelling stays where it was: Ctrl-C for the foreground command, `kill %N` for a job.
7. **The jobs view lists native jobs** with their number, command and state, read on the main
   thread from the session's own table, and Enter on a live job reopens it (§11.7, §21.4). A job
   that has no live view says so and names `fg %N`. Its state is the job's: running, done, failed
   or cancelled (`ono.job/1`).
8. **Generation guards.** Every binding has an id; a frame or a status of a binding the host no
   longer holds is dropped, so a late update cannot resurrect a closed view or overwrite a newer
   primary result (§30.5, §30.6).

## Consequences

- The painted-frame path of the Deck (`ToHost::Live`, `Primary::Live`, the Deck branch of
  `live::Region::draw`) is deleted (ADR-1469 item 2).
- The core build is unchanged: the feed, the binding and every hook that reports to them are in
  the `deck` tier (ADR-1453).
- Tests: `crates/ono-cli/tests/live_binding.rs` (mount, replace, reopen, cancel; the same job
  number, no new history entry, no new thread; the foreground and `fg`), the unit tests of
  `deck::binding`, `deck::feed`, and the churn case of §37.6.
- The v0.8 wording "Live view stopped" gives way to the execution's own outcome — `ENDED`,
  `CANCELLED`, `FAILED` (v0.9 §10.7, §14.6–§14.8); `deck_views.rs::should_say_a_live_view_stopped_once_it_has`
  asserts the same behaviour in the new words.

## Alternatives considered

- A second consumer of the stream for the Deck. Rejected: §5.5, §5.7.
- Copy the job's rows into the binding. Rejected: a second store of the same state (§5.6, §22.3).
- Keep painted frames and add scrolling to them. Rejected: painted lines lose the identities
  selection and anchors need (§7.7, §10.4).
