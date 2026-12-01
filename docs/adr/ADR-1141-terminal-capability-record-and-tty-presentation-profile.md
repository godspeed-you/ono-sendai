# ADR-1141: One terminal capability record and a derived TTY presentation profile

- Status: superseded by ADR-1165 (in part: decision 1's reading of an absent `TERM` as a capable sixteen-colour terminal)
- Date: 2026-11-30
- Spec refs: v0.7 §2 (invariants 3, 4, 9, 12, 19), §3.5, §4.1, §4.3, §4.7, §4.8, §4.10, §9.4,
  §20.1, §20.2, §20.4, §30.5, §45.1, §45.5; v0.2 §4.6, §13.1; v0.8 §13.1–§13.2
- Issues: #228
- Canonical earlier contracts: v0.2 §4.6's destination projection (`ono_render::Presentation`),
  ADR-0558 (markers where a person reads without colour), ADR-0166 (UTF-8 locale rule),
  ADR-0979 (a stated `COLUMNS` is the width of every view), ADR-0073 (readable column width),
  ADR-0861 (the first prompt asks the terminal nothing)
- Follows: ADR-1128
- Decided by: agent (autonomous)

## Context

The render-path audit (`render-path.md` §2.3, §5) found the terminal described in about forty
places: `Presentation::choose` called at twenty sites with three conventions for its input
(sixteen of them with an empty environment, so `NO_COLOR`, `TERM=dumb` and the configured theme
were ignored for every note and failure reported inside the evaluator), ten hard-coded
`Presentation::Terminal` sites, four "is it dumb" predicates with three rules, two environment
sources (session and process), five width functions and a separate cursor-position probe in the
REPL. `main.rs` passed `NO_COLOR=""` when the variable was absent, which `choose` read as present,
so the session's own reporter was plain at every terminal. v0.7 §20.1 asks for one small
normalised model; §4.1 forbids a semantic execution-mode enum; D1 fixes the shape.

## Decision

1. **`ono_render::TerminalCapabilities`** (`#[non_exhaustive]`, prose "terminal capability",
   never in `capabilities.yaml`) is built by one pure function,
   `TerminalCapabilities::detect(TerminalFacts, environment)`, from inspectable inputs: whether
   stdin, stdout and stderr are terminals, whether the session is interactive, the terminal's size,
   and the session environment's `TERM`, `COLORTERM`, `COLUMNS`, `LINES`, `LC_ALL`, `LC_CTYPE`,
   `LANG`. It answers colour depth (`None`/`Ansi16`/`Ansi256`/`TrueColor`), Unicode level, cursor
   addressing, region clear, bracketed paste, focus events, hyperlinks, cursor-position report,
   width and height. Unknown is the safer answer (§20.2):
   - `TERM` equal to `dumb`, empty or `unknown` is *dumb*: no colour, no cursor addressing, ASCII,
     never asked anything (§4.8). An **absent** `TERM` is not evidence either way — `docker run`,
     `script(1)` and `su -` give a real terminal no `TERM` — so it keeps v0.6's behaviour (capable)
     at the least colour depth, sixteen.
   - Colour depth: `COLORTERM=truecolor|24bit` or a `*-direct` `TERM` is true colour, a `TERM`
     containing `256color` is 256, anything else non-dumb is 16. No brand database (§4.10).
   - Unicode: ADR-0166's rule (a UTF-8 locale and a terminal that is not dumb).
   - Width: ADR-0979 unchanged — a stated `COLUMNS` (at least 20) is the width of every view, then
     the terminal's own size where stdout is a terminal, else 80. The line editor alone wraps at the
     live size first (`editor_width`), because `COLUMNS` goes stale on resize and a caret drawn at
     the wrong width corrupts the line being typed.
   - **Focus events and OSC 8 hyperlinks are never detected in v0.7**, so never requested or
     emitted (§20.4 makes hyperlinks a MAY that nothing may depend on; nothing reads focus).
   - The **cursor-position query** (`ESC [ 6 n`, issue #228's note) is part of the record: asked
     only of a terminal on stdin and stdout that is not dumb, never for the first prompt
     (ADR-0861), bounded by crossterm's two seconds, and switched off for the session the first
     time it goes unanswered (`cursor_position_unanswered`), so the wait is paid at most once.
2. **`ono_render::TerminalProfile`** is the v0.7 §3.5 "TTY presentation profile" (the definition
   of v0.2 §13.1's "presentation profiles"): `TerminalProfile::derive(&capabilities, &preferences)`,
   deterministic, giving styling (rich/plain), the `Presentation` of stdout and of stderr, colour
   depth or none, Unicode on/off, whether the cursor may move, whether interactive views may open,
   bracketed paste, density, guidance, progress (off/static/live) and width/height. Commands and
   providers never see it (§2 invariant 4).
3. **`Presentation` is evolved, not duplicated**: it stays the per-destination projection —
   `Terminal` (coloured), `Plain` (a person reads without colour: ADR-0558 markers), `Pipe`,
   `Redirect` — and the profile chooses it per stream. `NO_COLOR` turns colour off only; markers
   apply wherever a person reads without colour (amends ADR-0558; supersedes the `NO_COLOR` clause
   of `Presentation::choose`). The unreachable `Script` variant, the dead `allows_interaction` and
   `must_be_deterministic`, and `choose` itself are removed once nothing calls them.
4. **The theme follows the colour depth.** `Theme::with_depth` maps palette indices beyond the
   sixteen ANSI colours to the nearest ANSI colour for a 16-colour terminal and paints nothing at
   depth `None`; the session's theme is given the profile's depth.
5. **One record per session, published.** `ono-cli`'s `terminal` module builds the record once at
   startup from the session's environment (`terminal::install`) and republishes the preferences
   whenever configuration is read or a `render.*`/`completion.*` setting changes
   (`terminal::publish`), the way the prompt's snapshots are published (ADR-1032). Every
   presentation question — the sink's width and presentation, the session reporter
   (`terminal::reporter`, replacing every `Reporter::new(Presentation::choose(..))`), `view`, live
   tables, `fg`, the picker, full-screen views, the map charset, the REPL — reads it. No other module
   reads `TERM`, `NO_COLOR`, `COLUMNS` or the locale for presentation.
6. **Width tiers are centralised** in `ono_render::WidthTier` (§9.4): ≥ 80 full, 60–79 compact,
   < 60 narrow, with `render.density = compact` never offering the full tier. They are density
   defaults over ADR-0073 and ADR-0979, never a mode (ADR-1129). `NARROWEST_USABLE_WIDTH` (20),
   `ASSUMED_WIDTH` (80) and `ASSUMED_HEIGHT` (24) are the one home of the fallbacks.

## Consequences

- `NO_COLOR`, `TERM=dumb`, `--plain` and the theme hold for every diagnostic, note and notice,
  and the session reporter is coloured at a capable terminal again.
- A 16-colour terminal (`TERM=linux`, `TERM=xterm`) receives `3x`/`9x` colours, not `38;5;N`.
- Tests: `crates/ono-render/tests/capabilities.rs` (selection for `TERM=dumb`, no TTY,
  `NO_COLOR`, forced plain, forced colour, determinism, width, depth, CPR, tiers),
  `crates/ono-render/tests/presentation.rs` (depth), `crates/ono-cli/tests/presentation_pty.rs`
  (PTY: dumb terminal, redirected stdout, session diagnostics, notes under `NO_COLOR`/`--plain`).
- v0.8's terminal lease extends the record (`#[non_exhaustive]`) instead of re-detecting.

## Alternatives considered

- A new execution-context enum (`PLAIN_INTERACTIVE` …) — forbidden by v0.7 §4.1.
- Keeping `Presentation::choose` and fixing each call site's input — leaves twenty decisions that
  can drift apart again; the audit shows they did.
- Treating an absent `TERM` as dumb — would make every `docker run`/`script(1)` session
  line-oriented, including the acceptance harness's PTY cases.
- Detecting OSC 8 support by terminal brand — §4.10 forbids brand assumptions, and nothing needs it.
