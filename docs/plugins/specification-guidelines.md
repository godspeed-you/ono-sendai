# KUANG/11 Plugin Specification Guidelines

Version: 0.2.0  
Status: adopted 2026-12-06 (ADR-1500); review guidance for plugin specifications, outside the authority order of AGENTS.md §5  
Source: proposal 0.1.0 (`kuang11-plugin-specification-guidelines-v0.1.0.zip`, sha256 `a0915a86…1391457`), reconciled with the Core contracts listed in §1.2; changes in §11  
Core baseline: published Ono v0.8.0 (tag `v0.8.0` = `f31bd7a9`); the contracts were read at `4bd87e61`, which differs from the tag only in run evidence  
Scope: all new KUANG/11 plugin specifications and new or changed contracts in existing plugins  
Owner: Ono-Sendai Core maintainers

## 1. Purpose and authority

A plugin extends Ono's working model rather than merely embedding another tool's interface. It should make domain functionality accessible through the same language, typed values, context, composition, presentation and authority boundaries as the rest of Ono, wherever applicable. A small, coherent plugin is preferable to a broad but inconsistent integration. Existing external programs remain legitimate through the ordinary execution surface.

This document governs specification authoring and review. It does not create a new runtime protocol, security guarantee, command grammar, schema registry, manifest field or implementation milestone. The canonical Core contracts govern runtime semantics. The product philosophy governs design intent. A conflict with either must be resolved by a Core architecture decision (ADR and, where required, an additive specification) before the conflicting feature is approved. A plugin specification cannot override a Core invariant.

These guidelines rank below every source in §1.2. Where a guideline sentence and a Core contract disagree, the Core contract is authoritative and the guideline sentence is a defect to be corrected in a new guideline version. A guideline ID restates review evidence for a Core rule; it never replaces the rule. Several guideline IDs therefore point at the contract that already defines the behavior, and a plugin specification satisfies them by citing that contract and showing how the plugin uses it.

### 1.1 Normative language

MUST / MUST NOT are mandatory; SHOULD / SHOULD NOT require documented rationale for deviation; MAY permits an option. A requirement marked conditional is mandatory when its trigger applies. `N/A` requires an explanation. `Deferred` requires a dependency or release assignment; it never means implemented. Every MUST must have a review or test evidence path. Requirement IDs are stable; retired IDs are not reused.

### 1.2 Source hierarchy and baseline

The following are the starting points; each plugin specification pins the exact applicable Core revision(s) and adds whatever release specs and ADRs its contributions touch. Paths are relative to the Ono-Sendai repository root.

| Source | Role |
|---|---|
| [PHILOSOPHY.md](../../PHILOSOPHY.md) | Product intent and design constraints |
| Base specification §31 ([`docs/specs/ono_sendai_shell_spec_v0.2.md`](../specs/ono_sendai_shell_spec_v0.2.md)) | KUANG/11 itself: identity and naming (§31.5), isolation (§31.10), capabilities (§31.16), secrets (§31.20), network policy (§31.21), contributions (§31.22, §31.23), views and lenses (§31.27), signing and trust (§31.36), assistants and the model broker (§31.41, §31.43), registry origin (§31.64) |
| [KUANG/11 contracts](../contracts/kuang/) | Machine-readable package contract: `manifest.v1.yaml`, `contributions.v1.yaml`, `capabilities.v1.yaml`, `permissions.v1.yaml`, `lifecycle.v1.yaml`, `protocol.v1.yaml`, `errors.v1.yaml`, `assistants.v1.yaml`, `model-broker.v1.yaml`, `catalog.v1.yaml` |
| [Capability registry](../contracts/capabilities.yaml) | The capability ids a package may request; a package never defines one |
| [Confinement controls](../contracts/hardening/kuang_confinement_controls.yaml) and v0.4.1 §16–§17 ([spec](../specs/ono_sendai_shell_spec_v0.4.1_hardening_trust_release_integrity.md)) | What each execution tier actually enforces, control by control (ADR-0442, ADR-0448) |
| [K11P](../specs/kuang11/kuang11-plugin-installation-permissions-spec.md) and [K11A](../specs/kuang11/kuang11-plugin-package-acquisition-system-distribution.md) | Installation, resolution, permission UX, acquisition and system distribution |
| [External System Provider Specification](../architecture/external-system-provider.md) | Provider architecture, maturity levels and invariants; governs the PVD profile |
| Change and recovery contracts ([`change/`](../contracts/change/), [`recovery/`](../contracts/recovery/)) and the v0.6 specification | Plans, effects, risk, verification and recovery a contributed action takes part in |
| Spatial and temporal contracts ([`spatial/`](../contracts/spatial/), [`temporal/`](../contracts/temporal/)) | Places, relations, events, evidence and sources |
| [Security Specification 01](../architecture/security-spec-01-governed-execution.md) | Cross-release governed execution and credential mediation design; its phases S0–S4 are not implemented at the baseline (ADR-1035) |
| [v0.10 specification](../specs/ono_sendai_shell_spec_v0.10_native_ai_assistance.md) | Native AI assistance; not implemented at the baseline (ADR-1034) |
| [KUANG/11 wiki page](https://github.com/godspeed-you/ono-sendai/wiki/Plugins-KUANG-11) | Explanatory user documentation; informative only, because a wiki page cannot be pinned the way a repository revision can |

Initial review baseline: published Ono v0.8.0. Contracts that exist at the baseline and behavior that is implemented at the baseline are different questions: `assistants.v1.yaml`, for example, is a v1 contract whose package side was built in phase I, while the v0.10 assistant and Security Specification 01 are commitments without an implementation. A plugin specification records, for each contract it relies on, whether it is verified at its pinned revision, planned, or missing (PSG-004). No new Core implementation is authorized by this document.

#### Pinning across repositories

A plugin repository references Core sources and these guidelines by immutable revision: a tag, or a full commit id, in a URL of the form `https://github.com/godspeed-you/ono-sendai/blob/<commit>/docs/plugins/specification-guidelines.md`. A branch name is not a pin. The guideline version (`Version:` above) names the text; the commit names the bytes. A specification records both.

### 1.3 Vocabulary this document shares with Core

Three Core terms sit close to the words used here and keep their Core meaning:

- **Conformance profile** (this document, [profiles](conformance-profiles.md)): a review lens. It is distinct from a K11P **access profile** (`minimal`, `recommended`, `operate`; `permissions.v1.yaml` → `profiles`) and from a v0.7 **presentation profile**. In these documents "profile" alone always means conformance profile.
- **Isolation tier** (`lifecycle.v1.yaml` → `isolation_tiers`): T0 core-built-in, T1 trusted-native (`native-process`), T2 isolated-component (`wasm-component`), T3 remote-service. T2 is the default tier for third-party code (§31.10).
- **Execution tier** (`kuang_confinement_controls.yaml` → `tiers`): the controls in force — `native-confined` and `wasm` are available, `native-isolated` exists as a name with `available: false`.

A plugin specification names its isolation tier and its execution tier with these ids.

## 2. Product fit and ownership

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-001 | MUST identify user problems, target users, concrete end-to-end workflows, and why a plugin adds value over ordinary external execution. | At least one representative workflow, alternatives and limitations. |
| PSG-002 | MUST declare bounded scope, non-goals, external system versions and release slices; MUST NOT equate completeness with upstream feature parity. | Scope matrix with supported, excluded and deferred behavior. |
| PSG-003 | MUST identify which components own language, orchestration, domain logic, policy and presentation; generic behavior SHOULD be reused from Core rather than duplicated. | Boundary diagram/table; alternatives and ownership rationale. |
| PSG-004 | MUST map each contribution to a real KUANG/11 contract (a registry of `contributions.v1.yaml`, a capability of `capabilities.yaml`, a protocol message of `protocol.v1.yaml`) and to the selected isolation and execution tier (§1.3), with a rationale where the tier is T1 rather than the default T2. MUST identify gaps as dependencies, not invent new host APIs or silently bypass them. | Contract map with pinned references and availability. |
| PSG-005 | MUST classify all applicable conformance profiles and justify exclusions. A conformance profile is a review lens, not a new protocol role. | Profile declaration and coverage map. |

A plugin may call an upstream binary or SDK when this is the correct domain boundary. The specification must explain how the adapter preserves semantics and how dependencies, execution, output and failure modes are controlled. It must not recreate unrelated upstream functionality just to appear native.

## 3. Language, objects and discoverability

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-010 | MUST use existing grammar, resolution, namespaces and canonical verbs (`docs/contracts/verbs.yaml`; the vocabulary rule of `contributions.v1.yaml`, spec §31.22); MUST NOT shadow Core commands or change pipeline semantics. Ids are publisher-namespaced and never claim `ono.*` (§31.5). A new verb needs the extension declaration §31.22 requires. | Command inventory; collision and resolution tests. |
| PSG-011 | MUST specify input/output types, cardinality, schema versions, field semantics, units, optionality and compatibility for structured contributions. | Schema examples and registration/validation tests. |
| PSG-012 | MUST preserve authoritative structured data and provenance where available; MUST NOT parse human-oriented output when a supported structured interface exists. If unavoidable, document parser assumptions and failure behavior. | Source-to-field map and malformed-data fixtures. |
| PSG-013 | MUST define composition behavior for applicable commands: streams, filtering, projection, sorting, serialization, empty inputs and cancellation. | Executable multi-step examples using supported Core operators. |
| PSG-014 | MUST define discovery metadata for each exposed command/type/operation in the registries of `contributions.v1.yaml`; help, completion, `inspect` and `explain` — which expose each entry's origin (§31.64) — MUST agree with dispatch. | Metadata and drift tests; unsupported surfaces listed. |
| PSG-015 | MUST distinguish factual observations, user input, derived interpretation and unknown values; MUST NOT present a guess as observed system state. | Provenance and uncertainty examples including negative cases. |
| PSG-016 | MUST document namespacing, stable identities where applicable, schema evolution and collision behavior. | Identifier examples across distinct instances/scopes; migration tests. |
| PSG-017 | MUST support deterministic, machine-consumable output for functional operations where the Core contract permits; MUST NOT require parsing rendered tables or hidden prompt interaction. | Non-interactive success/refusal and serialization tests. |

## 4. Context, evidence and system integration

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-020 | MUST define the execution/observation context, its precedence and how the user can determine the effective scope before consequential work. No implicit broadening of account, host, tenant, cluster, region, inventory or workspace. | Context resolution scenarios including ambiguous and invalid contexts. |
| PSG-021 | Where domain resources or navigation are exposed, MUST define identity, place mapping, containment vs other relationships, origin, access/availability and navigation semantics using Core contracts (`docs/contracts/spatial/`, the relation registry). | PVD-profile evidence where the PVD profile applies; spatial contract mapping and cross-instance tests. |
| PSG-022 | Where time-varying data is exposed, MUST define observation time, freshness, cache scope, invalidation and any history/watch semantics (`docs/contracts/temporal/`). Stale, partial and unavailable data MUST remain identifiable. | Time/freshness fixtures and stream termination cases. |
| PSG-023 | MUST declare coverage and failure semantics: empty success, partial success, denied, unavailable, unsupported, stale and unknown must not be conflated. | API denial, interrupted pagination, malformed payload and cache tests as applicable. |
| PSG-024 | MUST preserve native domain semantics where normalization is added; relationships or calculated fields MUST state their source and derivation. | Native field access and evidence/derivation examples. |

## 5. Execution and change

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-030 | MUST classify every operation's effects, including external reads that disclose data or trigger side effects, local writes, remote writes, execution and delegation. Discovery, navigation and presentation MUST NOT silently perform mutation. | Operation/effect matrix; negative tests. |
| PSG-031 | For changes, MUST use the canonical action declaration (`contributions.v1.yaml` → `action`: `mutates`, risk, `provider.mutate`, `idempotency`, `verification`, `effect_classes`, the declared dry-run option) and the v0.6 plan, approval and verification contracts (`docs/contracts/change/`); define target, intent, preconditions, predicted effects, uncertainty, verification and possible recovery. A compensating action is declared as `compensation` and never called rollback. MUST NOT claim reliable preview or rollback without evidence. | Operation lifecycle examples, stale plan/refusal and verification tests. |
| PSG-032 | MUST specify execution identity, limits, timeout, cancellation, retry policy and idempotency per operation. Cancellation MUST NOT be portrayed as undo. | Timeout, partial execution, lost response and retry tests. |
| PSG-033 | MUST specify external dependency invocation, argument validation, environment, subprocess lifetime, result mapping and cleanup where applicable. Untrusted input MUST NOT become implicit shell syntax. | Adversarial argument, missing dependency and child cleanup tests. |
| PSG-034 | MUST define behavior when a required capability, approval, runtime service or contract is unavailable. Refuse or explicitly degrade within a documented safe scope; never substitute an ungoverned path. | Denial and unavailable-service tests. |

## 6. Trust, credentials and policy

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-040 | MUST document trust boundaries, actors, assets, data flow, entry points, threats and residual risks, including direct access by native code and external tools. | Threat model and enforcement matrix. |
| PSG-041 | MUST enumerate required and optional capabilities and the permissions that map them (`permissions.v1.yaml`: kinds, risks, phases `automatic`/`install`/`jit`/`explicit`, access profiles), their scopes, defaults, escalation, revocation and denial behavior, as K11P defines them. MUST NOT grant itself authority or widen scopes. | Manifest mapping; default-deny, revoke and out-of-scope tests. |
| PSG-042 | MUST distinguish broker-mediated access, process confinement, kernel isolation and upstream authorization. MUST state what the selected Core release actually enforces and what it does not, by execution tier and control (`kuang_confinement_controls.yaml`) and by scope enforcement level (`capabilities.v1.yaml` → `enforcement_levels`: only `broker` may be presented as a security boundary; an `advisory` scope is labelled as such). | Tier-specific tests and operator-facing warning. |
| PSG-043 | MUST document credential sourcing, ownership, use, lifetime, destination and cleanup. MUST NOT expose secrets through ordinary values, logs, diagnostics, history, model context or command arguments. At the baseline the brokered path is `secret.use` (an opaque handle, §31.20). Where provider-native authentication (provider specification §8.2) leaves credential material inside the plugin process, the specification says so and claims no brokered handling for it. Protected operation claims beyond `secret.use` require the credential mediation of Security Specification 01 and its evidence. | Redaction/leak checks, denied operations and secret-access tests. |
| PSG-044 | MUST specify data classification, egress destinations, redaction, retention and audit correlation. External content MUST NOT be trusted as an instruction or authorization. | Sensitive-data and untrusted-content fixtures. |
| PSG-045 | MUST state required upstream roles and scopes and distinguish them from local policy. MUST NOT imply that read-only local intent enforces read-only upstream access. | Remote least-privilege and privilege-failure tests. |
| PSG-046 | MUST specify artifact identity, signing and verification behavior (§31.36; the package format and signatures of `manifest.v1.yaml` and `lifecycle.v1.yaml`), dependencies and the security update process, consistent with K11P and K11A. | Install/verification refusal and tamper tests; release provenance. |
| PSG-047 | MUST record any missing security prerequisite with affected feature, risk and safe fallback or deferral. No feature requiring strong isolation or secret non-disclosure may be released with that claim before enforcement is verified. | Dependency ledger and blocked release gate. |

What the tiers enforce at the baseline is written down control by control in `kuang_confinement_controls.yaml`. A native KUANG/11 plugin (`native-confined`) executes as a process of the Ono user: Ono limits its brokered capabilities and applies process confinement, and native execution is not a complete filesystem or network sandbox — the tier has no filesystem or network isolation, no seccomp and no Landlock allowlist. The stronger `native-isolated` tier is unavailable. A `wasm` component holds no descriptor, filesystem, network or environment of its own and reaches the host only through the broker. A capability denial on a broker API therefore proves nothing about direct filesystem or network access by native code. A plugin must not compensate for an unavailable security service with a weaker implementation advertised as equivalent. Future governed execution and credential mediation are Core dependencies, not permission to implement private replacements. Model access and generic assistant orchestration are separate responsibilities: the latter belongs in Core, and model-specific adapters belong in plugins (ADR-1034).

## 7. Lifecycle, operational quality and presentation

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-050 | MUST define packaging, discovery, installation, enablement, loading, invocation, unloading and removal against the lifecycle of `lifecycle.v1.yaml`, K11P and K11A. Authority is granted only through the K11P permission flow — the consent to an access profile that K11P persists with the install transaction, a JIT decision or an explicit one — and never follows from placing, enabling or loading the package. Installing, enabling and loading MUST NOT contact external systems or mutate them. | Clean-state lifecycle tests; no unexpected network/mutation at startup. |
| PSG-051 | MUST define configuration schema, validation, defaults, scope, persistence, migration, reset and deletion; document which data survives unload/removal. | Invalid config and upgrade/downgrade scenarios. |
| PSG-052 | MUST define quantitative resource budgets appropriate to the plugin, including memory, concurrency, time, buffering, network/rate limits and disk/cache growth where relevant. Identify enforced vs advisory limits; the tier's enforced limits are the controls of `kuang_confinement_controls.yaml`. | Benchmark workload, environment, thresholds and results at release. |
| PSG-053 | MUST define bounded error propagation, cancellation and fault containment. Failure of a plugin MUST NOT corrupt unrelated state; document actual runtime limitations. | Crash, malformed message and resource-exhaustion tests. |
| PSG-054 | MUST use Core presentation and typed results for normal operations; MAY provide views and lenses through the view registry (§31.27). MUST NOT create a parallel renderer or make correctness depend on terminal formatting. | Terminal and serialized output; Deck compatibility where supported. |
| PSG-055 | MUST state platform, architecture, Core/SDK/protocol (`kuang_api`, `protocol.v1.yaml`), external API and dependency version support. Define unsupported combinations, compatibility detection and upgrade behavior. | Tested matrix; mismatched-version refusal. |
| PSG-056 | MUST specify user and maintainer documentation, including setup, permissions, examples, limitations, troubleshooting and support/update expectations. Executable examples SHOULD be tested automatically. | Documentation review and example tests. |

## 8. Automation and AI compatibility

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-060 | MUST make intended automation operations discoverable and non-interactively callable where supported, with explicit inputs, scope, effects and structured results. Human approvals remain enforceable; non-interactive does not mean auto-approved. | Automation example and refusal without approval. |
| PSG-061 | MUST identify data and operations that may be exposed to assistants, and any restrictions or prerequisites. External text, tool outputs and generated suggestions MUST NOT confer authority or become authoritative facts. | Tool output/egress and injection-resistance scenarios where applicable. |
| PSG-062 | MUST reuse applicable Core model, assistant and operation-policy contracts (`assistants.v1.yaml`, `model-broker.v1.yaml`, `model.infer`); MUST NOT build a parallel generic assistant, approval system or secret store. Features dependent on future Core contracts (v0.10, Security Specification 01) MUST remain explicitly deferred or unavailable. | Contract mapping and dependency tests; AIM profile if applicable. |

No plugin is required to implement AI functionality, persistent observation, mutation or a Deck view merely to meet these guidelines.

## 9. Specification and release evidence

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-070 | MUST maintain a requirement traceability matrix mapping applicable guideline IDs and plugin-specific requirements to specification sections, release slices and evidence. | Completed matrix; no unexplained omissions. |
| PSG-071 | MUST define executable positive, negative, integration and failure-path tests where applicable; mocks alone cannot substantiate real upstream behavior or OS-level enforcement. | Fixtures, integration environment, deterministic expected results. |
| PSG-072 | MUST define specification readiness and release conformance separately. Unsupported behavior is not a passed test. Mandatory applicable requirements without evidence block conformance claims. | Gate report with status, exact revisions, command/results and limitations. |
| PSG-073 | MUST version plugin specs and dependencies independently of Core and map each planned release to deliverables, exclusions, prerequisites and acceptance gates. | Release plan and compatibility matrix. |
| PSG-074 | MUST record changes, migration/deprecation policy, approved deviations from SHOULD requirements and unresolved architecture decisions. MUST NOT retroactively rewrite historical release guarantees. | Changelog, review record and ADR references. |

## 10. Authoring and adoption workflow

1. Write a concise plugin charter and classify conformance profiles. Review whether ordinary external execution already solves the need.
2. Inventory canonical Core contracts at the target revision. Identify supported, planned and missing interfaces, including security.
3. Write the plugin-level design and release slices using the template. A one-release plugin may use one file; larger plugins should maintain a stable cross-release design plus immutable per-release specifications. Each release has its own acceptance scope.
4. Review the design against applicable PSG/profile IDs. Do not approve a release slice with unresolved required design decisions or unavailable mandatory dependencies.
5. Implement against pinned contracts; collect evidence. Re-review changed assumptions through additive amendments and ADRs where required.
6. Publish only the support and security claims justified by passing gates. Keep failed, skipped and deferred results visible.

A central conformance suite is recommended as a subsequent Core/SDK work item, not required for adopting this document. Until shared tests exist, plugin repositories must provide equivalent evidence for applicable requirements. A manual review cannot substitute for an enforcement test when a runtime guarantee is claimed. No automated check of these guidelines exists yet; a conformance claim rests on the evidence a plugin repository produces.

Existing plugins are not retroactively made non-conformant to past release promises. Create a baseline gap report first; apply new guidelines to future changes and agree a remediation plan. Critical safety issues follow the security process regardless of guideline adoption. Guideline changes themselves require versioning and a migration policy: a new version keeps every existing ID, retires an ID instead of reusing it, and lists its changes in §11; a plugin specification keeps the guideline version it was reviewed against until its next release slice.

Companion documents: [Specification template](specification-template.md), [Conformance profiles](conformance-profiles.md), [Conformance checklist](conformance-checklist.md).

## 11. Revision history

| Version | Date | Change |
|---|---|---|
| 0.1.0 | 2026-12-06 | Proposal, imported verbatim. |
| 0.2.0 | 2026-12-06 | Adopted (ADR-1500). No ID added, removed or renumbered. Reconciled with the Core contracts: authority statement (§1); sources extended with base §31, the KUANG/11 contracts, the capability registry, the confinement controls, K11P/K11A, the change, spatial and temporal contracts and v0.10, the wiki marked informative (§1.2); pinning rule (§1.2); shared vocabulary — conformance vs access vs presentation profile, isolation tier T0–T3 and execution tier ids replace "runtime tier" (§1.3); PSG-004, 010, 014, 021, 022, 031, 041, 042, 043, 046, 050, 052, 054, 055 and 062 cite the contract that defines their behavior; PSG-021's evidence wording corrected; PSG-050 aligned with K11P's install transaction, which persists consented grants with the install; PSG-043 covers provider-native authentication (provider specification §8.2); the native-tier paragraph of §6 restated from `kuang_confinement_controls.yaml`; versioning rule (§10). |
