# ADR-1486: Stored unresolved runtime-derived grants are retired when the store is read

- Status: accepted
- Date: 2026-12-08
- Spec refs: spec §31.18, §31.19, §31.35; `capabilities.v1.yaml` → `grant.storage`,
  `grant.revocation`; ADR-0604, ADR-1483, ADR-1484, ADR-1485
- Decided by: agent (autonomous), within the owner's v0.9.1 security order

## Context

Releases up to 0.9.0 stored the grant an install or a confirmed decision minted for a
`runtime-derived` template with no scope (ADR-1483). Fixing how grants are made does not change
what an existing `~/.config/ono/kuang/policy.yaml` holds, and an upgraded shell reads it as
standing `always` grants. The store records, per grant, the permission that minted it
(`permission:`, ADR-0604 §1) — absent for a manual grant and for grants written before ADR-0604.

## Decision

1. **Classification is by provenance and the installed manifest, never by an empty scope alone.**
   A stored grant is *unresolved runtime-derived* when it names a permission, the installed
   package declares that permission, any of the permission's templates for the grant's family is
   `runtime-derived`, and the stored scope is not concrete (ADR-1483 §2) — which includes a scope
   that names hosts without ports. A stored grant that names a permission the installed package no
   longer declares cannot be classified; for a scoped family it is retired unless its scope is
   concrete (fail closed). A grant without a
   permission (a manual `grant capability`, or one written before ADR-0604) and a grant whose
   permission's template is a record or has no scope are **not** touched: an unscoped grant an
   operator made or a package asked for is a decision, not a defect.
2. **Retired once, on read.** When the shell reads the store and finds such grants for an
   installed package, it revokes them (retained as revoked, `capability.grant/1`), forgets the
   decision of each permission whose every template is runtime-derived and now holds nothing,
   rewrites the store, and records `capability.revoke` with correlation
   `migration:runtime-derived-unresolved` in the audit trail. A second read finds nothing to do
   once the store was rewritten; where it cannot be (a read-only configuration directory), every
   session retires the same grants in memory again and records them again.
3. **Inert before and regardless.** The broker ignores such a grant whatever the store says
   (ADR-1483 §5), so a store that cannot be rewritten (read-only configuration, a package not
   installed yet) stays safe; a grant retained with `remove --keep-grants` is classified at the
   first read after the package is installed again.
4. **Reauthorisation is explicit.** The next use asks for the exact value at a terminal, or fails
   with K11304 naming the `set permission … --scope` line; nothing is re-granted on anybody's
   behalf.

## Consequences

- Upgrading changes no legitimate grant: concrete scopes, manual grants and unscoped grants of
  permissions the package still declares and that ask unscoped survive byte for byte (a grant of a
  permission the package no longer declares survives only when concrete); a runtime-derived grant scoped by hosts
  alone, which 0.9.0 let `set permission` write, is not concrete and is retired.
- A running shell of an earlier release keeps what it loaded until it ends: there is no live
  revocation across processes (#338 is separate). Operators restart open `ono` sessions after
  upgrading (`MIGRATION.md`).
- A session of 0.9.0 still running while 0.9.1 retires the grants can write them back when it
  next writes the store: restart such sessions.
- Downgrading to 0.9.0 or earlier after the store was rewritten re-creates nothing by itself: the
  reference provider then shows `needs-permission`. A new install or `set permission … --profile
  recommended` under that release would mint the wide grant again; `grant capability
  network.connect --plugin <id> --scope hosts=… --scope ports=… --duration always` does not.
- Tests: `crates/ono-cli/tests/runtime_derived_permissions.rs` with stores in the exact shape
  0.9.0 writes.

## Alternatives considered

- **Leave the store and rely on the broker rule alone** — rejected: `get capability` would keep
  showing an allow that is not one, and a downgrade would honour it again.
- **Treat every stored grant without a scope as suspect** — rejected: it would revoke intentional
  unscoped grants on the strength of an empty field.
