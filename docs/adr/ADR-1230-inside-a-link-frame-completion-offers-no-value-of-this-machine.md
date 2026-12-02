# ADR-1230: Inside a link frame, completion offers no value of this machine, and says so

- Status: accepted; extended by ADR-1294 (no path of this machine is offered either)
- Date: 2026-12-01
- Spec refs: v0.7 §12.2, §30.3, §13.1; v0.2 §14.4; v0.4.1 §36.2
- Issues: #232 (review finding T-REV S5)
- Decided by: agent (autonomous)
- Supersedes: ADR-1203 decision 4

## Context

v0.7 §12.2 (MUST): "Candidate generation MUST continue to derive from the same grammar, command
registry, schema registry, provider metadata and context information used by execution and
introspection." Inside a `link` frame, execution asks the far side's providers (v0.2 §14.4).
Completion asked this machine's providers anyway, with a cache keyed by target alone, and
ADR-1203 decision 4 kept that as it was — an ADR waiving a MUST, which AGENTS.md §8 does not allow
without a recorded spec deviation. With guidance on, a remote `stop process` showed local PIDs
under "mutation yes".

Two remedies: answer from the link's providers, or say completion cannot.

## Decision

1. **Inside a link frame no provider value is offered.** The registry's own candidates — verbs,
   targets, options, the closed sets a contract declares — are the far side's too (the same
   contracts), and stay. Values only a provider knows are not asked of this machine's providers.
2. **The set says it is not whole** (v0.4.1 §36.2's `…`), so a lone registry candidate is never
   taken as the only answer, and **the guidance region says why**: a `values` fact, "not offered:
   the command runs on <host>, and only this machine's providers can be asked here". An empty
   partial set that carries facts gets the region on the second Tab for exactly this.
3. **Asking the link's providers per keystroke is not done in v0.7.** It is a network round trip
   on the editing path, which §30.3 allows only asynchronously and bounded; ADR-1203's detached
   read and cache would have to be keyed by link as well as target, and the link protocol has no
   completion query. That is a feature for the remote tranche, recorded on the state board, not a
   deviation: §12.2 is met by offering nothing derived from the wrong context.
4. The frame is read at every prompt from the session, so `enter link` and `leave` change what Tab
   offers from the next line on.

## Consequences

- `crates/ono-cli/tests/guidance_pty.rs::should_offer_no_local_value_inside_a_link_frame_and_say_why`
  — under `testbox://`, `get user ro` Tab inserts nothing and the region says why; after `leave`,
  the same Tab completes `root` again.
- `crates/ono-editor/tests/guidance.rs::should_show_why_a_partial_set_offers_nothing_yet` holds the
  editor's half.
- A user on a link types values by hand, or reads them with `get <target>` on the far side.

## Alternatives considered

- **Mark local values as local.** Rejected: a candidate that names the wrong machine's object is
  still offered for insertion into a command that runs elsewhere, under "mutation yes".
- **A spec deviation keeping local values.** Rejected: there is no evidence the MUST is
  unimplementable; offering nothing is compliant.
