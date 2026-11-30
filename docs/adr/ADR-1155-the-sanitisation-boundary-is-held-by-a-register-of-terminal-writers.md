# ADR-1155: The sanitisation boundary is held by a register of terminal writers

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §32.1, §32.2, §46.6; v0.2 §49
- Issues: #229
- Canonical earlier contracts: ADR-1149 (the boundary), ADR-1150 (the render paths of ADR-1127
  part e), ADR-0015 T1
- Decided by: agent (autonomous)

## Context

`docs/ACCEPTANCE.md` §4.13.4 owes `xtask/tests/presentation_evidence.rs::should_find_no_render_path_around_the_sanitiser`:
every render path passes `ono_render::sanitise`, including errors, notices, diagnostics, prompts,
overlays and pickers, and the duplicate sanitisers are gone or call it. ADR-1150 fixed the paths
the audit listed, but nothing stopped the next one: a `diagnostic!` that interpolates a place name,
a new function that takes `std::io::stderr()` and writes a package's name to it. A scan that
merely lists today's sites passes forever; one that tries to follow values through the type system
is a compiler. The rule needs to be checkable by reading source text, and it needs to bite.

## Decision

The scan reads every shipped source file (`crates/*/src`, without `ono-testkit`, the separate
programs under `src/bin/`, comments and `#[cfg(test)]` modules) and holds three rules:

1. **The statement rule.** Every `diagnostic!`, `println!`, `eprintln!`, `print!` and `eprint!`
   spells out its format, and everything it interpolates — a positional argument or a name the
   format captures — is a call of `ono_render::sanitise`, one of the product's names
   (`ono_core::SHORT_NAME`, `PRODUCT_NAME`, `VERSION`), or an expression `OWN_WORDS` lists for that
   file: a count, a status, an enum's fixed spelling, a duration, a fingerprint, a line already
   painted from sanitised text. Text a person or a peer supplied — a path, a place, a link, a
   package, a command line, an error message — is never an own word, including text the user typed
   themselves: a pasted command carries whatever its source carried.
2. **The function rule.** Every function that takes `io::stdout()` or `io::stderr()` is listed in
   `TERMINAL_WRITERS` with the call through which value text reaches the stream — `sanitise(`,
   a renderer whose cells sanitise as they are built (`self.render(`, `Node::text(`,
   `render_view_styled(`), the picker's or the editor's own frame — or, with an empty boundary and
   a reason, why no value text does (protocol frames, an explicit byte boundary of ADR-1150 S16, the
   audit log of S13, the terminal's own control sequences). The body must still make that call;
   a writer whose boundary is `sanitise(` holds every `write!` and `writeln!` in it to the
   statement rule as well.
3. **No second sanitiser.** `is_control()` and `is_ascii_control()` — the predicates a sanitiser
   is built from — appear outside `ono-render/src/sanitise.rs` only where `CONTROL_PREDICATES` says
   why that is not one (the protocol's stored-text stripping, ADR-1149 decision 4; a key's
   classification as input).

Register entries that no longer name anything are reported too, so the register cannot rot into
a list of allowances. The rule is proven twice, like every rule of the file: once against the
real tree, and once against a copy of it with three bypasses written in — a registered writer
that drops its sanitise call, a new function printing a name to standard error beside a
`diagnostic!` that interpolates one, and a second sanitiser built from `is_control()`.

## Consequences

- A diagnostic that names a place, link, package, path or command passes the boundary where it
  is written; the sites the first run of the scan found are fixed in the same change.
- Adding a terminal writer is a one-line register entry with a reason, which a reviewer reads.
- The scan is textual: a writer reached through a helper that formats into a `String` first is
  held by the function rule of its caller, not traced. The `say!` dialogue macro and the
  `Reporter` sanitise inside, and their call sites are not re-checked.

## Alternatives considered

- Sanitising inside `diagnostic!` itself — it also carries the shell's own multi-line output
  and renderer-painted text, and SGR would be escaped.
- A type (`Sanitised(String)`) required by every writer — the right end state, and a refactor of
  every diagnostic in the tree; the register holds the line until then.
