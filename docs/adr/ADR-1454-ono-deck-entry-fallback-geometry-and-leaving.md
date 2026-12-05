# ADR-1454: `ono deck` — entry, fallback, minimum geometry, nesting and leaving

- Status: accepted; decision 4 amended by ADR-1465
- Date: 2026-12-05
- Spec refs: v0.8 §1.4, §5, §6.5, §13.2–§13.4, §19.3, §33.2, §35, §37, §45 items 1, 2, 24; ADR-0008, ADR-1141, ADR-1165
- Decided by: agent (autonomous)

## Context

§5.1 recommends `ono deck`. `ono`'s command line has no subcommands: its first positional
argument is a script to run (`crates/ono-cli/src/invocation.rs`). §5.2 asks for a concise
diagnostic, no mode bytes, and a deterministic, test-configurable fallback when the Deck cannot
start. §6.5 asks for a documented floor below which the Deck refuses, §5.6 for nesting to be
refused or normalised, and §5.4 for leaving the Deck to be distinct from exiting the shell.

## Decision

1. **Spelling.** `ono [options] deck` starts the Deck: `deck` as the first positional argument,
   with no `-c`, no script and nothing after it. A script named `deck` in the working directory is
   still run by `ono ./deck` or `ono -- deck`; this one spelling changes meaning, and
   `docs/MIGRATION.md` says so. `ono --help` lists it. Nothing else starts the Deck: a capable
   terminal never does on its own (§5.1, §5.3); plain `ono` stays the v0.7 Rich TTY shell.
2. **Preconditions**, read from the v0.7 capability record and the settings (§13.1): standard input
   and standard output are terminals; the terminal can address the cursor (`TERM` is not `dumb`,
   `unknown` or empty); `render.tty` is not `plain`; the size is at least **60 columns × 16 rows**;
   and the process is not already inside a Deck (`ONO_DECK` is unset, see 4).
3. **Fallback.** When a precondition fails, `ono deck` writes one diagnostic line on standard error
   — what is missing, then what happens instead — writes no mode byte, and then:
   - when standard input is not a terminal there is no interactive session to fall back to: exit
     status 2;
   - otherwise the setting `deck.fallback` decides: `shell` (the default) continues as the normal
     interactive shell of the same invocation, `exit` ends with status 2. Tests set `exit`
     through `--config` or `ONO_CONFIG`, so the outcome is deterministic.
   The diagnostic is concise and names the remedy, e.g.
   `ono: the Deck needs a terminal of at least 60×16 (this one is 50×12); starting the normal shell instead.`
4. **Nesting.** The Deck sets `ONO_DECK=1` in the environment of every program it starts. An
   `ono deck` started inside it — necessarily through a terminal handoff — finds it and takes the
   fallback of 3 with the reason "already inside a Deck"; it never acquires the lease twice (§5.6).
5. **Too small while running.** A resize below the floor does not leave the Deck: the screen shows
   only `Deck needs a larger terminal (at least 60×16).` and how to leave, keeps every slot, the
   draft and the focus, and redraws the composition when the terminal grows again (§19.2).
6. **Leaving and exiting are two actions** (§5.4). *Leave the Deck* (ADR-1456) releases the lease
   and continues the **same session** — history, context, jobs, the draft as the next prompt's
   text — in the normal shell; the in-process way back is not offered in v0.8 (§5.5). *Exit* is the
   shell's own: `exit`, or Ctrl-D on an empty line, ends the process like at any prompt.
7. **Host failure** continues the session in the normal shell the same way (§33.2, #251).
8. **Configuration** is two keys in the existing catalogue, nothing else (§35): `deck.fallback`
   (`shell` | `exit`) and `deck.auxiliary` (`context` | `history` | `help` | `jobs` |
   `provenance` | `none`, default `context`): the auxiliary view the Deck opens with on a wide
   terminal. Colour, Unicode and density follow the existing `render.*` settings; no layout is
   persisted (§6.7).

## Consequences

- Acceptance cases cover each precondition's diagnostic, the absence of mode bytes and both
  fallbacks; a PTY test covers the 120×40 entry and exit (§39.1).
- `deck.startup` (Deck as a configured default, §5.3 "MAY") is not offered in v0.8: §44.10's
  dogfood evidence comes first.

## Alternatives considered

- `ono --deck`. Rejected: §5.1 recommends the subcommand, and its only collision — a script named
  `deck` given as a bare name — has a spelling that keeps working.
- Exit status 69 (`EX_UNAVAILABLE`). Rejected: ADR-0008's statuses name a usage problem 2, and a
  Deck request the session cannot honour is one.
