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

## Live views

Ono was live before the Deck: `watch` turns a query into a stream of updates, `tail file` follows
a file, `map --live` follows the topology, and a line ending in `&` runs as a background job. The
Deck only shows those streams; it never invents one, and a command does exactly the same thing in
the Deck, at the normal prompt or in a script. Run the same command into a file and you get the same
values in the same order: `watch file ./etc | take 3 | to jsonl > changes.jsonl`.

```text
watch process --every 1s &
```

```text
Live view · LIVE · watch process --every 1s                 │Current location
Source local · job #1 · by polling · updated 14:03:19       │Runs on    this machine (local)
     PID  NAME        CPU     MEMORY  USER                  │Directory  ~/work
       1  systemd    0.0%  17.43 MiB  root                  │
    1420  postgres  12.0%  651.0 MiB  postgres              │
  Rows 1–24 of 302 · in identity order · s: sort
```

- **The first line** says what the view is doing, in words: `LIVE` while updates may arrive,
  `BROWSING · +37 updates · End: latest` while you read older content, `ENDED 14:08:11`,
  `CANCELLED 14:08:11` or `FAILED (exit 1): …` once the command is over, and `LINK LOST … ·
  continuity after that unknown` when its link went away. None of it depends on colour.
- **The second line** says where the values come from: `Source local` or `Source NAME (link up)`,
  which job it is (`job #1`), how the values arrive where the source says (`by polling`, `by
  subscription`), and `updated HH:MM:SS` — the time of the last update the command applied, never
  the time the screen was redrawn. A source that is simply quiet is not called stale: a service
  that logs nothing for two hours is still `LIVE`, updated two hours ago.
- **Foreground and background stay what you typed.** `watch process` without `&` holds the
  command line like any running command (`foreground command · Ctrl-C stops it`); `watch process
  &` is a job, and the command line is free. The Deck never turns one into the other.

### Following and browsing

A live view starts **following**: a table shows its top rows, a log or a followed file shows its
newest records at the bottom. Press F6 (or Alt-O) to give the view the keys, then:

| Key | What it does |
|---|---|
| Up, Down | move the highlight (a table highlights an object, not a row number) |
| PageUp, PageDown | scroll — leaving the newest records or the top of the table is **browsing** |
| Home | the oldest record the view keeps, or the first row |
| End | back to the latest — following again |
| s | sort a table by the next field (rows re-sort at most once a second) |
| Enter | the highlighted object's fields, from the view's own row |
| Esc, Ctrl-G | back to the command line |

**Browsing does not pause anything.** The command, its provider and the recorder go on; only the
screen stays where you are reading. New records do not move it, and the first line counts them:
`+37 updates`. End returns to the latest content without running anything again. There is no key
that pauses a stream: stop a job with `kill %1`, or suspend the whole shell with Ctrl-Z.

A highlighted object stays highlighted while rows move around it. If it disappears — the process
ended — the view says `The selected row is gone: … ended. Nothing is selected.` and highlights
nothing, even when a new process with the same PID appears where the old one was.

### What a live view keeps, and what it lets go

A table keeps one current row per object and nothing else — no history of CPU values. A log or a
followed file keeps its newest records so you can scroll back: at most `deck.live.max_records`
(10,000) records and `deck.live.max_bytes` (16 MiB), whichever comes first. Older records are let
go, and at the top of what is kept the view says so:

```text
--- older records were not kept by this view (170 let go) ---
```

**That line is about the screen, not the source.** It means only that the Deck does not keep older
records for scrolling back. A real gap — time in which the source itself was not observed — is a
different line, drawn as the timeline draws it:

```text
14:02:21      ---- coverage gap: source disconnected 4.20s ----
```

and it stays where it is. Both can appear in the same view. Nothing a live view shows is written to
disk, to the recorder or to result history; what it keeps has passed the same secret redaction as
retained results (`password=<redacted>`). F2 shows the side view *Where this result comes from*,
which states the records and bytes kept against their limits, how many were let go and how many
updates were applied. Lower or raise the limits in the configuration file:

```text
set config deck.live.max_records = 2000
set config deck.live.max_bytes = 4MiB
set config deck.live.max_fps = 10
```

`deck.live.max_fps` (30 by default, at most 60) limits how often a live view is painted — useful on
a slow or remote terminal. It changes nothing about how often the source is asked: a view painted
ten times a second still applies every update.

### Static results stay static

`get process` is a snapshot. In the Deck it says `captured 14:01:03` and never refreshes itself,
however long it stays on screen. For a result that keeps changing, run the live form: `watch
process`. A result reopened from history says `not current`.

### Live jobs and other commands

While `watch process &` is shown, run any other command: its result replaces the live view, and the
job goes on. The status line counts it (`1 job`), and the jobs side view lists it:

```text
Jobs [focus]
> #1 running · live watch process --every 1s
```

Press F2 until *Jobs* shows, F6 until it has the keys, and Enter on a live job to show it again.
Nothing runs again: it is the same job, `#1`, with the same rows. A log view shown again starts with
what arrives from now on and says `--- this view starts here; earlier records of the job were not
kept for display ---`, because the Deck lets a hidden view's buffer go. `kill %1` ends a job;
leaving the Deck (F10) keeps it running in the normal shell.

### `map --live`

The live map keeps its own temporal controls inside the Deck: Space pauses the map's time cursor
(`PAUSED @14:03:12.410`) while the providers and the recorder go on, `[` and `]` step through
events, and `N` returns to now. A gap in the recorded evidence is shown where the cursor stands in
it. This pause is the map's own; the Deck's following and browsing do not replace it.

### Programs while a live job runs

`vim`, `less`, `ssh` or any program that needs the terminal gets it as usual: the Deck stops
drawing the moment the program starts, a background live job keeps running meanwhile, and when the
program ends the Deck draws one current screen — the job's view is one Enter away in the jobs side
view. Ctrl-Z suspends Ono; `fg` in the shell that started it brings the Deck back with a full
redraw, still browsing where you were.

### Troubleshooting live views

- **The view seems frozen but says BROWSING.** You are reading older content; updates still arrive
  and are counted (`+N updates`). Press End to return to the latest.
- **The live source ended or failed.** The first line says `ENDED`, `CANCELLED` or `FAILED (exit
  N): reason`; the error is also shown near the command line. Run the command again for a new
  execution — the old view never resumes by itself.
- **Updates seem delayed.** Compare `updated HH:MM:SS` with the clock: that is the last update the
  command applied. A polling watch updates every `--every` interval (2 s by default); an event
  source may simply be quiet. The Deck paints at most `deck.live.max_fps` frames a second and less
  while you type or on a slow terminal, but applies every update.
- **The view history is truncated.** `older records were not kept by this view` means the display
  limit was reached; raise `deck.live.max_records` / `deck.live.max_bytes`, or write the stream to a
  file (`tail file /var/log/syslog | to jsonl > copy.jsonl`) when you need all of it. It is not a
  gap in the source.
- **Remote continuity is unknown.** While a live view over a link runs, its source line says
  `Source NAME (link up)`. `LINK LOST HH:MM:SS · continuity after that unknown`, with
  `Source NAME (link lost)` below it, means the link to the remote host went away at that time; Ono
  has no reconnect, and nothing tells it what happened there meanwhile. Link again and run the
  command again; that is a new execution.
- **High CPU: the source or the screen?** `ps` the `ono` process's threads: a busy `ono-job-N`
  thread is the command's work (a fast `--every`, a busy provider); painting is bounded by
  `deck.live.max_fps`. Lower `--every` for less source work, `deck.live.max_fps` for less drawing.
- **A background watch is still running.** Live jobs outlive their views — replacing the view, and
  leaving the Deck, do not stop them. `jobs` or the jobs side view lists them; `kill %N` stops one.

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
