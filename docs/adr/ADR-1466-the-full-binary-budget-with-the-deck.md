# ADR-1466: The full binary's size budget grows by what the Deck costs

- Status: accepted — amended by ADR-1468 (its aarch64 sentence was wrong; the aarch64 budget is raised there)
- Date: 2026-12-06
- Spec refs: v0.4.1 §44.2, §50.1; ADR-0863, ADR-0864; v0.8 §42
- Decided by: owner, 2026-12-06 (proposed by the v0.8 run)

## Context

`build.ono_stripped_bytes` is ADR-0864's release size plus ten percent, 24,350,304 bytes; v0.7.1's
release build stood at 24,023,432. v0.8 adds the Deck — about 73 KB of its own code, the rest the
channels and threads it uses and the code the prompt and the Deck now share out of line — and the
release build of the candidate measures 24,386,688 bytes locally and 24,365,440 in the acceptance
image: 15–37 KB over. The run's order said to preserve every existing budget, so the candidate
does not raise it; "raising a budget is a decision and takes an ADR saying what the bytes buy".

## Decision

The budget becomes 24,750,000 bytes: the candidate's release size plus about 1.5 %, the same
headroom in bytes v0.7.1 had left (326,872), so the next release meets it as v0.8 met v0.7.1's.
The bytes buy the Deck (v0.8): the full-screen workspace, its host and its terminal handover.

## Confirmation

The owner authorised the raise on 2026-12-06, subject to the increase being sized to the
measurements. Measured with the Deck: 24,395,264 bytes (local `cargo build --release --locked -p
ono-cli`), 24,379,648 (CI's package build, run 47599683239) and 24,365,440 (the acceptance image).
The new budget leaves 354,736–384,560 bytes (1.45–1.58 %), against the 326,872 v0.7.1 had left
under the old one. aarch64's budget (21,359,924) is unchanged: it still has about 1.9 MB of
headroom over its v0.7 record. The core build's budget (7,999,999) is unchanged and no size work
is done for v0.8.0; the core binary's closeness to it stays tracked in #343.

## Consequences

- CI's packages job and the acceptance image build pass again; the core build's budget (#127)
  is unchanged.

## Alternatives considered

- A size reduction of about 40 KB elsewhere in the full build: possible, a project of its own.
- Keeping the Deck out of the default build: contradicts ADR-1453 (the deck tier in `full`).
