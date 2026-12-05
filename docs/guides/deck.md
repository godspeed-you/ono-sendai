# The Deck

The Deck is an optional full-screen way to use Ono. It keeps three things on one screen: the result
you are looking at, one side view (where you are, your command history, help, jobs), and the
command line. Commands run exactly as they do at the normal prompt — the same language, the same
history, the same results. Only the presentation changes.

```text
ono deck
```

Plain `ono` is still the normal shell. Nothing switches to the Deck by itself.

## What you see

```text
get process | sort memory desc · 312 results          │ Current location
Result @-1 (result 4) · captured 12:41:08 · local      │ Runs on    this machine (local)
  PID    NAME       MEMORY                              │ Directory  ~/work
> 3647   rustc      815 MiB                             │ User       masl
  1420   postgres   651 MiB                             │ Time       now
Row 1 of 312                                            │
── Command [focus] ─────────────────────────────────────────────────────────────
local://~/work > _
local · ~/work · 0 jobs · side: context          F1 Help  F2 Views  F6 Focus  F10 Leave Deck
```

- **The result** (left) shows the last command's output. The two lines on top say what it is, how
  many values it has, which result it is and **when it was captured**. A result never refreshes
  itself: run the command again for current data. `watch` and other live commands say
  `Live view · updated 12:41:10` instead.
- **The side view** (right) shows one of: context, history, help, jobs, provenance — or nothing.
  On a terminal narrower than 110 columns it is hidden, and F2 shows it in place of the result;
  Esc puts the result back. Your keys stay on the command line.
- **The command line** is the shell's own editor: completion with Tab, history with Up and Ctrl-R,
  multi-line commands — all as at the normal prompt.
- **The status line** says where commands run (`local` or the linked host), the directory, the
  jobs, the side view, and the keys. A short message replaces the keys for a moment when there is
  something to say.
- `[focus]` marks the part that receives your keys. A row marked `>` is only highlighted:
  highlighting runs nothing.

## Keys

Every action has a function key and an Alt key, because some terminals and multiplexers keep one
of them for themselves.

| Keys | What they do |
|---|---|
| F1, Alt-H | Help for the command you are typing (or the Deck's keys) in the side view |
| F2, Alt-V | Show the side view, then the next one: context, history, help, jobs, provenance, none |
| F6, Alt-O | Move the focus: command line → result → side view |
| Esc, Ctrl-G | Back to the command line (Ctrl-G always works, even inside a map) |
| F4, Alt-S | Show the terminal's own screen — what programs printed — until a key |
| F10, Alt-Q | Leave the Deck and continue in the normal shell (same session) |
| Ctrl-L | Draw the whole screen again |
| Ctrl-Z | Suspend Ono, back to the shell that started it; `fg` resumes |
| Ctrl-C | Stop the running command |
| Ctrl-D, `exit` | End the shell (Ctrl-D only on an empty line) |

In the result: Up, Down, PageUp, PageDown, Home and End move the highlight. **Enter** shows the
highlighted row's fields. **i** puts a reference to the row into the command line (`@3`, or
`@-2 | skip 4 | take 1` for an older result) — it runs only when you press Enter.

In the history view: **Enter** reopens a result that is still kept (it is not run again), **i**
copies the command into the command line.

A map, a timeline or a plugin's view opened in the Deck appears in the result area and keeps its
own keys (Esc closes the map, as outside the Deck). Ctrl-G or F6 brings you back to the command line
while it stays open.

## Programs

A program that needs the terminal — `vim`, `less`, `top`, `ssh`, `python`, or any other external
command — gets the real terminal. The Deck steps aside while it runs and comes back afterwards.

- A program starts on a clear screen; what was there before is in your terminal's scrollback.
- A full-screen program that restores the screen (vim, less) returns you straight to the Deck.
- A program that leaves output on the screen (`ls`, `git status`, `cat`, and `top`, which draws on
  the normal screen) is followed by `press any key to go back to the Deck`, so you can read it.
  F4 shows it again later.
- The Deck does not turn a program's output into a result: if you want values, use the commands
  that produce them (`get file`, adapters) or `from json`/`from csv`.
- A line you type while a command runs waits and runs after it, like typeahead in any shell.
- When a command asks a question — `Apply it? … [y/N]` before a risky change, a permission a
  package asks for — the command line becomes the answer line under `── Question [focus]`. Type the
  answer and Enter; Esc or Ctrl-C answers no. The answer is not a command and is not kept in
  history.

## Scrollback

The Deck uses the terminal's alternate screen, like `vim` or `less`. Its own output does not go into
your terminal's scrollback, and the scrollback from before the Deck is still there when you leave.
Large tables show their first `render.table.max_rows` rows (1000 by default) and say how many there
are; the rest stay in the result, reachable with `@-1 | skip 1000 | take 50` or by raising the
setting.

## When the Deck does not start

`ono deck` needs a real terminal at least 60 columns by 16 rows, with cursor addressing (`TERM` is
not `dumb`). Where something is missing it says so in one line and starts the normal shell instead.
With `deck.fallback` set to `exit` — in the configuration file, or `ONO_DECK_FALLBACK=exit` in the
environment — it ends with status 2 instead, which scripts and tests can rely on.
`ono deck` inside a Deck (for example from `vim`'s shell escape) starts the normal shell.

If the terminal becomes smaller than 60×16 while the Deck runs, it says so and waits; your command
line and result are kept.

Settings: `deck.fallback` (`shell` or `exit`) and `deck.auxiliary` — the side view the Deck opens
with (`context`, `history`, `help`, `jobs`, `provenance`, `none`). Colour and Unicode follow
`render.color` and `render.unicode`; with `NO_COLOR` or an ASCII terminal everything keeps its words.

## If the terminal looks wrong

The Deck restores the terminal when it ends, when it fails, and when a program it ran misbehaves.
Nothing can restore it after the process is killed with `SIGKILL` or the machine loses power. If a
terminal is left in a strange state:

- `set terminal sane` (inside Ono),
- `stty sane` or `reset` (in any shell; type it even if you cannot see what you type, then Enter).

## Leaving

- F10 or Alt-Q leaves the Deck; the same session continues at the normal prompt, with whatever you
  had typed. The Deck does not come back in that session: `ono deck` starts a new one.
- `exit` or Ctrl-D on an empty line ends Ono.
