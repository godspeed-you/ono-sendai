# ADR-1500: Plugin specifications follow versioned review guidelines in `docs/plugins/`

- Status: accepted
- Date: 2026-12-06
- Spec refs: base §31.5, §31.10, §31.16, §31.20, §31.22, §31.27, §31.36, §31.41, §31.43,
  §31.63, §31.64; v0.4.1 §16–§17, §19.1; External System Provider Specification §3, §5;
  K11P; K11A; Security Specification 01; ADR-0442, ADR-0448, ADR-0600, ADR-1034, ADR-1035
- Decided by: agent, on the owner's request to adopt the proposal package
  `kuang11-plugin-specification-guidelines-v0.1.0.zip` (sha256 `a0915a86…1391457`)

## Context

KUANG/11 has contracts for what a package is and may do — the manifest, contribution registries,
capabilities, permissions, lifecycle, the confinement controls, K11P and K11A, and the External
System Provider Specification for providers. It had no document that says how a plugin
*specification* is written and reviewed: which questions it must answer, which evidence a review
asks for, and how a conformance claim is kept honest. The Kubernetes provider wrote its own
specification without one.

The owner supplied a four-document proposal (guidelines with stable requirement IDs PSG-001 …
PSG-074, six conformance profiles, an authoring template and a conformance checklist), to be
adopted documentation-only after validation against the canonical contracts. Read against the
contracts at v0.8.0 (`f31bd7a9`; `4bd87e61` differs only in run evidence), the proposal held no
contradiction that needs an architecture decision, and several wordings that drifted from Core
vocabulary:

- it named a "runtime tier", where Core has the isolation tiers T0–T3 of `lifecycle.v1.yaml` and
  the execution tiers `native-confined`, `wasm` and the unavailable `native-isolated` of
  `kuang_confinement_controls.yaml`;
- "profile" collided with K11P's access profiles (`minimal`, `recommended`, `operate`) and v0.7's
  presentation profiles;
- its native-tier paragraph described the boundary loosely, where v0.4.1 §19.1's terminology
  contract fixes the wording and the confinement table lists every control;
- its sources omitted base §31, the KUANG/11 contracts, K11P/K11A and the change, spatial and
  temporal contracts, which define the behavior several PSG IDs ask about;
- the EXE profile's trigger ("starts processes") would have caught every native plugin, whose own
  process Core spawns;
- it did not say how a plugin repository pins the guidelines;
- PSG-050 ("separate installing from granting authority") contradicted K11P, whose install
  transaction persists the grants the user consented to; and PSG-043 did not cover the
  provider-native authentication the External System Provider Specification §8.2 permits.
  Both surfaced in the Kubernetes baseline review (`docs/plugins/reviews/`).

## Decision

1. The four documents live in `docs/plugins/`: `specification-guidelines.md`,
   `conformance-profiles.md`, `specification-template.md`, `conformance-checklist.md`. They are
   indexed from `README.md`, `CONTRIBUTING.md` (the entry point for writing or reviewing a plugin
   specification) and AGENTS.md §2.
2. Authority: the guidelines are review guidance and rank below every level of AGENTS.md §5. A
   guideline that disagrees with a specification or a contract is the defect. They create no
   runtime protocol, manifest field, extension role, security mechanism or release scope, and no
   gate is derived from them.
3. Versioning: the adopted text is version 0.2.0; 0.1.0 is the proposal, imported verbatim in the
   commit before the adoption so the reconciliation is its own diff. A new version keeps every
   ID, retires rather than reuses one, and records its changes in the guidelines' §11. Plugin
   repositories pin the guidelines by version and by full Ono-Sendai commit id or tag.
4. The reconciliation keeps every requirement ID and its meaning and changes only what the
   contracts already decide: Core vocabulary (§1.3), contract citations in PSG-004, 010, 014, 021,
   022, 031, 041, 042, 043, 046, 050, 052, 054, 055, 062 and in PVD-06, EXE-02, EXE-05, VIS-01,
   AIM-01, AIM-03, the EXE and AUT triggers, the native-tier statement in the terminology contract's
   words, and the pinning rule. The list is in the guidelines' §11.
5. Existing plugins are reviewed by a baseline gap report, kept under `docs/plugins/reviews/`;
   their released specifications and guarantees stay as published. The first is
   `ono-sendai-kubernetes-v0.2.3-baseline.md`.
6. This record is numbered 1500 although the highest ADR on `implementation` is 1468: the v0.9 run
   in flight on `implementation-v090` continues from 1469, and a number from its range would merge
   as a second record with the same number. Numbers stay monotonic; 1471–1499 are left to that run.

## Consequences

- A plugin author has one place to start and a checklist that maps every PSG ID to evidence; a
  reviewer can say READY, BLOCKED or DRAFT for a specification and CONFORMANT FOR DECLARED SCOPE,
  NOT DEMONSTRATED or BLOCKED for a release, without anything being certified by the documents
  themselves.
- The consistency of the four files (unique IDs, every universal ID in template and checklist,
  resolving links and paths, the terminology contract) was checked by a script outside the
  repository at adoption. Nothing in the gate checks it yet.
- `docs/plugins/` is not in `xtask::affected::HARNESS`, so a change there makes the local gate test
  every package; and it is not among the terminology contract's user-facing documents. Both are
  xtask changes with tests of their own, recorded in `docs/STATE.md`, and outside a
  documentation-only adoption.
- A central conformance suite in Core/SDK remains a recommendation (guidelines §10), not a
  decision.

## Alternatives considered

- `docs/specs/kuang11/` beside K11P and K11A — rejected: that directory holds narrative
  specifications, which AGENTS.md treats as immutable, and the guidelines are meant to evolve by
  version.
- `docs/architecture/` — rejected: an architecture specification is normative for the extension
  boundary it defines and sits beside level 2; review guidance placed there would read as a
  contract.
- Adopting the proposal verbatim — rejected: its vocabulary contradicted the contracts in the
  places listed above, and the package itself asked for validation first.
- Folding the four documents into one — rejected: the template, the normative guidelines, the
  profiles and the evidence checklist are used at different moments by different people, and the
  package keeps them apart on purpose.
