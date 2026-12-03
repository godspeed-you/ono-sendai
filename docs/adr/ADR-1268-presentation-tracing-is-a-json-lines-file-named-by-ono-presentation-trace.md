# ADR-1268: Presentation tracing is a JSON Lines file named by `ONO_PRESENTATION_TRACE`

- Status: accepted — amended by ADR-1331 (the file is opened without following a symlink, must be a regular file the user owns, and is made 0600 when it already exists)
- Date: 2026-12-01
- Spec refs: v0.7 §5.8, §27.3, §31.2, §34.1–§34.3, §44.4
- Issues: #238
- Canonical earlier contracts: ADR-0549 and ADR-0936 (a diagnostic write never ends the shell),
  ADR-1173 (a process-environment switch a script cannot set for itself), ADR-1191
  (`history.result_ref_evicted`'s subject, the tombstone), ADR-1141 (the capability record and the
  profile), ADR-1156 (the descriptor), ADR-1167 (the fallback), ADR-1202 (the guidance region)
- Decided by: agent (autonomous)

## Context

§34.1: developers "SHOULD be able to inspect rich TTY presentation decisions without attaching a
debugger". §34.2 lists useful events — `presentation.profile_selected`,
`presentation.capabilities_detected`, `presentation.descriptor_resolved`,
`presentation.view_selected`, `presentation.render_fallback`, `presentation.guidance_request`,
`presentation.completion_request`, `presentation.resize`, `history.result_ref_evicted` — and
§34.3 forbids recording "full sensitive command results by default". The repository has no
tracing or logging facility: no `tracing` or `log` dependency, no debug variable. Writing traces
to standard error would interleave them with the line editor's drawing at a terminal and with
`2>` captures in scripts; standard output is machine output (§27.3). ADR-1191 left eviction
silent apart from the tombstone.

## Decision

1. **One switch, the process environment's `ONO_PRESENTATION_TRACE`**, naming a file. Unset or
   empty, nothing is traced and the cost is one check of a value initialised once. It is read from
   the process environment the shell was started with, never the session's (`set env` in a script
   cannot switch it on, as ADR-1173 holds for its switch), and it is not a configuration setting:
   a trace is a developer's instrument, not presentation state, so it appears in no profile and in
   `get config` nowhere.
2. **The file**, opened once for appending and created with mode `0600`, receives one JSON object
   per line: `{"event":"presentation.profile_selected","pid":4242,…}`. A file that cannot be
   opened or written is silently not traced (ADR-0549, ADR-0936): a trace is never required runtime
   state (§5.8) and never a reason to fail or to print.
3. **The facility is `ono_core::trace`** — the one crate every presentation crate already depends
   on — with `enabled()` and `event(name, fields)`. A field is a word, a count or a flag; there is
   no variant that takes a value of the language.
4. **The events and where they are emitted**, with §34.2's names (presentation, never a "console"
   word — §44.4):
   - `presentation.capabilities_detected` — `ono-cli`'s `terminal::install`: the stream facts,
     interactivity, `dumb`, colour depth, Unicode level, cursor addressing, bracketed paste, width,
     height;
   - `presentation.profile_selected` — `terminal::install` and every `terminal::publish`: styling,
     the destinations, colour, Unicode, density, guidance, progress, width and its tier;
   - `presentation.descriptor_resolved` and `presentation.view_selected` — the sink, once per
     rendering: the schema id, shape, value count, the view and the fields with their winning
     sources, the family that draws, rich or plain;
   - `presentation.render_fallback` — the sink, when §5.6's chain takes a step: `plain` or
     `unrendered`;
   - `presentation.completion_request` and `presentation.guidance_request` — the line editor, when
     Tab asks the completer and when the guidance region is shown: counts and flags only;
   - `presentation.resize` — the line editor's terminal reader, when the terminal reports a new
     size: columns and rows;
   - `history.result_ref_evicted` — `ono-history`, when a retained result is evicted: its number,
     why (`age`, `count`, `bytes`) and its estimated bytes.
5. **No payload, by construction (§34.3).** A trace records closed-vocabulary words, schema ids,
   counts and sizes. It never records a value, a cell, a map's keys (which are data), a command
   line, a completion candidate, an environment value or a path. There is no opt-in for payloads:
   nothing has needed one, and §34.3's "by default" is then trivially kept.

## Consequences

- `ONO_PRESENTATION_TRACE=/tmp/p.jsonl ono` and `jq` answer "why was this drawn plain" after the
  fact, without a debugger and without disturbing the screen.
- A new presentation decision that wants tracing calls `ono_core::trace::event` with words and
  counts; a reviewer rejects a field built from a value.
- Proofs: `crates/ono-cli/tests/presentation_introspection.rs::should_trace_no_result_payload_by_default`
  (profile, capabilities, descriptor, view, fallback, eviction — and the payload absent),
  `crates/ono-cli/tests/presentation_pty.rs::should_trace_completion_guidance_and_resize_at_a_terminal`,
  `crates/ono-core` unit tests of the encoding.

## Alternatives considered

- **The `tracing` crate with a subscriber.** A framework, a dependency tree and a subscriber
  configuration for nine events; nothing else in the repository logs. Rejected as the larger
  thing where a function suffices (AGENTS.md §4).
- **Standard error.** Corrupts the editor's drawing at a terminal and a script's `2>` capture;
  rejected for §5.8.
- **A `render.trace` setting.** Makes a debugging instrument part of the inspectable presentation
  state and lets a configuration file write files; rejected.
