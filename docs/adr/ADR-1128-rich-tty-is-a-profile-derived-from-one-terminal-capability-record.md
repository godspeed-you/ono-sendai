# ADR-1128: Rich TTY is a profile derived from one terminal capability record

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §1.3, §2 invariants 3, 4, 9, 12, 19, §3.5, §4.1–§4.8, §8.1, §20.1, §20.2, §28.4,
  §43.1; v0.2 §4.6, §13.1, §44; v0.8 §13.1, §13.2
- Issues: #225 (Phase A decision D1, collisions C1, C2, C8, C19); implemented by #228
- Decided by: agent (autonomous)
- Amends: ADR-0558 (where a marker is emitted)

## Context

v0.7 §4.1 forbids "a new semantic execution-context enum such as `PLAIN_INTERACTIVE`,
`CONSOLE_INTERACTIVE` or `MACHINE_OUTPUT` merely to choose presentation" and lists the facts
renderer selection should be derived from instead. The tree already has an enum that looks like
the forbidden one: `ono_render::Presentation { Terminal, Plain, Pipe, Redirect, Script }`
(`crates/ono-render/src/presentation.rs:17-28`). Read one way it is exactly that enum; read the
other way it is v0.2 §4.6's destination projection, which predates v0.7, never changes what a
command computes, and is used only by `ono-render`, `ono-editor` and `ono-cli`.

It also fuses three facts v0.7 keeps apart — the kind of sink, rich or plain styling, and colour —
so `NO_COLOR` switches on ADR-0558's plain-layout markers as a side effect, `choose` never yields
`Redirect` or `Script`, and the type cannot express `--plain`, `--color=always`, a colour depth, a
Unicode level or a width. Meanwhile the facts themselves are read at about twenty sites with three
conventions (ADR-1127, appendix part d).

v0.2 §13.1 names "presentation profiles" and never defines them; v0.7 §3.5 defines a "TTY
presentation profile". And "capability" already names provider capabilities, KUANG/11
capabilities and `Frame.capabilities` (ADR-0012, v0.2 §14.1).

## Decision

1. **`Presentation` is the existing v0.2 §4.6 destination projection, evolved, not duplicated.** It
   remains the one value a renderer consults for "what may this destination receive"; it is not
   the §4.1 semantic enum, because no command, provider or pipeline stage observes it (§2
   invariant 4, §43.1) — that stays true and is what #228's tests hold. The unused `Script`
   variant, `allows_interaction` and `must_be_deterministic` are removed or given a caller in the
   increment that builds the profile; whichever it is, its ADR says so.
2. **Terminal facts are normalised once per session into one record.** Its Rust name is
   `TerminalCapabilities`; in prose it is always *terminal capability*, never a bare "capability";
   it never enters `docs/contracts/capabilities.yaml`. It lives in `ono-render`, is
   `#[non_exhaustive]`, and carries at least §20.1's set — colour depth, Unicode level, cursor
   addressing, region clearing, bracketed paste, focus events, hyperlinks, width, height — plus
   whether stdin, stdout and stderr are terminals and whether the shell is interactive. It must be
   able to grow v0.8 §13.2's fields (alternate screen, cursor visibility, raw mode, resize events)
   without v0.7 using them. Unknown is the safer fallback (§20.2). It is built from the session
   environment, never from the process environment, so a session's `NO_COLOR` and `TERM` are the
   ones that count.
3. **The TTY presentation profile is the definition of v0.2 §13.1's "presentation profiles".** It is
   a value derived deterministically from the terminal capability record and the settings of
   ADR-1129: styling `rich | plain`, colour depth or none, Unicode on or off, density, guidance on
   or off, progress `on | off | static`, width and height. The per-value choice of family stays
   `ono_render::View`, and per-type variation is the `PresentationDescriptor`'s (ADR-1131), so no
   third "profile" concept exists. Commands and providers never see the profile.
4. **`NO_COLOR` turns colour off, and only colour.** A person reading a colourless terminal still
   gets ADR-0558's markers, wherever colour is off for a person — not only at `Presentation::Plain`.
   This replaces the clause of `Presentation::choose` that maps `NO_COLOR` to plain layout, and
   amends ADR-0558's "a marker is emitted at `Presentation::Plain`, and nowhere else" to "a marker
   is emitted wherever a person reads without colour". Pipes, redirects and scripts still get no
   markers: ADR-0558's guarantee that a theme cannot change a machine destination's bytes stands.
5. **`TERM=dumb`, an empty `TERM` and an unknown terminal are terminal-capability facts.** They force
   plain styling and no cursor movement, whatever the settings say (§4.8 is a MUST; a setting
   cannot claim a capability the terminal lacks, §20.2, §43.4).
6. **The plain renderer is one renderer for a plain terminal and for a redirect.** They differ by
   the markers and nothing else, so §8.1's "plain text is a product surface" is one surface.

## Consequences

- #228 builds the record and the profile and migrates every site of ADR-1127's appendix part d;
  the sixteen `Reporter::new(Presentation::choose(stderr, &[]))` copies and the always-plain session
  reporter go with it.
- ADR-0558's own tests keep holding for pipes and files; new tests hold markers at a `NO_COLOR`
  terminal in rich layout.
- v0.8's terminal-ownership work extends `TerminalCapabilities` rather than probing again.
- The cursor-position query (`ESC[6n`) becomes part of building the record, with the bound #228's
  issue thread asks for.

## Alternatives considered

- **Dissolve `Presentation` into the raw facts.** Rejected: every renderer would re-derive the same
  answer from the facts, which is the scattering v0.7 §48.4 removes.
- **A new `RenderMode` beside `Presentation`.** Rejected by §0.2 and §50: two enums would answer one
  question.
- **`NO_COLOR` as plain layout, as today.** Rejected: the convention asks for no colour, not for a
  different layout, and a user who sets it globally would lose the rich layout v0.7 exists to give.
