# ADR-1411: A consent answer grants the exact values shown, never a pattern

- Status: accepted
- Date: 2026-12-04
- Spec refs: K11P §14.2, §14.3, §34.7; spec §31.19; ADR-0593, ADR-0603, ADR-0604
- Decided by: agent (autonomous)

## Context

A just-in-time question (ADR-0603) shows the person the concrete values a call will use — the
resolved program, the host and port, the secret's name — and a `session` or `always` answer is
stored as a grant "scoped to exactly those values" (K11P §14.3). The broker built that scope by
copying each value verbatim into a scope entry (`ask_consent`), and the shell persisted the same
scope (`kuang_permissions::ShellConsent::keep`). But a scope entry is a pattern:

- `name-list` / `id-list` entries (`policy::name_matches`) read a trailing `*` as a prefix, so a
  secret `*` or a host `api.example.com*` became a grant over every name with that prefix;
- `path-glob` entries (`policy::path_covered`) are compiled with `globset`, where `*`, `?`,
  `[…]`, `{…}` are syntax and `*` also crosses `/`, and a leading `~` is the operator's home
  (ADR-0593);
- `port-list` entries read `*` and `low-high`, but a port use is a number, so nothing a plugin
  sends can carry syntax there.

The values are chosen by the plugin, so a plugin could ask about a value that reads narrowly in
the prompt and receive a grant far wider than what was shown (#323). The only other matcher with
pattern words, `scope_names` (`*`, `operator-selected`, `prefix*` for `model.infer`'s
`providers`), is never reached by a consent-minted scope: `model.infer` is class D, decided only
explicitly, and its provider ids come from the operator's catalogue.

## Decision

The value shown stays the value shown; what is stored is the scope entry that covers that value
and nothing else (`ScopeUse::exact_entry`), per scope kind:

- **Path** (`path-glob`): stored as a glob that matches only itself — each of `* ? [ ] { }`, each
  backslash, and a leading `~` is preceded by a backslash, which `globset` (with its default
  `backslash_escape` on Unix) reads as "this character, literally", and which keeps
  `expand_home` from reading the `~` as the operator's home. Escaping is chosen over refusing
  here because real paths contain these characters (a directory such as `/opt/Tool [x64]/`)
  and the glob syntax has a literal form for each. `process.exec` also checks the program's file
  name as an `executables` name, so a program whose own file name carries one of the characters
  (`/usr/bin/[`) is refused by the name rule below.
- **Port** (`port-list`): its decimal number, as before.
- **Name** (`name-list`, `id-list` and every other non-path, non-port key): a `name-list` entry
  has no literal form for a trailing `*`, and inventing an escape would change how operator-written
  entries are read. So a name containing any of `* ? [ ] { }` is **refused without asking**: the
  call ends with `permission.required`, whose metadata carries `plugin`, `permission`,
  `capability`, `requested_scope`, a `reason` and a `remedy` (`permissions.v1.yaml`), nothing is
  audited as asked, and nothing is minted. All six characters are refused, not only `*`, so a
  future glob-reading name matcher cannot reopen the hole.

The person still sees the raw value in the prompt; the `details` view and the remedy line show
the stored entry. Operator-written entries (`grant capability --scope`, `set permission
--scope`, manifest scopes) are untouched and keep their pattern meaning.

## Consequences

- A consent answer covers exactly what was shown: a differing value is a new question
  (`ScopeViolation` on a grant a just-in-time answer minted, ADR-0604), and with nobody to answer
  it is refused.
- A plugin can no longer obtain consent for a name with a pattern character at all. Such names
  are not valid hosts, secret names a host keeps, or executable names anyone types; an operator
  who means one grants it deliberately.
- An `always` grant persisted by an earlier version keeps its verbatim value, and so its pattern
  reading. Release notes should tell users to review consent-minted grants
  (`get capability --plugin <id>`, source `prompt`) for entries containing pattern characters.
- Tests: `policy.rs` units
  `should_cover_exactly_the_consented_path_and_no_path_its_characters_would_match_as_a_glob` and
  `should_have_no_exact_entry_for_a_name_that_carries_a_pattern_character`;
  `crates/ono-cli/tests/plugin_consent.rs` —
  `should_grant_only_the_literal_program_when_consent_is_given_to_a_path_with_glob_characters`,
  `should_never_ask_about_or_grant_a_name_that_carries_a_pattern_character` (a secret `*` and a
  host `api.example.com*`). The SDK's existing consent suite keeps passing: its paths carry no
  pattern character, so their entries are unchanged.

## Alternatives considered

- Refusing every use value with a pattern character, paths included — simple and uniform, but
  refuses real programs and files for no gain, since the glob syntax can state them literally.
- Escaping names too, with a new `\*` form in `name-list` — changes the grammar operators write,
  and a backslash in an existing operator entry would change meaning.
- Marking consent-minted grants as "literal" in the policy instead of escaping — the persisted
  `policy.yaml` stores the scope as data, so the marker would have to survive the store and every
  reader of it; an escaped entry is already what every matcher understands.
