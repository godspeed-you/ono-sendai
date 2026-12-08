# ADR-1483: A runtime-derived permission is decided for the exact value at its use

- Status: accepted
- Date: 2026-12-08
- Spec refs: K11P §14, §19.3, §20.3; spec §31.16, §31.18, §31.19, §31.80; ADR-0600, ADR-0603,
  ADR-0604, ADR-0857, ADR-1411; `errors.v1.yaml` K11308; `permissions.v1.yaml` → `words`
- Decided by: agent (autonomous), within the owner's v0.9.1 security order

## Context

A permission descriptor may scope a capability with the word `runtime-derived` (K11P §19.3,
ADR-0600 §3): "the host derives the concrete scope from validated invocation/configuration data at
the time of use and grants only that concrete value". `errors.v1.yaml` K11308 adds that "where
that value cannot be established or the broker cannot enforce it, the permission is refused rather
than granted wider", and consent showed such a permission as "the exact value in use".

The shell resolved the word to *no scope at all* whenever it minted a grant outside the
just-in-time prompt (`kuang_permissions::resolve_scope`), and the broker reads a grant without a
scope as covering everything the family permits (`policy::scope_covers`). Three paths reached it:

- an install or profile decision on an install-phase permission (`apply_profile` → `allow`),
  which is how a package in the reference provider's shape was installed;
- `set permission … --decision allow` without `--scope` on a just-in-time permission, once
  `--confirm` acknowledged the widening;
- a just-in-time question whose call carried no value for the family's scope keys: the answer
  was stored with no scope.

The interactive just-in-time prompt itself was exact (ADR-1411). A package declares
`runtime-derived` for any scoped family (`families: any-scoped`), so the defect is not specific to
`network.connect`: `process.exec` was reached the same way.

## Decision

1. **Four states, kept apart.** A capability a permission maps is, for the broker, one of:
   *explicitly unscoped* (the template has no scope and the family or the operator asked for
   none — unchanged); *explicitly scoped* (a record of scope keys — unchanged); *runtime-derived,
   unresolved* (the template says `runtime-derived` and no concrete value has been decided); and
   *runtime-derived, concretely authorised* (a grant that permission minted with a concrete scope).
   Only the last two are new words for old states; an unresolved one is never a grant.
2. **Nothing is minted for an unresolved template.** `allow` mints a grant for a
   `runtime-derived` template only when the decision supplies a concrete scope for it — the
   exact values a just-in-time answer covers, or an operator's `--scope` (concrete as defined
   below). An install or profile decision records nothing for a
   permission whose every template is runtime-derived and unresolved, and mints nothing for such a
   template beside concrete ones.

   A scope is *concrete* for a family (`Capability::concrete_scope_gaps`) when it names every
   broker-enforced key that bounds where the family reaches — a path, a host, a port, a signal —
   or, for a family with none of those kinds, at least one broker-enforced key. A family whose
   keys the broker cannot enforce at all (`provider.mutate`, `change.action.execute`, …) has no
   concrete runtime-derived scope: such a permission is refused rather than granted wider
   (K11308). A `process.exec` scope naming only `executables` is not concrete: a basename does
   not bound which program runs.
3. **It is decided at its use.** A runtime-derived template of a `jit` or `install` permission is
   asked about where the value is concrete — at the broker, in the call: the broker treats it
   like a just-in-time permission (ADR-0603). Only for families the broker checks at a host call
   (`DECIDED_AT_CALL` in the supervisor, held to its call sites by a test): an install-phase
   runtime-derived permission over a family no call checks (`process.read`, `service.read`, …) is
   never asked about, so a command declaring it is refused rather than let run undecided. An `explicit` permission stays explicit whatever its
   scope: it is never asked at the call, and is decided only by `set permission … --scope` with
   a concrete value (the classes that may only be explicit, `permissions.v1.yaml`, are never made
   askable). An answer at the call covers the one capability the call used, never the others the
   permission maps. At a terminal the person sees the exact values and
   an answer covers exactly them (ADR-1411); where nobody can be asked the call fails with
   `permission.required` (K11304) and a remedy naming the exact `--scope` values (K11P §20.3). A
   call that carries no value for a key the template must decide is refused with
   `permission.scope_unavailable` (K11308) without asking.
4. **A decision ahead of use must name the value.** `set permission <plugin> <permission>
   --decision allow` on a permission with a runtime-derived template, without a concrete `--scope`
   for it, is refused with K11308 before anything changes, naming the keys to give. `--confirm`
   does not stand in for a value: confirming a widening is not deciding a scope.
5. **The broker enforces it whatever the store says.** (A command's declared family is checked
   before any call names a value — `Policy::evaluate_family` — and there a concrete grant counts
   and an unresolved one does not; a lease from `capabilities.request` is not issued from a
   runtime-derived grant, which would make a value into the family.) A grant whose permission's template for
   its family is `runtime-derived` covers a call only if its scope is concrete for the keys the
   call uses; otherwise it is ignored as if absent, and the call is asked about or refused as in
   (3). This holds for grants read from an earlier release's store, whatever path minted them.
6. **Shown as what it is.** The install dialogue lists such a permission under "Asked only when
   needed", never under the access it grants. `get permission` shows a `jit` or `install` one
   `ask` / `when-needed` with the scope "each exact value, asked at first use" until a concrete
   grant stands, and then the concrete scope that grant carries; an `explicit` one reads "an exact
   value, enabled with `set permission … --scope`", and one over a family the host cannot enforce
   reads "not decidable". Readiness waits only for the templates an install grants (ADR-0602 §2).

## Consequences

- An access-profile or upgrade that replaces a `runtime-derived` scope by a written-out record is
  a widening (`delta`), so it needs renewed consent rather than applying unattended.
- A `required` capability whose only permission derives its scope at use cannot be granted at
  load, so such a package fails to load until the value is decided (fail closed).
- Each new answer for a capability replaces the earlier answer's grant of the same permission and
  capability (the one-grant-per-capability store, unchanged by this ADR): a package reaching two
  cluster endpoints asks again when it alternates between them.

- A package in the reference provider's shape installs `ready` and asks, at its first connection,
  for the exact host and port; an unattended script meets K11304 with the `set permission … --scope
  hosts=<h> --scope ports=<p>` line to run once.
- `set permission … --decision allow --confirm` without a scope, which used to hand a
  runtime-derived permission the whole family, is refused.
- Persisted grants of earlier releases are handled by ADR-1486; the broker rule (5) is what keeps
  them inert before the store is rewritten.
- Tests: `crates/ono-cli/tests/runtime_derived_permissions.rs`, the policy unit tests, and the
  conformance cases for the native and the component tier in `crates/ono-kuang-sdk/tests`.

## Spec deviation

- Section: K11P §26.1 and §26.2 (with §6.5's `install` phase and §20.2's unattended form)
- Text: §26.1 maps "Connect to Kubernetes clusters | `network.connect` | install | allow in
  recommended"; §26.2: "After `install plugin kubernetes` with recommended access accepted, this
  MUST work without additional relation grants: `get k8s-pod --context prod` … provided the
  context does not require an unapproved exec helper and network/filesystem/credential access
  succeeds."
- Instead: an install-phase permission whose scope is `runtime-derived` is decided for the exact
  value at its first use — asked at a terminal, refused with K11304 and the exact `set permission
  … --scope` line where nobody can be asked. Accepting recommended access grants nothing wider. An
  unattended deployment decides the endpoint once: `set permission <plugin> <permission>
  --decision allow --scope hosts=<host> --scope ports=<port>`.
- Why: K11P §19.3, normative for the word, says the host "derives the concrete scope from validated
  invocation/configuration data at the time of use and grants only that concrete value", and
  K11308 refuses rather than granting wider. The reference provider's endpoint comes from a
  kubeconfig the package reads, which the host cannot validate. Granting at install made the grant
  the whole network family — the defect this ADR closes — and minting an exact grant
  automatically at each use would be a wider grant in instalments that nobody decided. The owner's
  v0.9.1 security order directs this resolution: "Install-time approval of a template must not
  mint a broad effective grant. A noninteractive unresolved request must fail closed with a useful
  remediation … No automatic authorization on behalf of an absent human." §26.2 still holds at a
  terminal after one question per cluster endpoint.

## Alternatives considered

- **Mint the exact value automatically at first use** because the install decision approved the
  template — rejected: the value is the package's choice, so one automatic exact grant per value
  is a wider grant in instalments, decided by nobody.
- **Refuse `runtime-derived` in install-phase descriptors at validation** — rejected for a patch:
  it would make the published reference provider uninstallable; deciding at use keeps it working
  and is what K11P §19.3 describes.
- **Fix only `network.connect`** — rejected: the word is accepted for every scoped family.
