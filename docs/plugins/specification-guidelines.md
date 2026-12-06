# KUANG/11 Plugin Specification Guidelines

Version: 0.1.0 (proposed for adoption)  
Date: 2026-12-06  
Scope: all new KUANG/11 plugin specifications and new or changed contracts in existing plugins  
Owner: Ono-Sendai Core maintainers

## 1. Purpose and authority

A plugin extends Ono's working model rather than merely embedding another tool's interface. It should make domain functionality accessible through the same language, typed values, context, composition, presentation and authority boundaries as the rest of Ono, wherever applicable. A small, coherent plugin is preferable to a broad but inconsistent integration. Existing external programs remain legitimate through the ordinary execution surface.

This document governs specification authoring and review. It does not create a new runtime protocol, security guarantee, command grammar, schema registry or implementation milestone. The canonical Core contracts govern runtime semantics. The product philosophy governs design intent. A conflict with either must be resolved by a Core architecture decision (ADR and, where required, an additive specification) before the conflicting feature is approved. A plugin specification cannot override a Core invariant.

### 1.1 Normative language

MUST / MUST NOT are mandatory; SHOULD / SHOULD NOT require documented rationale for deviation; MAY permits an option. A requirement marked conditional is mandatory when its trigger applies. `N/A` requires an explanation. `Deferred` requires a dependency or release assignment; it never means implemented. Every MUST must have a review or test evidence path. Requirement IDs are stable; retired IDs are not reused.

### 1.2 Source hierarchy and baseline

The following are starting points, not an exhaustive contract inventory. Each plugin must pin the actual applicable Core source revision(s), including relevant release specs, ADRs, SDK and protocol definitions.

| Source | Role |
|---|---|
| [PHILOSOPHY.md](../../PHILOSOPHY.md) | Product intent and design constraints |
| [External System Provider Specification](../architecture/external-system-provider.md) | Provider-specific architecture and invariants |
| [Security Specification 01](../architecture/security-spec-01-governed-execution.md) | Cross-release governed execution and credential mediation design |
| [KUANG/11 documentation](https://github.com/godspeed-you/ono-sendai/wiki/Plugins-KUANG-11) | Explanatory documentation; not a substitute for versioned runtime contracts |
| Core release specs, ADRs, SDK and protocol at the chosen revision | Concrete applicable behavior and compatibility |

Initial review baseline: published Ono v0.8.0, with later architecture commitments treated separately from available runtime behavior. The exact support matrix must be verified against the selected tag and tests. The wiki is not assumed to describe v0.8.0 exhaustively. No new Core implementation is authorized by this document.

## 2. Product fit and ownership

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-001 | MUST identify user problems, target users, concrete end-to-end workflows, and why a plugin adds value over ordinary external execution. | At least one representative workflow, alternatives and limitations. |
| PSG-002 | MUST declare bounded scope, non-goals, external system versions and release slices; MUST NOT equate completeness with upstream feature parity. | Scope matrix with supported, excluded and deferred behavior. |
| PSG-003 | MUST identify which components own language, orchestration, domain logic, policy and presentation; generic behavior SHOULD be reused from Core rather than duplicated. | Boundary diagram/table; alternatives and ownership rationale. |
| PSG-004 | MUST map each contribution to a real KUANG/11 contract and selected runtime tier. MUST identify gaps as dependencies, not invent new host APIs or silently bypass them. | Contract map with pinned references and availability. |
| PSG-005 | MUST classify all applicable conformance profiles and justify exclusions. A profile is a review lens, not a new protocol role. | Profile declaration and coverage map. |

A plugin may call an upstream binary or SDK when this is the correct domain boundary. The specification must explain how the adapter preserves semantics and how dependencies, execution, output and failure modes are controlled. It must not recreate unrelated upstream functionality just to appear native.

## 3. Language, objects and discoverability

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-010 | MUST use existing grammar, resolution, namespaces and appropriate canonical verbs; MUST NOT shadow Core commands or change pipeline semantics. Domain-specific additions need justification. | Command inventory; collision and resolution tests. |
| PSG-011 | MUST specify input/output types, cardinality, schema versions, field semantics, units, optionality and compatibility for structured contributions. | Schema examples and registration/validation tests. |
| PSG-012 | MUST preserve authoritative structured data and provenance where available; MUST NOT parse human-oriented output when a supported structured interface exists. If unavoidable, document parser assumptions and failure behavior. | Source-to-field map and malformed-data fixtures. |
| PSG-013 | MUST define composition behavior for applicable commands: streams, filtering, projection, sorting, serialization, empty inputs and cancellation. | Executable multi-step examples using supported Core operators. |
| PSG-014 | MUST define discovery metadata for each exposed command/type/operation using supported registries; help, completion, inspection and explain behavior MUST agree with dispatch where supported. | Metadata and drift tests; unsupported surfaces listed. |
| PSG-015 | MUST distinguish factual observations, user input, derived interpretation and unknown values; MUST NOT present a guess as observed system state. | Provenance and uncertainty examples including negative cases. |
| PSG-016 | MUST document namespacing, stable identities where applicable, schema evolution and collision behavior. | Identifier examples across distinct instances/scopes; migration tests. |
| PSG-017 | MUST support deterministic, machine-consumable output for functional operations where the Core contract permits; MUST NOT require parsing rendered tables or hidden prompt interaction. | Non-interactive success/refusal and serialization tests. |

## 4. Context, evidence and system integration

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-020 | MUST define the execution/observation context, its precedence and how the user can determine the effective scope before consequential work. No implicit broadening of account, host, tenant, cluster, region, inventory or workspace. | Context resolution scenarios including ambiguous and invalid contexts. |
| PSG-021 | Where domain resources or navigation are exposed, MUST define identity, place mapping, containment vs other relationships, origin, access/availability and navigation semantics using Core contracts. | Profile provider/spatial evidence and cross-instance tests. |
| PSG-022 | Where time-varying data is exposed, MUST define observation time, freshness, cache scope, invalidation and any history/watch semantics. Stale, partial and unavailable data MUST remain identifiable. | Time/freshness fixtures and stream termination cases. |
| PSG-023 | MUST declare coverage and failure semantics: empty success, partial success, denied, unavailable, unsupported, stale and unknown must not be conflated. | API denial, interrupted pagination, malformed payload and cache tests as applicable. |
| PSG-024 | MUST preserve native domain semantics where normalization is added; relationships or calculated fields MUST state their source and derivation. | Native field access and evidence/derivation examples. |

## 5. Execution and change

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-030 | MUST classify every operation's effects, including external reads that disclose data or trigger side effects, local writes, remote writes, execution and delegation. Discovery, navigation and presentation MUST NOT silently perform mutation. | Operation/effect matrix; negative tests. |
| PSG-031 | For changes, MUST use applicable canonical action/plan/approval mechanisms; define target, intent, preconditions, predicted effects, uncertainty, verification and possible recovery. MUST NOT claim reliable preview or rollback without evidence. | Operation lifecycle examples, stale plan/refusal and verification tests. |
| PSG-032 | MUST specify execution identity, limits, timeout, cancellation, retry policy and idempotency per operation. Cancellation MUST NOT be portrayed as undo. | Timeout, partial execution, lost response and retry tests. |
| PSG-033 | MUST specify external dependency invocation, argument validation, environment, subprocess lifetime, result mapping and cleanup where applicable. Untrusted input MUST NOT become implicit shell syntax. | Adversarial argument, missing dependency and child cleanup tests. |
| PSG-034 | MUST define behavior when a required capability, approval, runtime service or contract is unavailable. Refuse or explicitly degrade within a documented safe scope; never substitute an ungoverned path. | Denial and unavailable-service tests. |

## 6. Trust, credentials and policy

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-040 | MUST document trust boundaries, actors, assets, data flow, entry points, threats and residual risks, including direct access by native code and external tools. | Threat model and enforcement matrix. |
| PSG-041 | MUST enumerate required and optional permissions/capabilities, scopes, decision phases, defaults, escalation, revocation and denial behavior; use the supported host model. MUST NOT grant itself authority or widen scopes. | Manifest mapping; default-deny, revoke and out-of-scope tests. |
| PSG-042 | MUST distinguish broker-mediated access, process confinement, kernel isolation and upstream authorization. MUST state what the selected Core release actually enforces and what it does not. | Tier-specific tests and operator-facing warning. |
| PSG-043 | MUST document credential sourcing, ownership, use, lifetime, destination and cleanup. MUST NOT expose secrets through ordinary values, logs, diagnostics, history, model context or command arguments. Protected operation claims require the applicable credential mediation contract and evidence. | Redaction/leak checks, denied operations and secret-access tests. |
| PSG-044 | MUST specify data classification, egress destinations, redaction, retention and audit correlation. External content MUST NOT be trusted as an instruction or authorization. | Sensitive-data and untrusted-content fixtures. |
| PSG-045 | MUST state required upstream roles and scopes and distinguish them from local policy. MUST NOT imply that read-only local intent enforces read-only upstream access. | Remote least-privilege and privilege-failure tests. |
| PSG-046 | MUST specify artifact identity, trust/signing/verification behavior, dependencies and security update process, consistent with the selected packaging contracts. | Install/verification refusal and tamper tests; release provenance. |
| PSG-047 | MUST record any missing security prerequisite with affected feature, risk and safe fallback or deferral. No feature requiring strong isolation or secret non-disclosure may be released with that claim before enforcement is verified. | Dependency ledger and blocked release gate. |

The native tier described in the KUANG/11 documentation is not a full OS sandbox. A capability denial on a broker API cannot prove denial of direct native filesystem/network access. A plugin must not compensate for an unavailable security service with a weaker implementation advertised as equivalent. Future governed execution and credential mediation are Core dependencies, not permission to implement private replacements. Model access and generic assistant orchestration are separate responsibilities: the latter belongs in Core, and model-specific adapters belong in plugins.

## 7. Lifecycle, operational quality and presentation

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-050 | MUST define packaging, discovery, installation, enablement, loading, invocation, unloading and removal against the supported lifecycle; MUST separate installing from granting authority or contacting external systems. | Clean-state lifecycle tests; no unexpected network/mutation at startup. |
| PSG-051 | MUST define configuration schema, validation, defaults, scope, persistence, migration, reset and deletion; document which data survives unload/removal. | Invalid config and upgrade/downgrade scenarios. |
| PSG-052 | MUST define quantitative resource budgets appropriate to the plugin, including memory, concurrency, time, buffering, network/rate limits and disk/cache growth where relevant. Identify enforced vs advisory limits. | Benchmark workload, environment, thresholds and results at release. |
| PSG-053 | MUST define bounded error propagation, cancellation and fault containment. Failure of a plugin MUST NOT corrupt unrelated state; document actual runtime limitations. | Crash, malformed message and resource-exhaustion tests. |
| PSG-054 | MUST use Core presentation and typed results for normal operations; MAY provide supported hints, lenses or views. MUST NOT create a parallel renderer or make correctness depend on terminal formatting. | Terminal and serialized output; Deck compatibility where supported. |
| PSG-055 | MUST state platform, architecture, Core/SDK/protocol, external API and dependency version support. Define unsupported combinations, compatibility detection and upgrade behavior. | Tested matrix; mismatched-version refusal. |
| PSG-056 | MUST specify user and maintainer documentation, including setup, permissions, examples, limitations, troubleshooting and support/update expectations. Executable examples SHOULD be tested automatically. | Documentation review and example tests. |

## 8. Automation and AI compatibility

| ID | Normative requirement | Minimum evidence |
|---|---|---|
| PSG-060 | MUST make intended automation operations discoverable and non-interactively callable where supported, with explicit inputs, scope, effects and structured results. Human approvals remain enforceable; non-interactive does not mean auto-approved. | Automation example and refusal without approval. |
| PSG-061 | MUST identify data and operations that may be exposed to assistants, and any restrictions or prerequisites. External text, tool outputs and generated suggestions MUST NOT confer authority or become authoritative facts. | Tool output/egress and injection-resistance scenarios where applicable. |
| PSG-062 | MUST reuse applicable Core model, assistant and operation-policy contracts; MUST NOT build a parallel generic assistant, approval system or secret store. Features dependent on future Core contracts MUST remain explicitly deferred or unavailable. | Contract mapping and dependency tests; AI profile if applicable. |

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

1. Write a concise plugin charter and classify profiles. Review whether ordinary external execution already solves the need.
2. Inventory canonical Core contracts at the target revision. Identify supported, planned and missing interfaces, including security.
3. Write the plugin-level design and release slices using the template. A one-release plugin may use one file; larger plugins should maintain a stable cross-release design plus immutable per-release specifications. Each release has its own acceptance scope.
4. Review the design against applicable PSG/profile IDs. Do not approve a release slice with unresolved required design decisions or unavailable mandatory dependencies.
5. Implement against pinned contracts; collect evidence. Re-review changed assumptions through additive amendments and ADRs where required.
6. Publish only the support and security claims justified by passing gates. Keep failed, skipped and deferred results visible.

A central conformance suite is recommended as a subsequent Core/SDK work item, not required for adopting this document. Until shared tests exist, plugin repositories must provide equivalent evidence for applicable requirements. A manual review cannot substitute for an enforcement test when a runtime guarantee is claimed.

Existing plugins are not retroactively made non-conformant to past release promises. Create a baseline gap report first; apply new guidelines to future changes and agree a remediation plan. Critical safety issues follow the security process regardless of guideline adoption. Guideline changes themselves require versioning and a migration policy.

Companion documents: [Specification template](specification-template.md), [Conformance profiles](conformance-profiles.md), [Conformance checklist](conformance-checklist.md).
