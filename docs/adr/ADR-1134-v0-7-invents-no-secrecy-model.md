# ADR-1134: v0.7 invents no secrecy model — rich and plain derive from one descriptor

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §2 invariant 23, §6.5, §17.2, §17.4, §32.4, §32.5, §34.3; v0.2 §17.5, §20.2
- Issues: #225 (Phase A decision D7, collision C13); implemented by #229, #233, #238
- Decided by: agent (autonomous)
- Amends: ADR-0245 (threat T8's claim of a `Secret` semantic type)

## Context

v0.7 §32.4: "Rich summaries MUST NOT accidentally surface fields that plain views correctly redact.
Security filtering occurs before or during view-description construction according to the existing
secrecy contract." §17.2 and §17.4 add secrecy restrictions to a `ResultRef`.

The existing secrecy contract is pattern redaction of *text* at retention: ADR-0262 applies the
history `Policy` to retained results ("Where a secret is *rendered* it is still shown"), and
ADR-0624 makes redaction a property of the argument type for ledgers and says "There is also no
`Secret` value type in this tree". ADR-0245's threat table, row T8, still claims "a `Secret` semantic type
with redacted default rendering", which contradicts ADR-0624. No schema field carries a sensitivity
flag.

## Decision

1. **The inherited secrecy contract is ADR-0262 plus ADR-0624.** v0.7 adds no secret type, no
   sensitivity flag and no render-time redaction model (§2 invariant 23).
2. **Rich and plain output derive from the same descriptor** (ADR-1131), so a rich projection can
   never show a field the plain one omits; #229's test holds that for every rich projection of a
   redacted value.
3. **A `ResultRef`'s sensitive exclusion uses the history `Policy`** (ADR-1132): a value the policy
   redacts is retained redacted or not at all, as ADR-0262 already does, and the reference says so.
4. **Structured history applies the same `Policy` as command history** (§32.5), and presentation
   tracing records no result payload by default (§34.3, #238).
5. **ADR-0245's T8 claim of a `Secret` type is superseded by this record.** T8's protection is the
   secret-aware history policy its proofs already test; the type it names does not exist.

## Consequences

- A future field-level sensitivity marker needs its own ADR and a contract key; v0.7 does not
  pre-empt it.
- ADR-0245's status line records the amendment; its proofs are unchanged.

## Alternatives considered

- **A field-level `sensitive` schema key in v0.7.** Rejected: a new secrecy model is not
  presentation, and §2 invariant 23 forbids building one for a release that only presents.
