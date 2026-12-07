# KUANG/11 Plugin Conformance Profiles

Version: 0.2.0 — adopted 2026-12-06 (ADR-1500); revision history in [the guidelines](specification-guidelines.md) §11  
Companion to [Plugin Specification Guidelines](specification-guidelines.md).

Conformance profiles classify behavior for review. They are not manifest values, isolation or execution tiers, K11P access profiles (`minimal`, `recommended`, `operate`), new extension points or mutually exclusive plugin categories. Select every applicable profile based on behavior, including behavior delegated to upstream processes. All universal PSG requirements apply subject to their own conditions. Each applicable profile adds the requirements below. A profile does not make unavailable Core functionality available.

## Selection

| Profile | Trigger | Illustrative domain |
|---|---|---|
| PVD — Provider | Exposes external resources, their state or topology | Kubernetes, AWS, PostgreSQL inventory |
| EXE — Execution | Runs programs (`process.exec`, the `execute-helper` permission kind), declares an action with `mutates: true`, or otherwise performs or delegates operations with effects. The plugin's own process, which Core spawns and confines, is not a trigger. | Ansible playbook execution, Terraform apply |
| ANA — Analysis | Derives findings or transforms domain evidence | Log correlation, dependency analysis |
| VIS — Presentation/lens | Supplies specialized views or presentation metadata | Dependency view, topology lens |
| AUT — Automation | Runs coordinated workflows, schedules or triggers. Core has no scheduler or workflow contract at the v0.8.0 baseline, so this functionality is a Core dependency (AUT-04). | Maintenance workflow |
| AIM — AI/model | Implements model adapters or AI-specific contributions | Model provider, assistant extension |

A provider with mutations selects PVD and EXE. An Ansible inventory-only release could select PVD; a later run-management release may add EXE, and AUT only if it actually orchestrates workflows or triggers. A model plugin that can request effects also selects EXE. A generic typed command/utility that fits none still meets all applicable universal requirements and documents why no profile applies. Profiles are evaluated per release as well as at the cross-release design level.

## PVD — External system provider

The canonical [External System Provider Specification](../architecture/external-system-provider.md) applies in full to relevant functionality; this profile summarizes the additional review evidence, not a replacement contract.

| ID | Requirement | Evidence |
|---|---|---|
| PVD-01 | MUST map native resource identity, scope, provider instance identity, canonical schema and aliases. | Same-name resources in different accounts/clusters remain distinct. |
| PVD-02 | MUST define resource inventory, pagination, coverage, permission errors, freshness and cache partitioning. | Empty, denied, partial and stale cases. |
| PVD-03 | MUST describe relationships and places where supported, including evidence, direction, cardinality and unknown/unavailable neighbors. | Navigation and cross-scope negative tests. |
| PVD-04 | MUST specify read/watch/discovery capabilities and bounds, including rate limits, retries, cancellation and restart semantics. | Throttling and interrupted stream tests. |
| PVD-05 | MUST retain native attributes when exposing generic roles or normalized fields, and document unsupported API versions/kinds. | Schema and API compatibility evidence. |
| PVD-06 | MUST provide a mapping to applicable canonical provider invariants (provider specification §3) and declare the provider maturity level it reaches (§5, §5.7); read-only scope is a valid complete release. | Provider invariant traceability, declared maturity level and explicit mutation exclusions. |

## EXE — Execution and change

| ID | Requirement | Evidence |
|---|---|---|
| EXE-01 | MUST enumerate permitted operations, target selection, effective privilege, side effects, scope and blast-radius limitations. | Permission/target matrix; cross-target denial. |
| EXE-02 | MUST specify applicable canonical plan/approval/execute/verify behavior through the action declaration of `contributions.v1.yaml` and the v0.6 change contracts, including stale assumptions and unknown effects. | Plan drift and denied execution tests. |
| EXE-03 | MUST describe upstream code/module trust, executable resolution, environment, subprocess boundaries, remote credentials and data return. | Argument, malicious input and subprocess cleanup tests. |
| EXE-04 | MUST define per-target outcomes, partial success, idempotency, interruption, retries and recovery limits. | Multi-target partial failure, lost response, cancellation tests. |
| EXE-05 | MUST distinguish upstream dry-run/check mode from a proven preview, and rollback from compensating actions (declared as an effect's `compensation`, never called rollback). | Known blind spots and verification cases. |

## ANA — Analysis and transformation

| ID | Requirement | Evidence |
|---|---|---|
| ANA-01 | MUST define inputs, algorithm or inference method, output type, assumptions, evidence links and uncertainty. | Known-answer fixtures and insufficient-input case. |
| ANA-02 | MUST preserve distinction between source observations and derived findings; MUST NOT silently promote inference to authoritative topology/state. | Provenance and conflicting-evidence tests. |
| ANA-03 | MUST specify reproducibility or nondeterminism, versioning, resource bounds and handling of incomplete input. | Repeatability or explicitly bounded variability and partial-input tests. |

## VIS — Presentation and lenses

| ID | Requirement | Evidence |
|---|---|---|
| VIS-01 | MUST use supported Core view/lens/presentation contracts (the view registry, §31.27); MUST preserve underlying typed data, access constraints and uncertainty. | Same data inspectable without lens; missing values shown accurately. |
| VIS-02 | MUST specify input/output view model, interaction, refresh, terminal-size and fallback/non-interactive behavior. | Narrow/wide display and non-interactive cases. |
| VIS-03 | MUST NOT cause hidden mutation, hidden queries outside scope or arbitrary privileged rendering callbacks. | Refresh and interaction side-effect tests. |

## AUT — Automation

| ID | Requirement | Evidence |
|---|---|---|
| AUT-01 | MUST define trigger, schedule/event source if applicable, ownership, persistence, concurrency, reentrancy and stop semantics. | Duplicate trigger, restart, cancellation scenarios. |
| AUT-02 | MUST preserve policy and approval semantics for every effect, including delayed executions, revocation and identity changes. | Revocation after scheduling; no stale approval reuse. |
| AUT-03 | MUST specify workflow inputs/outputs, retries, partial completion, resumption and audit correlation. | Fault injection and resume tests. |
| AUT-04 | MUST NOT invent a competing generic scheduler or workflow runtime when the canonical Core contract is applicable; missing contracts are dependencies. | Ownership review and dependency map. |

## AIM — Model and assistant integration

| ID | Requirement | Evidence |
|---|---|---|
| AIM-01 | MUST separate model-specific adapters from generic assistant semantics (ADR-1034); map actual supported contribution roles and contracts (`assistants.v1.yaml`, `model-broker.v1.yaml`, the assistant registry). | Core/plugin ownership and compatibility evidence. |
| AIM-02 | MUST describe provider/model identity, capabilities, configuration, limits, availability, error handling and version policy. | Unsupported model, quota and timeout tests. |
| AIM-03 | MUST document all data destinations, retention/trust assumptions, classification, redaction, consent and egress enforcement. The `data_class` scope of `model.infer` is `advisory` at the baseline and is presented as such. | Denied disclosures and sensitive-data fixtures. |
| AIM-04 | MUST treat model output and external content as untrusted proposals. Operations require independent authorization; credentials MUST NOT be given to the model. | Prompt-injection fixture, invalid tool request, denied action and leak test. |
| AIM-05 | MUST distinguish generated interpretations from authoritative observations, disclose limitations and define verification where relevant. | Incorrect or unsupported finding scenario. |
| AIM-06 | MUST declare cost/usage/time limits and cancellation behavior; MUST NOT claim protected agent execution before applicable Security Specification 01 gates pass. | Budget, cancellation and security dependency report. |

## Cross-profile rule

If two profiles apply, satisfy their union and the canonical contracts. Where an operation spans profiles, trace evidence end to end rather than testing only each adapter in isolation. If a required profile feature is deliberately deferred, remove the corresponding functionality from the release scope or mark the release blocked; do not silently waive a mandatory requirement.
