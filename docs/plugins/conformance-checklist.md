# KUANG/11 Plugin Conformance Checklist

Version: 0.2.0 — adopted 2026-12-06 (ADR-1500). Use with the [guidelines](specification-guidelines.md), [profiles](conformance-profiles.md) and [template](specification-template.md).

Plugin / package ID: TBD  
Spec revision: TBD  
Guideline revision: TBD (version and Ono-Sendai commit)  
Target release / commit: TBD  
Core / SDK / protocol baseline: TBD  
Conformance profiles / isolation and execution tier: TBD  
Reviewer / date: TBD

## A. Specification readiness (before implementation)

A checked item means review evidence exists, not that code is already implemented. Complete per release slice.

- [ ] A01 — Product intent, workflows, non-goals and release scope are coherent; a wrapper alone is not the rationale. (PSG-001–002)
- [ ] A02 — Core/plugin/external boundaries and supported extension contracts are mapped to pinned sources; profiles justified. (PSG-003–005)
- [ ] A03 — Command semantics and typed schemas, namespacing, discovery and composition are specified. (PSG-010–017)
- [ ] A04 — Context, provenance, identity, coverage, spatial/temporal behavior and unknown states are defined where applicable. (PSG-020–024)
- [ ] A05 — Every operation has declared effects; applicable plan/approval, execution, verification, cancellation, recovery and refusal behavior are defined. (PSG-030–034)
- [ ] A06 — Threat model identifies direct and mediated access, credential ownership, permission scopes, upstream role, egress, audit, trust and real runtime guarantees. (PSG-040–047)
- [ ] A07 — Lifecycle, dependency management, error handling, performance budgets, presentation and compatibility are specified. (PSG-050–056)
- [ ] A08 — Automation/AI compatibility and limits are specified; no future Core capability is represented as available. (PSG-060–062)
- [ ] A09 — Every applicable guideline/profile ID is traced to acceptance evidence; each N/A is justified. (PSG-070–072)
- [ ] A10 — Release slices, blockers, ADRs, migration and revision policy are documented. (PSG-073–074)
- [ ] A11 — All applicable profile-specific requirements are covered by concrete designs and tests.
- [ ] A12 — Mandatory unresolved dependencies/architecture decisions are resolved for the release or the affected feature is removed from scope. No conflicting Core contract is silently overridden.

Decision: `READY` / `BLOCKED` / `DRAFT`  
Review evidence and rationale: TBD

## B. Release conformance (after implementation)

Use the exact release-candidate commit and clean test environment. Run against supported Core versions. Mark inapplicable tests N/A with rationale, never PASS. Negative tests are mandatory where the corresponding boundary exists.

| Gate | Check | Evidence expected |
|---|---|---|
| B01 Contract | Manifest, contribution/schema registration, version negotiation (`kuang_api`, negotiation at load, §31.63) and compatibility | Validation output, tested versions, mismatch refusal |
| B02 UX | Commands, help, completion, inspect/explain, pipeline composition and machine output | Executed examples and collision tests |
| B03 Truth | Identity, evidence, coverage, unknown/stale data, empty vs denied, partial results | Fixtures and real upstream reads where applicable |
| B04 Scope | Effective context, cross-instance isolation of data, cache partitioning, explicit target | Cross-scope negative tests |
| B05 Effects | No hidden mutation, change/approval/verification semantics, uncertainty, retry behavior | Read-side-effect checks and mutation/partial-failure tests where applicable |
| B06 Authority | Default denial, grant, scope, revocation, refusal, upstream role | Broker and real upstream permission tests |
| B07 Security | Tier-specific guarantees, credential protection, data egress, audit and trust | Enforcement evidence, leak/redaction tests, tamper tests; OS boundary tests for OS claims |
| B08 Lifecycle | Clean install, enable/load, unload/remove, upgrade, config and persistence | Fresh environment and cleanup tests |
| B09 Resilience | Timeouts, cancellation, crash, malformed responses, bounded resources | Failure injection, performance/limit measurements |
| B10 Presentation | Typed output, rendering/fallback, supported Deck/lens behavior | Executed display and serialization examples |
| B11 Automation/AI | Structured invocation, no approval bypass, applicable prompt-injection/egress behavior | Non-interactive success/refusal and profile-specific tests |
| B12 Release | Reproducible build/test instructions, support matrix, artifact verification, documentation | Candidate evidence, versioned artifacts, verified install and examples |
| B13 Profiles | Every applicable PVD/EXE/ANA/VIS/AUT/AIM ID | Per-profile evidence linked to traceability matrix |
| B14 Dependencies | Required Core features actually available and passing applicable gates | Pinned contract and runtime evidence; no simulated enforcement claims |

Record every gate using the evidence format below. A gate may group tests but may not hide failures or exclusions.

| Gate / requirement ID | Status | Test command / review artifact | Environment and revision | Expected / actual | Evidence link / limitation |
|---|---|---|---|---|---|
| B01 | NOT RUN | TBD | TBD | TBD | TBD |
| TBD | TBD | TBD | TBD | TBD | TBD |

Allowed evidence states: `PASS`, `FAIL`, `NOT RUN`, `BLOCKED`, `N/A`, `DEFERRED`. `N/A` requires rationale. `DEFERRED` is valid only for functionality outside the release's declared scope and does not count as a pass. A missing required test, failed gate or unverified mandatory prerequisite blocks a conformance claim. Mock tests do not establish OS or upstream enforcement. Do not average security failures into a score.

## C. Final review decision

- Specification readiness: READY / BLOCKED / DRAFT.
- Release conformance: CONFORMANT FOR DECLARED SCOPE / NOT DEMONSTRATED / BLOCKED.
- Supported Core revisions and environment: TBD.
- Declared security guarantees and residual risks: TBD.
- Deferred/excluded features: TBD.
- Justified SHOULD deviations: TBD.
- Open issues and owners: TBD.
- Reviewer / date / immutable evidence link: TBD.

## D. Existing plugin baseline review

For previously released plugins, first produce a non-retroactive gap analysis. Record the current released version and actual contracts rather than assuming compliance or editing old specifications. Separate missing documentation, missing implementation, missing proof, Core blockers and genuinely inapplicable requirements. Prioritize safety and semantic correctness, then usability and operational quality. Assign each actionable gap to the responsible repository and future release or issue. A baseline review is not certification and does not silently change past guarantees.
