# ADR-1481: The core binary's budget grows by the page a security fix costs

- Status: accepted
- Date: 2026-12-07
- Spec refs: #127, #343; v0.4.1 §44.2, §50.1; ADR-0863, ADR-0864, ADR-0867, ADR-0912
- Decided by: owner, 2026-12-07 (proposed by the v0.9 run)

## Context

`build.ono_core_stripped_bytes` holds the static core build (`ono` without its enhancements, musl,
the release profile of ADR-0863) to 7,999,999 bytes: #127's exit test, "a static binary under
8 MB", which ADR-0912 read as decimal megabytes, the stricter reading. #343 recorded that the core
binary stood within 10 KB of it after v0.7.1, and asked for a stated margin and a recorded decision
before the next change to the core profile.

On 2026-12-07 two advisories were published against serde_json 1.0.151 — RUSTSEC-2026-0649
(deserializing a `RawValue` from a `Map` skipped JSON validation) and RUSTSEC-2026-0650 (a crafted
`$serde_json::private::RawValue` key in untrusted input could overflow the stack) — and the v0.9
release check failed on them. Their stated solution, serde_json 1.0.157 (8475ec1b, f7920423), adds
3,712 bytes of code to the core build: the core's `.text` grew from 5,242,531 to 5,246,243 bytes.
The stripped binary is laid out in 4,096-byte pages, and before the update its `.text` ended 285
bytes short of the next page boundary; after it, `.text` ends at 5,573,987, past the boundary at
5,570,560, and every later section moves one page on. The binary grew from 7,998,048 to
**8,002,144 bytes** — 2,145 over the budget — measured by `scripts/build-core.sh` locally and by
CI's core-build job (run 47798465411).

Size work was tried that would keep the security fix and every v0.9 fix: serde_json alone at
`opt-level = "z"` in a scratch copy brought `.text` under the boundary (5,241,923 bytes, ending at
5,569,667) but carried another section across one, and the binary measured 8,006,240 bytes. Taking
the v0.9 changes out of the core (the in-stream refusal's fallback to polling, ADR-1479; a
subscription's failure, ADR-1476) would undo fixes; suppressing the advisories or pinning the
vulnerable version is no option.

## Decision

1. `build.ono_core_stripped_bytes` becomes **8,040,000 bytes**. At the measured 8,002,144 it
   leaves **37,856 bytes** — nine pages — of stated margin, which is #343's acceptance criterion.
2. #127's exit test as ADR-0912 read it ("under 8,000,000 bytes") no longer holds; the core build is
   still under 8 MiB (8,388,608 bytes) and stays static, musl, and free of the enhancements. The
   bytes buy the fix of RUSTSEC-2026-0649 and RUSTSEC-2026-0650 in the core build.
3. Every other budget is unchanged: `build.ono_stripped_bytes` 24,750,000 (x86_64, measured
   24,453,376), `build.ono_aarch64_stripped_bytes` 21,850,000 (21,587,048), and the two
   `kuang-compile` budgets (7,440,288 and 5,706,576 measured).
4. The size control of ADR-0863 stands: a budget is raised only by a decision that says what the
   bytes buy, and this one is bounded to the page the fix cost plus the margin above.

## Confirmation

The owner authorised raising the budget to 8,040,000 bytes on 2026-12-07, with the other budgets
retained. `docs/baselines/binary-size.yaml` records what the recording machine built from the
candidate's tree, as it always does (ADR-0864): the core binary from `scripts/build-core.sh`
(8,002,144); `ono` and `kuang-compile` for x86_64 from `scripts/package.sh` (24,453,376; 7,440,288 —
the same bytes as the release workflow's native package build); and, for aarch64, a cross build by
`scripts/package.sh --target aarch64-unknown-linux-gnu` (21,529,904; 5,645,224). The aarch64 figures
had not been refreshed since an earlier build (19,418,112 and 5,591,976) because no aarch64 build had
been made where the record is written. What ships on aarch64 is the native runner's build, and the
budgets apply to it (ADR-0866): release run 47798485969 measured 21,587,048 and 5,706,576 bytes —
0.26 % and 1.07 % above the cross build, both within their budgets.

## Consequences

- CI's core-build job, the core acceptance image and `spec-check` hold the core binary to the new
  budget.
- #343 is satisfied: the budget and the recorded figure leave a stated margin (37,856 bytes), and
  this ADR records the decision. The page-granular layout stays a long-term concern for the core
  build — a small addition can cost a whole page — and the margin, not size work, absorbs it.

## Alternatives considered

- Keeping 7,999,999 and the vulnerable serde_json: refused; an advisory is fixed, not waived.
- The minimal budget of about 8,003,000: it would leave 856 bytes, and the next change to the core
  profile would cross the next page.
- A general size reduction of the core build: a project of its own, not a release fix.
