# ADR-1484: A scoped grant that names no hosts, ports or signals covers none

- Status: accepted
- Date: 2026-12-08
- Spec refs: spec §31.16, §31.19, §31.21; `capabilities.v1.yaml` → `scope_types`, `network.connect`,
  `process.signal`, `grant.precedence`; ADR-0022, ADR-0264, ADR-0857
- Decided by: agent (autonomous), within the owner's v0.9.1 security order

## Context

`capabilities.v1.yaml` says of `network.connect`'s `ports`: "The only ports reachable. Absent means
no port, which denies the capability in practice", and of `process.signal`'s `signals`: "Absent
means none". Its precedence rules add: "A scoped grant covers a request only if the request's
scope is a subset of the grant's."

The broker read every key a scoped grant does not carry as unconstrained (`policy::scope_covers`:
"a scope key the grant does not carry leaves that key unconstrained"). A grant scoped
`{hosts: [h]}` therefore reached every port of `h`, a grant scoped `{ports: [p]}` reached `p` on
every host, and a signal grant scoped by `selector` alone could send every signal. For a
`wasm-component` package the broker is the only network path, so that was real authority beyond
what the grant, the consent and `get capability` showed.

Applying the subset rule to every key is not what the contract or the shell's users mean either:
`process.exec` grants are scoped by `programs`, the documented and tested remedy
(`set permission … --scope programs=…`), while the call also names the `executables` key; a path
bound already decides which program runs, and refusing it would break every such grant without a
security gain.

## Decision

In a **scoped** grant — one that carries a scope record — a key of kind `host-list`, `port-list`
or `signal-list` that the grant does not name **covers no use of that key**. These are the kinds
whose families give absence a meaning of "none" (`ports`, `signals`) or whose family is useless
without it (`hosts` of `network.connect`, the only `host-list` key). Every other key keeps its
meaning: absent from a scoped grant, it does not narrow the call.

- An **unscoped** grant (no scope record at all) is unchanged: it covers what the family permits.
  Such a grant is made only by an operator's `grant capability` without `--scope`, by a manifest
  that asks unscoped (`manifest.v1.yaml`: "Null means the package asks unscoped"), or by a
  permission whose template has no scope; it is shown as `unscoped`.
- An **empty** list covers nothing (`scope_types` → `port-list`), as before.
- A port entry is a number, `low-high` with `low <= high`, or `*`; anything else covers nothing.
- The manifest's declared request and the operator's `--scope` keep combining key by key
  (ADR-0857, spec §31.19's precedence); the result is what the broker checks.

`capabilities.v1.yaml` says this beside the three scope types, so the rule is read where the types
are defined.

## Consequences

- A stored grant scoped by `hosts` alone stops reaching any port, and one scoped by `ports` alone
  stops reaching any host; the operator re-grants naming both (`MIGRATION.md`, v0.9.1). Nothing
  is widened by the change, and no stored grant needs rewriting.
- Grants a manifest declared with both keys (the reference fixture's
  `{hosts: ["127.0.0.1"], ports: ["*"]}`) and grants a just-in-time answer minted (always both
  keys) are unaffected.
- Tests: the policy unit tests for absence, emptiness, ranges and malformed entries;
  `crates/ono-cli/tests/network_scopes.rs`.

## Alternatives considered

- **Amend the contract to "absent means every port" and show it in consent** — rejected: the
  documented boundary is the safer one, and nothing depends on the wider reading except grants
  that were shown narrower than they were.
- **Subset semantics for every key** — rejected (above): it breaks the documented
  `programs`-scoped `process.exec` grants without closing anything.
