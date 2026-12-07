# [Plugin name] — Plugin Specification

> Authoring template for [Plugin Specification Guidelines](specification-guidelines.md) 0.2.0 (adopted 2026-12-06, ADR-1500). Replace placeholders, retain requirement IDs in the traceability matrix, and explain N/A sections. Do not copy illustrative contract names into production interfaces without verification. Remove authoring instructions from the completed specification.

| Metadata | Value |
|---|---|
| Package ID / repository | TBD |
| Specification version / status | TBD / Draft |
| Owner / reviewers | TBD |
| Target plugin release(s) | TBD |
| Guidelines revision | 0.2.0, Ono-Sendai commit TBD (full id or tag, never a branch) |
| Core minimum / tested versions | TBD |
| Core contract baseline | tag/commit, SDK/protocol, ADRs TBD |
| Conformance profiles | TBD |
| Isolation tier (T0–T3) / execution tier / platforms | TBD (e.g. T2 `wasm`, or T1 `native-confined` with rationale) |

## 1. Product intent (PSG-001)

Problem, target users, current workflows and why an Ono-native contribution is valuable. Compare ordinary external execution and existing integrations. Provide representative end-to-end workflows with desired outcomes; distinguish proposed syntax from verified commands.

## 2. Scope and non-goals (PSG-002)

Supported domain functions, explicitly unsupported functions, upstream systems and versions. State what constitutes a complete release without requiring upstream parity.

| Feature/workflow | Release | In scope / excluded / deferred | Rationale / prerequisite |
|---|---|---|---|
| TBD | TBD | TBD | TBD |

## 3. Classification and contracts (PSG-004, 005)

Select all applicable conformance profiles in `conformance-profiles.md` and explain exclusions. Enumerate actual contributions, not aspirational host services. Name the isolation and execution tier and, for T1 `native-confined`, why the default T2 `wasm` tier does not fit. Record exact authoritative source references (tag/commit and section/path).

| Contribution | Profile | Core contract / revision | Availability at baseline | Required release / fallback |
|---|---|---|---|---|
| TBD | TBD | TBD | verified / planned / missing | TBD |

## 4. Architecture and ownership (PSG-003)

Describe components, boundary and data flow from Ono through the plugin to external systems. Explain which layer owns language, schemas, domain adaptation, credentials, policy, orchestration, presentation, persistent state and cleanup. Document alternative designs and rejected duplications of Core. Include diagram or table and dependency inventory.

## 5. Domain and object model (PSG-011, 012, 015, 016, 024)

For every type: identity, schema/version, namespace, scope, field types/units, nullable and unknown values, provenance, cardinality, lifecycle, native-field retention, normalization and compatibility. Include valid and invalid examples. Explain authoritative versus inferred data. Do not invent types provided by Core.

| Object/type | Identity and scope | Fields/schema reference | Source/provenance | Evolution policy |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 6. Command and interaction model (PSG-010, 013, 014, 017)

List every public command/contribution, its canonical verb/namespace, parameters, inputs and outputs, stream and error semantics, metadata/help/completion/explain behavior. Provide executable examples for composition with Core and other plugins where applicable. Explain unsupported interaction surfaces and collision handling.

| Command / contribution ID | Input / parameters | Output / cardinality | Context | Effect class | Registry / discovery metadata |
|---|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD | TBD |

## 7. Spatial and context integration (PSG-020, 021)

Describe context selection and precedence, visible scope, resource/instance identity, places, containment, relationships and evidence, navigation, unavailable neighbors and cross-scope behavior. If no spatial contribution, explain N/A while still documenting execution context.

## 8. Temporal and evidence integration (PSG-022, 023)

Describe observation timestamps, source clock, freshness, caching/invalidation, query coverage, event/watch/history semantics and availability. Document pagination and gaps, partial results and stale versus live reads. No persistent observation by default unless explicitly justified and supported.

## 9. Change and execution model (PSG-030–034)

List effect classification for every operation, including discovery, read-side effects and egress. For mutations explain explicit target, plan, approval, preconditions, execution, verification, uncertainty, retries, cancellation and recovery. Separate real dry-run guarantees from estimates. Explain upstream execution and subprocess controls. If read-only, state how that restriction is enforced.

| Operation | Effects / target | Required permission | Plan/approval | Timeout/retry/cancel | Verify / recovery / limits |
|---|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD | TBD |

## 10. Security and trust (PSG-040–047)

Threat model: subjects, trust boundaries, assets, credentials, attack surfaces, direct and mediated paths, upstream authorization, package trust, data flows, audit, retention and residual risk. Identify trusted vs untrusted code and all credential holders. Declare actual enforced guarantees separately from planned features. Use canonical security architecture; never hide a missing prerequisite behind an alternate execution path.

| Permission / capability | Scope | Required / optional | Default / phase | Revocation / denial behavior | Enforcement / upstream role |
|---|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD | TBD |

| Asset / data class | Source | Allowed destination | Credential or redaction mechanism | Retention / audit | Enforcement and proof |
|---|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD | TBD |

| Security claim | Broker / process / OS / upstream; enforcement level (broker / advisory) | Available on baseline? | Evidence | Residual risk / blocked feature |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 11. Configuration and lifecycle (PSG-050, 051)

Package structure and artifact verification, install/enable/load/unload/remove states, configuration/schema, defaults, precedence, migration, lazy behavior, cleanup, persistent data ownership and no-startup-side-effects policy. List dependencies and update behavior. Describe unexpected restart and recovery.

## 12. Failure semantics (PSG-023, 034, 053)

Map domain/upstream errors to supported structured errors or statuses. Distinguish invalid inputs, denied access, unsupported functions, empty results, partial coverage, timeouts, unavailable data, stale data and cancellation. Describe fault containment and recovery.

| Failure | Result/error and coverage | Retry? | Operator remedy | Test ID |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 13. Performance and resource limits (PSG-052)

Provide measurable workload targets and budgets. Include concurrency, network calls, rate limits, timeouts, memory, buffering, disk/cache growth, startup and streaming latency as applicable. Separate enforced from advisory limits and include benchmark methodology.

| Metric | Workload/environment | Threshold | Enforcement | Acceptance test |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 14. Presentation and Deck integration (PSG-054)

Specify supported renderer hints, default columns, views/lenses, unknown data representation, non-interactive serialization, terminal fallback and Deck behavior where available. Do not require a plugin-specific renderer. Explain N/A for specialized presentation.

## 15. Automation and AI compatibility (PSG-060–062)

Specify machine-readable operation metadata, deterministic inputs/results where applicable, non-interactive invocation, data exposure/egress and approvals. List operations permitted or forbidden for assistants and the reasons. Map future Core dependencies; do not make AI functionality mandatory. Apply AIM profile for model/AI contributions.

## 16. Compatibility, versioning and documentation (PSG-046, 055, 056, 074)

Define tested Core, SDK/protocol, OS/architecture and upstream versions, supported upgrade paths, deprecation, schema compatibility and version detection. Specify packaging, signature/provenance and update/support policies. Identify user documentation, examples, troubleshooting and maintainer documentation.

| Plugin version | Core/SDK/protocol | External version | Platform | Support state / evidence |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 17. Requirements, tests and acceptance (PSG-070–072)

Assign stable IDs to plugin-specific requirements (e.g. `<PLUGIN>-001`). Define positive, negative, integration, security and failure-path tests appropriate to the release. Separate fixtures/mocks from real integration and enforcement tests. Include a clear specification-readiness gate and a release gate. List reproducible commands, test data/environment, expected outcomes and evidence locations.

| Requirement ID | Normative behavior | Acceptance test / evidence | Release |
|---|---|---|---|
| TBD | MUST ... | Given / when / then ... | TBD |

Trace every applicable PSG and profile ID. IDs may share one evidence item where it demonstrably covers all referenced conditions. Add one row per ID in the real specification.

| Guideline / profile ID | Applicability / rationale | Spec section / local requirement | Release | Required evidence | Status |
|---|---|---|---|---|---|
| PSG-001 | Applicable | §1 / TBD | TBD | TBD | Defined / pending |
| TBD | Applicable / N/A / deferred | TBD | TBD | TBD | TBD |

## 18. Release roadmap (PSG-073)

For each release specify coherent user workflows, contribution/profile scope, dependencies, exclusions and independent acceptance gates. A large plugin should have a cross-release architecture document and additive release specs; a small plugin may combine both in one document. Never claim planned features available in earlier releases.

| Release | User-visible outcome | Scope | Dependency / blocking issue | Acceptance gate |
|---|---|---|---|---|
| TBD | TBD | TBD | TBD | TBD |

## 19. Decision and dependency ledger (PSG-004, 047, 074)

| ID | Decision / conflict / missing prerequisite | State | Core contract / ADR / issue | Affected feature and release | Resolution / safe behavior |
|---|---|---|---|---|---|
| TBD | TBD | open / resolved / deferred | TBD | TBD | TBD |

List justified SHOULD deviations, not silent MUST waivers. Unresolved decisions affecting mandatory behavior block the affected slice.

## 20. Review record and revision history

| Revision / date | Change | Reviewer / decision | Evidence / ADR |
|---|---|---|---|
| TBD | TBD | TBD | TBD |

Specification approval is not implementation certification. Complete `conformance-checklist.md` independently for the target release.
