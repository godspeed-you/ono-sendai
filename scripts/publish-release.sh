#!/usr/bin/env bash
# Publishes a release, in the order §49.1 and §49.4 draw it (ADR-0532).
#
#     verify -> draft -> upload -> check what is attached, by digest -> publish
#
# The order is the whole point. A release that becomes visible before its inventory has been
# checked is the partially populated release §49.4 asks the workflow to avoid: it looks complete,
# and somebody downloads a package that is not there or not whole.
#
# Nothing here builds anything. The bytes it attaches were produced by the `package` job,
# installed and proven by `scripts/package-check.sh` in that same job, and carried here unchanged;
# §48.4 forbids rebuilding after the tests and uploading the rebuild. `--tested` is where that is
# checked, by hash, before this script runs.
#
# usage: scripts/publish-release.sh --tag <tag> [--dir <dir>]
set -euo pipefail
# A function run inside `$(…)` stops at its first failure too, rather than answering half a state.
shopt -s inherit_errexit

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

tag=""
dir="dist"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --tag) tag="$2"; shift 2 ;;
    --tag=*) tag="${1#--tag=}"; shift ;;
    --dir) dir="$2"; shift 2 ;;
    --dir=*) dir="${1#--dir=}"; shift ;;
    *) echo "usage: scripts/publish-release.sh --tag <tag> [--dir <dir>]" >&2; exit 2 ;;
  esac
done
if [[ -z "$tag" ]]; then
  echo "publish-release: --tag names the release being published" >&2
  exit 2
fi
if ! command -v gh >/dev/null 2>&1; then
  echo "publish-release: the GitHub CLI is not installed" >&2
  exit 127
fi

# `gh` reads which repository to act on from the git remote of the directory it runs in, and the
# directory this script publishes from is the artifact directory — which in the release workflow
# sits beside the checkout rather than inside it (`actions/checkout` with `path: repository`). The
# first real tag found that out: every verification passed and `gh release create` then died with
# "not a git repository". So the repository is named rather than inferred — from the environment
# where Actions states it, and from the checkout this script belongs to otherwise, which is what a
# maintainer running it from anywhere gets (ADR-0579).
if [[ -z "${GH_REPO:-}" ]]; then
  if [[ -n "${GITHUB_REPOSITORY:-}" ]]; then
    export GH_REPO="$GITHUB_REPOSITORY"
  elif origin="$(git -C "$repo" remote get-url origin 2>/dev/null)"; then
    GH_REPO="$(printf '%s' "$origin" | sed -E 's#^(git@github\.com:|ssh://git@github\.com/|https://github\.com/)##; s#\.git$##')"
    export GH_REPO
  fi
fi
if [[ -z "${GH_REPO:-}" ]]; then
  echo "publish-release: no repository to publish to. Actions states one in GITHUB_REPOSITORY," >&2
  echo "publish-release: and a checkout states one in its origin remote; this environment has" >&2
  echo "publish-release: neither, and guessing which repository to write a release to is not a" >&2
  echo "publish-release: guess this script may make." >&2
  exit 2
fi

cd "$dir"
dir="$PWD"
step() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

# --- 1. verify, before anything exists on the release ---------------------------------------

step "verifying $tag before publishing it"
bash "$repo/scripts/verify-release.sh" --dir "$dir"

# --- 2. a draft, so nothing half-populated is ever visible -----------------------------------

# The release note this repository wrote for this tag, where there is one. `docs/releases/v0.4.1.md`
# is held against the checklist on every gate run (ADR-0577), so it is the document that already
# has to agree with what was and was not delivered — and a release whose page says less than that
# document does is a release that made the reader look for it. Its first line is the title, the
# way `v0.4.0`'s page carries it (ADR-0580).
#
# `--generate-notes` stays the fallback rather than the default: a tag with no written note gets
# the commit range, which is worth more than an empty page.
notes="$repo/docs/releases/$tag.md"
draft=(--draft)
if [[ -f "$notes" ]]; then
  draft+=(--notes-file "$notes" --title "$(sed -n '1s/^# //p' "$notes")")
else
  echo "publish-release: no $notes; the page carries the generated commit range instead" >&2
  draft+=(--generate-notes --title "$tag")
fi

# Which releases carry this tag, and whether each is still a draft — asked of the API, which lists
# drafts as well, and never inferred from a failed `gh release view`, which reads the same for "no
# such release" and for an outage or a missing token. A state this script cannot read is a state
# it does not write into (ADR-1487).
releases_of_tag() {
  gh api --paginate "repos/$GH_REPO/releases?per_page=100" \
    --jq ".[] | select(.tag_name == \"$tag\") | \"\(.id) \(.draft)\""
}
release_state() {
  local listed
  if ! listed="$(releases_of_tag)"; then
    echo "publish-release: the releases of $GH_REPO could not be read; the state of $tag is unknown," >&2
    echo "publish-release: and a release whose state is unknown is not written to (ADR-1487)" >&2
    exit 1
  fi
  printf '%s' "$listed" | sed '/^$/d'
}
# The one draft this run may write into: refuses a published release (a delayed or duplicate run
# of the workflow must never replace what was published and verified), and more than one release
# under the tag (what two runs drafting at once leave behind; which one a call reaches is not
# defined).
the_draft() {
  local state count
  state="$(release_state)" || exit 1
  count="$(printf '%s' "$state" | grep -c . || true)"
  if [[ "$count" -gt 1 ]]; then
    echo "publish-release: $count releases carry $tag; another run may be publishing it. Nothing is" >&2
    echo "publish-release: written; a person decides which draft to keep (ADR-1487)" >&2
    exit 1
  fi
  if [[ "$count" -eq 1 && "${state#* }" != "true" ]]; then
    echo "publish-release: $tag is already published; a published release is never replaced (ADR-1487)" >&2
    exit 1
  fi
  printf '%s' "${state%% *}"
}

step "drafting $tag"
release_id="$(the_draft)"
if [[ -z "$release_id" ]]; then
  gh release create "$tag" "${draft[@]}"
  release_id="$(the_draft)"
  if [[ -z "$release_id" ]]; then
    echo "publish-release: the draft of $tag is not listed after it was created; nothing more is written" >&2
    exit 1
  fi
else
  echo "publish-release: $tag exists as a draft; completing it"
fi

# --- 3. upload what is not there yet, and never replace ---------------------------------------
#
# An asset the draft already holds is compared by digest: byte-identical — an earlier run of this
# release that stopped half-way, whose builds are reproducible — it stays and is not uploaded
# again; different bytes are not replaced, because which of the two is right is a person's
# judgement and a release run cannot make it. Nothing is uploaded with `--clobber`: if another run
# attaches the same name between the check and the upload, the upload fails rather than
# overwriting it (ADR-1487).

step "uploading the assets of $tag"
mapfile -t assets < <(find . -maxdepth 1 -type f -printf '%f\n' | LC_ALL=C sort)
if [[ ${#assets[@]} -eq 0 ]]; then
  echo "publish-release: $dir holds nothing to publish" >&2
  exit 1
fi
present="$(mktemp -d)"
trap 'rm -rf "$present"' EXIT
if ! held="$(gh api --paginate "repos/$GH_REPO/releases/$release_id/assets?per_page=100" --jq '.[] | "\(.id) \(.name)"')"; then
  echo "publish-release: the assets of the draft of $tag could not be read; nothing is uploaded" >&2
  exit 1
fi
for asset in "${assets[@]}"; do
  id="$(printf '%s\n' "$held" | awk -v name="$asset" '$2 == name { print $1 }')"
  if [[ -n "$id" ]]; then
    gh api "repos/$GH_REPO/releases/assets/$id" -H 'Accept: application/octet-stream' > "$present/$asset"
    if [[ "$(sha256sum < "$present/$asset")" != "$(sha256sum < "$dir/$asset")" ]]; then
      echo "publish-release: the draft of $tag holds $asset with other bytes than were verified here;" >&2
      echo "publish-release: it is not replaced, and the draft stays a draft (ADR-1487)" >&2
      exit 1
    fi
    echo "publish-release: $asset is already attached, byte-identical"
  else
    if ! gh release upload "$tag" "$asset"; then
      echo "publish-release: $asset could not be attached — another run may have attached it; nothing" >&2
      echo "publish-release: was replaced, and the draft stays a draft (ADR-1487)" >&2
      exit 1
    fi
  fi
done

# --- 4. the asset inventory ------------------------------------------------------------------
#
# By digest rather than by name: an upload that truncated has the right name and the wrong bytes,
# and a count of files cannot tell the difference (§62.6).

step "checking the asset inventory of $tag"
published="$(mktemp -d)"
trap 'rm -rf "$present" "$published"' EXIT
mapfile -t attached < <(gh release view "$tag" --json assets --jq '.assets[].name' | LC_ALL=C sort)
if [[ "${assets[*]}" != "${attached[*]}" ]]; then
  echo "publish-release: the release holds [${attached[*]}] and $dir holds [${assets[*]}]" >&2
  echo "publish-release: the draft stays a draft (spec §49.4)" >&2
  exit 1
fi
gh release download "$tag" --dir "$published"
for asset in "${assets[@]}"; do
  here="$(sha256sum "$dir/$asset" | cut -d' ' -f1)"
  there="$(sha256sum "$published/$asset" | cut -d' ' -f1)"
  if [[ "$here" != "$there" ]]; then
    echo "publish-release: $asset is $there on the release and $here here" >&2
    echo "publish-release: the draft stays a draft (spec §49.4, §62.6)" >&2
    exit 1
  fi
done
( cd "$published" && sha256sum --check --strict SHA256SUMS >/dev/null )
echo "publish-release: ${#attached[@]} assets, each byte-identical to what was verified here"

# --- 5. and only now is it a release ---------------------------------------------------------

# The release is read once more: still the one draft this run filled. Another run that published it
# or drafted a second one meanwhile leaves this run nothing to do but stop (ADR-1487).
step "publishing $tag"
if [[ "$(the_draft)" != "$release_id" ]]; then
  echo "publish-release: the draft of $tag changed while it was being filled; it is not published" >&2
  exit 1
fi
gh release edit "$tag" --draft=false
printf '\033[1;32mpublish-release: %s published, %d assets\033[0m\n' "$tag" "${#attached[@]}"
