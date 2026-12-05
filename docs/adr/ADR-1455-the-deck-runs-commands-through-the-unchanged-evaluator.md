# ADR-1455: The Deck runs commands through the unchanged evaluator; a host thread owns the screen

- Status: accepted; decision 3 amended and decision 6 superseded by ADR-1465 (ADR-1461)
- Date: 2026-12-05
- Spec refs: v0.8 §1.2, §2 invariants 1–3, 8, 11, 18, §4.1, §4.6, §7.1, §7.3, §9.5, §9.6, §16, §17.4, §20.2, §28, §31.1, §34, §46.1; v0.3 boundary; ADR-0958, ADR-1132, ADR-1189, ADR-1451, ADR-1452
- Decided by: agent (autonomous)

## Context

The evaluator writes human output straight to the process's standard streams: the sink
(`ono_cli::sink::Sink::write`), the reporter, `diagnostic!` notes, the live region of `watch`, the
progress line, and every external program that inherits them. In Rich TTY that output scrolls by.
In the Deck the terminal shows a composed screen on the alternate screen, and a stray byte would
corrupt it (§14.5). The Deck must nonetheless run exactly the parser, evaluator, providers and
history of the normal shell (§2.1, §46.1), keep typing responsive while a live view repaints
(§31.1, §39.8), and hand the terminal to real programs (§16).

## Decision

1. **The evaluator does not change thread or code path.** The session stays on the main thread. A
   submitted line runs through the same function the normal prompt uses — parse, `run_source`,
   history record with context and `ResultRef`, recall — extracted from `repl::run` so both call
   it; nothing in the evaluator, a command or a provider asks whether the Deck is active.
2. **A host thread owns the terminal** while the Deck runs: the lease (`FullScreen`), the
   `ono-view-host` screen, the input, and the embedded `ono_editor::Editor` with the shell's own
   completer. It is the one writer (§4.6, §34.1). The main thread and the host exchange messages:
   the host submits a line; the main thread reports output, notices, the end of a command and its
   status.
3. **Output reaches the Deck through one presentation port.** In Rich TTY the port is standard
   output and standard error, as today. In the Deck:
   - the sink hands the **values** it would render to the host, which renders them at the
     primary view's size through the same v0.7 path (`ono_render::Node`, the descriptor). When the
     command's result is retained, the primary view holds its `ResultRef` and reads the values
     through `ResultHistory::resolve`, sharing the `Arc` rather than copying (§7.1, §32.1); when it
     is not, the host keeps a bounded preview and says that the rest is not retained;
   - the reporter hands **structured errors** to the host, which shows them near the command
     surface without erasing the primary view (§9.5, §9.6);
   - the live region hands its **frames** to the host, which shows the latest in the primary view
     (§20.2); the progress line becomes a status-line fact.
   - everything else a native command writes to the shell's own standard output or error — notes,
     help pages, plain text — is captured: while the Deck owns the terminal, descriptors 1 and 2 of
     the shell point at a pipe the host reads, so no stray byte reaches the screen; the host shows
     it as sanitised text in the primary view (§18.6, §28.1, §28.2). The terminal itself is written
     through a descriptor the host opened for it.
4. **Every grant of the terminal to a job is a handoff** (§16.2, §16.3). `ono_process` calls a
   hook before it gives the terminal to a process group — before the fork, so the child inherits
   the real terminal as its standard streams — and after it takes it back. The Deck's hook asks the
   host to stop drawing and reading, flush, show the cursor, leave the alternate screen, restore the
   cooked modes and the original descriptors 1 and 2, and waits for that to finish; after the
   reclaim it reacquires the modes, the alternate screen and the capture and forces a full redraw
   from state (§16.3, §34.5). A pipeline the shell consumes without giving away the terminal
   (`start_piped`) is not handed off (§16.5); its standard error is captured like any other byte.
5. **What a handed-off program printed stays on the terminal's normal screen**, where the
   alternate screen preserved it. The Deck claims no captured result for it (§16.4, §28.3): the
   primary view states that the program ran in the terminal, with its exit status and duration, and
   offers *Show terminal screen* (ADR-1456), which leaves the alternate screen until the next key.
6. **Input while a command runs.** The host keeps editing the draft (§31.1). Enter while a command
   runs does not queue or cancel it: the host says that a command is running and how to stop it.
   Ctrl-C while a command runs is delivered as the interrupt the terminal would have delivered — the
   shell's own `SIGINT` flag — so cancellation is the existing semantics (§20.2).
7. **Generation guards** (§34.3): every command is a generation; output arriving for an older one is
   dropped.

## Consequences

- Semantic parity is structural: the Deck has no evaluation code of its own, and a parity test
  compares values, status, history and provider calls between the two presentations (§39.2).
- A command whose only output is text written to standard output shows as text; a typed result
  shows as a table, tree or record with selection — the same distinction Rich TTY makes.
- Every external program flips the screen for its run, including short ones like `ls`; this is the
  price of not emulating a terminal (§16.1, §28.5) and is part of the dogfood questions (#253).

## Alternatives considered

- Capture external output through a pseudo-terminal and show it in a pane. Rejected: a terminal
  emulator (§28.5, §46.4).
- Run the Deck's UI on the main thread and the evaluator on a worker. Rejected: the session,
  signals and job control assume the main thread; moving the evaluator is a semantic change.
- Reroute every write site to a port, without capturing the descriptors. Rejected: one missed site
  corrupts the screen; the capture is the guarantee, the port is the structure.
