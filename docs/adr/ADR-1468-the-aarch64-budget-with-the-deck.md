# ADR-1468: The aarch64 shell's size budget grows by what the Deck costs there

- Status: accepted
- Date: 2026-12-06
- Spec refs: v0.4.1 §44.2, §50.1; ADR-0863, ADR-0866, ADR-1466
- Decided by: owner, 2026-12-06 (proposed by the v0.8 run)

## Context

ADR-1466 raised the x86_64 shell's budget for the Deck and stated, in its confirmation, that
aarch64's budget (21,359,924 bytes) "still has about 1.9 MB of headroom over its v0.7 record".
That was wrong. The record it read, 19,418,112 bytes in `docs/baselines/binary-size.yaml`, dates
from September (ADR-0866's cross build); no machine of the run builds aarch64, so
`cargo xtask metrics --write` never refreshed it, and the confirmation trusted it instead of a
measurement. v0.7.1's published `ono` for arm64 (`ono_0.7.1_arm64.deb`) is 21,324,648 bytes —
35,276 under the budget. The v0.8.0 release workflow (run 47637392705) built the tagged tree on its
native arm64 runner at 21,521,384 bytes: the Deck's 196,736 bytes there, 161,460 over the budget.
`package (aarch64)` and `rebuild (aarch64)` failed on it and nothing was published.

## Decision

`build.ono_aarch64_stripped_bytes` becomes 21,850,000 bytes: the measured size plus about 1.5 %
(328,616 bytes), the rule ADR-1466 applied to x86_64. The bytes buy the Deck on aarch64. The x86_64,
core and `kuang-compile` budgets are unchanged. ADR-1466's aarch64 sentence is superseded by this
ADR; the rest of ADR-1466 stands.

## Consequences

- The release workflow's aarch64 jobs pass the budget again; a `workflow_dispatch` run on the
  release line proves it before the tag is created again (the owner's decision: `v0.8.0`, pushed but
  never released, is re-created on the commit that carries this ADR).
- `docs/baselines/binary-size.yaml` keeps its stale aarch64 figure until a machine that builds
  aarch64 runs `metrics --write`; `docs/STATE.md` records that a budget check must read a
  published or CI-built aarch64 binary, not that figure.

## Alternatives considered

- Raising it just past the measurement (about 39 KB of headroom, as v0.7.1 had): the next release
  with any growth fails the same way.
- A size reduction of about 165 KB on aarch64: a project of its own, which the owner ruled out for
  v0.8.0.
