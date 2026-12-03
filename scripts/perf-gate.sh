#!/usr/bin/env bash
# The performance gate of a release (docs/ACCEPTANCE.md section 4.13.15, ADR-1386, ADR-1388): this
# tree's release `ono` against the previous release's, sampled alternately on this host, every
# row held to the relative tolerance, and the keystroke rows to the figure recorded for this host
# in docs/contracts/hardening/performance_relative_baseline.json.
#
# The previous release is the newest `v*` tag reachable from HEAD. `ONO_PERF_REFERENCE=<path>`
# names its binary; otherwise the tag's tree is exported into target/perf-reference/<tag> and
# built there once, as a release.
#
# Exit status as `perf --compare` (ADR-0909): 0 every row held, 3 a row regressed, 4 a row could
# not be adjudicated (a keystroke row on a host no figure was recorded for). Anything but 0 fails.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

reference="${ONO_PERF_REFERENCE:-}"
if [[ -z "$reference" ]]; then
  tag="$(git describe --tags --abbrev=0 --match 'v[0-9]*' HEAD)"
  tree="$PWD/target/perf-reference/$tag"
  reference="$tree/target/release/ono"
  if [[ ! -x "$reference" ]]; then
    printf 'perf-gate: building the previous release, %s, in %s\n' "$tag" "$tree"
    rm -rf "$tree"
    mkdir -p "$tree"
    git archive "$tag" | tar -x -C "$tree"
    (cd "$tree" && cargo build --release --locked --package ono-cli)
  fi
fi

printf 'perf-gate: this tree against %s (%s)\n' "$reference" "$("$reference" --version)"
cargo build --release --locked --package ono-cli --package xtask
target/release/xtask perf --against "$reference"
