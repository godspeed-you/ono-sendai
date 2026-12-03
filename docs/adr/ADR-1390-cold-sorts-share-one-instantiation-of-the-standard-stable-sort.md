# ADR-1390: Cold sorts share one instantiation of the standard stable sort

- Status: accepted
- Date: 2026-12-03
- Spec refs: v0.4.1 §35.3 (binary size); v0.7 §30.4
- Issues: #239
- Decided by: agent (autonomous)
- Follows: ADR-0863 and ADR-0912 (the static core binary and its 7,999,999-byte budget),
  ADR-1389 (the file table's memory fix waits for room in that budget)

## Context

ADR-1389's fix grows the static core binary by about 1.2 KB of code and 0.35 KB of unwind
tables, and the binary, at 7,998,016 bytes, had 826 bytes of room in its executable segment and
212 in its read-only one before the next segment moves a page. The budget is the release's
static-core requirement and is not raised; the room has to be found in what the binary already
carries, without changing what it does.

The symbol table of an unstripped core build (`CARGO_PROFILE_RELEASE_STRIP=none`, otherwise the
recipe of `scripts/build-core.sh`) names where it is: 48 instantiations of the standard library's
stable sort — `quicksort`, `drift::sort`, `driftsort_main`, `smallsort`, `median3_rec`, about
230 KB together — one per call site of `sort_by` or `sort_by_key`, because a closure is part of
the sort's type. Most sort a handful of elements, once, off any hot path: a provider's bindings,
a device list, the layers of a setting, completion candidates.

## Decision

1. **`ono_core::order::sort_stable_by(items, &|a, b| …)`** sorts a slice stably by a comparison
   passed as `&dyn Fn`. It sorts the indices `0..len` — one `#[inline(never)]` function, the one
   instantiation of the standard stable sort every caller shares — and then moves the elements
   into that order by walking each cycle of the permutation once. A stable sort of the indices
   keeps equal elements in their original order, so the result is `sort_by`'s, element for
   element; `sort_by_key(f)` becomes `sort_stable_by(&|a, b| f(a).cmp(&f(b)))`, which is how
   `sort_by_key` compares.
2. **Where it is used:** a sort whose input is the shell's own short list — not user data in
   bulk. The `sort` transform and `aggregate`'s samples keep `sort_by`: a comparison through the
   trait object is an indirect call, and those sorts run over whatever a pipeline holds.
3. **Each conversion is a `refactor:` commit with no test changed**, measured with
   `scripts/build-core.sh` as CI runs it, and its commit states the bytes it saved.

## Consequences

- The first conversion — the helper and five call sites in `ono-core` and `ono-provider-linux` —
  took the core binary from 7,998,016 to 7,969,344 bytes (−28,672: code −35,200, unwind tables
  −2,264). The later commits state theirs.
- A new cold sort should use `sort_stable_by`; a `sort_by` on a short list costs the core
  binary about 4.5 KB.
- Behaviour is held by the callers' existing tests; the helper was also checked against
  `sort_by` on 4,000 random inputs of up to 200 elements with repeated keys while it was written.

## Alternatives considered

- **`sort_unstable_by`.** Rejected: a different order among equal elements is a behaviour change,
  and unstable sorts are instantiated per call site as well.
- **A function pointer instead of a closure.** Shares an instantiation only among sites sorting
  the same element type; most of these sort different types.
- **Raise the budget.** Not this run's to do (ADR-1389).
