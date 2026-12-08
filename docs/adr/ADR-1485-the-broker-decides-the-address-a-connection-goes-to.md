# ADR-1485: The broker decides the address a connection goes to

- Status: accepted
- Date: 2026-12-08
- Spec refs: spec §31.21; `capabilities.v1.yaml` → `scope_types.host-list`, `network.connect.hosts`;
  `docs/architecture/security-spec-01-governed-execution.md` §13.1; ADR-0570, ADR-1484
- Decided by: the owner (address semantics, 2026-12-08), recorded by the agent

## Context

`capabilities.v1.yaml` says a `hosts` entry is "Checked against the resolved address at connect
time as well as the requested name, because a name-only check is not a boundary", and the
`host-list` type: "Checked against the *resolved address* at connect time, not only against the
name that was asked for". The broker compared only the requested name; the shell's host then
resolved the name itself and connected to whatever it resolved to. A granted name whose answer
pointed somewhere unintended — a loopback service, a link-local metadata address — was followed
without a decision, and the audit recorded the name only.

The contract does not say which addresses a *name* entry authorises. The owner chose between four
readings (below) on 2026-12-08.

## Decision

1. **One resolution, in the host, before the connection.** After the name and port are covered
   (including any just-in-time answer), the host resolves the requested host once. A requested
   host that is an IP literal in canonical form (`std::net::IpAddr`'s own syntax) is not resolved;
   anything else is a name, including numeric forms such as `127.1` that a resolver would read
   as an address.
2. **Every resolved address is decided; all must pass.** An address is authorised by the grant
   that covered the call when
   - an **address entry** of its `hosts` names it — compared canonically: an IPv4-mapped IPv6
     address is its IPv4 address, on both sides; or
   - the call named a host that matched a **name entry**, and the address is **not
     special-use**; or
   - the matching entry is exactly `localhost`, and the address is loopback.

   A name entry matches as the contract writes host entries: an exact name (compared without
   regard to case or a final dot), `*.example.com` for every name below `example.com` (not
   `example.com` itself), or `*` for every name. A trailing `*` is not a pattern for hosts: a host
   entry is never a prefix (`10.0.0.*` does not admit `10.0.0.attacker.example`). Two IP literals
   match when they are the same address in canonical form.

   Special-use means: loopback (`127.0.0.0/8`, `::1`), unspecified (`0.0.0.0/8`, `::`),
   link-local (`169.254.0.0/16`, which holds the cloud metadata address, and `fe80::/10`),
   multicast (`224.0.0.0/4`, `ff00::/8`) and broadcast (`255.255.255.255`) — and an IPv6 address
   carrying one of those IPv4 addresses (IPv4-mapped, IPv4-compatible, IPv4-translated or NAT64
   `64:ff9b::/96`). These are reached only
   through an address entry that names them (or `localhost` for loopback).
   Private ranges (RFC 1918, IPv6 ULA, CGNAT) stay reachable through a name, because a LAN
   Proxmox or Kubernetes endpoint is the ordinary case.

   If any resolved address is not authorised, the call is refused with
   `capability.scope_violation` naming the address, and nothing is connected. A name that
   resolves to nothing fails with `provider.unavailable` and nothing is connected.
3. **The connection goes only to checked addresses.** The host connects to the addresses it
   decided, in the resolver's order, and never resolves the name again; a DNS answer that
   changes after the decision does not change where this connection goes. A later call resolves
   afresh (dynamic DNS is allowed; nothing is pinned).
4. **The trail says where.** The audit record of a `network.connect` names the requested host,
   the port and the address connected to, refused, or last tried when every address failed.
5. **Unscoped stays unscoped.** A grant with no scope record (ADR-1484) authorises every
   destination, as it always has; the rules above apply to grants that carry `hosts`.

Resolution answers where a name points; it does not authenticate the application at the other
end. TLS, SSH host keys and cluster identity remain the package's and the protocol's business.

## Consequences

- A name grant keeps working across ordinary DNS changes, but cannot be steered onto the machine's
  own loopback services or a link-local metadata address; an operator who means those names the
  address (`hosts=127.0.0.1`) or `localhost`.
- Residual risk, documented in `MIGRATION.md` and the advisory: a name whose DNS an attacker
  controls can still be pointed at another *private* or shared address on a granted port —
  including cloud metadata services some providers place in those ranges (`fd00:ec2::254`,
  `100.100.100.200`, `192.0.0.192`); an operator who must exclude them grants addresses.
- Host entries that relied on a trailing `*` as a prefix (`hosts=10.0.0.*`) match nothing now;
  they were never a documented form and admitted unrelated names.
- The host API changes: `HostServices::network_connect` receives one decided socket address (the
  broker tries each decided address in turn), and `HostServices::resolve` — a defaulted method
  using the system resolver — answers the resolution. Implementers of `HostServices` (test hosts
  in plugin repositories) adapt the signature, and override `resolve` if they serve fake names:
  the default performs a real lookup. This breaks the source compatibility ADR-0722 aimed for,
  once, because a host that connects by name is exactly what this ADR removes. Packages, the SDK,
  the protocol crate and the wire protocol are unchanged.
- A name the operator's own system resolves to loopback — Docker Desktop's
  `kubernetes.docker.internal`, Debian's `127.0.1.1` host name — is not reached through the name
  alone: the grant names the name and the address together (`--scope
  hosts=kubernetes.docker.internal,127.0.0.1`), and the refusal prints exactly that. A
  just-in-time answer stores the name only, so such an endpoint is decided with `set permission`
  or `grant capability`.
- A connection may take the resolver's time (bounded at 10 s) plus up to 10 s per address tried.
- Security Specification 01 §13.2 (governed execution) pins the authorised destination; when
  protected execution uses `network.connect`, that pin is applied there rather than this per-call
  resolution.
- Tests: the conformance cases with a controlled resolver for the native and the component tier
  (`crates/ono-kuang-sdk/tests/conformance.rs`); `crates/ono-cli/tests/network_scopes.rs` for
  numeric names, literals and `localhost` through the real binary.

## Alternatives considered (the owner's choice, 2026-12-08)

- **Also require address entries for private ranges** — stronger against rebinding into a LAN,
  but every LAN endpoint grant would need its address; rejected as the default.
- **Strict reading: the name and every address must both appear** — a name-only grant would reach
  nothing; an operator-maintained pin by another name; rejected.
- **Pin the addresses at authorisation** (Security Specification 01 §13.2 for governed
  execution) — re-prompts on legitimate DNS changes and changes the stored grant format; rejected
  for KUANG/11 grants.
