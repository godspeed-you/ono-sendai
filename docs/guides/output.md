# Reading Ono's output

What a person reads at a terminal, in a pipe and in a file, and what each promises. The values a
pipeline carries are typed and never change because of how they are shown. This page is about the
showing: how v0.7 draws the same values at a capable terminal, at a plain one, through a pipe and
into a file, and the controls that decide which (v0.7 §4–§9, §14–§18, §26, §28, §29).

One rule sums it up, and the rest of the page follows from it:

> **A richer terminal draws the same answer better. It never gives a different answer.**

There is no "console mode". A capable terminal gets a *profile* that allows colour, a narrower
table, a guidance region and a progress line. A pipe gets the plain profile. Both read the same
values, the same schemas and the same field types. `to json` writes the same bytes under every
profile, width, theme and setting.

The examples below run in a directory holding this small file. Each ```` ```ono ```` block is a
set of lines to type at the prompt; they run as they stand, and case
`559-v07-documentation-examples` runs every one of them against the real binary.

```ono
echo '[{"name":"web-01","role":"frontend","state":"running","owner":"ops","note":"primary entry point for the public site"},{"name":"web-02","role":"frontend","state":"running","owner":"ops","note":null},{"name":"db-01","role":"database","state":"degraded","owner":"data","note":"replica lag above threshold since the last failover"}]' > hosts.json
read file hosts.json | from json
```

## Profiles, and how one is chosen

Ono decides once, at startup, what the terminal around it can do. It reads the session's own
facts: whether each stream is a terminal, `TERM`, `COLORTERM`, the locale, and the terminal's size
as the kernel reports it. It starts no program to ask and sends no query before the first prompt.
From that record and the `render.*` settings it derives the profile:

| where the output goes | profile | what you get |
|---|---|---|
| an interactive terminal that can be driven | **rich** | colour to the terminal's depth, tables fitted to the width, the guidance region, transient progress, the result footer |
| the same terminal with `--plain` or `render.tty = plain` | **plain** | no colour, no output repainted in place, every column kept; the line editor (history, Ctrl-R, completion) stays |
| `TERM=dumb`, an empty `TERM`, `TERM=unknown` or no `TERM` at all | **dumb** | plain and line-oriented: the terminal's own line discipline, no cursor movement, no colour, ASCII, no completion |
| a pipe or a file | **redirected** | plain text with no control byte at all; every value, no note, no footer |
| `ono -c '…'` or a script at a terminal | the terminal's profile, not interactive | coloured and fitted if the terminal can do it, but no footer, no guidance and no progress unless asked for |

`inspect presentation` shows what was decided. Here is the same question asked three ways:

```ono
inspect presentation | select styling stdout color unicode guidance progress
```

`ono -c` at a 256-colour terminal:

```text
styling  rich
stdout   terminal
color    ansi256
unicode  true
guidance true
progress off
```

The same with `TERM=dumb`, and identically with `TERM` unset. The answer is one row, so it is
drawn as a plain table:

```text
STYLING  STDOUT  COLOR  UNICODE  GUIDANCE  PROGRESS
plain    plain   none   false    false     off
```

Through a pipe (`ono -c '…' | cat`):

```text
STYLING  STDOUT  COLOR  UNICODE  GUIDANCE  PROGRESS
plain    pipe    none   true     false     off
```

At the interactive prompt of that 256-colour terminal, `progress` reads `live`. A script or
`ono -c` shows progress only when asked to (see [Progress](#progress)).

Colour depth follows what the terminal declares. `COLORTERM=truecolor` (or `24bit`), or a `TERM`
ending in `-direct`, gives `truecolor`. A `TERM` containing `256color` gives `ansi256`. Any other
terminal that is not dumb, `TERM=xterm` for example, gives `ansi16`. A theme's colours are mapped
down to the depth it has. Hyperlinks (OSC 8) are never emitted in v0.7.

## The controls

Four flags, each the command-line spelling of a setting:

| flag | setting |
|---|---|
| `--plain` | `render.tty = plain` |
| `--rich` | `render.tty = rich` |
| `--no-color` | `render.color = never` |
| `--color=auto\|always\|never` | `render.color` |

Two environment variables come from outside Ono:

- **`NO_COLOR`**, when it is set and not empty, is the environment layer's `render.color = never`.
  It removes colour and **keeps the layout**: the table is fitted to the width as before, and
  every word that carried meaning stays. To get the old plain layout as well, also set
  `render.tty = plain` or pass `--plain`.
- **`TERM=dumb`**, empty, `unknown` or absent describes a terminal that prints lines and nothing
  else, and **a dumb terminal wins over every override**. `--rich`, `render.tty = rich` and
  `--color=always` colour nothing and move nothing on it. `--color=always` still colours a pipe,
  for a pager that reads colour:

```sh
ono --color=always -c 'read file hosts.json | from json' | less -R
```

The settings, with their defaults:

| setting | values | default | what it decides |
|---|---|---|---|
| `render.tty` | `auto`, `rich`, `plain` | `auto` | rich where the terminal can be driven, plain where it cannot |
| `render.color` | `auto`, `always`, `never` | `auto` | colour where a person reads a capable terminal |
| `render.unicode` | `auto`, `on`, `off` | `auto` | box glyphs and symbols when the locale is UTF-8 and the terminal not dumb; `off` gives ASCII spellings |
| `render.density` | `normal`, `compact` | `normal` | `compact` shows a rich table's compact field set at any width |
| `render.progress` | `auto`, `on`, `off` | `auto` | see [Progress](#progress) |
| `render.reduced_motion` | `true`, `false` | `false` | progress written once per step instead of redrawn |
| `render.table.max_rows` | int | `1000` | how many values a table shows *at a terminal* (0: all) |
| `render.result_footer` | `true`, `false` | `true` | the `result N` line after a reusable result |
| `completion.guidance` | `true`, `false` | `true` | the guidance region on the second Tab |
| `history.exclude_sensitive_results` | `true`, `false` | `false` | keep a result holding a secret out of retention entirely |
| `history.strict_durability` | `true`, `false` | `false` | end the shell (status 74) when its history cannot be written |
| `limits.history_result_age_ms` | int | `86400000` | how long a result stays reusable (one day) |

Each is read from a configuration file (`set config render.tty = plain` in `config.ono`), its
`ONO_*` variable (`ONO_RENDER_TTY=plain`), a flag, or `set config` at the prompt. Later layers win:
**default < configuration file < environment < command line < `set config` at the prompt**.
`get config` names the layer each value came from:

```ono
get config render.
set config render.density = compact
```

```text
$ NO_COLOR=1 ono -c 'get config render.color'
KEY           VALUE  LAYER        SOURCE
render.color  never  environment  null
```

A word the setting does not know is refused, and the layer below stays in force. A flag with a
bad word is a usage error (status 2):

```text
$ ono --color=sometimes -c true
ono: --color takes one of auto, always, never
try `ono --help`
```

The profile is read again at every prompt, so `set config render.tty = plain` applies from the
next line. Settings change what Ono *draws*. A program Ono starts sees `TERM`, `COLORTERM`,
`COLUMNS`, `LINES` and `NO_COLOR` exactly as the session has them, and nothing about `--plain` or
`render.*`.

## How a view is chosen

Which view draws a result, and which fields it shows, is decided in this order. The first source
that says anything wins:

1. **what you asked for**: `select pid name`, `format list`, `format table --columns [...]`,
   `view tree`, `inspect presentation --view list`;
2. **what the command says**: a `timeline` draws its events against the window it read;
3. **what the schema says**: its default columns, and, for a plan, a map, a place, a recovery
   asset or a timeline, the view family its contract names;
4. **the shape of the values**: a table of a record's fields, of a map's keys, or a `VALUE` column.

After `select`, the fields you did not select never come back as columns. A safety or uncertainty
field — a plan's `risk` and `protection_level`, an effect's `confidence` — stays visible in the
table, list and record forms unless you projected it away yourself.

## Tables at the width you have

A rich table is fitted to the terminal. The plain profile, a pipe and a file are not; they keep
every column and cut the widest one, as v0.6 did.

### Width tiers

| width | tier | fields a table starts from |
|---|---|---|
| 80 columns or more | `full` | every field the view shows |
| 60–79 | `compact` | four |
| under 60 | `narrow` | three |

A tier's field set is applied only when the whole set does not fit at its natural width. A table
whose columns fit is drawn whole at any width. `render.density = compact` asks for the compact set
at any width. Identity, safety state and outcome columns are never dropped by a tier.
*(Re-check after the dogfood merge: the rule that a tier applies only where the full set does
not fit, and that outcome columns are protected.)*

The fields that stay are chosen by rank: identity first, then the column that stands for the
object (a file's name), safety state and any column showing a failure, a risk or an unknown, then
the key you last sorted by, then the rest in their order. Whatever was left out is named on the
table's last line, so a narrow table never looks complete when it is not:

```ono
read file hosts.json | from json
read file hosts.json | from json | sort owner
read file hosts.json | from json | take 2
```

At 100 columns:

```text
NAME    ROLE      STATE     OWNER  NOTE
web-01  frontend  running   ops    primary entry point for the public site
web-02  frontend  running   ops    null
db-01   database  degraded  data   replica lag above threshold since the last failover
```

At 72 columns:

```text
NAME    ROLE      STATE     OWNER
web-01  frontend  running   ops
web-02  frontend  running   ops
db-01   database  degraded  data
hidden at this width: note
```

At 40 columns, then sorted by `owner`, which keeps that column:

```text
NAME    ROLE      STATE
web-01  frontend  running
web-02  frontend  running
db-01   database  degraded
hidden at this width: owner, note

NAME    ROLE      OWNER
db-01   database  data
web-01  frontend  ops
web-02  frontend  ops
hidden at this width: state, note
```

The last of them at 60 columns, rich and then with `--plain`:

```text
NAME    ROLE      STATE    OWNER
web-01  frontend  running  ops
web-02  frontend  running  ops
hidden at this width: note

NAME    ROLE      STATE    OWNER  NOTE
web-01  frontend  running  ops    primary entry point for...
web-02  frontend  running  ops    null
```

### Truncation is always visible

A value that is cut ends, or is interrupted, by `...`: three ASCII dots in every profile. A name or
an identity is cut in the middle, keeping the end that tells two of them apart:

```ono
get file *
```

In a directory of two release archives, at 40 columns:

```text
NAME                          KIND  SIZE
ono-sendai-0....rch64.tar.gz  file   2 B
ono-sendai-0....86_64.tar.gz  file   2 B
hidden at this width: modified, owner
2 File values  result 1 (@-1)
```

Where two different rows would still read alike, the table gives up its columns and draws each
record as labelled lines instead, so two objects never draw as one row.

### One object is a record

A single value with more than one field is drawn as a record, labelled by its field names. A value
too long to stand beside its label goes on the line below it rather than being cut:

```ono
read file hosts.json | from json | where name == "db-01"
```

At 50 columns:

```text
name  db-01
role  database
state degraded
owner data
note
  replica lag above threshold since the last fa...
```

### A preview at a terminal, everything in a pipe or a file

At a terminal, `render.table.max_rows` (default 1000; 0 for all) bounds how many values a table or
list shows, and the output ends with a note. After `set config render.table.max_rows = 3`:

```text
local://~/proj > get process | sort pid
PID  NAME                     CPU     MEMORY  USER
  1  systemd                 4.7%  10.00 MiB  root
  2  kthreadd                0.0%        0 B  root
  3  pool_workqueue_release  0.0%        0 B  root
showing 3 of 489 values (486 more hidden from display only)
489 Process values  result 1 (@-1)
```

Only the display left them out: the result still holds all 489, and `@-1` reuses all of them.
`take` is different. It changes the result and prints no such note:

```ono
get process | sort pid | take 2
```

A pipe, a file (`> procs.txt`) and `ono -c` writing to either get every value and no note, so a
file never looks complete when it is not. `format table` and `format list` are complete too: they
are cut only by their own `--max-rows`, which then adds the same note:

```ono
read file hosts.json | from json | select name state | format table --max-rows 2
```

```text
NAME    STATE
web-01  running
web-02  running
showing 2 of 3 values (1 more hidden from display only)
```

A rendering returned by `format` is laid out at 80 columns, whatever the terminal's width.

## `null` and `unknown`

- **`null`** is a value that is not there: a field a provider could not read, a column a record
  does not have — `web-02`'s `note` above. It never reads as `0`, as an empty cell or as `false`,
  which are values.
- **`unknown`** is the one word a view uses for a state it could not establish: a plan whose risk
  could not be classified, a field whose value at a past instant was not recorded. v0.6's own
  classes spell that state `unknown` too.

## Plain text carries no terminal control

Output to a pipe or a file, and every `ono -c` run that does not write to a terminal, holds no
colour, cursor or OSC byte. Byte sizes, durations and percentages read in their units (`1.20 GiB`,
`4d 03h`, `24.8%`). `to json`, `to yaml`, `to csv` and `to jsonl` write the typed values
themselves, byte for byte the same whatever the terminal, width, theme or `render.*` setting.

Text that comes from outside — a file name, a process title, a remote host's answer, a plugin's
label — is made inert before it is drawn. A control character, DEL, a C1 control, a bidirectional
override or an invisible format character is shown as an escape rather than sent to the terminal:

```ono
echo '[{"name":"bell\u0007\u001b[31mred","tag":"a\u007fb\u200bc"}]' > odd.json
read file odd.json | from json
read file odd.json | from json | to json
```

```text
NAME                    TAG
bell\u{7}\u{1b}[31mred  a\u{7f}b\u{200b}c
[{"name":"bell\u0007\u001b[31mred","tag":"a\u007fb\u200bc"}]
```

The serialisers keep the value itself. `to json` and `to jsonl` write the C0 controls, DEL, the
C1 controls and every format character as `\uXXXX` escapes, so the JSON stays valid and inert in
any terminal that later shows it, and it parses back to the same string.

## The prompt

The prompt says where a command will run and in what context, and nothing else:

```text
local://~/proj >
one://~/proj >
one disconnected://~/proj >
local://~/proj +1 (1 failed) >
local://~/proj @18:49:16 [PAST?] >
```

- **The place.** `local://` is this machine. Inside `enter link one` the prompt names the link,
  `one://`. A link whose connection has died reads `one disconnected://`, and the word is never
  dropped for width.
- **Time.** In a historical context set by `at`, the prompt carries the instant and a marker.
  `[PAST]` means the context's coverage is complete. `[PAST?]` means it is partial or uncertain,
  which is what a few recorded seconds are, and the two are never collapsed into one. `now` ends
  the context and the marker goes with it.
- **Jobs.** `+N` counts the jobs the shell holds, background pipelines included. Where one is
  stopped or has failed and not yet been collected, the count is said in words:
  `+3 (1 stopped, 1 failed)`.
- **Privilege.** A shell running as root adds ` root` before the terminator.
- **Source control.** `git:<branch>` is read from the checkout's own files. A `HEAD` that is not a
  small regular file is not read at all.

The prompt shows no last exit status and no theme marker, and without colour every marker is the
word alone. When the terminal is narrow, the prompt gives up parts in this order: the branch, the
clock beside the historical marker, the jobs, the directory down to its last component, the place
to its last component, the directory, the place. The link, ` root`, the historical marker and the
terminator are never dropped; the prompt wraps instead. `prompt.path` (`smart`, `full`, `name`)
chooses how the directory is spelled. The context the prompt summarises is a value you can ask
for: `get context`.

## Guidance while you type

The first Tab completes. The second opens the **guidance region** under the line: what the
registry knows about the command being written, then the candidates for the word under the cursor,
each with its kind, type and description.

```text
local://~/proj > remove file
usage     remove file [path] [--recursive] [--confirm]
types     null | stream<ono.file/1> → stream<ono.action-result/1>
mutation  yes · risk destructive · --confirm above the bulk threshold
more      help remove file  ·  explain <line>  ·  inspect <value>
  .            value  What to delete; omitted when files arrive through the pipeline. A glob reso...
  hosts.json   path
  nested.json  path
```

- **Facts** come from the same registry `help`, `explain` and `inspect` read, never from a guess.
  `mutation` reads `yes · risk mutate`, `yes · risk destructive`, `no · risk read` or
  `by target · …`, and `--confirm above the bulk threshold` appears only for a mutating command
  that declares `--confirm`. A command whose metadata states no risk gets no `mutation` line.
  *(Re-check after the dogfood merge: the `--confirm` phrase.)*
- **Keys.** Tab completes or extends the word, then steps through the candidates; Shift-Tab steps
  back; PageDown and PageUp turn pages of a large set, whose last line reads like `1-11 of 52 …`;
  Enter on a highlighted candidate inserts it without running the line; **Esc** dismisses the
  region and leaves the line exactly as it was; **Ctrl-C** cancels the input, as it always has.
  Neither key runs or inserts anything.
- **Opaque commands.** A program no contract describes is offered by name and path, and the region
  says so instead of inventing a synopsis:

```text
local://~/proj > grep -r needle
program  external and opaque: no contract describes its arguments or its output
  creds.json   path
  hosts.json   path
  nested.json  path
```

- **Slow sources** answer *pending* (`…`) at once. Typing goes on, and a late answer never
  replaces candidates for newer text.
- **Remote frames.** Inside `enter link …`, the command runs on the other machine, so no value of
  this one is offered. The region says `not offered: the command runs on one, and only this
  machine's providers can be asked here`, and offers no local path.
  *(Re-check after the dogfood merge: no local path is listed in a link frame.)*

The region takes at most half the terminal's height, is redrawn when the terminal is resized, and
leaves nothing in the scrollback once the line is run. `completion.guidance = false` keeps v0.6's
plain listing on the second Tab, with the same candidates. `ono --complete '<line>'` prints what
Tab would offer as one `ono.completion/1` document, for an editor or a test.

## Results you can reuse

Every result that had values is retained under a number that is never reused. At an interactive
terminal, a result of objects ends with one dim line naming it:

```text
local://~/proj > get process 1
pid    1
name   systemd
cpu    0.8%
memory 10.00 MiB
user   root
1 Process value  result 2 (@-1)
```

`result 2` is the name: it is a label, not syntax. `@-1` is what you type to reach it now, and the
number after `@-` grows as later commands are retained. `@17` still means item 17 of the current
result, as it always has. The footer is shown for records of a schema with an identity of their
own (processes, files, plans, jobs). It is not shown for an answer about the session itself — a
temporal context, an inspection, the presentation profile — although that result is retained and
`@-1` still reaches it. It is never shown by `ono -c`, a script, a pipe or a file.
`render.result_footer = false` turns it off. *(Re-check after the dogfood merge: which results get
the footer.)*

```ono
get process 1; @-1 | select pid name
```

A result stays reusable while it is among the last `limits.history_results` (16), within the byte
limits of `limits.history_bytes_*`, and younger than `limits.history_result_age_ms` (one day).
After that, a reference to it **fails**. Nothing is run again to answer it, and nothing answers
`null`:

```ono
set config limits.history_results = 1; get process 1; get process 1; @-2   # fails: result.expired
```

```text
ono: error: Ono-Sendai-E2001 result.expired `@-2` names result 1 (1 Process value), which has expired: evicted to keep `limits.history_results`
  help: nothing was run again to answer it (v0.7 §17.3); run the command again for its current answer, or raise the limit deliberately
```

A reference to a result that never had values, or before the first one, fails as
`result.not_retained`. An `@N` past the end of the current result is still
`resolve.target_not_found`.

### Secrets are redacted, and can be left out

A string held under a field whose name the history policy treats as secret (`password`, `token`,
`secret`, `api key`, `credential`, or a name like `AWS_SECRET_ACCESS_KEY`) is retained as
`<redacted>`. The command's own output is complete; only the copy kept for `@-N` is redacted:

```ono
echo '[{"service":"db","password":"hunter2"}]' > creds.json
read file creds.json | from json
```

```text
local://~/proj > read file creds.json | from json
service  db
password hunter2
local://~/proj > @-1
service  db
password <redacted>
```

With `history.exclude_sensitive_results = true`, such a result is not kept at all. A notice says
so, and a reference to it fails:

```ono
set config history.exclude_sensitive_results = true; read file creds.json | from json; @-1   # fails: result.not_retained
```

```text
ono: result history withheld this result because it holds a secret the history policy names (`history.exclude_sensitive_results` is `true`); the command's own output was complete
SERVICE  PASSWORD
db       hunter2
ono: error: Ono-Sendai-E2002 result.not_retained `@-1` names result 1 (1 map value), which was withheld from result history because it holds a secret the history policy names
  help: `history.exclude_sensitive_results` is `true` (v0.7 §17.4, ADR-1193)
```

### The history file

Command history stays where it was, one JSON line per command, recalled with Up and Ctrl-R as
before. v0.7 lines carry `"format": 2` and, beside the command, its context, the number of its
retained result, a summary of the result, and for a mutation what it changed:

```text
{"format":2,"id":"01a237e6-692b-7000-853c-2355caf7206a","at":"2026-12-02T17:56:16.811797568Z","command":"get process 1","cwd":"/","status":0,"duration_ms":304,"session":"01a237e6-61d8-7000-853c-2355caf7206a","context":{"place":"local"},"result_ref":1,"result_summary":{"type":"Process","schema":"ono.process/1","count":1}}
```

No value of a result is ever written to it, and every field passes the same redaction as the
command text. Lines written by earlier versions have no `format` and are read as format 1; they
are rewritten as format 2 only when the file is next trimmed. A line that cannot be read is
skipped with one warning at startup, and the rest of the history is kept:

```text
ono: warning: 2 history entries in <path> could not be read and were skipped; the rest of the history is intact
```

A history that cannot be opened or written gives a warning and the shell goes on.
`history.strict_durability = true` makes that an error that ends the interactive shell with
status 74.

## Reading a diagnostic

Something that went wrong is reported on standard error: one headline, then only the lines the
error carries.

```ono
read file /no/such/file   # fails: io.not_found
echo '[{"name":"web-01","ports":{"http":80}}]' > nested.json
read file nested.json | from json | to csv   # fails: type.mismatch
try { read file /no/such/file } catch e { $e.name }
```

```text
ono: error: Ono-Sendai-E0301 io.not_found /no/such/file: No such file or directory (os error 2)
  target: /no/such/file

ono: error: Ono-Sendai-E0201 type.mismatch `ports` holds a map and CSV cannot nest
  caused by: Ono-Sendai-E0201 type.mismatch a map has no single text form
  help: use `to json`, or `select` the leaf fields you want as columns
```

- `error` is the severity, as a word. Colour, where there is any, only repeats it.
- `Ono-Sendai-E0201` is the stable code, and `type.mismatch` is the name a script catches by
  (`catch e { $e.name }`).
- `target:` names the object the error is about, `caused by:` each error it was raised from
  (outermost first), and `help:` what to do about it, each only where the error has one. Nothing is
  made up to fill a gap: an error without help shows no help line.
- A parse error shows the line and a caret under the part it is about, measured in display cells,
  so it lines up after wide (CJK) and combining characters:

```text
$ ono -c 'get file | where name == "日本語" )'
ono: error: Ono-Sendai-E0001 parse.syntax expected the end of the statement, found `)` (line 1, column 32)
  get file | where name == "日本語" )
                                    ^
```

The text is the same at a colour terminal, with `NO_COLOR`, and in a file. When every value of a
stream raises the same error, it is reported once, with a `details` line counting the others.
*(Re-check after the dogfood merge: the folded report.)* Instants in an error read as the prompt
and the tables read them, the wall clock in the session's zone. *(Re-check after the dogfood
merge.)*

## Safety, time and confidence are words first

Where a result carries v0.4–v0.6 state, the view says it in words. Colour, where there is any,
only repeats the word (v0.7 §14.5–§14.8, §23, §25):

```ono
plan copy file hosts.json hosts.bak
```

```text
protection
  UNPROTECTED !

  by domain
    filesystem-persistent  preserve-exact    COMPENSATABLE  !

  not covered
    no exclusion was recorded for this plan
```

- A plan shows its **risk** class (`MODERATE`) and **protection** level (`UNPROTECTED`,
  `COMPENSATABLE`, `PARTIALLY_PROTECTED`, `PROTECTED`) as v0.6 spells them, its unknowns as `?`
  lines, and under each planned action the effects Ono expects, each marked `proposed` with its
  **confidence** class: `GUARANTEED`, `EXPECTED`, `POSSIBLE` or `UNKNOWN`. A plan's list view and
  its record view spell risk and protection the same way. *(Re-check after the dogfood merge.)*
- A recovery asset that was validated says `validated  5 of 5 checks passed`.
- **Historical** values say when they are from: `changes` opens with the window it compares —
  `since 2026-08-31 12:17:00  until …` — because the earlier side of every change is a value from
  then, not from now.
- `why` keeps a correlation apart from a cause, names its evidence and strength
  (`evidence ono.recorder   correlated`), and never draws it like a proven edge.
- A link that is not connected reads `disconnected` or `stale` in the place view.
- **Provenance:** at a terminal, a table whose rows come from more than one link, or that an
  adapter read from a program's text, ends with one line saying so —
  ``provenance: from 2 links (local, web01); see `inspect` `` or
  `adapted from /usr/bin/ss by ono.adapter.ss (lines, version-constrained)`. `inspect` shows the
  whole provenance of any value.

A label appears only when the record carries the field it comes from: a plan without a risk class
says `no risk class was recorded` rather than inventing one.

## Progress, jobs, `watch`, and programs that take the terminal

### Progress

`apply` — and so `recover`'s plans and `resume plan` — reports how far it is while it runs, on
standard error and only where that is a terminal. The line names the phase — preparing
protection, applying, verifying — with a count of its steps and a running clock, never a
percentage, and it is erased before the result is shown. Where a phase has no total it counts
what is done.

It belongs to the operation you are waiting for. A background job never draws it, not even after
`fg`. `render.progress` decides where it appears:

- `auto` (the default) redraws one transient line at an interactive rich terminal, and shows
  nothing for `ono -c`, a script, a plain or a dumb terminal;
- `on` also writes it, at those, as plain lines: one when a phase starts and one when it ends;
- `off` never shows it.

`render.reduced_motion = true` gives the same static lines at the prompt:

```sh
ONO_RENDER_PROGRESS=on ono -c 'plan copy file hosts.json hosts.bak | apply | select operation status changed'
```

```text
Applying  0/1
Applying  1/1
Verifying  0/1
Verifying  1/1
note: PREPARE  none
note: APPLY    1/1
note: VERIFY   1/1
operation copy file hosts.json hosts.bak
status    success
changed   true
```

### Jobs

`&` starts a job, `jobs` and `get job` list them, and `fg`, `bg` and Ctrl-Z work as before. The
prompt's `+N` summary is described [above](#the-prompt).

### `watch`

`watch` at a rich terminal draws its table in one region that is updated in place, as many rows as
the terminal's height leaves room for, with the preview note under them. The values flowing on are
not cut, and the frames are not written one after another into the scrollback. **Ctrl-C** ends
the view without an error line, with status 130 as before, and the prompt returns below the last
frame. *(Re-check after the dogfood merge: updated in place, ending quietly on Ctrl-C.)*

At a plain or dumb terminal, `watch` keeps running and appends the rows that changed, and a
`removed <identity>` line for a row that went away. Off a terminal a live stream needs a
representation, or a bound:

```ono
watch process | take 2 | to jsonl
```

```text
$ ono -c 'watch process' | cat
ono: error: Ono-Sendai-E0801 stream.unbounded_operation a live stream needs a representation when nobody is watching it
  help: write it as it arrives with the streaming serializer — `watch process | to jsonl` — or bound it with `take` (spec §18.3, ADR-0954)
```

### External programs

A program you run gets the terminal and its bytes untouched: Ono adds no colour, no frame and no
structure to them. `vim`, `less` and `top` take the screen and give it back. Before the next
prompt Ono puts back the modes it knows — a visible cursor, normal cursor keys and keypad, mouse
and focus reporting off — after any program that had the terminal, including one an `apply` ran.

A program that left the terminal in a worse state than that can be undone with
`set terminal sane`:

```ono
set terminal sane
```

It restores the attributes the shell started with and, at a terminal that can be driven, the main
screen, bracketed paste, autowrap, the character set, insert mode, reverse video and the scroll
region. Tab stops, the palette and the screen's contents are `reset(1)`'s, which still works.
Where the terminal belongs to another process group it writes nothing and fails with `io.busy`.
With no terminal at all it writes nothing and succeeds.

## Asking how output is drawn

`inspect presentation` answers, as one record, how the shell draws its standard output: the
profile, whether each stream is a terminal, the width and its tier, the colour, Unicode, guidance
and progress policy, and the settings they came from. Pipe values into it and it adds what the
resolution above decided about them: which source won the view and the fields (`user_projection`,
`command_hint`, `schema` or `fallback`), the family that draws them, the columns a narrow terminal
keeps, drops or cuts, and whether a renderer had to fall back:

```ono
inspect presentation
get process | select pid name | inspect presentation
read file hosts.json | from json | inspect presentation | select width_tier view_source layout kept dropped_for_tier dropped_for_width cut | format list
read file hosts.json | from json | select name note | inspect presentation --view list | select view view_source fields fields_source drawn_as | format list
```

The third at 40 columns, and the fourth:

```text
width_tier        narrow
view_source       fallback
layout            table
kept              [name, role, state]
dropped_for_tier  [owner, note]
dropped_for_width []
cut               []

view          list
view_source   user_projection
fields        [name, note]
fields_source user_projection
drawn_as      list
```

`--view table` (or `list`, `record`, `tree`, `raw`, `hex`) describes the values as if you had asked
for that view. The record is metadata: asking changes nothing that runs afterwards, and redirected
or piped it is plain text like everything else. Without values piped in it shows the profile
alone. *(Re-check after the dogfood merge: the profile alone, without rows of `null`.)*

To follow the decisions as they happen, start the shell with `ONO_PRESENTATION_TRACE` naming a
file. Each decision — the terminal detected, the profile chosen, a descriptor resolved, a view
selected, a renderer fallback, a completion or guidance request, a resize, an evicted result — is
appended to it as one line of JSON:

```sh
ONO_PRESENTATION_TRACE=$HOME/ono-trace.jsonl ono -c 'read file hosts.json | from json | select name state' > /dev/null
```

```text
{"event":"presentation.capabilities_detected","pid":1853310,"stdin_terminal":false,"stdout_terminal":false,"stderr_terminal":false,"interactive":false,"dumb":false,"color":"none","unicode":true,"cursor_addressing":false,"bracketed_paste":false,"columns":null,"rows":null,"width":80}
{"event":"presentation.profile_selected","pid":1853310,"styling":"plain","stdout":"pipe","stderr":"pipe","color":"none","unicode":true,"density":"normal","guidance":false,"progress":"off","width":80,"width_tier":"full"}
{"event":"presentation.descriptor_resolved","pid":1853310,"values":3,"schema":"ono.selection/1","shape":"records","view":"table","view_source":"fallback","fields":2,"fields_source":"user_projection"}
{"event":"presentation.view_selected","pid":1853310,"view":"table","projection":"plain","presentation":"pipe"}
```

The trace holds words, counts and sizes only, never a value of a result. It is created readable by
you alone, it is read from the process environment only (not from `set env`), and it is not a
setting.

## tmux, screen and SSH

Ono describes the terminal it is actually given, not a list of products. Inside tmux or GNU
screen, the size is the pane's and the colour depth is what the multiplexer's `TERM` declares:
`tmux-256color` or `screen-256color` gives 256 colours, `screen` gives 16, and a `TERM=dumb` inside
a multiplexer is as plain as anywhere. Editing, the guidance region, Ctrl-C on a live view,
resizing and a pager handing the terminal back are proved inside the real tmux, the real screen
and over a real SSH connection (case `557-multiplexer-smoke`).

Over SSH the far end sees the `TERM` your client forwards and the size it reports. `ssh host ono`
with a terminal is an interactive rich session. `ssh host ono -c '…'` without one is a redirected
run and writes plain text. Ono never repaints its prompt from the screen's home position, so a
multiplexer that saves the screen before a clear does not fill its scrollback with prompt copies.

## Accessibility

- **No colour needed.** Every state that matters is a word: `failed`, `unknown`, `[PAST?]`,
  `disconnected`, `MODERATE`, `UNPROTECTED`. Colour, when there is any, repeats the word, and with
  `NO_COLOR` or `--no-color` the text is identical with the colour removed.
- **ASCII.** `render.unicode = off`, a locale that is not UTF-8 or a dumb terminal gives ASCII
  spellings: `...` for truncation (always), `_.-=+*#` for a sparkline, `[####----]` for a gauge,
  `>` for a picker's cursor, `*` on a timeline. *(Re-check after the dogfood merge: the place
  view's own prose is ASCII as well.)*
- **Reduced motion.** Nothing in the rich renderer animates. `render.reduced_motion = true` writes
  progress once per step instead of redrawing it, and `spatial.reduced_motion` does the same for
  the spatial views.
- **Linear output.** Committed output is ordinary scrollback: nothing above the prompt is rewritten,
  and a resize never rewrites it. `--plain` keeps the line editor but draws nothing in place, for a
  screen reader that follows the text as it is written:

```sh
ono --plain -c 'read file hosts.json | from json'
ono --no-color -c 'read file hosts.json | from json'
```

## Upgrading

What changed for someone coming from v0.6.6 is in [`docs/MIGRATION.md`](../MIGRATION.md) §17.
