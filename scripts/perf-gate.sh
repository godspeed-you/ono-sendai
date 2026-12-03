#!/usr/bin/env bash
# The performance gate of a release (docs/ACCEPTANCE.md section 4.13.15, ADR-1386, ADR-1388): this
# tree's release `ono` against the previous release's, sampled alternately on this host, every
# row held to the relative tolerance, and the keystroke rows to the figure recorded for this host
# in docs/contracts/hardening/performance_relative_baseline.json.
#
# The previous release is the newest `v*` tag reachable from HEAD that is not HEAD's own: on a
# tagged HEAD — the release check run again after tagging — `git describe` names HEAD itself, and
# the gate would compare this tree with itself (RE-REV S2, ADR-1392). `ONO_PERF_REFERENCE=<path>`
# names its binary; otherwise the tag's tree is exported into target/perf-reference/<tag> and
# built there once, as a release, and a cached build that does not report the tag's version is
# built again. `perf --against` refuses a reference with the candidate's bytes, version or commit.
# Every build is offline (ADR-1393): a previous release whose crates are not in the local cargo
# cache fails the gate with the `cargo fetch` that would cache them, run by whoever decides to.
#
# Exit status as `perf --compare` (ADR-0909): 0 every row held, 3 a row regressed, 4 a row could
# not be adjudicated (a keystroke row on a host no figure was recorded for). Anything but 0 fails.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

reference="${ONO_PERF_REFERENCE:-}"
if [[ -z "$reference" ]]; then
  own=()
  while read -r at_head; do
    [[ -n "$at_head" ]] && own+=(--exclude "$at_head")
  done < <(git tag --points-at HEAD --list 'v[0-9]*')
  tag="$(git describe --tags --abbrev=0 --match 'v[0-9]*' "${own[@]}" HEAD)"
  if [[ "$(git rev-parse "$tag^{commit}")" == "$(git rev-parse HEAD)" ]]; then
    printf 'perf-gate: %s is the commit under test, not a previous release\n' "$tag" >&2
    exit 1
  fi
  tree="$PWD/target/perf-reference/$tag"
  reference="$tree/target/release/ono"
  expected="ono ${tag#v}"
  if [[ -x "$reference" && "$("$reference" --version 2>/dev/null)" != "$expected" ]]; then
    printf 'perf-gate: the cached %s does not report %s; building it again\n' "$reference" "$expected"
    rm -f "$reference"
  fi
  if [[ ! -x "$reference" ]]; then
    printf 'perf-gate: building the previous release, %s, in %s\n' "$tag" "$tree"
    rm -rf "$tree"
    mkdir -p "$tree"
    git archive "$tag" | tar -x -C "$tree"
    # Offline: the release check does not reach the network on its own (RE-REV N3, ADR-1393).
    # A reference whose crates are not all cached fails here, naming the explicit fetch.
    host="$(rustc -vV | sed -n 's/^host: //p')"
    if ! (cd "$tree" && cargo fetch --locked --offline --target "$host"); then
      printf 'perf-gate: the dependencies of %s are not in the local cargo cache, and the gate builds
' "$tag" >&2
      printf 'perf-gate: offline. Fetch them explicitly, then run the gate again:
' >&2
      printf 'perf-gate:   (cd %s && cargo fetch --locked)
' "$tree" >&2
      exit 1
    fi
    (cd "$tree" && cargo build --release --locked --offline --package ono-cli)
  fi
  if [[ "$("$reference" --version 2>/dev/null)" != "$expected" ]]; then
    printf 'perf-gate: the build of %s reports %s, not %s\n' "$tag" "$("$reference" --version 2>&1 || true)" "$expected" >&2
    exit 1
  fi
fi

printf 'perf-gate: this tree against %s (%s)\n' "$reference" "$("$reference" --version)"
cargo build --release --locked --offline --package ono-cli --package xtask
target/release/xtask perf --against "$reference"
