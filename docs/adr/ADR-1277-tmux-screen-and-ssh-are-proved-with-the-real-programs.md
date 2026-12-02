# ADR-1277: tmux, GNU screen and SSH are proved with the real programs, in the gate and in the container

- Status: accepted — amended by ADR-1311 (the colour depth its proofs expect is what TERM and COLORTERM declare together)
- Date: 2026-12-01
- Spec refs: v0.7 §4.10, §20.1, §33.4, §46.3, §47 "Interaction", §48.9; v0.4.1 §38.2, §38.3
- Issues: #239
- Canonical earlier contracts: ADR-0513 (the skip marker), ADR-1128 and ADR-1141 (the capability
  record), the acceptance harness of `scripts/acceptance.sh` (`--network=none`, an unprivileged
  user whose login shell is `ono`)
- Decided by: agent (autonomous)

## Context

§46.3 makes "tmux/screen/SSH basic scenarios pass integration tests" an acceptance criterion, and
§4.10 says capability detection "MUST describe the effective terminal contract, not maintain a
collection of brand-specific product assumptions". A simulated terminal proves neither: what a
multiplexer does with the bytes — its own emulation, its escape-time, how it redraws, how it passes
a resize on — is exactly the thing in question. The acceptance container runs with its network
disabled, and the gate runs on developer hosts and CI runners that may lack one of the programs.

## Decision

1. **Real programs only.** `crates/ono-cli/tests/multiplexer_pty.rs` runs the real `tmux`, the real
   GNU `screen`, and the real `ssh` against a real `sshd`, each at a pseudo-terminal the test owns,
   with the real `ono` inside. Acceptance case `557-multiplexer-smoke` does the same in the
   container. Neither fakes a program it lacks.
2. **One scenario through each.** The capability record ono reports equals the terminal it was
   given — the size the multiplexer (tmux's own `pane_width`/`pane_height`) or `stty` reports for
   it, and the colour depth its `TERM` declares (`…256color` gives 256, any other non-dumb terminal
   16) — and a `TERM=dumb` inside the same multiplexer is plain. Then: a typo mended with the arrow
   keys and Backspace, two Tabs opening the guidance region and Escape and Ctrl-C clearing it,
   Ctrl-C ending a live view, a resize reaching ono, and `less` getting the terminal and leaving
   `stty -g` as it was. The Rust tests read the outer screen through `ono_testkit::Screen`, which
   learns the sequences a multiplexer redraws with (a scroll region, scrolling inside it, line and
   cell insertion and deletion, a saved cursor, reverse index); the case reads tmux's and screen's
   own screens (`capture-pane`, `hardcopy`).
3. **SSH without a network.** The test and the case start an `sshd` of their own, as the
   unprivileged user who runs them, listening on `127.0.0.1` on a high port, with a host key and a
   client key generated inside the test, `UsePAM no`, `StrictModes no` and password logins off.
   The container keeps `--network=none`: loopback is all it uses. In the container the far end is
   the account's login shell, which is `ono`.
4. **The container carries the programs.** The runtime image installs `tmux`, `screen`,
   `openssh-client`, `openssh-server` and `ncurses-term` (the terminfo entries the programs look
   up). The package's host keys and service are never used.
5. **A host without a program skips, loudly.** Each Rust test announces
   `external_tool_unavailable` through `ono_testkit::skipped` when its program is missing, and the
   three are declared in `docs/contracts/hardening/expected_test_skips.yaml`. CI's `ono-cli` test
   job installs all three, so the canonical environment's expected skip set does not grow (§38.2
   prefers it empty).
6. **A person's timing, not a script's.** A lone Escape is held by a multiplexer for its
   `escape-time` (tmux: 500 ms) to tell the key from the start of a sequence; the test waits longer
   than that before the next key, as a person does.

## Consequences

- A developer host without GNU screen (this run's) skips the screen test; the container and CI run
  it. The SSH and tmux tests ran green on the reference host.
- mosh, which §4.10's heading names, is not proved: it needs UDP and a server process the
  container's disabled network cannot serve, and §46.3 names tmux, screen and SSH only.
- The scenario is a smoke test of the interaction, not a matrix of every key: the per-feature PTY
  suites (guidance, history, handoff, presentation) remain the detailed proofs.

## Alternatives considered

- **tmux and screen only in the container.** Rejected: the gate is where a regression is caught
  first, and tmux and ssh exist on most hosts and on every CI runner after one `apt-get`.
- **A mock multiplexer** (a PTY pair relaying bytes). Rejected: it proves nothing about what a
  multiplexer does to the bytes, which is the question.
- **sshd as root on port 22 in the container.** Rejected: the case user is unprivileged on purpose,
  and a loopback port of its own needs no privilege and no network.
