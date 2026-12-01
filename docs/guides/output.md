# Reading Ono's output

What a person reads at a terminal, in a pipe and in a file — and what it promises. The values a
pipeline carries are typed and never change because of how they are shown; this page is about the
showing (v0.7 §5–§8, §14, §15).

## One resolution decides how values are drawn

Which view draws a result, and which fields it shows, is decided in this order — the first that
says anything wins:

1. **what you asked for**: `select pid name`, `format list`, `format table --columns [...]`,
   `view tree`;
2. **what the command says**: a `timeline` draws its events against the window it read;
3. **what the schema says**: its default columns, and for a plan, a map, a place, a recovery asset
   or a timeline the view family its contract names;
4. **the shape of the values**: a table of a record's fields, of a map's keys, or a `VALUE` column.

After `select`, the fields you did not select never come back as columns. A safety or uncertainty
field — a plan's `risk` and `protection_level`, an effect's `confidence` — stays visible in the table,
list and record forms unless you projected it away yourself.

## A preview at a terminal, everything in a pipe or a file

At a terminal, `render.table.max_rows` (default 1000; 0 for all) bounds how many values a table or
list shows, and the output ends with a note:

```text
showing 1000 of 8241 values (7241 more hidden from display only)
```

Only the display left them out: the result still holds all 8241, and `@-1` reuses all of them.
`get process | take 50` is different — it changes the result, and prints no such note. A pipe, a
file (`> procs.txt`) and `ono -c` writing to either get every value and no note, so a file never
looks complete when it is not.

## `null` and `unknown`

- **`null`** is a value that is not there: a field a provider could not read, a column a record
  does not have. It never reads as `0`, as an empty cell or as `false`, which are values.
- **`unknown`** is the one word a view uses for a state it could not establish — a plan whose risk
  could not be classified, a field whose value at a past instant was not recorded. v0.6's own
  classes spell that state `unknown` too.


## Plain text carries no terminal control

Output to a pipe or a file, and every `ono -c` run that is not writing to a terminal, holds no
colour, cursor or OSC bytes. Byte sizes, durations and percentages read in their units (`1.20 GiB`,
`4d 03h`, `24.8%`); `to json`, `to yaml`, `to csv` and `to jsonl` write the typed values themselves,
byte for byte the same whatever the terminal, width, theme or `render.*` setting.

## Asking how output is drawn

`inspect presentation` answers, as one record, how the shell draws its standard output: the
profile (`rich` or `plain`), whether each stream is a terminal, the width and its tier, the colour,
Unicode, guidance and progress policy, and the settings they came from. Pipe values into it and it
adds what the resolution above decided about them — which source won the view and the fields
(`user_projection`, `command_hint`, `schema` or `fallback`), the family that draws them, the
columns a narrow terminal keeps, drops or cuts, and whether a renderer had to fall back:

```text
inspect presentation
get process | select pid name | inspect presentation
get process | take 3 | inspect presentation | select view_source layout kept dropped_for_tier
```

`--view table` (or `list`, `record`, `tree`, `raw`, `hex`) describes the values as if you had asked
for that view. The record is metadata: asking changes nothing that runs afterwards, and redirected
or piped it is plain text like everything else.

To follow those decisions as they happen, start the shell with `ONO_PRESENTATION_TRACE` naming a
file: each decision — the profile chosen, the terminal detected, a descriptor resolved, a view
selected, a fallback, a completion or guidance request, a resize, an evicted result — is appended
to it as one line of JSON. The trace holds words, counts and sizes only, never a value of a
result.
